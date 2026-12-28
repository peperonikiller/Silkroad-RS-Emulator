//! Quests whose conversations have more pages or answers than an offer, and quests with a clock.
//! The numbers of the speeches are those of the client. See docs/npc-quests.md for the local choices.
use super::*;
use crate::game::cutscene::{self, Cutscene, Film};
use silkroad_protocol::quest::EndScene;

/// A question before the offer. Every answer is a speech of the quest. 0 is the usual refusal.
struct Fork {
    quest: u32,
    answers: &'static [(u8, Answer)],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Answer {
    /// Shows the ordinary offer.
    Offer,
    Accept,
    /// Accepts, and waits instead of doing the work.
    Wait,
    /// Hears this and has no quest. The question can be asked again.
    Leave(u8),
    Refuse,
}

static FORKS: [Fork; 2] = [
    // Soboi asks who helped Mamoje. Whoever admits it is sent away.
    Fork { quest: 40, answers: &[(2, Answer::Offer), (4, Answer::Leave(5))] },
    // Bukhra remembers when he has his feathers, or after two months.
    Fork { quest: 137, answers: &[(2, Answer::Accept), (6, Answer::Wait), (0, Answer::Refuse)] },
];

const HOUR: i64 = 60 * 60;
/// "Within 4 days" in the speeches is "within 120 minutes" in the notes of quest 39, so a day in
/// the game has 30 minutes. The two months of quest 137 have 60 of them.
const BET: i64 = 2 * HOUR;
const TWO_MONTHS: i64 = 60 * HOUR / 2;

/// What is said by somebody who waited for quest 137.
const WAITING: Waiting = Waiting { quest: 137, objective: 1, accepted: 7, progress: 8, ready: 13, turn_in: &[(15, 0), (11, 0)] };

struct Waiting {
    quest: u32,
    objective: u8,
    accepted: u8,
    progress: u8,
    ready: u8,
    turn_in: &'static [feats::Step],
}

/// People with something to say about a quest that changes nothing.
const HINTS: [(u32, u32, u8); 2] = [(139, 5904, 5), (139, 5906, 7)];

pub(super) fn question(quest: u32) -> Option<impl Iterator<Item = u8>> {
    FORKS.iter().find(|fork| fork.quest == quest).map(|fork| fork.answers.iter().map(|answer| answer.0))
}

pub(super) fn answer(quest: u32, number: usize) -> Option<Answer> {
    FORKS.iter().find(|fork| fork.quest == quest)?.answers.get(number).map(|answer| answer.1)
}

/// The end of the time for a quest that is taken now.
pub(super) fn due(quest: u32, waits: bool) -> Option<i64> {
    match quest {
        39 => Some(quest_now() + BET),
        137 if waits => Some(quest_now() + TWO_MONTHS),
        _ => None,
    }
}

/// The player chose to wait. There is no work to do and nothing to earn.
pub(super) fn waits(row: &StoredQuest) -> bool {
    row.id == WAITING.quest && row.due_at.is_some()
}

/// Only one of the objectives has to be fulfilled.
pub(super) fn one_is_enough(quest: u32) -> bool {
    quest == WAITING.quest
}

/// The pages before this action, if there are several.
pub(super) fn steps(quest: u32, action: QuestTransition, row: Option<&StoredQuest>) -> &'static [feats::Step] {
    match (quest, action) {
        (140, QuestTransition::Accept) => &[(1, 2), (3, 4), (5, 6), (7, 8), (9, 0)],
        (276, QuestTransition::Accept) => &[(1, 0), (2, 3)],
        (303, QuestTransition::Visit { .. }) => &[(6, 7)],
        (142, QuestTransition::Complete) => &[(10, 7), (8, 0)],
        (137, QuestTransition::Complete) if row.is_some_and(waits) => WAITING.turn_in,
        (137, QuestTransition::Complete) => &[(14, 0), (10, 0)],
        (138, QuestTransition::Visit { .. }) => &[(5, 6), (7, 8)],
        (299, QuestTransition::Complete) => &[(6, 7), (8, 0)],
        (304, QuestTransition::Complete) => &[(9, 10), (11, 12), (13, 0)],
        (307, QuestTransition::Complete) => &[(11, 6), (7, 0), (10, 0)],
        // Leebaek comes. The client numbers three of his lines behind the others.
        (308, QuestTransition::Accept) => {
            &[(1, 0), (2, 0), (3, 0), (11, 0), (4, 0), (5, 0), (6, 0), (12, 0), (7, 0), (13, 0)]
        },
        (308, QuestTransition::Complete) => &[(9, 0), (14, 0), (15, 0), (10, 0)],
        // The scene behind the house, without a place of its own.
        (309, QuestTransition::Complete) => &[
            (36, 3), (4, 0), (17, 0), (5, 0), (6, 0), (7, 8), (9, 10), (18, 0), (11, 0), (19, 0), (20, 0), (12, 0),
            (13, 0), (21, 0), (14, 0),
        ],
        _ => &[],
    }
}

