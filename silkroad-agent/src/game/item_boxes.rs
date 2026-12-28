//! Boxes that are opened from the bag (7680). What can be in a box is in the
//! client's data. How likely each item is, is not. So only the recipe box is
//! open, and the owner of the server opens the others in `[game.boxes]`.
//! See docs/systems/item-boxes.md.
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::game::alchemy::processing::ProcessError;
use crate::game::alchemy::stones::catalog::table;
use crate::game::crafting::{free, place, show_gain, Occupied};
use crate::game::inventory::checkout::{self, Draft, Receipt};
use crate::input::PlayerInputEvent;
use crate::world::WorldData;
use bevy::prelude::*;
use pk2_sync::sync::Pk2;
use rand::{Rng, RngExt};
use serde::Deserialize;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::{DataEntry, DataMap};
use silkroad_definitions::TypeId;
use silkroad_game_base::MainInventorySlot;
use silkroad_protocol::item_box::{kind_of, OpenBoxReply, OpenBoxRequest};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use std::sync::OnceLock;

const FIRST_BAG_SLOT: u8 = 17;
/// The box that brings avatar parts "with low probability", as its text says,
/// and otherwise ten potions.
const MOONLIGHT: u8 = 8;
const MOONLIGHT_POTIONS: u16 = 10;
/// The texts of the client for a full bag, a busy bag and an unusable item.
const FULL: u16 = 0x1807;
const BUSY: u16 = 0x181e;
const UNUSABLE: u16 = 0x183e;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct BoxConfig {
    /// Item codes of the boxes that can be opened.
    pub(crate) open: HashSet<String>,
    /// Chance of an avatar part in a Moonlight Box. Without it the box stays closed.
    pub(crate) moonlight_avatar_percent: Option<f64>,
}

impl Default for BoxConfig {
    fn default() -> Self {
        BoxConfig { open: HashSet::from(["ITEM_ETC_RECIPE_BOX".to_owned()]), moonlight_avatar_percent: None }
    }
}

/// Item codes by the item ID of the box. A repeated row counts again.
type Catalog = HashMap<u32, Vec<String>>;

static CATALOG: OnceLock<Catalog> = OnceLock::new();

/// Without the table no box opens. Everything else on the server works.
pub(crate) fn load(media: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) {
    if CATALOG.get().is_none() {
        match table(media, "refsilkroadbox_smcdata.txt") {
            Ok(text) => {
                let _ = CATALOG.set(parse(&text, items));
            },
            Err(error) => tracing::warn!(%error, "No table of boxes. No box can be opened"),
        }
    }
}

/// Columns: 0 in use, 1 box, 2 item, 3 a list. The lists 0 and 1 repeat list 3.
fn parse(text: &str, items: &DataMap<RefItemData>) -> Catalog {
    let mut catalog = HashMap::<u32, Option<Vec<String>>>::new();
    for line in text.lines() {
        let row: Vec<_> = line.split('\t').map(str::trim).collect();
        let &[used, item_box, item, list, ..] = &row[..] else { continue };
        let Ok(item_box) = item_box.parse::<u32>() else { continue };
        let is_box = items.find_id(item_box).is_some_and(|found| kind(found).is_some());
        if used != "1" || list != "3" || !is_box {
            continue;
        }
        let item = item.parse().ok().and_then(|id| items.find_id(id)).filter(|item| {
            item.common.service && item.max_stack_size > 0 && matches!(item.common.type_id, TypeId(3, 1 | 3, ..))
        });
        // One unusable row would change the odds of the others, so the box stays closed.
        let contents = catalog.entry(item_box).or_insert_with(|| Some(Vec::new()));
        match (contents.as_mut(), item) {
            (Some(list), Some(item)) => list.push(item.code().to_owned()),
            _ => *contents = None,
        }
    }
    catalog.into_iter().filter_map(|(id, contents)| Some((id, contents?))).collect()
}

fn kind(item: &RefItemData) -> Option<u8> {
    match item.common.type_id {
        TypeId(3, 3, 14, last) if item.common.service => kind_of(last),
        _ => None,
    }
}

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<OpenBoxRequest>>().add_systems(
        Update,
        open.after(checkout::finish).run_if(|settings: Res<GameConfig>| settings.systems.item_boxes),
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) struct Reply {
    kind: u8,
    item: u32,
}

impl Reply {
    pub(in crate::game) fn send(self, client: &Client) {
        client.send(OpenBoxReply::Success { kind: self.kind, item: (self.kind != MOONLIGHT).then_some(self.item) });
    }

