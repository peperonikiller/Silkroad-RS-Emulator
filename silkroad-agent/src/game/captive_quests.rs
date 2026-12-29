//! Quests that ask for a living monster (131, 265 and 298). An item from the giver subdues the
//! monster, and then it walks behind the player for a while. The items, the models, the times and
//! the numbers of the speeches are those of the client. See docs/npc-quests.md for the local choices.
use super::feats::{held, Follow, INVALID_ITEM, BUSY, CANNOT_BE_USED, REACH};
use super::*;
use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::state::AgentStateQueue;
use crate::comp::visibility::Visibility;
use crate::ext::EntityIdPool;
use crate::sync::{SynchronizationCollector, Update as Sync};
use silkroad_protocol::announcements::MonsterCaptured;
use silkroad_protocol::inventory::ItemUseRequest;
use std::collections::HashMap;

pub(super) struct Capture {
    quest: u32,
    item: u32,
    /// The monster as somebody's companion (type 1.2.3.6).
    model: u32,
    lasts: Duration,
    lines: Lines,
}

/// 0 where the client has no text.
struct Lines {
    missed: u8,
    ran_away: u8,
    died: u8,
    pause: u8,
    already: u8,
    wrong_target: u8,
    /// 10 and 5 minutes are left.
    warnings: [u8; 2],
}

static CAPTURES: [Capture; 3] = [
    Capture {
        quest: 131, item: 5924, model: 7063, lasts: Duration::from_secs(50 * 60),
        lines: Lines { missed: 16, ran_away: 10, died: 17, pause: 19, already: 13, wrong_target: 18, warnings: [14, 15] },
    },
    // The texts of 265 do not say how long the rope holds. The next capture has 60 minutes.
    Capture {
        quest: 265, item: 10525, model: 22639, lasts: Duration::from_secs(60 * 60),
        lines: Lines { missed: 15, ran_away: 12, died: 13, pause: 0, already: 18, wrong_target: 20, warnings: [16, 17] },
    },
    Capture {
        quest: 298, item: 10568, model: 22656, lasts: Duration::from_secs(60 * 60),
        lines: Lines { missed: 12, ran_away: 13, died: 14, pause: 16, already: 17, wrong_target: 18, warnings: [19, 20] },
    },
];

/// The giver has more tools for whoever used all of them. 0 where the client has no text.
struct Spares {
    quest: u32,
    item: u32,
    /// The offer and the answer below it.
    more: (u8, u8),
    given: u8,
    /// "Come back tomorrow". Without it the giver never runs out.
    tomorrow: u8,
    full: u8,
}

static SPARES: [Spares; 4] = [
    Spares { quest: 131, item: 5924, more: (5, 0), given: 0, tomorrow: 0, full: 6 },
    Spares { quest: 265, item: 10525, more: (5, 6), given: 7, tomorrow: 8, full: 9 },
    Spares { quest: 286, item: 10556, more: (5, 6), given: 7, tomorrow: 9, full: 8 },
    Spares { quest: 298, item: 10568, more: (5, 6), given: 7, tomorrow: 8, full: 9 },
];

/// Local choices. The client knows failures, a reuse time and an amount, but no numbers.
const CHANCE: u32 = 50;
const PAUSE: Duration = Duration::from_secs(10);
pub(super) const TOOLS: u16 = 5;
/// The captive keeps this distance. Where nobody can follow any more (`max-follow-distance`), it
/// catches up at once, also after a gate or a return scroll.
const BEHIND: f32 = 20.;
const WARNINGS: [Duration; 2] = [Duration::from_secs(10 * 60), Duration::from_secs(5 * 60)];

fn spares(quest: u32) -> Option<&'static Spares> {
    SPARES.iter().find(|spares| spares.quest == quest)
}

pub(super) fn has_spares(quest: u32) -> bool {
    spares(quest).is_some()
}

