//! Quests that need more than a hunt or a delivery: repeats, errands to other
//! people, job quests, and things done outside of a quest.
//! The rules come from tools/more_quests.py. See docs/npc-quests.md.
use super::*;
use crate::game::jobs::{job_type, Career};
use silkroad_protocol::world::JobType;

/// Speech numbers of a quest. 0 stands for a speech that the client has no
/// English text for. The name of the quest is shown instead.
pub(super) struct Lines {
    pub(super) offer: u8,
    /// The offer to somebody who has finished the quest before.
    pub(super) again: u8,
    pub(super) accepted: u8,
    pub(super) refused: u8,
    pub(super) progress: u8,
    /// The bag has no room for what this person hands out.
    pub(super) full: u8,
}

/// Somebody else to talk to on the way.
pub(super) struct Visit {
    pub(super) npcs: &'static [u32],
    pub(super) takes: &'static [u32],
    pub(super) gives: &'static [u32],
    /// The objectives that this visit fulfils, one bit each.
    pub(super) done: u8,
    pub(super) speech: u8,
    /// Said while the items change hands.
    pub(super) given: u8,
    /// Said to somebody who comes back.
    pub(super) after: u8,
    pub(super) full: u8,
    /// Shown on the screen afterwards. Not needed for the last visit.
    pub(super) notice: Option<u8>,
}

pub(super) struct JobTerms {
    pub(super) side: JobType,
    pub(super) outfit: bool,
    pub(super) transport: bool,
    /// Safe Mode and Danger Mode can be chosen.
    pub(super) modes: bool,
    /// What a player hears that lacks the outfit or the transport.
    pub(super) unfit: u8,
    /// Accepted in Danger Mode.
    pub(super) danger: u8,
    /// Job experience for the whole quest.
    pub(super) exp: u64,
    /// The speech and the job experience of one item, if a part can be turned in.
    pub(super) part: Option<(u8, u64)>,
}

/// Something done outside of the quest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Deed {
    AcademyMatching,
    FriendRequest,
    Dismantling,
    AcademyFounding,
    /// Defeats players of the other union in the Egypt temple.
    TemplePlayers,
}

pub(super) struct More {
    pub(super) rule: HuntDefinition,
    /// The code that the speeches are filed under.
    talk: &'static str,
    pub(super) lines: Lines,
    pub(super) limit: QuestLimit,
    /// Quests of which only one can be done a day.
    pub(super) same_day: &'static [u32],
    pub(super) givers: &'static [u32],
    pub(super) receivers: &'static [u32],
    pub(super) sp_exp: u32,
    pub(super) gold: u64,
    /// Further monsters that count for an objective of a hunt.
    pub(super) also: &'static [(u32, u8)],
    pub(super) visits: &'static [Visit],
    /// What the receiver takes after the visits.
    pub(super) returns: &'static [u32],
    pub(super) job: Option<JobTerms>,
    pub(super) deed: Option<Deed>,
    /// The player chooses one of these at the end, by item and name.
    pub(super) select: &'static [(u32, &'static str)],
}

include!("more_quests_data.rs");
include!("egypt_temple_data.rs");

/// What the quests of the temple have in common.
const PLAIN: More = More {
    rule: HuntDefinition {
        id: 0, code: "", race: None, previous: &[], giver: 0, turn_in: 0, turn_in_line: 0, ready_line: 0,
        monsters: &[], collection: None, packages: &[], exp: 0, sp: 0, item_reward: None,
    },
    talk: "",
    lines: Lines { offer: 0, again: 0, accepted: 0, refused: 0, progress: 0, full: 0 },
    limit: QuestLimit::Once,
    same_day: &[],
    givers: &[],
    receivers: &[],
    sp_exp: 0,
    gold: 0,
    also: &[],
    visits: &[],
    returns: &[],
    job: None,
    deed: None,
    select: &[],
};

pub(super) fn rules() -> impl Iterator<Item = &'static HuntDefinition> {
    MORE.iter().chain(TEMPLE).map(|more| &more.rule)
}

pub(super) fn find(id: u32) -> Option<&'static More> {
    MORE.iter().chain(TEMPLE).find(|more| more.rule.id == id)
}

pub(super) fn of_temple(id: u32) -> bool {
    TEMPLE.iter().any(|more| more.rule.id == id)
}

/// The union that a quest of the temple belongs to, as the client numbers them.
pub(crate) fn temple_union(id: u32) -> Option<u8> {
    find(id)?.job.as_ref().map(|job| job.side as u8)
}

impl More {
    /// What somebody hears who has no party with shared experience and items.
    pub(super) fn party_line(&self) -> Option<u8> {
        PARTY_ONLY.contains(&self.rule.id).then_some(7)
    }

    pub(super) fn line(&self, data: &QuestDefinition, number: u8) -> String {
        if number == 0 { data.name_key.clone() } else { format!("SN_TALK_{}_{number:02}", self.talk) }
    }

    /// The published reward has to be the one that is paid, and every item has to exist.
    pub(super) fn validated(&self, data: &QuestDefinition) -> bool {
        let paid = (self.rule.exp, self.sp_exp, self.rule.sp, self.gold);
        let published = data.reward.as_ref().map_or((0, 0, 0, 0), |r| (r.exp, r.sp_exp, r.sp, r.gold));
        let mut errands = self.visits.iter().flat_map(|visit| visit.takes.iter().chain(visit.gives)).chain(self.returns);
        // The SP of the daily quests stand in their own column.
        (paid == published || !self.same_day.is_empty())
            && self.select.iter().all(|&(id, _)| supplier::equipment(id).is_some())
            && errands.all(|&id| quest_item(id, 1).is_some_and(|item| is_quest_item(&item)))
    }

