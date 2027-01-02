use super::pet::{Kind, Pet, PetKeeper, FULL_HUNGER};
use crate::comp::inventory::{apply_inventory_tx, item_from_stored};
use crate::comp::player::Player;
use crate::game::jobs::Gain;
use crate::persistence::{retry_rolled_back, ProgressionWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use silkroad_agent_persistence::CharacterWorldItem;
use silkroad_data::DataEntry;
use silkroad_game_base::{InventoryChange, Item};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(crate) struct StoredPet {
    id: i64,
    scroll_ref: i32,
    model_ref: i32,
    name: String,
    settings: i64,
    expires_at: i64,
    experience: i64,
    hunger: i32,
    hp: Option<i64>,
    pub(super) summoned: bool,
    items: Vec<CharacterWorldItem>,
    fellow: Option<super::fellow::Fellow>,
}

type PetRow = (i64, i32, i32, String, i64, i64, i64, i32, Option<i64>, bool);
type ItemRow = (i64, i16, i32, i16, Option<i64>, i16, Option<i32>, Vec<i64>, i16, Vec<i64>);

// Reserve a disjoint high range for the one recovery bag per character.
// The world uses owner-local pet 0. Only the bag persists, never the summon.
pub(super) const CALLED_BASE: i64 = i64::MAX - u32::MAX as i64;

fn called_id(character: u32) -> i64 {
    CALLED_BASE + i64::from(character)
}

fn decode_item(row: ItemRow) -> Result<CharacterWorldItem, sqlx::Error> {
    let (pet, slot, reference, upgrade, variance, amount, durability, magic, advanced, sockets) = row;
    let invalid = || sqlx::Error::Decode(format!("invalid item in slot {slot} of pet {pet}").into());
    Ok(CharacterWorldItem {
        magic: std::array::from_fn(|i| magic.get(i).copied().unwrap_or_default() as u64),
        advanced: advanced.try_into().map_err(|_| invalid())?,
        sockets: sockets.try_into().map_err(|_| invalid())?,
        durability: durability.map(|value| value.max(0) as u32),
        reference_id: reference as u32,
        upgrade_level: upgrade.try_into().map_err(|_| invalid())?,
        variance: variance.map(|value| value as u64),
        slot: slot.try_into().map_err(|_| invalid())?,
        amount: amount.try_into().map_err(|_| invalid())?,
    })
}

fn stored_id(character: u32, id: u64) -> i64 {
    if id == super::summons::CALLED { called_id(character) } else { id as i64 }
}

// Run behind all accepted deals for this account. A sale or wreck may have
// already removed some or all of the stacks still visible in the world.
pub(super) async fn unload(pool: &PgPool, character: u32, pet: u64) -> Result<Vec<Item>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let rows: Vec<ItemRow> = sqlx::query_as(
        "WITH dismissed AS (
            UPDATE character_pets SET summoned = false
            WHERE character_id = $1 AND id = $2 RETURNING id
         )
         DELETE FROM character_pet_items i USING dismissed d WHERE i.pet_id = d.id
         RETURNING i.pet_id, i.slot, i.item_obj_id, i.upgrade_level, i.variance, i.amount,
                   i.durability, i.magic, i.advanced, i.sockets",
    )
    .bind(character as i32)
    .bind(stored_id(character, pet))
    .fetch_all(&mut *tx)
    .await?;
    let mut cargo = Vec::with_capacity(rows.len());
    for row in rows {
        let item = item_from_stored(&decode_item(row)?)
            .filter(|item| super::is_trade_goods(item.reference) && item.stack_size() > 0)
            .ok_or_else(|| sqlx::Error::Decode("invalid transport cargo".into()))?;
        cargo.push(item);
    }
    tx.commit().await?;
    Ok(cargo)
}

pub(crate) async fn load(pool: &PgPool, character: u32) -> Result<Vec<StoredPet>, sqlx::Error> {
    load_on(&mut *pool.acquire().await?, character).await
}