pub(super) fn of(quest: u32) -> Option<&'static Capture> {
    CAPTURES.iter().find(|capture| capture.quest == quest)
}

/// A monster that follows its captor.
#[derive(Component, Clone)]
pub(crate) struct Captive {
    pub(crate) owner: EntityReference,
    character: u32,
    quest: u32,
    until: Duration,
    warned: usize,
}

/// The capture is stored. The monster appears next to the player.
#[derive(Message)]
pub(crate) struct Captured {
    pub(super) player: Entity,
    pub(super) quest: u32,
}

/// The answer of the giver to somebody who is still hunting.
pub(super) fn page(row: &StoredQuest, journal: &QuestJournal) -> Option<(Option<QuestTransition>, u8)> {
    let spares = spares(row.id).filter(|_| journal.empty_handed.contains(&row.id))?;
    if spares.tomorrow != 0 && row.supplied_day.is_some_and(|day| day >= quest_day()) {
        return Some((None, spares.tomorrow));
    }
    Some((Some(spares.supply()), spares.more.0))
}

/// The page with the offer of more items and its answer.
pub(super) fn steps(quest: u32, action: QuestTransition) -> &'static [feats::Step] {
    match spares(quest) {
        Some(spares) if spares.supply() == action => std::slice::from_ref(&spares.more),
        _ => &[],
    }
}

impl Spares {
    fn supply(&self) -> QuestTransition {
        if self.tomorrow == 0 { QuestTransition::Exchange } else { QuestTransition::Supply }
    }
}

/// Hands out more items. Returns what the giver says if that is impossible.
pub(super) fn asked(
    rule: &StarterQuest, player: &Player, session: &mut QuestSession, bag: &mut PlayerInventory, writes: &mut QuestWrites,
) -> Option<u8> {
    let (spares, feat) = spares(rule.id()).zip(feats::of(rule.id()))?;
    if bag.busy() {
        return None;
    }
    if held(bag, spares.item) > 0 {
        return Some(rule.more?.lines.progress);
    }
    let mut next = bag.preview();
    if feat.equip(&mut next).is_none() {
        return Some(spares.full);
    }
    let plan = InventoryPlan::new(bag, next, None);
    let write =
        writes.transition_inventory(player, rule.id(), spares.supply(), bag, plan, None, QuestTerms::default())?;
    let given = spares.given;
    session.pending.push_back(QuestWrite { follow: (given != 0).then_some(Follow::Say(rule.id(), given)), ..write });
    None
}

pub(super) fn is_tool(item: u32) -> bool {
    CAPTURES.iter().any(|capture| capture.item == item)
}

