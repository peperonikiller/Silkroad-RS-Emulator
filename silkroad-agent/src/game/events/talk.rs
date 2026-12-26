//! The conversations about an event. The text keys come from the client's
//! data. No code of the client names them, so the server has to send them.
use super::claims::Claim;
use super::doors::{Doors, HoldsEvent};
use super::{balloon, draw, Guest, Hosts, Reply};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::config::GameConfig;
use crate::game::inventory::checkout::{Draft, Receipt, Store};
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use bevy::prelude::*;
use silkroad_protocol::quest::{QuestDialogue, QuestDialogueChoices, QuestDialogueSelection};
use silkroad_protocol::world::{NpcTalkRequest, UnTargetEntityResponse, NPC_OPTION_TALK_START};
use std::time::Duration;

pub(super) const BAG_FULL: &str = "SN_TALK_QEV_CH_EVENT_CLOWN_101216_D";
pub(super) const ALREADY_GIVEN: &str = "SN_TALK_QEV_CH_EVENT_CLOWN_101216_E_1";
/// The number that the client sends for the first line of a list (30D4).
const FIRST_CHOICE: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Topic {
    Balloon,
    Draw,
}

/// A page that waits for an answer.
#[derive(Component, Debug)]
pub(super) struct Talk {
    npc: Entity,
    /// Nothing once only the closing line is left.
    topic: Option<Topic>,
    expires: Duration,
}

pub(super) fn say(client: &Client, line: &str) {
    client.send(QuestDialogue { kind: 1, text_key: line.into(), choices: None, extra: None });
}

fn ask(client: &Client, line: &str, answer: &str) {
    let mut text_keys = vec![answer.into()];
    if answer == "SN_TALK_QEV_CH_EVENT_CLOWN_101216_B_1" {
        text_keys.push("SN_TALK_QEV_CH_EVENT_CLOWN_101216_B".into());
    }
    text_keys.push("SN_TALK_COMMON_EXIT".into());
    client.send(QuestDialogue { kind: 4, text_key: line.into(), choices: Some(QuestDialogueChoices { text_keys }), extra: None });
}

fn close(client: &Client) {
    client.send(UnTargetEntityResponse::new(true));
}

pub(super) fn open(
    mut requests: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    players: Query<(&Client, Guest)>,
    hosts: Query<&HoldsEvent>,
    npcs: Hosts,
    lookup: Res<EntityLookup>,
    time: Res<Time<Real>>,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, guest)) = players.get(event.player) else { continue };
        cmd.entity(event.player).try_remove::<Talk>();
        let Some((npc, _)) = guest.visits(&npcs).filter(|_| event.input.option == NPC_OPTION_TALK_START) else { continue };
        if lookup.get_entity_for_id(event.input.unique_id) != Some(npc) {
            continue;
        }
        let Ok(HoldsEvent(topic)) = hosts.get(npc) else { continue };
        match topic {
            Topic::Balloon => ask(client, "SN_TALK_QEV_CH_EVENT_CLOWN_101216_A", "SN_TALK_QEV_CH_EVENT_CLOWN_101216_B_1"),
            Topic::Draw => ask(client, "UIIT_STT_ENTER_FOR_EVENT_NPC_TALK", "UIIT_STT_ENTER_FOR_EVENT_NPC_CHAT"),
        }
        let expires = time.elapsed() + Duration::from_secs(60);
        cmd.entity(event.player).try_insert(Talk { npc, topic: Some(*topic), expires });
    }
}

pub(super) fn choose(
    mut requests: MessageReader<PlayerInputEvent<QuestDialogueSelection>>,
    mut players: Query<(&Client, Guest, &mut Talk, &mut PlayerInventory, &GoldPouch)>,
    npcs: Hosts,
    doors: Res<Doors>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut store: Store,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, guest, mut talk, mut bag, gold)) = players.get_mut(event.player) else { continue };
        let here = guest.visits(&npcs).is_some_and(|(npc, _)| npc == talk.npc) && time.elapsed() < talk.expires;
        let exchange = event.input.selection == FIRST_CHOICE + 1;
        let topic = talk.topic.take().filter(|topic| here &&
            (event.input.selection == FIRST_CHOICE || (*topic == Topic::Balloon && exchange)));
        if topic != Some(Topic::Balloon) {
            cmd.entity(event.player).try_remove::<Talk>();
            close(client);
        }
        match topic {
            None => {},
            Some(Topic::Draw) => draw::open_window(client, &settings, &doors),
            Some(Topic::Balloon) => {
                let events = &settings.events.balloon;
                if doors.balloon.is_none() || guest.claims.is_none() || bag.busy() {
                    say(client, BAG_FULL);
                    continue;
                }
                let mut draft = Draft::new(&bag, *gold);
                let line = if exchange {
                    if !balloon::has_rubber(&draft.inventory) {
                        say(client, "SN_TALK_QEV_CH_EVENT_CLOWN_101216_E");
                        continue;
                    }
                    balloon::exchange(&mut draft, super::goods())
                } else {
                    let gift = doors.giveaway.map(|hour| Claim::once(balloon::GIFT, hour).with_stock(events.hourly_claims));
                    let Some(gift) = gift.filter(|gift| guest.claims.is_some_and(|c| c.allows(gift))) else {
                        say(client, ALREADY_GIVEN);
                        continue;
                    };
                    balloon::hand_out(&mut draft, super::goods(), gift, &mut rand::rng())
                };
                if let Some(line) = line {
                    let receipt = Receipt::Event(Reply::Balloon { line });
                    store.submit(event.player, guest.player, &mut bag, draft, receipt, client);
                } else {
                    say(client, BAG_FULL);
                }
            },
        }
    }
}