pub(super) async fn load_on(conn: &mut sqlx::PgConnection, character: u32) -> Result<Vec<StoredPet>, sqlx::Error> {
    let pets: Vec<PetRow> = sqlx::query_as(
        "SELECT id, scroll_ref, model_ref, name, settings, expires_at, experience, hunger, hp, summoned
         FROM character_pets WHERE character_id = $1",
    )
    .bind(character as i32)
    .fetch_all(&mut *conn)
    .await?;
    let rows: Vec<ItemRow> = sqlx::query_as(
        "SELECT i.pet_id, i.slot, i.item_obj_id, i.upgrade_level, i.variance, i.amount, i.durability,
                i.magic, i.advanced, i.sockets
         FROM character_pet_items i JOIN character_pets p ON p.id = i.pet_id
         WHERE p.character_id = $1 ORDER BY i.pet_id, i.slot",
    )
    .bind(character as i32)
    .fetch_all(&mut *conn)
    .await?;
    let mut items = HashMap::<i64, Vec<CharacterWorldItem>>::new();
    for row in rows {
        items.entry(row.0).or_default().push(decode_item(row)?);
    }
    let mut fellows = super::fellow::store::load(conn, character).await?;
    Ok(pets
        .into_iter()
        .map(|(id, scroll_ref, model_ref, name, settings, expires_at, experience, hunger, hp, summoned)| StoredPet {
            id: if scroll_ref == 0 && id == called_id(character) { super::summons::CALLED as i64 } else { id },
            scroll_ref,
            model_ref,
            name,
            settings,
            expires_at,
            experience,
            hunger,
            hp,
            summoned,
            items: items.remove(&id).unwrap_or_default(),
            fellow: fellows.remove(&id),
        })
        .collect())
}

impl PetKeeper {
    /// A pet with anything unreadable is left out as a whole. Its scroll then
    /// stays locked instead of showing a bag with missing items.
    pub(crate) fn from_stored(rows: Vec<StoredPet>) -> Self {
        let mut unreadable = HashSet::new();
        let mut resume = Vec::new();
        let pets = rows.into_iter().filter_map(|row| {
            let id = row.id;
            let summoned = row.summoned;
            let pet = restore(row);
            if summoned && id as u64 != super::summons::CALLED && pet.is_some() {
                resume.push(id as u64);
            }
            if pet.is_none() {
                tracing::error!(pet = id, "Stored pet has unknown data. Its scroll stays locked.");
                unreadable.insert(id as u64);
            }
            pet
        });
        let mut keeper = Self::new(pets);
        keeper.resume = resume;
        keeper.unreadable = unreadable;
        keeper
    }
}

fn restore(row: StoredPet) -> Option<Pet> {
    let model = WorldData::characters().find_id(row.model_ref as u32)?;
    let kind = Kind::of_model(model)?;
    let mut pet = Pet::new(row.id as u64, row.scroll_ref as u32, kind, model, row.expires_at);
    if let Some(fellow) = &mut pet.fellow {
        // Without its row nobody knows its level. It must not start again.
        *fellow = row.fellow?;
        pet.hp = pet.full_hp();
    }
    if kind.fights() {
        if let Some(hp) = row.hp {
            pet.hp = u32::try_from(hp).ok()?.min(pet.full_hp());
        }
    }
    pet.name = row.name;
    pet.settings = row.settings as u32;
    pet.experience = row.experience.max(0) as u64;
    pet.hunger = row.hunger.clamp(0, FULL_HUNGER as i32) as u32;
    for item in &row.items {
        if !pet.bag.restore(item.slot, item_from_stored(item)?) {
            return None;
        }
    }
    Some(pet)
}

/// Everything about one pet that has to be stored, as absolute values.
#[derive(Clone)]
pub(super) struct PetWrite {
    character: u32,
    id: i64,
    scroll_ref: i32,
    model_ref: i32,
    name: String,
    settings: i64,
    expires_at: i64,
    experience: i64,
    hunger: i32,
    hp: i64,
    slots: Vec<(u8, Option<Item>)>,
    fellow: Option<super::fellow::Fellow>,
    /// What else the same action changes.
    pub(super) also: super::fellow::store::Also,
}

