use super::*;
use crate::game::companions::tests::item;
use rand::{rngs::StdRng, SeedableRng};

const ELDER: u32 = 33634;

fn bag() -> PlayerInventory {
    let mut bag = PlayerInventory::for_test(40);
    for (raw, id, kind, amount) in [(17, FIRST, TALISMAN, 2), (18, FIRST + 25, TALISMAN, 1), (19, 9, TypeId(3, 3, 11, 3), 1)] {
        let slot = bag.slot_from_raw(raw).unwrap();
        bag.set_item(slot, item(id, kind, amount)).unwrap();
    }
    bag
}

fn ask(slot: u8) -> ItemUseRequest {
    ItemUseRequest { slot, type_id: TALISMAN.to_packed_le_bytes(), extra: Vec::new() }
}

#[test]
fn a_talisman_fills_its_page_once() {
    let bag = bag();
    let mut book = Book::default();
    for (slot, talisman, left) in [(17, Talisman { theme: 1, page: 0 }, 1), (18, Talisman { theme: 4, page: 1 }, 0)] {
        let mut draft = Draft::new(&bag, GoldPouch::new(0));
        let used = plan(&mut draft, &ask(slot), &book).unwrap();
        assert!(matches!(used, ItemUseResponse::Success { slot: s, remaining_amount, .. } if (s, remaining_amount) == (slot, left)));
        assert_eq!(draft.progress, Some(Progress::Talisman(talisman)));
        assert!(!book.has(talisman), "nothing is noted before the commit");
        book.put(talisman);
        assert_eq!(plan(&mut Draft::new(&bag, GoldPouch::new(0)), &ask(slot), &book).err(), Some(REGISTERED));
    }
    assert_eq!(book.themes().iter().map(|theme| (theme.index, theme.pages)).collect::<Vec<_>>(), [(1, 1), (4, 2)]);
}

#[test]
fn other_items_are_no_talismans() {
    let bag = bag();
    let refused = |request: &ItemUseRequest| plan(&mut Draft::new(&bag, GoldPouch::new(0)), request, &Book::default()).err();
    assert_eq!([19, 30, 6, 255].map(|slot| refused(&ask(slot))), [Some(INVALID_ITEM); 4]);
    assert_eq!(refused(&ItemUseRequest { type_id: [0; 4], ..ask(17) }), Some(INVALID_ITEM));
    assert_eq!(refused(&ItemUseRequest { extra: vec![1], ..ask(17) }), Some(INVALID_ITEM));
    assert!(claims_item_use(&bag, &ask(17)) && !claims_item_use(&bag, &ask(19)) && !claims_item_use(&bag, &ask(30)));
    assert_eq!([FIRST - 1, FIRST + 32].map(Talisman::of), [None; 2]);
    assert!((FIRST..FIRST + 32).all(|id| Talisman::of(id).unwrap().item() == id));
}

#[test]
fn a_collection_needs_all_eight_pages() {
    let mut book = Book::default();
    for page in 0..PAGES {
        assert!(!book.complete(2));
        book.put(Talisman { theme: 2, page });
    }
    assert!(book.complete(2) && !book.complete(1));
    let begun = book.0[&2].1;
    assert!(Book::restore(&[(2, 0xff, begun), (3, 0x7f, begun)]).complete(2));
    assert!(!Book::restore(&[(3, 0x7f, begun)]).complete(3));
}

#[test]
fn only_the_last_boss_and_the_boxes_leave_talismans() {
    let mut rng = StdRng::seed_from_u64(7);
    // 0 turns them off, and a high rate makes them certain.
    assert!((0..200).all(|_| spoils(ELDER, 0., &mut rng).is_empty()));
    for (monster, theme, stars) in [(ELDER, 1, 1), (ELDER + 1, 1, 2), (33533, 2, 4)] {
        let found = spoils(monster, 100., &mut rng);
        assert_eq!(found.len(), stars, "{monster}");
        assert!(found.iter().all(|&id| Talisman::of(id).unwrap().theme == theme));
    }
    assert!([1, 33633 - 8, 33442, 33538, 33610, 33656].iter().all(|&monster| spoils(monster, 100., &mut rng).is_empty()));
}

#[test]
fn shipwreck_has_no_second_roll_in_the_dungeon_handler() {
    let mut rng = StdRng::seed_from_u64(7);
    for monster in (33626..=33633).chain(33648..=33655) {
        assert!(spoils(monster, 100., &mut rng).is_empty(), "{monster}");
    }
}

#[test]
fn every_page_can_be_found() {
    let count = |wanted| (0..100).filter(|&roll| page(roll) == wanted).count() as u32;
    assert_eq!(std::array::from_fn(|page| count(page as u32)), WEIGHTS);
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn packed_talismans_and_their_sources_are_the_ones_of_the_client() {
    use crate::world::WorldData;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let themes = ["TOGUI", "FLAME", "GREEN", "RESENTMENT"];
    for id in FIRST..FIRST + THEMES * PAGES {
        let talisman = WorldData::items().find_id(id).unwrap();
        assert!(talisman.common.type_id == TALISMAN, "{id}");
        println!("{id} {} {}", talisman.common.id, themes[Talisman::of(id).unwrap().theme as usize - 1]);
    }
    // Verify the separate loot table covers the actual client IDs for both Shipwreck themes.
    let progression = include_str!("../../../configs/loot/progression.ron");
    for id in (33626..=33633).chain(33648..=33655) {
        let code = WorldData::character_code(id).unwrap();
        assert!(progression.contains(&format!("\"{code}\"")), "{id} {code}");
    }
    for (first, stars, theme, _) in SOURCES {
        for id in first..first + stars {
            let code = WorldData::character_code(id).unwrap();
            let (name, end) = code.split_at(code.len() - 1);
            assert_eq!(end.parse(), Ok(id - first + 1), "{code} has as many stars as its number");
            let place = match theme { 1 => "TOGUI", 2 => "FLAME", _ => "GHOST" };
            assert!(name.contains(place) && (theme < 3 || name.ends_with(if theme == 3 { "_A" } else { "_B" })), "{code}");
            assert!(["TREASUREBOX", "TOGUIELDER", "COWKING", "UNDINE"].iter().any(|boss| code.contains(boss)), "{code}");
        }
    }
}
