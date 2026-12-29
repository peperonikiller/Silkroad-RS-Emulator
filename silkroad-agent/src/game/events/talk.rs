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
    Seasonal(u8, bool),
    SnowGift(u8),
    Genie(u32),
}

/// A page that waits for an answer.
#[derive(Component, Debug)]
pub(in crate::game) struct Talk {
    npc: Entity,
    /// Nothing once only the closing line is left.
    topic: Option<Topic>,
    expires: Duration,
    revision: String,
}

pub(super) fn say(client: &Client, line: &str) {
    client.send(QuestDialogue {
        kind: 1,
        text_key: line.into(),
        choices: None,
        extra: None,
    });
}

fn ask(client: &Client, line: &str, answer: &str) {
    let mut text_keys = vec![answer.into()];
    if answer == "SN_TALK_QEV_CH_EVENT_CLOWN_101216_B_1" {
        text_keys.push("SN_TALK_QEV_CH_EVENT_CLOWN_101216_B".into());
    }
    text_keys.push("SN_TALK_COMMON_EXIT".into());
    client.send(QuestDialogue {
        kind: 4,
        text_key: line.into(),
        choices: Some(QuestDialogueChoices { text_keys }),
        extra: None,
    });
}

fn close(client: &Client) {
    client.send(UnTargetEntityResponse::new(true));
}

pub(super) fn open(
    mut requests: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    players: Query<(&Client, Guest)>,
    inventories: Query<(&PlayerInventory, &GoldPouch, &crate::comp::exp::Leveled)>,
    hosts: Query<&HoldsEvent>,
    seasons: Option<Res<super::seasonal::Seasonal>>,
    npcs: Hosts,
    lookup: Res<EntityLookup>,
    time: Res<Time<Real>>,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, guest)) = players.get(event.player) else {
            continue;
        };
        cmd.entity(event.player).try_remove::<Talk>();
        let Some((npc, _)) = guest
            .visits(&npcs)
            .filter(|_| event.input.option == NPC_OPTION_TALK_START)
        else {
            continue;
        };
        if lookup.get_entity_for_id(event.input.unique_id) != Some(npc) {
            continue;
        }
        let Ok(HoldsEvent(topic)) = hosts.get(npc) else {
            continue;
        };
        let mut shown = *topic;
        match topic {
            Topic::Genie(_) => {
                let Ok((bag, gold, level)) = inventories.get(event.player) else {
                    continue;
                };
                if bag.busy() || super::genie::degree(level.current_level()).is_none() {
                    say(client, "SN_QEV_GACHA_LAMP_E");
                    continue;
                }
                let Some((_, id)) = super::genie::next_lamp(&Draft::new(bag, *gold)) else {
                    say(client, "SN_QEV_GACHA_LAMP_E");
                    continue;
                };
                shown = Topic::Genie(id);
                if id != 41440 {
                    super::seasonal::notice(
                        client,
                        format!(
                            "Hand the lamp will use one {} Silk Genie's Lamp.",
                            if id == 41385 { "Normal" } else { "Premium" }
                        ),
                    );
                }
                ask(client, "SN_QEV_GACHA_LAMP_A", "SN_QEV_GACHA_LAMP_B");
            },
            Topic::Balloon => ask(
                client,
                "SN_TALK_QEV_CH_EVENT_CLOWN_101216_A",
                "SN_TALK_QEV_CH_EVENT_CLOWN_101216_B_1",
            ),
            Topic::Seasonal(mask, draw) => {
                let mut text_keys = super::seasonal::choices(*mask);
                if *draw {
                    text_keys.push("UIIT_STT_ENTER_FOR_EVENT_NPC_CHAT".into());
                }
                text_keys.push("SN_TALK_COMMON_EXIT".into());
                client.send(QuestDialogue {
                    kind: 4,
                    text_key: "SN_NPC_CH_EVENT_KISAENG1".into(),
                    choices: Some(QuestDialogueChoices { text_keys }),
                    extra: None,
                });
            },
            Topic::SnowGift(_) => continue,
            Topic::Draw => ask(
                client,
                "UIIT_STT_ENTER_FOR_EVENT_NPC_TALK",
                "UIIT_STT_ENTER_FOR_EVENT_NPC_CHAT",
            ),
        }
        let expires = time.elapsed() + Duration::from_secs(60);
        cmd.entity(event.player).try_insert(Talk {
            npc,
            topic: Some(shown),
            revision: seasons.as_ref().map(|s| s.revision().to_owned()).unwrap_or_default(),
            expires,
        });
    }
}