pub(crate) fn subdue(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut players: Query<(QuestPlayer, &mut QuestSession, &mut PlayerInventory), (Without<Recovery>, Without<Monster>)>,
    mut monsters: Query<(&GameEntity, &Position, &mut Health), With<Monster>>,
    rules: Res<StarterQuests>,
    time: Res<Time<Real>>,
    // By character, so that a new login does not end them.
    mut pauses: Local<HashMap<(u32, u32), Duration>>,
    mut writes: QuestWrites,
    collector: Res<SynchronizationCollector>,
    mut commands: Commands,
) {
    let now = time.elapsed();
    pauses.retain(|_, until| *until > now);
    for event in requests.read() {
        let Ok((player, mut session, mut bag)) = players.get_mut(event.player) else { continue };
        let slot = bag.slot_from_raw(event.input.slot & 0x7F).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)));
        let Some((slot, item)) = slot.and_then(|slot| Some((slot, *bag.get_item_at(slot)?))) else { continue };
        let Some(capture) = CAPTURES.iter().find(|capture| capture.item == item.reference.ref_id()) else { continue };
        let refuse = |error_code, line| {
            player.client.send(ItemUseResponse::Failure { error_code });
            if let Some(rule) = rules.by_id(capture.quest).filter(|_| line != 0) {
                player.client.send(QuestNotice { text_key: rule.line(line) });
            }
        };
        let lines = &capture.lines;
        let state = player.journal.state(capture.quest);
        if state == Some(QuestState::Ready) {
            refuse(CANNOT_BE_USED, lines.already);
            continue;
        }
        let rule = rules.by_id(capture.quest).filter(|_| state == Some(QuestState::Hunting));
        let Some(rule) = rule.filter(|_| event.input.is_for(item.reference.common.type_id)) else {
            refuse(INVALID_ITEM, 0);
            continue;
        };
        if player.player.character.state != SpawningState::Finished || player.health.is_dead() || bag.busy() || session.busy() {
            refuse(BUSY, 0);
            continue;
        }
        let character = player.player.character.id;
        if pauses.contains_key(&(character, capture.quest)) {
            refuse(BUSY, lines.pause);
            continue;
        }
        let wild = rule.definition.monsters[0].0;
        let aimed = player.target.map(|target| target.entity()).filter(|&target| {
            monsters.get(target).is_ok_and(|(body, there, health)| {
                body.ref_id == wild && !health.is_dead() && player.position.gap_to(there) < REACH * REACH
            })
        });
        let Some(target) = aimed else {
            refuse(CANNOT_BE_USED, lines.wrong_target);
            continue;
        };
        let mut next = bag.preview();
        if next.take_from_slot(slot, 1).is_err() {
            refuse(INVALID_ITEM, 0);
            continue;
        }
        let left = next.get_item_at(slot).map_or(0, Item::stack_size);
        let (action, follow) = if rand::rng().random_range(0..100) < CHANCE {
            (QuestTransition::Collect { index: 0, needed: 1, total: 1 }, Follow::Capture(capture.quest))
        } else {
            (QuestTransition::Exchange, Follow::Notice(capture.quest, lines.missed))
        };
        let plan = InventoryPlan::new(&bag, next, None);
        let write = writes.transition_inventory(
            player.player, capture.quest, action, &mut bag, plan, None, QuestTerms::default(),
        );
        let Some(write) = write else {
            refuse(BUSY, 0);
            continue;
        };
        pauses.insert((character, capture.quest), now + PAUSE);
        let used = ItemUseResponse::Success {
            slot: event.input.slot & 0x7F, remaining_amount: left, type_id: event.input.type_id,
        };
        session.pending.push_back(QuestWrite { follow: Some(follow), used: Some(used), ..write });
        if matches!(follow, Follow::Capture(_)) {
            // It is gone at once, so that nobody else can take or kill the same one.
            if let Ok((body, _, mut health)) = monsters.get_mut(target) {
                // Before the end of the monster, because the client looks for it.
                let captured = MonsterCaptured { trap: 0, monster: body.unique_id };
                collector.send_update(Sync::others_update(target, captured));
                let rest = health.current_health;
                health.reduce(rest);
            }
            commands.entity(target).try_insert(feats::taken_away(now));
        }
    }
}

fn speeds(model: u32) -> Agent {
    #[cfg(test)]
    if !WorldData::loaded() {
        return Agent::default();
    }
    WorldData::characters().find_id(model).map(Agent::from_character_data).unwrap_or_default()
}

fn appear(commands: &mut Commands, ids: &mut EntityIdPool, captive: Captive, at: &Position) {
    let (Some(capture), Some(unique_id)) = (of(captive.quest), ids.request_id()) else { return };
    let mut goal = GoalTracker::default();
    goal.switch_goal(AgentGoal::follow(captive.owner.0, BEHIND));
    commands.spawn((
        GameEntity { unique_id, ref_id: capture.model }, *at, speeds(capture.model), AgentStateQueue::default(),
        MovementState::default_player(), goal, Visibility::of_a_body(), captive,
    ));
}

