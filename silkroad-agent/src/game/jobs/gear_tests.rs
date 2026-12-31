use super::gear::{cell, change, counted};
use super::*;
use crate::comp::inventory::PlayerInventory;
use silkroad_definitions::type_id::TypeId;
use silkroad_game_base::{ChangeTracked, Inventory, Item, ItemTypeData};
use silkroad_protocol::inventory::InventoryOperationResponseData as Reply;

const HUNTER: i16 = 1;
const THIEF: i16 = 2;

fn gear(id: u32, group: u8, part: u8, level: u8) -> Item {
    let mut columns = vec!["0".to_owned(); 160];
    for (column, value) in [(0, 1), (1, id), (9, 3), (10, 4), (11, group.into()), (12, part.into()), (32, 4), (33, level.into())] {
        columns[column] = value.to_string();
    }
    columns[2] = format!("TEST_{id}");
    item_of(Box::leak(Box::new(columns.join("\t").parse().unwrap())))
}

fn item_of(reference: &'static silkroad_data::itemdata::RefItemData) -> Item {
    Item {
        reference,
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        variance: None,
    }
}

fn at_level(level: u8) -> Career {
    Career { level, ..Career::default() }
}

fn bag(items: Vec<(u8, Item)>) -> PlayerInventory {
    let mut bag = PlayerInventory::for_test(45);
    for (raw, item) in items {
        bag.set_item(MainInventorySlot::from_raw(raw).unwrap(), item).unwrap();
    }
    bag
}

fn content(bag: &Inventory) -> Vec<(u8, u32)> {
    let mut all: Vec<_> = bag.items().map(|(slot, item)| (slot.as_raw(), item.reference.common.ref_id)).collect();
    all.sort_unstable();
    all
}

/// A refusal throws the draft away, like in the game.
fn act(live: &mut PlayerInventory, level: u8, job: i16, raw: u8, cell: u8, equip: bool) -> Result<Reply, Error> {
    let mut draft = live.preview();
    let reply = change(&mut draft, &at_level(level), job, raw, cell, equip)?;
    assert_eq!(draft.changes().len(), 1);
    live.apply_quest_inventory(draft);
    Ok(reply)
}

#[test]
fn every_piece_has_its_cell_and_comes_off_again() {
    for (first, job) in [(1, HUNTER), (4, THIEF)] {
        for (group, part, cells) in [
            (0, 1, &[0][..]), (0, 2, &[2]), (0, 3, &[1]), (0, 4, &[4]), (0, 5, &[3]), (0, 6, &[5]),
            (1, 1, &[6]), (2, 1, &[7]), (2, 2, &[8]), (2, 3, &[9, 10]),
        ] {
            for asked in 0..=255 {
                let mut live = bag(vec![(20, gear(7, first + group, part, 20))]);
                let result = act(&mut live, 20, job, 20, asked, true);
                if !cells.contains(&asked) {
                    assert!(result.is_err(), "{group} {part} in {asked}");
                    assert_eq!(content(&live), [(20, 7)]);
                    continue;
                }
                assert!(matches!(result.unwrap(), Reply::EquipJob { bag: 20, cell, amount: 1 } if cell == asked));
                assert_eq!(content(&live), [(0xF2 + asked, 7)]);
                assert_eq!(live.items().find_map(|(slot, _)| cell(slot)), Some(asked));
                assert_eq!((live.job_items().count(), live.equipment_items().count()), (1, 0));
                let reply = act(&mut live, 20, job, 30, asked, false).unwrap();
                assert!(matches!(reply, Reply::UnequipJob { bag: 30, cell, amount: 1 } if cell == asked));
                assert_eq!(content(&live), [(30, 7)]);
            }
        }
    }
}

