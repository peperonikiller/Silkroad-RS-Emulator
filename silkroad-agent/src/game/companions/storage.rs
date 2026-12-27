//! A used scroll and the pet it names change owners in the same checkout.
use super::{pet_id, store, Companions, Kind, PetKeeper};
use crate::world::WorldData;
use bevy::prelude::Entity;
use silkroad_game_base::Item;
use silkroad_protocol::inventory::{InventoryOperationError as Error, PetScrollRecord, PetScrollState};

pub(crate) async fn load_states(
    pool: &sqlx::PgPool,
    account: i32,
    chest: &mut crate::game::chest::LoadedAccountChest,
) -> Result<(), sqlx::Error> {
    if !chest.items.iter().any(|item| {
        item.variance.unwrap_or_default() != 0
            && WorldData::items()
                .find_id(item.reference_id)
                .is_some_and(super::is_companion_scroll)
    }) {
        return Ok(());
    }
    type Row = (i64, i32, i32, String, i64, Option<i64>, Option<i16>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT p.id, p.scroll_ref, p.model_ref, p.name, p.expires_at, p.hp, f.level
         FROM character_pets p LEFT JOIN character_fellows f ON f.pet_id=p.id
         WHERE p.storage_user_id=$1",
    )
    .bind(account)
    .fetch_all(pool)
    .await?;
    for (id, reference, model, name, expiry, hp, level) in rows {
        let Some(item) = chest
            .items
            .iter_mut()
            .find(|item| item.variance == Some(id as u64) && item.reference_id == reference as u32)
        else {
            continue;
        };
        let Some(model) = WorldData::characters().find_id(model as u32) else {
            continue;
        };
        let Some(kind) = Kind::of_model(model) else { continue };
        let left = expiry.saturating_sub(super::unix_now()).clamp(0, i64::from(i32::MAX));
        let record = PetScrollRecord::new(
            model.common.ref_id,
            name,
            level.map_or(model.level, |v| v as u8),
            left as u32,
        );
        item.pet_state = Some(if kind.fights() && hp == Some(0) {
            PetScrollState::Dead(record)
        } else {
            PetScrollState::Dismissed(record)
        });
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Scroll {
    id: i64,
    reference: i32,
    kind: Kind,
}

fn scroll(item: Option<&Item>) -> Result<Option<Scroll>, Error> {
    let Some(item) = item else { return Ok(None) };
    let Some(id) = pet_id(item) else { return Ok(None) };
    let kind = Kind::of_scroll(item.reference).ok_or(Error::InvalidStorageItem)?;
    if kind == Kind::Transport || item.stack_size() != 1 || id >= store::CALLED_BASE as u64 {
        return Err(Error::InvalidStorageItem);
    }
    Ok(Some(Scroll {
        id: id as i64,
        reference: item.reference.common.ref_id as i32,
        kind,
    }))
}

#[derive(Clone, Copy)]
pub(in crate::game) struct Transfer {
    deposit: Option<Scroll>,
    withdraw: Option<Scroll>,
}

pub(in crate::game) struct Update {
    remove: Option<u64>,
    add: Option<super::pet::Pet>,
}

impl std::fmt::Debug for Update {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pet storage update")
    }
}

impl Update {
    pub(in crate::game) fn apply(self, keeper: &mut PetKeeper, chest: &mut crate::game::chest::AccountChest) {
        if let Some(id) = self.remove {
            if let Some(pet) = keeper.get(id) {
                chest.pets.insert(id, pet.resting_state());
            }
            keeper.retire(id);
        }
        if let Some(pet) = self.add {
            chest.pets.remove(&pet.id);
            keeper.put(pet);
        }
    }
}

impl Transfer {
    pub(in crate::game) fn plan(before: Option<&Item>, after: Option<&Item>) -> Result<Option<Self>, Error> {
        let deposit = scroll(before)?;
        let withdraw = scroll(after)?;
        if deposit.is_some_and(|a| withdraw.is_some_and(|b| a.id == b.id)) {
            return Err(Error::InvalidStorageItem);
        }
        Ok((deposit.is_some() || withdraw.is_some()).then_some(Self { deposit, withdraw }))
    }

    pub(in crate::game) fn allowed(&self, owner: Entity, keeper: &PetKeeper, active: &Companions) -> bool {
        if keeper.locked {
            return false;
        }
        if let Some(key) = self.deposit {
            let id = key.id as u64;
            let Some(pet) = keeper.get(id) else { return false };
            if pet.kind != key.kind
                || pet.scroll_ref != key.reference as u32
                || pet.bag.items().any(|(_, item)| {
                    !item.reference.can_store || super::pet::may_be_carried(item).is_err()
                })
                || keeper.resume.contains(&id)
                || active.active(owner, pet.kind) == Some(id)
            {
                return false;
            }
        }
        self.withdraw
            .is_none_or(|key| keeper.get(key.id as u64).is_none() && !keeper.unreadable.contains(&(key.id as u64)))
    }

    // Called after the guarded chest update and before the backpack write.
    // A missing, duplicate, active or foreign pet aborts the entire transaction.
    pub(in crate::game) async fn write(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        account: i32,
        character: u32,
    ) -> Result<Update, sqlx::Error> {
        if let Some(key) = self.deposit {
            sqlx::query(
                "UPDATE character_pets SET character_id=NULL, storage_user_id=$1
                 WHERE id=$2 AND character_id=$3 AND scroll_ref=$4 AND NOT summoned
                   AND (SELECT count(*) FROM character_items
                        WHERE character_id=$3 AND variance=$2 AND item_obj_id=$4) = 1
                   AND (SELECT count(*) FROM account_chest_items
                        WHERE user_id=$1 AND variance=$2 AND item_obj_id=$4) = 1
                 RETURNING id",
            )
            .bind(account)
            .bind(key.id)
            .bind(character as i32)
            .bind(key.reference)
            .fetch_one(&mut **tx)
            .await?;
            // Lock the owner before the bag, as in PetWrite. Even if the in-memory
            // bag was empty, reject restricted or unknown saved items and roll back.
            let contents = sqlx::query_scalar::<_, i32>(
                "SELECT item_obj_id FROM character_pet_items WHERE pet_id=$1 FOR UPDATE",
            )
            .bind(key.id)
            .fetch_all(&mut **tx)
            .await?;
            for id in contents {
                let item = WorldData::items().find_id(id as u32).ok_or(sqlx::Error::RowNotFound)?;
                if !item.can_store || super::is_companion_scroll(item) || super::is_trade_goods(item)
                    || matches!(item.common.type_id, silkroad_definitions::TypeId(3, 3, 9, _))
                {
                    return Err(sqlx::Error::RowNotFound);
                }
            }
        }
        let add = if let Some(key) = self.withdraw {
            sqlx::query(
                "UPDATE character_pets SET storage_user_id=NULL, character_id=$3
                 WHERE id=$2 AND storage_user_id=$1 AND scroll_ref=$4 AND NOT summoned
                   AND NOT EXISTS (SELECT 1 FROM account_chest_items
                                   WHERE user_id=$1 AND variance=$2 AND item_obj_id=$4)
                   AND NOT EXISTS (SELECT 1 FROM character_items
                                   WHERE character_id=$3 AND variance=$2 AND item_obj_id=$4)
                 RETURNING id",
            )
            .bind(account)
            .bind(key.id)
            .bind(character as i32)
            .bind(key.reference)
            .fetch_one(&mut **tx)
            .await?;
            let rows = store::load_on(tx, character).await?;
            let keeper = PetKeeper::from_stored(rows);
            let pet = keeper
                .get(key.id as u64)
                .filter(|pet| pet.kind == key.kind)
                .ok_or(sqlx::Error::RowNotFound)?;
            Some(pet.clone())
        } else {
            None
        };
        Ok(Update {
            remove: self.deposit.map(|key| key.id as u64),
            add,
        })
    }
}
