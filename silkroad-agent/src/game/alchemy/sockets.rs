//! Socket binding group 1. See 01061C40, 01063960 and 00E62CD0.
use super::*;
use crate::world::WorldData;
use rand::RngExt;
use silkroad_data::{skilldata::RefSkillData, DataEntry, DataMap};

pub(super) fn decode(request: &SocketRequest) -> (u8, AlchemyAction) {
    use SocketRequest::*;
    match *request {
        Stop { method: 9 } => (1, AlchemyAction::Stop),
        Insert {
            method: 9,
            target,
            stone,
            index,
        } => (
            2,
            AlchemyAction::Combine {
                method: index,
                slots: vec![target, stone],
            },
        ),
        Make {
            method: 8,
            target,
            index,
        } => (
            3,
            AlchemyAction::Combine {
                method: index,
                slots: vec![target],
            },
        ),
        Remove {
            method: 10,
            target,
            index,
        } => (
            4,
            AlchemyAction::Combine {
                method: index,
                slots: vec![target],
            },
        ),
        invalid => {
            let number = match invalid {
                Stop { .. } => 1,
                Insert { .. } => 2,
                Make { .. } => 3,
                Remove { .. } => 4,
            };
            (
                number,
                AlchemyAction::Combine {
                    method: u8::MAX,
                    slots: vec![],
                },
            )
        },
    }
}

pub(crate) fn grants(inventory: &Inventory, skill: &RefSkillData) -> bool {
    skill.ref_id <= u32::from(u16::MAX)
        && skill.id.starts_with("SKILL_ITEM_ETC_SOCKET_STONE_")
        && inventory
            .equipment_items()
            .any(|(_, gear)| !gear.broken() && gear.sockets.iter().any(|&word| word > 0 && word as u32 == skill.ref_id))
}

fn socket_word(gear: &Item, stone: &Item, skills: &DataMap<RefSkillData>, rng: &mut impl rand::Rng) -> Option<i64> {
    let source = stone.reference;
    if source.common.type_id != TypeId(3, 3, 11, 8) || !matches!(stone.type_data, ItemTypeData::Consumable { .. }) {
        return None;
    }
    let family = match gear.reference.common.type_id {
        TypeId(3, 1, 6, _) => 1,
        TypeId(3, 1, 1..=3 | 9..=11, _) => 2,
        _ => return None,
    };
    // D11 covers levels through 110. The stone requirement can exceed
    // the first equip level of the same degree.
    let max_level = u16::from(gear.reference.combat.degree()) * 10;
    if source.params[1] != family || source.required_level.is_some_and(|n| u16::from(n.get()) > max_level) {
        return None;
    }
    let ranks = source.socket_skills.as_ref()?;
    let rank = skills.find_code(&ranks[rng.random_range(0..ranks.len())])?;
    if !rank.id.starts_with("SKILL_ITEM_ETC_SOCKET_STONE_") || rank.ref_id == 0 || rank.ref_id > 65535 {
        return None;
    }
    if gear.sockets.iter().any(|&word| {
        word > 0
            && ((word >> 32) as u32 == source.common.ref_id
                || skills
                    .find_id(word as u32)
                    .is_some_and(|other| other.group == rank.group))
    }) {
        return None;
    }
    Some((i64::from(source.common.ref_id) << 32) | i64::from(rank.ref_id))
}

fn reagent(bag: &Inventory, action: u8) -> Option<u8> {
    // Make/remove carry no reagent slot. Choose a deterministic stack.
    bag.items()
        .filter_map(|(slot, item)| {
            if !matches!(slot, MainInventorySlot::Bag(_)) || !item.reference.common.service {
                return None;
            }
            match (action, item.reference.code()) {
                (3, "ITEM_ETC_ARCHEMY_ETC_02" | "ITEM_ETC_ARCHEMY_LEVEL_ETC_02")
                | (4, "ITEM_ETC_ARCHEMY_RONDO_03" | "ITEM_PRE_ETC_ARCHEMY_RONDO_03") => Some(u8::from(slot)),
                _ => None,
            }
        })
        .min()
}