impl PetWrite {
    pub fn of(character: u32, pet: &mut Pet) -> Self {
        Self {
            character,
            id: stored_id(character, pet.id),
            scroll_ref: pet.scroll_ref as i32,
            model_ref: pet.model.ref_id() as i32,
            name: pet.name.clone(),
            settings: i64::from(pet.settings),
            expires_at: pet.expires_at,
            experience: pet.experience.min(i64::MAX as u64) as i64,
            hunger: pet.hunger as i32,
            hp: i64::from(pet.hp),
            slots: pet.bag.take_changes(),
            fellow: pet.fellow.clone(),
            also: Default::default(),
        }
    }

    pub(super) async fn apply(&self, tx: &mut sqlx::Transaction<'_, sqlx::Postgres>) -> Result<(), sqlx::Error> {
        // RETURNING makes a number that belongs to somebody else an error.
        sqlx::query(
            "INSERT INTO character_pets AS p (id, character_id, scroll_ref, model_ref, name, settings, expires_at,
                 experience, hunger, hp)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (id) DO UPDATE SET
                 name = EXCLUDED.name, settings = EXCLUDED.settings, expires_at = EXCLUDED.expires_at,
                 model_ref = EXCLUDED.model_ref, experience = EXCLUDED.experience, hunger = EXCLUDED.hunger, hp = EXCLUDED.hp
             WHERE p.character_id = EXCLUDED.character_id AND p.scroll_ref = EXCLUDED.scroll_ref
             RETURNING id",
        )
        .bind(self.id)
        .bind(self.character as i32)
        .bind(self.scroll_ref)
        .bind(self.model_ref)
        .bind(&self.name)
        .bind(self.settings)
        .bind(self.expires_at)
        .bind(self.experience)
        .bind(self.hunger)
        .bind(self.hp)
        .fetch_one(&mut **tx)
        .await?;
        if let Some(fellow) = &self.fellow {
            super::fellow::store::save(tx, self.id, fellow).await?;
        }
        for (slot, item) in &self.slots {
            let Some(item) = item else {
                sqlx::query("DELETE FROM character_pet_items WHERE pet_id = $1 AND slot = $2")
                    .bind(self.id)
                    .bind(i16::from(*slot))
                    .execute(&mut **tx)
                    .await?;
                continue;
            };
            sqlx::query(
                "INSERT INTO character_pet_items
                 (pet_id, slot, item_obj_id, upgrade_level, variance, amount, durability, magic, advanced, sockets)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
                 ON CONFLICT (pet_id, slot) DO UPDATE SET
                 item_obj_id = EXCLUDED.item_obj_id, upgrade_level = EXCLUDED.upgrade_level,
                 variance = EXCLUDED.variance, amount = EXCLUDED.amount, durability = EXCLUDED.durability,
                 magic = EXCLUDED.magic, advanced = EXCLUDED.advanced, sockets = EXCLUDED.sockets",
            )
            .bind(self.id)
            .bind(i16::from(*slot))
            .bind(item.reference.ref_id() as i32)
            .bind(i16::from(item.type_data.upgrade_level().unwrap_or_default()))
            .bind(item.variance.map(|value| value as i64))
            .bind(item.type_data.amount() as i16)
            .bind(item.type_data.durability().map(|value| value as i32))
            .bind(item.saved_magic())
            .bind(i16::from(item.advanced))
            .bind(item.sockets.as_slice())
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }
}

/// The wallet before and after a trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Payment {
    pub before: u64,
    pub after: u64,
}

/// Store a pet, the main bag slots, the wallet and the job experience of the
/// same action together.
pub(super) async fn commit(
    pool: &PgPool, pet: &PetWrite, bag: &[InventoryChange], payment: Option<Payment>, gain: Option<Gain>,
) -> WriteOutcome {
    commit_sale(pool, pet, bag, payment, gain, &[]).await
}

