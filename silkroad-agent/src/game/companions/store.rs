use super::pet::{Kind, Pet, PetKeeper, FULL_HUNGER};
use crate::comp::inventory::{apply_inventory_tx, item_from_stored};
use crate::comp::player::Player;
use crate::persistence::{retry_rolled_back, ProgressionWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use silkroad_agent_persistence::CharacterWorldItem;
use silkroad_data::DataEntry;
use silkroad_game_base::{InventoryChange, Item};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

pub(crate) struct StoredPet {
    id: i64,
    scroll_ref: i32,
    model_ref: i32,
    name: String,
    settings: i64,
    expires_at: i64,
    experience: i64,
    hunger: i32,
    hp: Option<i32>,
    items: Vec<CharacterWorldItem>,
}

type PetRow = (i64, i32, i32, String, i64, i64, i64, i32, Option<i32>);
type ItemRow = (i64, i16, i32, i16, Option<i64>, i16, Option<i32>, Vec<i64>, i16, Vec<i64>);

pub(crate) async fn load(pool: &PgPool, character: u32) -> Result<Vec<StoredPet>, sqlx::Error> {
    let pets: Vec<PetRow> = sqlx::query_as(
        "SELECT id, scroll_ref, model_ref, name, settings, expires_at, experience, hunger, hp
         FROM character_pets WHERE character_id = $1",
    )
    .bind(character as i32)
    .fetch_all(pool)
    .await?;
    let rows: Vec<ItemRow> = sqlx::query_as(
        "SELECT i.pet_id, i.slot, i.item_obj_id, i.upgrade_level, i.variance, i.amount, i.durability,
                i.magic, i.advanced, i.sockets
         FROM character_pet_items i JOIN character_pets p ON p.id = i.pet_id
         WHERE p.character_id = $1 ORDER BY i.pet_id, i.slot",
    )
    .bind(character as i32)
    .fetch_all(pool)
    .await?;
    let mut items = HashMap::<i64, Vec<CharacterWorldItem>>::new();
    for (pet, slot, reference, upgrade, variance, amount, durability, magic, advanced, sockets) in rows {
        let invalid = || sqlx::Error::Decode(format!("invalid item in slot {slot} of pet {pet}").into());
        items.entry(pet).or_default().push(CharacterWorldItem {
            magic: std::array::from_fn(|i| magic.get(i).copied().unwrap_or_default() as u64),
            advanced: advanced.try_into().map_err(|_| invalid())?,
            sockets: sockets.try_into().map_err(|_| invalid())?,
            durability: durability.map(|value| value.max(0) as u32),
            reference_id: reference as u32,
            upgrade_level: upgrade.try_into().map_err(|_| invalid())?,
            variance: variance.map(|value| value as u64),
            slot: slot.try_into().map_err(|_| invalid())?,
            amount: amount.try_into().map_err(|_| invalid())?,
        });
    }
    Ok(pets
        .into_iter()
        .map(|(id, scroll_ref, model_ref, name, settings, expires_at, experience, hunger, hp)| StoredPet {
            id,
            scroll_ref,
            model_ref,
            name,
            settings,
            expires_at,
            experience,
            hunger,
            hp,
            items: items.remove(&id).unwrap_or_default(),
        })
        .collect())
}

impl PetKeeper {
    /// A pet with anything unreadable is left out as a whole. Its scroll then
    /// stays locked instead of showing a bag with missing items.
    pub(crate) fn from_stored(rows: Vec<StoredPet>) -> Self {
        let mut unreadable = HashSet::new();
        let pets = rows.into_iter().filter_map(|row| {
            let id = row.id;
            let pet = restore(row);
            if pet.is_none() {
                tracing::error!(pet = id, "Stored pet has unknown data. Its scroll stays locked.");
                unreadable.insert(id as u64);
            }
            pet
        });
        let mut keeper = Self::new(pets);
        keeper.unreadable = unreadable;
        keeper
    }
}

fn restore(row: StoredPet) -> Option<Pet> {
    let model = WorldData::characters().find_id(row.model_ref as u32)?;
    let kind = Kind::of_model(model)?;
    let mut pet = Pet::new(row.id as u64, row.scroll_ref as u32, kind, model, row.expires_at);
    pet.name = row.name;
    pet.settings = row.settings as u32;
    pet.experience = row.experience.max(0) as u64;
    pet.hunger = row.hunger.clamp(0, FULL_HUNGER as i32) as u32;
    if let Some(hp) = row.hp.filter(|_| kind == Kind::Attack) {
        pet.hp = (hp.max(0) as u32).min(pet.full_hp());
    }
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
    hp: i32,
    slots: Vec<(u8, Option<Item>)>,
}

impl PetWrite {
    pub fn of(character: u32, pet: &mut Pet) -> Self {
        Self {
            character,
            id: pet.id as i64,
            scroll_ref: pet.scroll_ref as i32,
            model_ref: pet.model.ref_id() as i32,
            name: pet.name.clone(),
            settings: i64::from(pet.settings),
            expires_at: pet.expires_at,
            experience: pet.experience.min(i64::MAX as u64) as i64,
            hunger: pet.hunger as i32,
            hp: pet.hp.min(i32::MAX as u32) as i32,
            slots: pet.bag.take_changes(),
        }
    }

    async fn apply(&self, tx: &mut sqlx::Transaction<'_, sqlx::Postgres>) -> Result<(), sqlx::Error> {
        // RETURNING makes a number that belongs to somebody else an error.
        sqlx::query(
            "INSERT INTO character_pets AS p (id, character_id, scroll_ref, model_ref, name, settings, expires_at,
                 experience, hunger, hp)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (id) DO UPDATE SET
                 name = EXCLUDED.name, settings = EXCLUDED.settings, expires_at = EXCLUDED.expires_at,
                 model_ref = EXCLUDED.model_ref, experience = EXCLUDED.experience, hunger = EXCLUDED.hunger,
                 hp = EXCLUDED.hp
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

/// Store a pet, the main bag slots and the wallet of the same action together.
pub(super) async fn commit(
    pool: &PgPool, pet: &PetWrite, bag: &[InventoryChange], payment: Option<Payment>,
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

/// Queue a change that concerns the pet alone.
pub(super) fn save(writes: &mut ProgressionWrites, tasks: &TaskCreator, pool: &PgPool, player: &Player, pet: &mut Pet) {
    let write = Arc::new(PetWrite::of(player.character.id, pet));
    let pool = pool.clone();
    writes.save(tasks, player.user.id, "pet", move || {
        let (write, pool) = (write.clone(), pool.clone());
        async move {
            let mut tx = pool.begin().await?;
            write.apply(&mut tx).await?;
            tx.commit().await
        }
    });
}

/// What a change of a pet came to. Known before the next write of the account runs.
pub(super) type Landed = Arc<OnceLock<WriteOutcome>>;

/// The health to store. A kit that is still on its way decides which value is right.
#[derive(Clone, Debug)]
pub(super) struct LastHealth {
    hp: u32,
    /// The answer, and the health if the item was used up.
    pending: Option<(Landed, u32)>,
}

impl From<u32> for LastHealth {
    fn from(hp: u32) -> Self {
        Self { hp, pending: None }
    }
}

impl LastHealth {
    pub fn after(hp: u32, landed: Landed, treated: u32) -> Self {
        Self { hp, pending: Some((landed, treated)) }
    }

    /// Nothing to write if nobody knows whether the kit was used up. The
    /// database then holds the kit and the old health, or the new health alone.
    pub fn value(&self) -> Option<u32> {
        let Some((landed, treated)) = &self.pending else { return Some(self.hp) };
        match landed.get()? {
            WriteOutcome::Stored => Some(*treated),
            WriteOutcome::Rejected => Some(self.hp),
            // A dead pet is dead in both cases.
            WriteOutcome::Uncertain => (*treated == self.hp).then_some(self.hp),
        }
    }
}

/// Queue the health alone. It touches nothing that a pending change of the pet
/// holds, so it may follow such a change at any time.
pub(super) fn save_hp(
    writes: &mut ProgressionWrites, tasks: &TaskCreator, pool: &PgPool, player: &Player, pet: u64, hp: LastHealth,
) {
    let (character, pool) = (player.character.id as i32, pool.clone());
    writes.save(tasks, player.user.id, "pet health", move || {
        // Every earlier change of the pet has its outcome by now.
        let (pool, hp) = (pool.clone(), hp.value());
        async move {
            let Some(hp) = hp else { return Ok(()) };
            sqlx::query("UPDATE character_pets SET hp = $1 WHERE id = $2 AND character_id = $3")
                .bind(hp.min(i32::MAX as u32) as i32)
                .bind(pet as i64)
                .bind(character)
                .execute(&pool)
                .await
                .map(|_| ())
        }
    });
}

#[cfg(test)]
impl StoredPet {
    pub(super) fn hp(&self) -> Option<i32> {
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