pub(super) fn prepare(draft: &mut checkout::Draft, action: u8, index: u8, slots: &[u8]) -> Result<Reply, u16> {
    let raw = *slots.first().ok_or(INVALID)?;
    let material = match action {
        2 => *slots.get(1).ok_or(INVALID)?,
        3 | 4 => reagent(&draft.inventory, action).ok_or(INVALID)?,
        _ => return Err(INVALID),
    };
    let items = inputs(&draft.inventory, &[raw, material])?;
    let (target, mut gear) = items[0];
    let (feed, stone) = items[1];
    let stats = &gear.reference.combat;
    if !matches!(gear.type_data, ItemTypeData::Equipment { .. })
        || gear.broken()
        || !matches!(gear.reference.common.type_id, TypeId(3, 1, 1..=3 | 6 | 9..=11, _))
        || stats.degree() < 11
        || index >= stats.max_sockets.min(3)
    {
        return Err(INVALID);
    }
    let i = usize::from(index);
    gear.sockets[i] = match (action, gear.sockets[i]) {
        (3, -1) => 0,
        (2, 0) => socket_word(&gear, &stone, WorldData::skills(), &mut rand::rng()).ok_or(INVALID)?,
        (4, word) if word > 0 => 0,
        _ => return Err(INVALID),
    };
    let item = wire(&gear)?;
    draft.inventory.put_item_at(target, gear).map_err(|_| INVALID)?;
    draft.inventory.take_from_slot(feed, 1).map_err(|_| INVALID)?;
    draft.debits.push(match draft.inventory.get_item_at(feed) {
        Some(remaining) => InventoryOperationResult::success_gain_item(material, build_item_content_data(remaining)),
        None => InventoryOperationResult::success_remove_item(material),
    });
    Ok(Reply::Socket(match action {
        2 => SocketResult::Inserted { slot: raw, item },
        3 => SocketResult::Made { slot: raw, item },
        4 => SocketResult::Removed { slot: raw, item },
        _ => return Err(INVALID),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn packed_socket_ranks_and_equipment_permissions() {
        let items = crate::world::packed_test_items();
        let skills = crate::world::packed_test_skills();
        let mut total = 0;
        let mut unavailable = Vec::new();
        for stone in items
            .iter()
            .filter(|s| s.common.service && s.common.type_id == TypeId(3, 3, 11, 8))
        {
            for code in stone.socket_skills.as_ref().unwrap().iter() {
                total += 1;
                if !skills
                    .find_code(code)
                    .is_some_and(|s| s.ref_id > 0 && s.ref_id <= 65535)
                {
                    unavailable.push(code);
                }
            }
        }
        eprintln!(
            "socket ranks available {}/{}; missing {:?}",
            total - unavailable.len(),
            total,
            unavailable
        );
        assert!(total > 0 && unavailable.is_empty());
        let make = |id| Item {
            reference: items.find_id(id).unwrap(),
            type_data: if id == 101 {
                ItemTypeData::Equipment {
                    upgrade_level: 0,
                    durability: Some(60),
                }
            } else {
                ItemTypeData::Consumable { amount: 1 }
            },
            variance: None,
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3], locked: false,
        };
        let mut sword = make(101);
        let mut rng = StdRng::seed_from_u64(11);
        assert!(socket_word(&sword, &make(26593), skills, &mut rng).is_none());
        let stone = make(26599);
        let word = socket_word(&sword, &stone, skills, &mut rng).unwrap();
        assert_eq!(word >> 32, 26599);
        sword.sockets[0] = word;
        assert!(socket_word(&sword, &stone, skills, &mut rng).is_none());
        let rank = skills.find_id(word as u32).unwrap();
        let mut bag = Inventory::new(30);
        bag.put_item_at(bag.slot_from_raw(17).unwrap(), sword).unwrap();
        assert!(!grants(&bag, rank));
        bag.put_item_at(bag.slot_from_raw(6).unwrap(), sword).unwrap();
        assert!(grants(&bag, rank));
    }
}