pub(super) async fn commit_sale(
    pool: &PgPool, pet: &PetWrite, bag: &[InventoryChange], payment: Option<Payment>, gain: Option<Gain>,
    escorts: &[(u32, Gain)],
) -> WriteOutcome {
    let result = retry_rolled_back(|| async {
        let mut tx = pool.begin().await?;
        if let Some(Payment { before, after }) = payment {
            let paid = sqlx::query("UPDATE characters SET gold = $1 WHERE id = $2 AND gold = $3")
                .bind(after as i64)
                .bind(pet.character as i32)
                .bind(before as i64)
                .execute(&mut *tx)
                .await?;
            // The stored wallet is not the one that the price was checked with.
            if paid.rows_affected() != 1 {
                tx.rollback().await?;
                return Ok(WriteOutcome::Uncertain);
            }
        }
        for (character, Gain { before, after }) in gain.map(|g| (pet.character, g)).into_iter().chain(escorts.iter().copied()) {
            let grown = sqlx::query(
                "UPDATE character_jobs SET level = $1, exp = $2 WHERE character_id = $3 AND level = $4 AND exp = $5",
            )
            .bind(i16::from(after.0))
            .bind(after.1 as i64)
            .bind(character as i32)
            .bind(i16::from(before.0))
            .bind(before.1 as i64)
            .execute(&mut *tx)
            .await?;
            if grown.rows_affected() != 1 {
                tx.rollback().await?;
                return Ok(WriteOutcome::Uncertain);
            }
        }
        pet.also.apply(&mut tx, pet.character).await?;
        pet.apply(&mut tx).await?;
        apply_inventory_tx(&mut tx, pet.character, bag, None).await?;
        // Nothing before the commit can have lasted. Only its answer can be lost.
        let committed = tx.commit().await.map(|()| 1);
        Ok::<_, sqlx::Error>(WriteOutcome::of(committed, pet.character, "pet and bag"))
    });
    result.await.unwrap_or_else(|error| {
        tracing::error!(%error, character = pet.character, pet = pet.id, "Pet change was rolled back");
        WriteOutcome::Rejected
    })
}

/// A sold transport: gold in, scroll and animal out, all or nothing.
pub(super) async fn commit_transport(
    pool: &PgPool, character: u32, cart: super::transport_sale::Sold, payment: Payment,
) -> WriteOutcome {
    let result = retry_rolled_back(|| async {
        let mut tx = pool.begin().await?;
        let paid = sqlx::query("UPDATE characters SET gold = $1 WHERE id = $2 AND gold = $3")
            .bind(payment.after as i64)
            .bind(character as i32)
            .bind(payment.before as i64)
            .execute(&mut *tx)
            .await?;
        // The items of a bag go with its pet, so one that still has any stays.
        let retired = sqlx::query(
            "DELETE FROM character_pets p
             WHERE id = $1 AND character_id = $2 AND scroll_ref = $3
               AND NOT EXISTS (SELECT 1 FROM character_pet_items WHERE pet_id = p.id)",
        )
        .bind(cart.id as i64)
        .bind(character as i32)
        .bind(cart.scroll as i32)
        .execute(&mut *tx)
        .await?;
        let surrendered = sqlx::query("DELETE FROM character_items WHERE character_id = $1 AND item_obj_id = $2 AND variance = $3")
            .bind(character as i32)
            .bind(cart.scroll as i32)
            .bind(cart.id as i64)
            .execute(&mut *tx)
            .await?;
        if [paid, retired, surrendered].iter().any(|done| done.rows_affected() != 1) {
            tx.rollback().await?;
            return Ok(WriteOutcome::Uncertain);
        }
        let committed = tx.commit().await.map(|()| 1);
        Ok::<_, sqlx::Error>(WriteOutcome::of(committed, character, "sold transport"))
    });
    result.await.unwrap_or_else(|error| {
        tracing::error!(%error, character, pet = cart.id, "The sale of a transport was rolled back");
        WriteOutcome::Rejected
    })
}

/// Queue a change that concerns the pet alone.
pub(super) fn save(writes: &mut ProgressionWrites, tasks: &TaskCreator, pool: &PgPool, player: &Player, pet: &mut Pet) {
    save_write(writes, tasks, pool, player, PetWrite::of(player.character.id, pet));
}

pub(super) fn save_write(writes: &mut ProgressionWrites, tasks: &TaskCreator, pool: &PgPool, player: &Player, write: PetWrite) {
    let write = Arc::new(write);
    let pool = pool.clone();
    writes.save(tasks, player.user.id, "pet", move || {
        let (write, pool) = (write.clone(), pool.clone());
        async move {
            let mut tx = pool.begin().await?;
            write.also.apply(&mut tx, write.character).await?;
            write.apply(&mut tx).await?;
            tx.commit().await
        }
    });
}

