//! Granting a magic option to an avatar item at a blacksmith. It costs nothing, and each option
//! fits once on an item. See docs/systems/avatar-options.md.
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::game::alchemy::stones::catalog::table;
use crate::game::chest::build_item_content_data;
use crate::game::crafting::{free, Occupied};
use crate::game::inventory::checkout::{self, Draft, Receipt};
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use cgmath::MetricSpace;
use pk2_sync::sync::Pk2;
use silkroad_data::FileError;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::avatar_options::*;
use silkroad_protocol::inventory::ItemInfo;
use silkroad_protocol::world::NPC_MENU_BIT_AVATAR_MAGIC;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use std::sync::OnceLock;

#[cfg(test)]
#[path = "avatar_options_tests.rs"]
mod tests;

static CATALOG: OnceLock<Catalog> = OnceLock::new();

pub(crate) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<AvatarOptionRequest>>().add_systems(
        Update,
        grant
            .after(checkout::finish)
            .run_if(|settings: Res<GameConfig>| settings.systems.avatar_options),
    );
}

#[derive(Default)]
struct Catalog {
    /// The packed word of each option: the ID in the low half and its value in the high half.
    options: HashMap<String, u64>,
    /// Codes by the last number of the item type: 1 hat, 2 dress, 3 attachment.
    allowed: HashMap<u8, HashSet<String>>,
}

/// Without the tables no option can be granted. Everything else on the server works.
pub(crate) fn load(media: &Pk2<impl Read + Seek>) {
    if CATALOG.get().is_none() {
        match read(media) {
            Ok(catalog) => {
                let _ = CATALOG.set(catalog);
            },
            Err(error) => tracing::warn!(%error, "No avatar option tables. No option can be granted"),
        }
    }
}

fn read(media: &Pk2<impl Read + Seek>) -> Result<Catalog, FileError> {
    let mut catalog = Catalog::default();
    for name in table(media, "magicoption.txt")?.lines().map(str::trim).filter(|name| !name.is_empty()) {
        catalog.add_options(&table(media, name)?);
    }
    catalog.add_assignments(&table(media, "magicoptionassign.txt")?);
    Ok(catalog)
}

impl Catalog {
    fn add_options(&mut self, data: &str) {
        for line in data.lines() {
            let f: Vec<_> = line.split('\t').collect();
            if f.len() < 11 || f[0] != "1" || !f[2].starts_with("MATTR_AVATAR_") {
                continue;
            }
            // Columns 9 and 10 hold the lowest and highest value. They are equal for avatars,
            // so nothing is rolled.
            let (Ok(id), Ok(low), Ok(high)) = (f[1].parse::<u16>(), f[9].parse::<u16>(), f[10].parse::<u16>()) else {
                continue;
            };
            if id != 0 && low == high && high != 0 {
                self.options.insert(f[2].to_owned(), u64::from(high) << 32 | u64::from(id));
            }
        }
    }

    fn add_assignments(&mut self, data: &str) {
        for line in data.lines() {
            let mut row = line.trim_end().split('\t');
            if [row.next(), row.next(), row.next()] != [Some("1"), Some("3"), Some("13")] {
                continue;
            }
            let Some(part) = row.next().and_then(|v| v.parse::<u8>().ok()).filter(|part| (1..=3).contains(part)) else {
                continue;
            };
            self.allowed.entry(part).or_default().extend(row.filter(|code| *code != "xxx").map(str::to_owned));
        }
    }

    fn grant(&self, mut item: Item, code: &str) -> Result<Item, u16> {
        // Part 4 is an attachment that gets its options from a gacha machine.
        let TypeId(3, 1, 13, part @ 1..=3) = item.reference.common.type_id else {
            return Err(codes::ONLY_AVATARS);
        };
        if !item.reference.common.service || !matches!(item.type_data, ItemTypeData::Equipment { .. }) {
            return Err(codes::ONLY_AVATARS);
        }
        if item.locked {
            return Err(codes::FAILED);
        }
        let mut options = item.magic_options().to_vec();
        if options.len() >= usize::from(item.reference.combat.max_magic_options).min(item.magic.len()) {
            return Err(codes::FULL);
        }
        let &word = self
            .options
            .get(code)
            .filter(|_| self.allowed.get(&part).is_some_and(|codes| codes.contains(code)))
            .ok_or(codes::WRONG_OPTION)?;
        if options.iter().any(|&held| held as u32 == word as u32) {
            return Err(codes::WRONG_OPTION);
        }
        options.push(word);
        item.set_magic(&options);
        Ok(item)
    }
}

#[derive(Clone, Debug)]
pub(in crate::game) struct Reply {
    slot: u8,
    item: Box<ItemInfo>,
}

impl Reply {
    pub(in crate::game) fn send(self, client: &Client) {
        client.send(AvatarOptionReply::Success { granted: 1, slot: self.slot, item: *self.item });
    }

    pub(in crate::game) fn reject(&self, client: &Client) {
        client.send(AvatarOptionReply::Failure { error: codes::FAILED });
    }
}

fn plan(
    catalog: &Catalog,
    bag: &PlayerInventory,
    gold: GoldPouch,
    request: &AvatarOptionRequest,
) -> Result<(Draft, Reply), u16> {
    let slot = bag
        .slot_from_raw(request.slot)
        .ok()
        .filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))
        .ok_or(codes::ONLY_AVATARS)?;
    let item = catalog.grant(*bag.get_item_at(slot).ok_or(codes::ONLY_AVATARS)?, &request.option)?;
    let mut draft = Draft::new(bag, gold);
    draft.inventory.put_item_at(slot, item).map_err(|_| codes::FAILED)?;
    let info = ItemInfo { rent: super::devil::rent(&item), content: build_item_content_data(&item) };
    Ok((draft, Reply { slot: request.slot, item: Box::new(info) }))
}

fn grant(
    mut requests: MessageReader<PlayerInputEvent<AvatarOptionRequest>>,
    mut players: Query<(&Client, &Player, &Position, &mut PlayerInventory, &GoldPouch, &Health, Occupied)>,
    npcs: Query<(&Position, &NPC)>,
    mut store: checkout::Store,
) {
    for event in requests.read() {
        let Ok((client, player, position, mut bag, gold, health, occupied)) = players.get_mut(event.player) else {
            continue;
        };
        // The request names no NPC, and the dialogue may be closed by now.
        let at_smith = npcs.iter().any(|(place, npc)| {
            npc.option_mask & (1 << NPC_MENU_BIT_AVATAR_MAGIC) != 0
                && place.position().distance2(position.position().0) < MAX_TARGET_DISTANCE
        });
        let planned = match CATALOG.get() {
            Some(catalog) if at_smith && !bag.busy() && free(player, health, occupied) => {
                plan(catalog, &bag, *gold, &event.input)
            },
            _ => Err(codes::FAILED),
        };
        match planned {
            Ok((draft, reply)) => {
                store.submit(event.player, player, &mut bag, draft, Receipt::Avatar(reply), client);
            },
            Err(error) => client.send(AvatarOptionReply::Failure { error }),
        }
    }
}
