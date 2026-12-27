//! Take one item of a kind out of the bag as part of a larger transaction.
//! The caller locks the bag first and shows the change after COMMIT.
use crate::comp::inventory::PlayerInventory;
use silkroad_agent_persistence::storage_slot;
use silkroad_data::itemdata::RefItemData;
use silkroad_protocol::companions::BagItemUpdate;
use silkroad_protocol::inventory::InventoryOperationResult;
use skrillax_stream::stream::DynamicPacket;
use sqlx::PgConnection;

const FIRST_BAG_SLOT: u8 = 17;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spend {
    slot: u8,
    reference: u32,
    /// Before one is taken.
    amount: u16,
}

impl Spend {
    pub(crate) fn stored_crest(slot: i16, reference: i32, amount: i16) -> Option<Self> {
        ((17..253).contains(&slot) && (9268..=9271).contains(&reference) && amount > 0)
            .then_some(Self { slot: slot as u8, reference: reference as u32, amount: amount as u16 })
    }

    /// The first matching item in the bag. Worn items never match.
    pub(crate) fn find(inventory: &PlayerInventory, wanted: impl Fn(&RefItemData) -> bool) -> Option<Self> {
        inventory
            .items()
            .map(|(slot, item)| (u8::from(slot), item))
            .filter(|(slot, item)| *slot >= FIRST_BAG_SLOT && item.stack_size() > 0 && wanted(item.reference))
            .min_by_key(|(slot, _)| *slot)
            .map(|(slot, item)| Spend { slot, reference: item.reference.common.ref_id, amount: item.stack_size() })
    }

    /// One of the item in this slot of the bag, which the player used.
    pub(crate) fn at(inventory: &PlayerInventory, slot: u8, wanted: impl Fn(&RefItemData) -> bool) -> Option<Self> {
        let item = inventory.slot_from_raw(slot).ok().and_then(|place| inventory.get_item_at(place))?;
        let usable = slot >= FIRST_BAG_SLOT && item.stack_size() > 0 && wanted(item.reference);
        usable.then(|| Spend { slot, reference: item.reference.common.ref_id, amount: item.stack_size() })
    }

    /// Returns false when the stored bag differs. The caller rolls back then.
    pub(crate) async fn write(self, db: &mut PgConnection, character: i32) -> Result<bool, sqlx::Error> {
        let sql = if self.amount == 1 {
            "DELETE FROM character_items WHERE character_id=$1 AND slot=$2 AND item_obj_id=$3 AND amount=$4"
        } else {
            "UPDATE character_items SET amount=amount-1 WHERE character_id=$1 AND slot=$2 AND item_obj_id=$3 AND amount=$4"
        };
        let changed = sqlx::query(sql)
            .bind(character)
            .bind(i16::from(storage_slot(self.slot)))
            .bind(self.reference as i32)
            .bind(self.amount as i16)
            .execute(db)
            .await?;
        Ok(changed.rows_affected() == 1)
    }

    /// Show the stored change. Returns nothing when the live bag differs, which
    /// only a reload can repair.
    pub(crate) fn show(self, inventory: &mut PlayerInventory) -> Option<DynamicPacket> {
        let slot = inventory.slot_from_raw(self.slot).ok()?;
        let unchanged = inventory
            .get_item_at(slot)
            .is_some_and(|item| item.reference.common.ref_id == self.reference && item.stack_size() == self.amount);
        if !unchanged {
            return None;
        }
        let mut next = inventory.preview();
        next.take_from_slot(slot, 1).ok()?;
        let packet = match next.get_item_at(slot) {
            Some(item) => BagItemUpdate::amount(self.slot, item.stack_size()).into(),
            None => InventoryOperationResult::success_remove_item(self.slot).into(),
        };
        inventory.apply_quest_inventory(next);
        Some(packet)
    }
}

/// A consumable for tests. It has no entry in the game data.
#[cfg(test)]
pub(crate) fn ticket(ref_id: u32, code: &str, amount: u32) -> silkroad_game_base::Item {
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::itemdata::{RefBiologicalType, RefItemRarity};
    use silkroad_definitions::TypeId;
    let reference = RefItemData {
        common: RefCommon {
            service: true,
            ref_id,
            id: code.into(),
            type_id: TypeId(3, 3, 12, 6),
            country: RefOrigin::General,
            despawn_time: std::time::Duration::ZERO,
        },
        price: 0,
        npc_sell_price: None,
        repair_cost: 0,
        broken_repair_cost: 0,
        rarity: RefItemRarity::General,
        can_drop: false,
        public_drop: false,
        can_trade: true,
        can_store: true,
        storage_unit_price: 0,
        standard_exchange_flags: false,
        max_stack_size: 10,
        durability_range: [0; 2],
        range: None,
        required_level: None,
        equip_requirements: Default::default(),
        biological_type: RefBiologicalType::Both,
        params: [0; 4],
        linked_skill: None,
        extra_params: [0; 4],
        stone_option: None,
        socket_skills: None,
        processing: None,
        combat: Default::default(),
    };
    silkroad_game_base::Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference: Box::leak(Box::new(reference)),
        type_data: silkroad_game_base::ItemTypeData::Consumable { amount: amount as _ },
        variance: None,
    }
}

#[cfg(test)]
pub(crate) fn bag(items: &[(u8, silkroad_game_base::Item)]) -> PlayerInventory {
    let mut inventory = PlayerInventory::for_test(45);
    for &(slot, item) in items {
        let slot = inventory.slot_from_raw(slot).unwrap();
        inventory.set_item(slot, item).unwrap();
    }
    inventory.take_final_slots();
    inventory
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_data::DataEntry;

    #[test]
    fn takes_one_from_the_first_matching_stack() {
        let mut inventory = bag(&[(20, ticket(8, "TICKET", 2)), (19, ticket(9, "OTHER", 1)), (30, ticket(8, "TICKET", 5))]);
        let wanted = |item: &RefItemData| item.code() == "TICKET";
        let spend = Spend::find(&inventory, wanted).unwrap();
        assert_eq!(spend, Spend { slot: 20, reference: 8, amount: 2 });
        let shown = spend.show(&mut inventory).unwrap();
        assert_eq!(shown.opcode(), 0x3040, "the rest of a stack is not a gain");
        assert!(spend.show(&mut inventory).is_none(), "the bag has moved on");
        let last = Spend::find(&inventory, wanted).unwrap();
        assert_eq!(last.amount, 1);
        assert!(last.show(&mut inventory).is_some());
        assert_eq!(Spend::find(&inventory, wanted).unwrap().slot, 30);
        assert!(inventory.take_final_slots().is_empty(), "the transaction already stored it");
        assert!(Spend::find(&inventory, |_| false).is_none());
    }

    #[tokio::test]
    #[ignore = "requires a local PostgreSQL connection, uses only temporary tables"]
    async fn a_stale_stack_is_never_changed() -> Result<(), sqlx::Error> {
        let pool = sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await?;
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE character_items(character_id int,slot smallint,item_obj_id int,amount smallint);
             INSERT INTO character_items VALUES(1,20,8,2)",
        )
        .execute(&mut *tx)
        .await?;
        let spend = Spend { slot: 20, reference: 8, amount: 2 };
        assert!(!spend.write(&mut tx, 2).await?);
        assert!(spend.write(&mut tx, 1).await?);
        assert!(!spend.write(&mut tx, 1).await?);
        assert!(Spend { amount: 1, ..spend }.write(&mut tx, 1).await?);
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM character_items").fetch_one(&mut *tx).await?;
        assert_eq!(left, 0);
        tx.rollback().await
    }
}