// Serialize with other saves. A bag or growth snapshot must never overwrite this flag.
pub(super) fn remember(writes: &mut ProgressionWrites, tasks: &TaskCreator, pool: &PgPool, player: &Player, id: u64, summoned: bool) {
    let pool = pool.clone();
    let character = player.character.id as i32;
    writes.save(tasks, player.user.id, "pet visibility", move || {
        let pool = pool.clone();
        async move { set_summoned(&pool, character, id, summoned).await }
    });
}

pub(super) async fn set_summoned(pool: &PgPool, character: i32, id: u64, summoned: bool) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE character_pets SET summoned = $1 WHERE character_id = $2 AND id = $3 RETURNING id")
        .bind(summoned)
        .bind(character)
        .bind(id as i64)
        .fetch_one(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
impl StoredPet {
    pub(super) fn hp(&self) -> Option<i64> {
        self.hp
    }

    pub(super) fn growth(&self) -> (i64, i32) {
        (self.experience, self.hunger)
    }

    /// Slot, item and count of the stored bag.
    pub(super) fn stacks(&self) -> Vec<(u8, u32, u16)> {
        self.items.iter().map(|item| (item.slot, item.reference_id, item.amount)).collect()
    }
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL and 1.696 media"]
async fn skill_cart_recovery_is_owner_local_across_reconnects() -> Result<(), sqlx::Error> {
    use super::{cargo_tests::goods, summons::CALLED};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE character_pets (LIKE public.character_pets INCLUDING ALL);
         CREATE TEMP TABLE character_pet_items (LIKE public.character_pet_items INCLUDING ALL);"
    ).execute(&pool).await?;
    let goods_id = WorldData::items().iter().find(|item| super::is_trade_goods(item) && item.max_stack_size == 40).unwrap().ref_id();
    for (character, model) in [(1, 35752), (2, 35755)] {
        let mut pet = Pet::new(CALLED, 0, Kind::Transport, WorldData::characters().find_id(model).unwrap(), i64::MAX);
        pet.bag.set(1, Some(goods(goods_id, character as u16)));
        let mut tx = pool.begin().await?;
        PetWrite::of(character, &mut pet).apply(&mut tx).await?;
        tx.commit().await?;
    }
    for character in [1, 2] {
        let keeper = PetKeeper::from_stored(load(&pool, character).await?);
        assert!(keeper.resume.is_empty() && !keeper.leads_transport());
        let pet = keeper.get(CALLED).unwrap();
        assert_eq!(pet.bag.get(1).unwrap().stack_size(), character as u16);
        let cargo = unload(&pool, character, CALLED).await?;
        assert_eq!(cargo.len(), 1);
        assert_eq!(cargo[0].stack_size(), character as u16);
        assert!(unload(&pool, character, CALLED).await?.is_empty());
        assert!(!PetKeeper::from_stored(load(&pool, character).await?).has_goods());
    }
    Ok(())
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn a_fellow_pet_without_its_row_is_damaged_data() {
    let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let model = WorldData::characters().iter().find(|model| Kind::of_model(model) == Some(Kind::Fellow)).unwrap();
    let grown = super::fellow::Fellow { level: 40, ..super::fellow::Fellow::new(model) };
    for fellow in [Some(grown), None] {
        let whole = fellow.is_some();
        let row = StoredPet {
            id: 55, scroll_ref: 30, model_ref: model.common.ref_id as i32, name: String::new(), settings: 0,
            expires_at: i64::MAX, experience: 0, hunger: 0, hp: None, summoned: true, items: vec![], fellow,
        };
        let keeper = PetKeeper::from_stored(vec![row]);
        assert_eq!(keeper.get(55).map(Pet::level), whole.then_some(40));
        assert_eq!((keeper.unreadable.contains(&55), keeper.resume.contains(&55)), (!whole, whole));
    }
}

#[test]
fn a_new_pet_never_gets_the_number_of_a_called_transport() {
    let ids = super::pet::NEW_IDS;
    for character in [0, 1, u32::MAX] {
        assert!(!ids.contains(&(called_id(character) as u64)));
    }
}
