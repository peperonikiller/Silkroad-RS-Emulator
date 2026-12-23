use super::*;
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

fn equipment(id: u32) -> Option<Item> {
    let reference = WorldData::items().find_id(id)?;
    if !reference.common.service
        || !matches!(
            ObjectType::from_type_id(&reference.common.type_id),
            Some(ObjectType::Item(ObjectItem::Equippable(_)))
        )
    {
        return None;
    }
    Some(Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference,
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        variance: Some(0),
    })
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
