//! The four treasure boxes on level 2 of the Tomb of Qin-Shi. The texts of the client say that a
//! box needs its key and brings a treasure, damage or monsters. How often, how much and what is not
//! in its data. See docs/systems/treasure-boxes.md for the local choices.
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::{Monster, SpawnedBy};
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::{EntityDeath, SpawnMonster};
use crate::game::alchemy::processing::{output, ProcessError};
use crate::game::crafting::{free, place, show_gain, Occupied};
use crate::game::drop::SpawnDrop;
use crate::game::inventory::checkout::{self, Draft, Receipt};
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use rand::{Rng, RngExt};
use serde::Deserialize;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::{DataEntry, DataMap};
use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::quest::{QuestDialogue, QuestDialogueChoices, QuestDialogueSelection};
use silkroad_protocol::world::{NpcTalkRequest, UnTargetEntityResponse, NPC_OPTION_TALK_START};
use std::time::Duration;

/// NPC_TQ_TREASUREBOX1, the first of four in a row.
const FIRST_BOX: u32 = 23261;
/// The keys of the boxes 1 to 4: the Courage, Trial, Challenge and Hero Box.
const KEYS: [&str; 4] = [
    "ITEM_ETC_TREASUREBOX_KEY_COURAGE",
    "ITEM_ETC_TREASUREBOX_KEY_TRIAL",
    "ITEM_ETC_TREASUREBOX_KEY_CHALLENGE",
    "ITEM_ETC_TREASUREBOX_KEY_HERO",
];
/// Level 2 of the tomb. All four boxes stand there.
const LEVEL_TWO: u16 = 0x8006;
/// Local. "Monsters" is a plural.
const MONSTERS: usize = 2;
/// The number that the client sends for the first line of a list (30D4).
const FIRST_CHOICE: u8 = 5;
const OPEN: &str = "SN_TALK_QET_TQ_TREASUREBOX_01";
const HURT: &str = "SN_TALK_QET_TQ_TREASUREBOX_02";
const SUMMONED: &str = "SN_TALK_QET_TQ_TREASUREBOX_03";
const NO_KEY: &str = "SN_TALK_QET_TQ_TREASUREBOX_04";
const FULL: &str = "SN_TALK_QET_TQ_TREASUREBOX_05";

/// Every value is a local choice.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct TreasureConfig {
    /// The chance that a monster of level 2 leaves one of the four keys.
    key_percent: f64,
    treasure_percent: f64,
    damage_percent: f64,
    /// Of the full health. It never kills.
    loss_percent: u32,
    contents: Vec<Content>,
    monsters: Vec<String>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct Content {
    item: String,
    amount: u16,
}

impl Default for TreasureConfig {
    fn default() -> Self {
        let content = |item: &str| Content { item: item.into(), amount: 20 };
        Self {
            key_percent: 0.5,
            treasure_percent: 50.,
            damage_percent: 25.,
            loss_percent: 20,
            contents: ["ITEM_ETC_HP_POTION_05", "ITEM_ETC_MP_POTION_05", "ITEM_ETC_CURE_ALL_05"].map(content).into(),
            monsters: ["MOB_TQ_TOMBSTONEGHOST_CLON", "MOB_TQ_ROYALSOLDIER_CLON"].map(String::from).into(),
        }
    }
}

/// A box and the index of its key.
#[derive(Component, Clone, Copy)]
pub(crate) struct TreasureBox(usize);

/// An offer that waits for an answer.
#[derive(Component)]
struct Offer {
    npc: Entity,
    expires: Duration,
}

/// What came out. It stays at the player from the moment that the key is stored as used until
/// `spring` has seen it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum Found {
    Treasure,
    Damage,
    Monsters,
}

impl Found {
    pub(in crate::game) fn send(self, client: &Client) {
        match self {
            Self::Treasure => close(client),
            Self::Damage => say(client, HURT),
            Self::Monsters => say(client, SUMMONED),
        }
    }
}

/// The items and monsters of the running server. Tests bring their own.
#[derive(Resource)]
struct Tables(&'static DataMap<RefItemData>, Option<&'static DataMap<RefCharacterData>>);

fn say(client: &Client, line: &str) {
    client.send(QuestDialogue { kind: 1, text_key: line.into(), choices: None, extra: None });
}

pub(in crate::game) fn close(client: &Client) {
    client.send(UnTargetEntityResponse::new(true));
}

