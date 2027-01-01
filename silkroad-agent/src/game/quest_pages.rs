//! Quests whose conversations have more pages or answers than an offer, and quests with a clock.
//! The numbers of the speeches are those of the client. See docs/npc-quests.md for the local choices.
use super::*;
use crate::game::boosters::Boosters;
use crate::game::inventory::current_unix_ms;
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

/// The trade markets. They have one speech for a full bag at the start and another at the end.
const MARKETS: std::ops::RangeInclusive<u32> = 211..=213;

/// The quest for Resuscitation Potions, and how many of them the merchants let anybody have:
/// "You can't have more than 30 pieces".
const REBIRTH: (u32, u32, u32, u8) = (29, 3673, 30, 23);

/// Quests for whoever uses a premium ticket. `plus` needs one of PLUS. The skill points depend on
/// how many items the player brings, and the numbers are those of the client.
struct Premium {
    quest: u32,
    plus: bool,
    steps: [(u16, u32); 5],
}

static PREMIUM: [Premium; 2] = [
    Premium { quest: 224, plus: false, steps: [(100, 300), (200, 700), (300, 1200), (400, 1600), (500, 2500)] },
    Premium { quest: 398, plus: true, steps: [(100, 1200), (200, 2800), (300, 4800), (400, 6400), (500, 10_000)] },
];

/// How many of a hundred monsters leave the item of a quest. Local choice: the client says only
/// that all monsters have it.
const CHANCES: [(u32, u8); 3] = [(29, 20), (224, 50), (398, 50)];

/// What the Medicine Suppliers hand out. Local choice: 20. The client says "plenty".
const POTIONS: (u32, u16) = (38992, 20);

fn premium(quest: u32) -> Option<&'static Premium> {
    PREMIUM.iter().find(|premium| premium.quest == quest)
}

/// Whether the player has the premium ticket that the quest is for.
pub(super) fn entitled(quest: u32, boosters: Option<&Boosters>) -> bool {
    premium(quest).is_none_or(|premium| boosters.is_some_and(|b| b.premium(premium.plus, current_unix_ms())))
}

/// "Quest Item Dropped Only During Gold Time"
pub(super) fn drops_for(quest: u32, boosters: Option<&Boosters>) -> bool {
    premium(quest).is_none_or(|premium| boosters.is_some_and(|b| b.gold_time(premium.plus, current_unix_ms())))
}

pub(super) fn pays_by_count(quest: u32) -> bool {
    premium(quest).is_some()
}

/// How many items pay how many skill points.
pub(super) fn pay_steps(quest: u32) -> &'static [(u16, u32)] {
    premium(quest).map_or(&[], |premium| &premium.steps)
}

/// The skill points for what the player has collected.
pub(super) fn earned(row: &StoredQuest) -> u32 {
    let count = row.objective_counts.first().copied().unwrap_or(0);
    pay_steps(row.id).iter().rev().find(|step| step.0 <= count).map_or(0, |step| step.1)
}

pub(super) fn chance(quest: u32, usual: u8) -> u8 {
    CHANCES.iter().find(|chance| chance.0 == quest).map_or(usual, |chance| chance.1)
}

/// Percent per eligible kill. Opt-in estimates only where all three IDs match
/// and the collection still uses a guaranteed roll. See docs/systems/progression-lab.md.
pub(super) fn collection_chance(enabled: bool, quest: u32, mob: u32, item: u32, usual: u8) -> u8 {
    let current = chance(quest, usual);
    if !enabled || current != 100 {
        return current;
    }
    match (quest, mob, item) {
        (39, 3797 | 3799, 2214) | (222, 1995, 10134) | (223, 3874, 10135) => 10,
        (40 | 41, 3800 | 3801, 3740)
        | (42, 3802 | 3804, 3741)
        | (43, 3802 | 3804, 3742)
        | (127, 3869, 5919)
        | (129, 3870, 5922)
        | (221, 1966, 10133)
        | (253, 14777, 10519) => 20,
        (220, 1933, 10132) | (252, 5851, 10518) => 33,
        (125, 3866, 5916) => 50,
        _ => current,
    }
}

#[test]
fn community_estimates_require_opt_in_and_exact_collection() {
    assert!(!crate::config::LootConfig::default().community_quest_rates);
    assert_eq!(collection_chance(false, 39, 3797, 2214, 100), 100);
    assert_eq!(collection_chance(true, 39, 3797, 2214, 100), 10);
    assert_eq!(collection_chance(true, 39, 3797, 2214, 45), 45);
    assert_eq!(collection_chance(true, 39, 3798, 2214, 100), 100);
    assert_eq!(collection_chance(true, 42, 3802, 3742, 100), 100);
    assert_eq!(collection_chance(true, 43, 3802, 3742, 100), 20);
    assert_eq!(collection_chance(true, 220, 1933, 10132, 100), 33);
    assert_eq!(collection_chance(true, 125, 3866, 5916, 100), 50);
    assert_eq!(collection_chance(true, 29, 3797, 2214, 100), 20);
}

/// Ordinary items that somebody on the way gives.
pub(super) fn handout(quest: u32) -> Option<(u32, u16)> {
    matches!(quest, 1117 | 1123).then_some(POTIONS)
}

/// What is said when the reward cannot be handed over, if it is not the usual speech.
pub(super) fn no_reward(quest: u32, bag: &Inventory) -> Option<u8> {
    if MARKETS.contains(&quest) {
        return Some(8);
    }
    has_enough(quest, bag).then_some(REBIRTH.3)
}

pub(super) fn has_enough(quest: u32, bag: &Inventory) -> bool {
    quest == REBIRTH.0 && more::held(bag, REBIRTH.1) >= REBIRTH.2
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
    if MARKETS.contains(&row.id) {
        let done = |index: usize, needed| row.objective_counts.get(index).is_some_and(|&count| count >= needed);
        return Some(match (done(0, 1), done(1, 20)) {
            (true, false) => 4,
            (false, true) => 5,
            _ => 6,
        });
    }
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