    pub(in crate::game) fn news(&self, player: &str) -> Option<super::announcements::News> {
        super::announcements::unpacked(self.kind, self.item, player)
    }

    pub(in crate::game) fn reject(self, client: &Client) {
        client.send(OpenBoxReply::Failure { kind: self.kind, error: BUSY });
    }
}

/// The tables of the running server. Tests bring their own.
#[derive(Resource, Clone, Copy)]
struct Boxes(&'static Catalog, &'static DataMap<RefItemData>);

fn open(
    mut requests: MessageReader<PlayerInputEvent<OpenBoxRequest>>,
    mut players: Query<(&Client, &Player, &mut PlayerInventory, &GoldPouch, &Health, Occupied)>,
    tables: Option<Res<Boxes>>,
    settings: Res<GameConfig>,
    mut store: checkout::Store,
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, gold, health, occupied)) = players.get_mut(event.player) else {
            continue;
        };
        let tables = tables.as_deref().copied().or_else(|| Some(Boxes(CATALOG.get()?, WorldData::items())));
        let mut draft = Draft::new(&bag, *gold);
        let planned = match tables {
            _ if bag.busy() => Err(BUSY),
            Some(Boxes(catalog, items)) if free(player, health, occupied) => {
                unpack(&mut draft, catalog, items, &settings.boxes, &event.input, &mut rand::rng())
            },
            _ => Err(UNUSABLE),
        };
        match planned {
            Ok(reply) => store.submit(event.player, player, &mut bag, draft, Receipt::Box(reply), client),
            Err(error) => client.send(OpenBoxReply::Failure { kind: event.input.kind, error }),
        }
    }
}

/// Take one box and put one of its items into the bag.
fn unpack(
    draft: &mut Draft,
    catalog: &Catalog,
    items: &'static DataMap<RefItemData>,
    config: &BoxConfig,
    request: &OpenBoxRequest,
    rng: &mut impl Rng,
) -> Result<Reply, u16> {
    let raw = if request.kind <= 4 { Some(request.slot) } else { request.slot.checked_add(FIRST_BAG_SLOT) };
    let slot = raw.and_then(|raw| draft.inventory.slot_from_raw(raw).ok()).ok_or(UNUSABLE)?;
    if !matches!(slot, MainInventorySlot::Bag(_)) {
        return Err(UNUSABLE);
    }
    let held = draft.inventory.get_item_at(slot).ok_or(UNUSABLE)?.reference;
    if kind(held) != Some(request.kind) || !config.open.contains(held.code()) {
        return Err(UNUSABLE);
    }
    let contents = catalog.get(&held.common.ref_id).ok_or(UNUSABLE)?;
    let (code, amount) = draw(contents, items, config, request.kind, rng).ok_or(UNUSABLE)?;

    draft.inventory.take_from_slot(slot, 1).map_err(|_| UNUSABLE)?;
    draft.show_rest(slot);
    // Boxes do not stack, so the slot of the box has room for every outcome.
    let mut touched = Vec::new();
    place(&mut draft.inventory, items, code, amount, &mut touched)
        .map_err(|error| if error == ProcessError::Full { FULL } else { UNUSABLE })?;
    for raw in touched {
        show_gain(draft, raw).ok_or(UNUSABLE)?;
    }
    let item = items.find_code(code).ok_or(UNUSABLE)?.common.ref_id;
    Ok(Reply { kind: request.kind, item })
}

/// Every row of a box counts the same.
fn draw<'a>(
    contents: &'a [String],
    items: &DataMap<RefItemData>,
    config: &BoxConfig,
    kind: u8,
    rng: &mut impl Rng,
) -> Option<(&'a str, u16)> {
    let mut choice: Vec<&str> = contents.iter().map(String::as_str).collect();
    let mut amount = 1;
    if kind == MOONLIGHT {
        let percent = config.moonlight_avatar_percent.filter(|percent| (0.0..=100.0).contains(percent))?;
        let avatar = rng.random::<f64>() * 100.0 < percent;
        choice.retain(|code| {
            let part = items.find_code(code).is_some_and(|item| matches!(item.common.type_id, TypeId(3, 1, ..)));
            part == avatar
        });
        amount = if avatar { 1 } else { MOONLIGHT_POTIONS };
    }
    (!choice.is_empty()).then(|| (choice[rng.random_range(0..choice.len())], amount))
}

#[cfg(test)]
#[path = "item_boxes_tests.rs"]
mod tests;