pub(crate) fn follow_captor(
    mut captured: MessageReader<Captured>,
    mut captives: Query<(Entity, &mut Captive, &Position, &mut GoalTracker)>,
    mut players: Query<
        (Entity, &GameEntity, &Player, &Client, &Position, &Health, &mut QuestJournal, &mut QuestSession, &PlayerInventory, Has<Recovery>),
        Without<Captive>,
    >,
    rules: Res<StarterQuests>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut ids: ResMut<EntityIdPool>,
    mut writes: QuestWrites,
    mut commands: Commands,
) {
    let now = time.elapsed();
    let stray = settings.max_follow_distance * settings.max_follow_distance;
    let mut led: Vec<(Entity, u32)> = Vec::new();
    let mut lost: Vec<(Entity, u32, u8)> = Vec::new();
    for Captured { player, quest } in captured.read() {
        let (Ok((_, object, owner, _, place, ..)), Some(capture)) = (players.get(*player), of(*quest)) else { continue };
        let captive = Captive {
            owner: EntityReference(*player, *object), character: owner.character.id, quest: *quest,
            until: now + capture.lasts, warned: 0,
        };
        appear(&mut commands, &mut ids, captive, place);
        led.push((*player, *quest));
    }
    for (entity, mut captive, place, mut goal) in &mut captives {
        let owner = captive.owner.0;
        let Ok((_, object, player, client, captor, health, journal, _, _, travels)) = players.get(owner) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        let Some((rule, capture)) = rules.by_id(captive.quest).zip(of(captive.quest)) else { continue };
        let ours = *object == captive.owner.1 && player.character.id == captive.character;
        if !ours || journal.state(captive.quest) != Some(QuestState::Ready) {
            // Delivered or given up.
            commands.entity(entity).try_despawn();
            continue;
        }
        if health.is_dead() || now >= captive.until {
            commands.entity(entity).try_despawn();
            lost.push((owner, captive.quest, if health.is_dead() { capture.lines.died } else { capture.lines.ran_away }));
            continue;
        }
        led.push((owner, captive.quest));
        if travels {
            continue;
        }
        let left = captive.until - now;
        let passed = WARNINGS.iter().filter(|&&warning| left <= warning).count();
        if passed > captive.warned {
            captive.warned = passed;
            client.send(QuestNotice { text_key: rule.line(capture.lines.warnings[passed - 1]) });
        }
        if place.gap_to(captor) >= stray {
            // A new body, because the client has no way to move the old one there.
            commands.entity(entity).try_despawn();
            appear(&mut commands, &mut ids, captive.clone(), captor);
        } else if !goal.has_goal() {
            goal.switch_goal(AgentGoal::follow(owner, BEHIND));
        }
    }
    for (entity, _, player, _, _, _, mut journal, mut session, bag, travels) in &mut players {
        let mut empty = std::collections::BTreeSet::new();
        for spares in &SPARES {
            if journal.state(spares.quest) == Some(QuestState::Hunting) && held(bag, spares.item) == 0 {
                empty.insert(spares.quest);
            }
        }
        for capture in &CAPTURES {
            match journal.state(capture.quest) {
                // Whoever signs out leaves the captive behind.
                Some(QuestState::Ready) if player.character.state == SpawningState::Finished => {
                    let reason = lost.iter().find(|loss| (loss.0, loss.1) == (entity, capture.quest)).map(|loss| loss.2);
                    let open = travels && reason.is_none()
                        || led.contains(&(entity, capture.quest))
                        || session.pending.iter().any(|write| write.quest == capture.quest)
                        || session.follow.iter().any(|follow| *follow == Follow::Capture(capture.quest));
                    if !open {
                        let write = writes.transition(player, capture.quest, QuestTransition::Lose, QuestTerms::default());
                        let line = reason.unwrap_or(capture.lines.ran_away);
                        session.pending.push_back(QuestWrite { follow: Some(Follow::Notice(capture.quest, line)), ..write });
                    }
                },
                _ => {},
            }
        }
        if journal.empty_handed != empty {
            journal.empty_handed = empty;
        }
    }
}