#[test]
fn the_job_its_level_and_the_kind_decide_and_a_refusal_changes_nothing() {
    let mut live = bag(vec![(20, gear(1, 2, 1, 50)), (21, gear(2, 5, 1, 50)), (22, gear(3, 1, 1, 50)), (0xF2, gear(4, 1, 1, 50))]);
    let before = content(&live);
    for (level, job, raw, cell, equip, error) in [
        (49, HUNTER, 20, 6, true, Error::JobLevelTooLow),
        (50, THIEF, 20, 6, true, Error::OutfitNotAllowed),
        (50, HUNTER, 21, 6, true, Error::OutfitNotAllowed),
        (50, 0, 20, 6, true, Error::OutfitNotAllowed),
        (50, HUNTER, 20, 0, true, Error::EquipItemErr),
        (50, HUNTER, 23, 6, true, Error::InvalidTarget),
        (50, HUNTER, 6, 6, true, Error::InvalidTarget),
        (50, HUNTER, 0xF2, 0, true, Error::InvalidTarget),
        (50, HUNTER, 200, 6, true, Error::InvalidTarget),
        // Taking off: an empty cell, onto a weapon, and out of the bag.
        (50, HUNTER, 23, 6, false, Error::InvalidTarget),
        (50, HUNTER, 20, 0, false, Error::EquipItemErr),
        (50, HUNTER, 0xF3, 0, false, Error::InvalidTarget),
    ] {
        let refused = act(&mut live, level, job, raw, cell, equip).unwrap_err();
        assert_eq!(format!("{refused:?}"), format!("{error:?}"), "{level} {job} {raw} {cell} {equip}");
        assert_eq!(content(&live), before);
    }
    // A worn piece changes places with the new one, from both sides.
    act(&mut live, 50, HUNTER, 22, 0, true).unwrap();
    assert_eq!(content(&live), [(20, 1), (21, 2), (22, 4), (0xF2, 3)]);
    act(&mut live, 50, HUNTER, 22, 0, false).unwrap();
    assert_eq!(content(&live), before);
}

#[test]
fn no_other_message_reaches_worn_job_equipment() {
    let live = bag(vec![(0xF8, gear(1, 2, 1, 20))]);
    for raw in 0xF2..=0xFC {
        assert!(live.slot_from_raw(raw).is_err());
        let slot = MainInventorySlot::from_raw(raw).unwrap();
        assert!(matches!(slot, MainInventorySlot::Equipment(_)) && slot.is_job() && slot.as_raw() == raw);
    }
    for raw in (0..=0xF1).chain([0xFD]) {
        assert!(!MainInventorySlot::from_raw(raw).unwrap().is_job());
    }
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn real_gear_counts_only_with_the_outfit_of_its_job() {
    use crate::comp::player::StatPoints;
    use crate::game::combat_stats::compute_player_combat_stats;
    use crate::world::WorldData;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    WorldData::load_data_from(&media).unwrap();
    let all: Vec<_> = WorldData::items().iter().filter(|item| matches!(item.common.type_id, TypeId(3, 4, ..))).collect();
    assert_eq!(all.len(), 900);
    for reference in all {
        let hunter = matches!(reference.common.type_id, TypeId(_, _, 1..=3, _));
        let level = reference.equip_requirements.level;
        assert!([20, 50, 80, 100, 120].contains(&level), "{}", reference.common.id);
        let fits = |career: u8| {
            (0..11).any(|cell| {
                let mut live = bag(vec![(20, item_of(reference))]);
                act(&mut live, career, if hunter { HUNTER } else { THIEF }, 20, cell, true).is_ok()
            })
        };
        assert!(fits(level) && !fits(level - 1), "{}", reference.common.id);
    }
    let suit = |side| {
        WorldData::items().iter().find(|item| job_outfit(&item.common.type_id) == Some(side)).map(item_of).unwrap()
    };
    let real = |id| item_of(WorldData::items().find_id(id).unwrap());
    let points = StatPoints::new(silkroad_game_base::Stats::new(100, 100), 0);
    let stats = |items| {
        let stats = compute_player_combat_stats(40, &points, Some(&bag(items)), None, None);
        (stats.phy_atk_min, stats.phy_def, stats.phy_abs)
    };
    // A hunter weapon, armor and ring of the first grade.
    let worn = || vec![(0xF8, real(33975)), (0xF3, real(34290)), (0xFB, real(34710))];
    let with = |side| worn().into_iter().chain([(8, suit(side))]).collect::<Vec<_>>();
    let plain = stats(vec![(8, suit(JobType::Hunter))]);
    let dressed = stats(with(JobType::Hunter));
    assert!(dressed.0 > plain.0 && dressed.1 > plain.1 && dressed.2 > plain.2, "{plain:?} {dressed:?}");
    assert_eq!(stats(worn()), stats(vec![]));
    assert_eq!(stats(with(JobType::Thief)), stats(vec![(8, suit(JobType::Thief))]));
    assert_eq!(counted(&bag(with(JobType::Hunter))).count(), 3);
}
