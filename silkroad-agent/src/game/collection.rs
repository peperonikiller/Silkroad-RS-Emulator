//! The collection book of the Forgotten World. A talisman that is used goes into the book, one bit
//! for each page. See docs/systems/forgotten-world.md.
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::game::crafting::{free, Occupied};
use crate::game::inventory::checkout::{self, Draft, Progress, Receipt};
use crate::game::quest::QuestJournal;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use chrono::{DateTime, Utc};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, MainInventorySlot};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::spawn::CollectionBookTheme;
use std::collections::BTreeMap;

const INVALID_ITEM: u16 = 0x1803;
/// UIIT_MSG_COLLECTION_WINDOW_RECORD_ERR, "already registered" (00CDF747).
const REGISTERED: u16 = 0x1818;
const BUSY: u16 = 0x181e;
/// 00C87CF0 looks for this type.
const TALISMAN: TypeId = TypeId(3, 3, 12, 5);
/// The talismans in itemdata.txt, eight for each theme in the order of collectionbook_item.txt.
const FIRST: u32 = 32944;
const PAGES: u32 = 8;
pub(crate) const THEMES: u32 = 4;
const COMPLETE: u32 = (1 << PAGES) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) struct Talisman {
    pub(in crate::game) theme: u32,
    /// From 0 on.
    pub(in crate::game) page: u32,
}

impl Talisman {
    pub(in crate::game) fn of(item: u32) -> Option<Self> {
        let number = item.checked_sub(FIRST).filter(|number| *number < THEMES * PAGES)?;
        Some(Self { theme: number / PAGES + 1, page: number % PAGES })
    }

    pub(in crate::game) fn item(self) -> u32 {
        FIRST + (self.theme - 1) * PAGES + self.page
    }

    pub(in crate::game) fn bit(self) -> u32 {
        1 << self.page
    }
}

/// The pages of each theme, and when it was begun.
#[derive(Clone, Debug, Default)]
pub(crate) struct Book(BTreeMap<u32, (u32, DateTime<Utc>)>);

impl Book {
    pub(crate) fn restore(rows: &[(u32, u32, DateTime<Utc>)]) -> Self {
        Self(rows.iter().map(|&(theme, pages, begun)| (theme, (pages, begun))).collect())
    }

    fn pages(&self, theme: u32) -> u32 {
        self.0.get(&theme).map_or(0, |theme| theme.0)
    }

    pub(crate) fn complete(&self, theme: u32) -> bool {
        self.pages(theme) & COMPLETE == COMPLETE
    }

    fn has(&self, talisman: Talisman) -> bool {
        self.pages(talisman.theme) & talisman.bit() != 0
    }

    pub(in crate::game) fn put(&mut self, talisman: Talisman) {
        self.0.entry(talisman.theme).or_insert((0, Utc::now())).0 |= talisman.bit();
    }

    /// For the character data. The client reads the time and does not use it (009F736F). It has
    /// whole seconds.
    pub(crate) fn themes(&self) -> Vec<CollectionBookTheme> {
        let theme = |(&index, &(pages, begun)): (&u32, &(u32, DateTime<Utc>))| {
            Some(CollectionBookTheme { index, start: chrono::SubsecRound::trunc_subsecs(begun, 0).try_into().ok()?, pages })
        };
        self.0.iter().filter_map(theme).collect()
    }
}

fn talisman_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Talisman)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = bag.get_item_at(slot)?;
    Some((slot, Talisman::of(item.reference.common.ref_id)?))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    talisman_at(bag, request.slot).is_some()
}

pub(super) fn register(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut players: Query<(&Client, &Player, &mut PlayerInventory, &GoldPouch, &Health, &QuestJournal, Occupied)>,
    mut store: checkout::Store,
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, gold, health, journal, occupied)) = players.get_mut(event.player) else {
            continue;
        };
        if !claims_item_use(&bag, &event.input) {
            continue;
        }
        let planned = if free(player, health, occupied) && !bag.busy() {
            let mut draft = Draft::new(&bag, *gold);
            plan(&mut draft, &event.input, &journal.book).map(|used| (draft, used))
        } else {
            Err(BUSY)
        };
        match planned {
            Ok((draft, used)) => {
                store.submit(event.player, player, &mut bag, draft, Receipt::Decoration(used), client);
            },
            Err(error_code) => client.send(ItemUseResponse::Failure { error_code }),
        }
    }
}

/// Takes one talisman and notes its page, both in one draft.
fn plan(draft: &mut Draft, request: &ItemUseRequest, book: &Book) -> Result<ItemUseResponse, u16> {
    let (slot, talisman) = talisman_at(&draft.inventory, request.slot).ok_or(INVALID_ITEM)?;
    if request.kind() != TALISMAN.to_packed_le_bytes() || !request.extra.is_empty() {
        return Err(INVALID_ITEM);
    }
    if book.has(talisman) {
        return Err(REGISTERED);
    }
    draft.inventory.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    draft.progress = Some(Progress::Talisman(talisman));
    let remaining_amount = draft.inventory.get_item_at(slot).map_or(0, Item::stack_size);
    Ok(ItemUseResponse::Success { slot: slot.as_raw(), remaining_amount, type_id: request.type_id })
}

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<ItemUseRequest>>().add_systems(
        Update,
        register.after(checkout::finish).run_if(|settings: Res<GameConfig>| settings.systems.collection_book),
    );
}

/// Local choice for the numbers, which come from a site of players and not from the game data. Only
/// the last boss of a dungeon and its two treasure boxes have talismans. First the monster with the
/// lowest difficulty, then how many difficulties there are, the theme, and the percentages for one
/// or two stars and for three or four.
const SOURCES: [(u32, u32, u32, [f64; 2]); 14] = [
    (33634, 2, 1, [15., 15.]),
    (33636, 2, 1, [30., 30.]),
    (33638, 2, 1, [60., 60.]),
    (33436, 2, 1, [15., 15.]),
    (33438, 2, 1, [30., 30.]),
    (33440, 2, 1, [60., 60.]),
    (33640, 4, 2, [7., 14.]),
    (33644, 4, 2, [15., 28.]),
    (33530, 4, 2, [7., 14.]),
    (33534, 4, 2, [15., 28.]),
    (33648, 4, 3, [20., 40.]),
    (33626, 4, 3, [20., 40.]),
    (33652, 4, 4, [5.5, 11.]),
    (33630, 4, 4, [5.5, 11.]),
];

/// How often each page of a theme comes, in percent.
const WEIGHTS: [u32; PAGES as usize] = [20, 20, 20, 10, 10, 10, 5, 5];

/// The talismans that this monster leaves. There are as many as its dungeon has stars.
pub(in crate::game) fn spoils(monster: u32, rate: f64, rng: &mut impl rand::RngExt) -> Vec<u32> {
    let source = SOURCES.iter().find(|source| (source.0..source.0 + source.1).contains(&monster));
    let Some(&(first, _, theme, chances)) = source else { return vec![] };
    let stars = monster - first + 1;
    let chance = chances[usize::from(stars > 2)] / 100. * rate;
    if !rng.random_bool(chance.clamp(0., 1.)) {
        return vec![];
    }
    (0..stars).map(|_| Talisman { theme, page: page(rng.random_range(0..100)) }.item()).collect()
}

/// The page for a number below 100.
fn page(mut roll: u32) -> u32 {
    for (page, weight) in (0..).zip(WEIGHTS) {
        if roll < weight {
            return page;
        }
        roll -= weight;
    }
    0
}

#[cfg(test)]
#[path = "collection_tests.rs"]
mod tests;
