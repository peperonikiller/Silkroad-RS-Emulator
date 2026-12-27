use super::*;
use silkroad_data::itemdata::RefItemData;
use silkroad_definitions::type_id::{ObjectItem, ObjectType};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Body {
    Man,
    Woman,
    Any,
}

#[derive(Debug)]
pub(super) struct Gift {
    pub(super) ref_id: u32,
    pub(super) label: &'static str,
    body: Body,
    pieces: &'static [u32],
}

pub(super) struct Offer {
    pub(super) rule: HuntDefinition,
    pub(super) vendors: [u32; 3],
    gifts: &'static [Gift],
}

include!("supplier_data.rs");

pub(super) fn rules() -> impl Iterator<Item = &'static HuntDefinition> {
    SUPPLIERS.iter().map(|s| &s.rule)
}

pub(super) fn offer(id: u32) -> Option<&'static Offer> {
    SUPPLIERS
        .get(id.checked_sub(1052)? as usize)
        .filter(|s| s.rule.id == id)
}

pub(super) fn equipment(id: u32) -> Option<Item> {
    #[cfg(test)]
    if !WorldData::loaded() {
        return Some(more_quest_tests::stand_in(id, 1));
    }
    let reference = WorldData::items().find_id(id)?;
    if !reference.common.service
        || !matches!(
            ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Equippable(_)))
        )
    {
        return None;
    }
    Some(new_piece(reference))
}

fn new_piece(reference: &'static RefItemData) -> Item {
    Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference,
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        // The quest transaction stores NULL. A different value here makes the
        // next inventory checkout see a diverged bag and disconnect the player.
        variance: None,
    }
}

impl Offer {
    pub(super) fn validated(&self) -> bool {
        self.gifts
            .iter()
            .all(|g| g.pieces.iter().all(|&id| equipment(id).is_some()))
    }

    fn for_body(&self, body: Body) -> Vec<&'static Gift> {
        self.gifts
            .iter()
            .filter(|g| g.body == Body::Any || g.body == body)
            .collect()
    }

    pub(super) fn choices(&self, model: u32) -> Vec<&'static Gift> {
        let body = match WorldData::characters().find_id(model).map(|m| m.common.id.as_str()) {
            Some(code) if code.contains("_MAN_") => Body::Man,
            Some(code) if code.contains("_WOMAN_") => Body::Woman,
            _ => Body::Any,
        };
        self.for_body(body)
    }
}

pub(super) fn plan(inventory: &Inventory, gift: &Gift) -> Option<InventoryPlan> {
    let mut next = inventory.preview();
    for &id in gift.pieces {
        next.add_item(equipment(id)?)?;
    }
    Some(InventoryPlan::new(inventory, next, None))
}

#[test]
fn new_gear_matches_the_row_written_by_the_quest_transaction() {
    let item = new_piece(Box::leak(Box::new(crate::game::loot::fake_gold_item(1))));
    // apply_inventory writes upgrade_level 0 and variance NULL, and leaves durability at NULL.
    assert_eq!((item.variance, item.type_data.durability(), item.upgrade_level()), (None, None, 0));
    assert!(item.saved_magic().is_empty() && item.advanced == 0 && item.sockets == [-1; 3]);
}

#[test]
fn all_gift_sets_are_complete_and_choices_are_limited_to_the_player() {
    assert_eq!(SUPPLIERS.len(), 64);
    for id in 1052..=1115 {
        let offer = offer(id).unwrap();
        for body in [Body::Man, Body::Woman] {
            let gifts = offer.for_body(body);
            let key = offer.rule.code;
            if key.contains("_DEFENSE_") {
                assert_eq!(gifts.len(), 3);
                assert!(gifts.iter().all(|g| g.body == body && g.pieces.len() == 6));
            } else if key.contains("_ACCESSORY_") {
                assert_eq!(gifts.len(), 1);
                assert_eq!(gifts[0].pieces.len(), 4);
                assert_eq!(gifts[0].pieces[2], gifts[0].pieces[3]);
            } else if key.contains("_WEAPON_") {
                assert_eq!(gifts.len(), if key.contains("_CH_") { 5 } else { 9 });
            } else {
                assert_eq!(gifts.len(), 1);
                assert_eq!(gifts[0].pieces.len(), 1);
            }
        }
    }
}