/// A key has the type of the quest items, but no quest counts it. So everybody may pick it up.
pub(crate) fn is_key(item: &Item) -> bool {
    KEYS.contains(&item.reference.code())
}

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<NpcTalkRequest>>()
        .add_message::<PlayerInputEvent<QuestDialogueSelection>>()
        .add_message::<EntityDeath>()
        .add_message::<SpawnDrop>()
        .add_message::<SpawnMonster>()
        .add_systems(
            Update,
            (label, open, choose, spring, leave_keys)
                .chain()
                .after(checkout::finish)
                .after(crate::game::target::open_npc_shop)
                .run_if(|settings: Res<GameConfig>| settings.systems.treasure_boxes),
        );
}

fn label(npcs: Query<(Entity, &GameEntity), Added<NPC>>, mut cmd: Commands) {
    for (entity, object) in &npcs {
        let number = object.ref_id.checked_sub(FIRST_BOX).map(|number| number as usize);
        if let Some(number) = number.filter(|&number| number < KEYS.len()) {
            cmd.entity(entity).try_insert(TreasureBox(number));
        }
    }
}

/// The selected box, if the player stands at it.
fn visited(
    boxes: &Query<(&Position, &TreasureBox)>, target: Option<&Target>, position: &Position,
) -> Option<(Entity, usize)> {
    let entity = target?.entity();
    let (place, number) = boxes.get(entity).ok()?;
    (place.gap_to(position) < MAX_TARGET_DISTANCE).then_some((entity, number.0))
}

fn open(
    mut requests: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    players: Query<(&Client, &Player, &Position, &Health, Option<&Target>, Occupied)>,
    boxes: Query<(&Position, &TreasureBox)>,
    lookup: Res<EntityLookup>,
    time: Res<Time<Real>>,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, player, position, health, target, occupied)) = players.get(event.player) else { continue };
        cmd.entity(event.player).try_remove::<Offer>();
        if event.input.option != NPC_OPTION_TALK_START || !free(player, health, occupied) {
            continue;
        }
        let Some((npc, number)) = visited(&boxes, target, position)
            .filter(|found| lookup.get_entity_for_id(event.input.unique_id) == Some(found.0))
        else {
            continue;
        };
        client.send(QuestDialogue {
            kind: 4,
            text_key: format!("SN_NPC_TQ_TREASUREBOX{}_BS", number + 1),
            choices: Some(QuestDialogueChoices { text_keys: vec![OPEN.into(), "SN_TALK_COMMON_EXIT".into()] }),
            extra: None,
        });
        cmd.entity(event.player).try_insert(Offer { npc, expires: time.elapsed() + Duration::from_secs(60) });
    }
}

type Opener<'a> = (
    &'a Client,
    &'a Player,
    &'a Position,
    &'a Health,
    &'a mut PlayerInventory,
    &'a GoldPouch,
    Option<&'a Target>,
    Occupied,
    &'a Offer,
);

fn choose(
    mut requests: MessageReader<PlayerInputEvent<QuestDialogueSelection>>,
    mut players: Query<Opener>,
    boxes: Query<(&Position, &TreasureBox)>,
    settings: Res<GameConfig>,
    tables: Option<Res<Tables>>,
    time: Res<Time<Real>>,
    mut store: checkout::Store,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, player, position, health, mut bag, gold, target, occupied, offer)) = players.get_mut(event.player)
        else {
            continue;
        };
        cmd.entity(event.player).try_remove::<Offer>();
        let number = visited(&boxes, target, position)
            .filter(|found| found.0 == offer.npc && time.elapsed() < offer.expires)
            .map(|found| found.1);
        let Some(number) = number
            .filter(|_| free(player, health, occupied) && event.input.selection == FIRST_CHOICE && !bag.busy())
        else {
            close(client);
            continue;
        };
        let items = tables.as_deref().map_or_else(WorldData::items, |tables| tables.0);
        let mut draft = Draft::new(&bag, *gold);
        match unlock(&mut draft, items, number, &settings.treasure_boxes, &mut rand::rng()) {
            Ok(found) => store.submit(event.player, player, &mut bag, draft, Receipt::Treasure(found), client),
            Err(Some(line)) => say(client, line),
            Err(None) => close(client),
        }
    }
}