    /// The rewards for this race. Nobody can use the weapons of the other one.
    pub(super) fn choices(&self, race: Race) -> Vec<(u32, &'static str)> {
        let other = if race == Race::European { "SN_ITEM_CH_" } else { "SN_ITEM_EU_" };
        self.select.iter().filter(|(_, name)| !name.starts_with(other)).copied().collect()
    }

    /// No map marker leads to a quest that several people offer in different
    /// towns, or that only one side can take.
    pub(super) fn unmarked(&self) -> bool {
        self.givers.len() > 1
    }

    pub(super) fn shows_offer(&self, row: Option<&StoredQuest>) -> bool {
        self.job.is_none() && !self.unmarked() && (row.is_none() || self.limit == QuestLimit::Daily)
    }

    /// Whether somebody else's version of a daily quest has been taken today.
    pub(super) fn taken_elsewhere(&self, journal: &QuestJournal, today: i32) -> bool {
        self.same_day.iter().filter(|&&id| id != self.rule.id).filter_map(|id| journal.quests.get(id))
            .any(|row| row.active() || row.completed_day.is_some_and(|day| day >= today))
    }

    pub(super) fn visit(&self, done: u8) -> Option<&Visit> {
        self.visits.iter().find(|visit| visit.done == done)
    }

    /// The visit that comes next, and the ones that were made.
    pub(super) fn next_visit(&self, row: &StoredQuest) -> usize {
        self.visits
            .iter()
            .position(|visit| row.objective_counts.get(visit.done.trailing_zeros() as usize).is_none_or(|&count| count == 0))
            .unwrap_or(self.visits.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fitness {
    Fit,
    /// Has the job, but not what the quest needs.
    Unfit(u8),
    Stranger,
}

impl JobTerms {
    pub(super) fn fitness(&self, job: i16, career: Option<&Career>, leads_transport: bool) -> Fitness {
        let Some(career) = career.filter(|_| job_type(job) == self.side) else { return Fitness::Stranger };
        let dressed = !self.outfit || career.worn() == Some(self.side);
        if dressed && (!self.transport || leads_transport) { Fitness::Fit } else { Fitness::Unfit(self.unfit) }
    }

    /// Half the experience in Safe Mode, as the client says.
    pub(super) fn pay(&self, row: &StoredQuest, part: bool) -> u64 {
        let whole = match self.part.filter(|_| part) {
            Some((_, each)) => each * row.objective_counts.iter().map(|&count| u64::from(count)).sum::<u64>(),
            None => self.exp,
        };
        if row.safe_mode { whole / 2 } else { whole }
    }
}

/// A dismantling that was stored. Removed as soon as the quests have seen it.
#[derive(Component)]
pub(crate) struct Dismantled;

pub(crate) fn credit_deeds(
    mut matching: MessageReader<PlayerInputEvent<silkroad_protocol::community::MentorPageRequest>>,
    mut friends: MessageReader<PlayerInputEvent<silkroad_protocol::community::FriendCommand>>,
    academies: Res<crate::game::academy::Academies>,
    mut players: Query<(Entity, &Player, &QuestJournal, &mut QuestSession, Has<Dismantled>), Without<Recovery>>,
    rules: Res<StarterQuests>,
    mut writes: QuestWrites,
    mut commands: Commands,
) {
    use silkroad_protocol::community::FriendCommand;
    let looked: Vec<Entity> = matching.read().map(|event| event.player).collect();
    let asked: Vec<Entity> =
        friends.read().filter(|event| matches!(event.input, FriendCommand::Add(_))).map(|event| event.player).collect();
    for (entity, player, journal, mut session, dismantled) in &mut players {
        if dismantled {
            commands.entity(entity).try_remove::<Dismantled>();
        }
        for row in journal.quests.values().filter(|row| row.state == QuestState::Hunting) {
            let Some(deed) = rules.by_id(row.id).and_then(|quest| quest.more?.deed) else { continue };
            let done = match deed {
                Deed::AcademyMatching => looked.contains(&entity),
                Deed::FriendRequest => asked.contains(&entity),
                Deed::Dismantling => dismantled,
                Deed::AcademyFounding => academies.leads(player.character.id),
                Deed::TemplePlayers => false,
            };
            if done && !session.pending.iter().any(|write| write.quest == row.id) {
                let credit = QuestTransition::CreditKill { index: 0, needed: 1, total: 1 };
                session.pending.push_back(writes.transition(player, row.id, credit, QuestTerms::default()));
            }
        }
    }
}

pub(crate) fn credit_temple_kills(
    mut kills: MessageReader<crate::game::egypt_temple::TempleKill>,
    mut players: Query<(&Player, &QuestJournal, &mut QuestSession), Without<Recovery>>,
    rules: Res<StarterQuests>,
    mut writes: QuestWrites,
) {
    for kill in kills.read() {
        let Ok((player, journal, mut session)) = players.get_mut(kill.0) else { continue };
        for row in journal.quests.values().filter(|row| row.state == QuestState::Hunting) {
            let Some(quest) = rules.by_id(row.id) else { continue };
            if quest.more.and_then(|more| more.deed) != Some(Deed::TemplePlayers) {
                continue;
            }
            // Kills after the last one that counts change nothing in the database.
            let needed = quest.objectives[0].needed;
            let credit = QuestTransition::CreditKill { index: 0, needed, total: needed };
            session.pending.push_back(writes.transition(player, row.id, credit, QuestTerms::default()));
        }
    }
}