/// What a scene of the client shows instead of the pages. The first page of 309 is the way to it.
pub(super) fn film(quest: u32, action: QuestTransition) -> Option<Film> {
    (quest == 309 && action == QuestTransition::Complete)
        .then_some(Film { name: "qno_tq_baekryoung_15", seconds: 202 })
}

/// Whoever saw the scene of 307 or 309 only hears the last page.
pub(super) fn rest(quest: u32, action: QuestTransition, steps: &'static [feats::Step]) -> &'static [feats::Step] {
    match (quest, action) {
        (307 | 309, QuestTransition::Complete) => &steps[steps.len().saturating_sub(1)..],
        _ => steps,
    }
}

/// Ends the scenes of conversations. The last page follows, and with it the usual way to the
/// reward. Whoever dies, leaves or loses the connection can speak to the same person again.
pub(crate) fn watch_scenes(
    mut skips: MessageReader<PlayerInputEvent<EndScene>>,
    mut players: Query<(QuestPlayer, &mut QuestSession), Without<Recovery>>,
    npcs: Query<(&NPC, &Position)>,
    rules: Res<StarterQuests>,
    time: Res<Time<Real>>,
) {
    let skipped: Vec<Entity> = skips.read().map(|event| event.player).collect();
    let now = time.elapsed();
    for (player, mut session) in &mut players {
        let Some(Dialogue { npc, page: DialoguePage::Scene { quest, action, scene }, .. }) = session.dialogue.as_ref() else { continue };
        let (npc, quest, action) = (*npc, *quest, *action);
        if player.player.character.state != SpawningState::Finished {
            session.dialogue = None;
            continue;
        }
        if scene.lasts(now) && !player.health.is_dead() && !skipped.contains(&player.entity) {
            continue;
        }
        Cutscene::end(player.client);
        cutscene::put_back(player.client, player.model, player.position);
        let near = npcs.get(npc).is_ok_and(|(body, place)| valid_npc(&player, npc, body, place));
        let page = rules.by_id(quest).filter(|_| near).and_then(|rule| {
            show_steps(player.client, rule, action, rest(quest, action, steps(quest, action, player.journal.quests.get(&quest))))
        });
        if page.is_none() {
            close_dialogue(player.client);
        }
        session.dialogue = page.map(|page| Dialogue { npc, page, expires: now + Duration::from_secs(60) });
    }
}

pub(super) fn hint(quest: u32, npc: u32) -> Option<u8> {
    HINTS.iter().find(|hint| (hint.0, hint.1) == (quest, npc)).map(|hint| hint.2)
}

pub(super) fn accepted(row: &StoredQuest) -> Option<u8> {
    waits(row).then_some(WAITING.accepted)
}

pub(super) fn progress(row: &StoredQuest) -> Option<u8> {
    waits(row).then_some(WAITING.progress)
}

pub(super) fn ready(row: &StoredQuest) -> Option<u8> {
    waits(row).then_some(WAITING.ready)
}

/// The visits can be made in any order.
pub(super) fn any_order(quest: u32) -> bool {
    quest == 300
}

/// "Wing Tribe Guardian Champions carry a special spirit inside of them."
pub(super) fn counts(quest: u32, rarity: EntityRarity) -> bool {
    quest != 128 || rarity.kind() == EntityRarityType::Champion
}

/// What is said when the time of a quest is over.
fn failed(quest: u32) -> Option<u8> {
    (quest == 39).then_some(9).or(more::weekend::late(quest))
}

/// Ends quests whose time is over, and the waiting of those who chose to wait. Both also happen to
/// somebody who was away.
pub(crate) fn run_out(
    mut players: Query<(&Player, &QuestJournal, &mut QuestSession, &mut PlayerInventory), Without<Recovery>>,
    rules: Res<StarterQuests>,
    mut writes: QuestWrites,
) {
    for (player, journal, mut session, mut bag) in &mut players {
        if player.character.state != SpawningState::Finished {
            continue;
        }
        for row in journal.quests.values().filter(|row| row.overdue()) {
            let Some(rule) = rules.by_id(row.id) else { continue };
            if session.pending.iter().any(|write| write.quest == row.id) {
                continue;
            }
            if waits(row) {
                if row.state == QuestState::Hunting {
                    let action = QuestTransition::Waited { index: WAITING.objective };
                    session.pending.push_back(writes.transition(player, row.id, action, QuestTerms::default()));
                }
                continue;
            }
            if bag.busy() {
                continue;
            }
            let action = QuestTransition::Expire;
            let Some(plan) = quest_inventory(&bag, rule, action, TurnInFee::Free, Some(row), None) else { continue };
            let write = if plan.slots.is_empty() {
                Some(writes.transition(player, row.id, action, QuestTerms::default()))
            } else {
                writes.transition_inventory(player, row.id, action, &mut bag, plan, None, QuestTerms::default())
            };
            if let Some(write) = write {
                let follow = failed(row.id).map(|line| feats::Follow::Notice(row.id, line));
                session.pending.push_back(QuestWrite { follow, ..write });
            }
        }
    }
}