/// Uses the key and rolls. The error is the line to say, None for a mistake in the settings.
fn unlock(
    draft: &mut Draft, items: &'static DataMap<RefItemData>, number: usize, rules: &TreasureConfig, rng: &mut impl Rng,
) -> Result<Found, Option<&'static str>> {
    let key = draft
        .inventory
        .items()
        .filter(|(slot, item)| matches!(slot, MainInventorySlot::Bag(_)) && item.reference.code() == KEYS[number])
        .map(|(slot, _)| slot)
        .min_by_key(|slot| slot.as_raw())
        .ok_or(Some(NO_KEY))?;
    // Checked before the roll, so that a full bag gives nothing away.
    let full = draft.inventory.empty_slot().is_none();
    if full {
        return Err(Some(FULL));
    }
    let roll = rng.random::<f64>() * 100.;
    draft.inventory.take_from_slot(key, 1).map_err(|_| None)?;
    draft.show_rest(key);
    if roll >= rules.treasure_percent {
        let hurt = roll < rules.treasure_percent + rules.damage_percent;
        return Ok(if hurt { Found::Damage } else { Found::Monsters });
    }
    if rules.contents.is_empty() {
        return Err(None);
    }
    let content = &rules.contents[rng.random_range(0..rules.contents.len())];
    let mut touched = Vec::new();
    place(&mut draft.inventory, items, &content.item, content.amount, &mut touched).map_err(|error| {
        if error == ProcessError::Full {
            return Some(FULL);
        }
        tracing::warn!(item = content.item, "A treasure box cannot hold this item");
        None
    })?;
    for raw in touched {
        show_gain(draft, raw).ok_or(None)?;
    }
    Ok(Found::Treasure)
}

/// The trap goes off when the used key is stored.
fn spring(
    mut players: Query<(Entity, &Found, &Position, &mut Health)>,
    settings: Res<GameConfig>,
    tables: Option<Res<Tables>>,
    mut monsters: MessageWriter<SpawnMonster>,
    mut cmd: Commands,
) {
    for (entity, found, position, mut health) in &mut players {
        cmd.entity(entity).try_remove::<Found>();
        let rules = &settings.treasure_boxes;
        match found {
            Found::Treasure => {},
            Found::Damage => {
                let loss = u64::from(health.max_health) * u64::from(rules.loss_percent.min(100)) / 100;
                let loss = (loss as u32).min(health.current_health.saturating_sub(1));
                if loss > 0 {
                    health.reduce(loss);
                }
            },
            Found::Monsters => {
                let known = tables.as_deref().map_or_else(|| Some(WorldData::characters()), |tables| tables.1);
                for code in rules.monsters.iter().cycle().take(MONSTERS) {
                    let Some(monster) = known.and_then(|known| known.find_code(code)) else {
                        tracing::warn!(code, "A treasure box cannot summon this monster");
                        continue;
                    };
                    monsters.write(SpawnMonster {
                        ref_id: monster.ref_id(),
                        location: position.position().to_location(),
                        beside: Some(*position),
                        spawner: None,
                        rarity: None,
                    });
                }
            },
        }
    }
}

/// Nothing in the client's data says where the keys come from. This is a local source.
fn leave_keys(
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<(&Position, &SpawnedBy), With<Monster>>,
    players: Query<(), With<Player>>,
    settings: Res<GameConfig>,
    tables: Option<Res<Tables>>,
    mut drops: MessageWriter<SpawnDrop>,
) {
    for death in deaths.read() {
        let Some(killer) = death.killer.filter(|killer| players.contains(killer.0)) else { continue };
        // Not the ones out of a box.
        let Ok((place, SpawnedBy::Spawner(_))) = monsters.get(death.died.0) else { continue };
        let mut rng = rand::rng();
        if place.position().region().id() != LEVEL_TWO
            || place.copy_number() != 0
            || rng.random::<f64>() * 100. >= settings.treasure_boxes.key_percent
        {
            continue;
        }
        let items = tables.as_deref().map_or_else(WorldData::items, |tables| tables.0);
        if let Ok(mut key) = output(items, KEYS[rng.random_range(0..KEYS.len())]) {
            key.type_data = ItemTypeData::Consumable { amount: 1 };
            drops.write(SpawnDrop { fallback_y: place.position().y, ..SpawnDrop::new(key, place, Some(killer)) });
        }
    }
}

#[cfg(test)]
#[path = "treasure_boxes_tests.rs"]
mod tests;