pub(super) fn choose(
    mut requests: MessageReader<PlayerInputEvent<QuestDialogueSelection>>,
    mut players: Query<(&Client, Guest, &mut Talk, &mut PlayerInventory, &GoldPouch)>,
    npcs: Hosts,
    journals: Query<&crate::game::quest::QuestJournal>,
    models: Query<(&crate::comp::exp::Leveled, &crate::comp::GameEntity)>,
    doors: Res<Doors>,
    seasons: Option<Res<super::seasonal::Seasonal>>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut store: Store,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, guest, mut talk, mut bag, gold)) = players.get_mut(event.player) else {
            continue;
        };
        let here = guest.visits(&npcs).is_some_and(|(npc, _)| npc == talk.npc) && time.elapsed() < talk.expires;
        if let Some(topic @ (Topic::Seasonal(..) | Topic::SnowGift(_))) = talk.topic {
            let (mask, draw, gift) = match topic {
                Topic::Seasonal(mask, draw) => (mask, draw, false),
                Topic::SnowGift(mask) => (mask, false, true),
                _ => unreachable!(),
            };
            talk.topic = None;
            let current = seasons
                .as_ref()
                .filter(|s| here && s.menu() == mask && s.revision() == talk.revision);
            let selection = event.input.selection.checked_sub(FIRST_CHOICE);
            if current.is_some() && mask & 1 != 0 && selection == Some(0) && !gift {
                ask(
                    client,
                    "SN_TALK_QEV_SERVER_EVENT_QUEST_A",
                    "SN_TALK_QEV_SERVER_EVENT_QUEST_B",
                );
                talk.topic = Some(Topic::SnowGift(mask));
                continue;
            }
            cmd.entity(event.player).try_remove::<Talk>();
            close(client);
            let (Some(s), Some(index)) = (current, selection) else {
                continue;
            };
            if gift && index != 0 {
                continue;
            }
            if draw && doors.draw.is_some() && u32::from(index) == mask.count_ones() {
                draw::open_window(client, &settings, &doors);
            } else if let Some(kind) = (0..4).filter(|i| mask & (1 << i) != 0).nth(index as usize) {
                if kind == 3 && !journals.get(event.player).is_ok_and(|q| !q.has_lamp_mission()) {
                    super::seasonal::notice(client, "Finish your daily lamp hunt at the Daily Quest Manager first.".into());
                    continue;
                }
                if kind == 1 && !s.ready(guest.claims) {
                    continue;
                }
                if let Some(draft) = super::seasonal::trade(
                    s,
                    kind,
                    guest.player.character.id as u32,
                    guest.claims,
                    &bag,
                    *gold,
                    client,
                ) {
                    store.submit(
                        event.player,
                        guest.player,
                        &mut bag,
                        draft,
                        Receipt::Event(Reply::Seasonal((kind == 0).then(|| s.start()))),
                        client,
                    );
                }
            }
            continue;
        }
        let exchange = event.input.selection == FIRST_CHOICE + 1;
        let topic = talk
            .topic
            .take()
            .filter(|topic| here && (event.input.selection == FIRST_CHOICE || (*topic == Topic::Balloon && exchange)));
        if topic != Some(Topic::Balloon) {
            cmd.entity(event.player).try_remove::<Talk>();
            close(client);
        }
        match topic {
            None | Some(Topic::Seasonal(..) | Topic::SnowGift(_)) => {},
            Some(Topic::Genie(id)) => {
                use silkroad_data::DataEntry;
                let Ok((level, model)) = models.get(event.player) else {
                    continue;
                };
                if bag.busy() {
                    continue;
                }
                let Some(ch) = crate::world::WorldData::characters().find_id(model.ref_id) else {
                    continue;
                };
                let mut draft = Draft::new(&bag, *gold);
                if super::genie::redeem(
                    &mut draft,
                    super::goods(),
                    level.current_level(),
                    guest.player.character.race,
                    ch.code().contains("_WOMAN_"),
                    id,
                    rand::random_range(0..100),
                )
                .is_none()
                {
                    say(client, "SN_QEV_GACHA_LAMP_E");
                    continue;
                }
                store.submit(
                    event.player,
                    guest.player,
                    &mut bag,
                    draft,
                    Receipt::Event(Reply::Seasonal(None)),
                    client,
                );
            },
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
                    let gift = doors
                        .giveaway
                        .map(|hour| Claim::once(balloon::GIFT, hour).with_stock(events.hourly_claims));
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
