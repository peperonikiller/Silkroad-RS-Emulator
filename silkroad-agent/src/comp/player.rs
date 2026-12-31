use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::damage::DamageReceiver;
use crate::comp::exp::{Experienced, Leveled, SP};
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::pos::Position;
use crate::comp::skill::{Hotbar, SkillBook};
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health, Mana};
use crate::persistence::Persistable;
use crate::sync::Reset;
use bevy::prelude::*;
use derive_more::{Deref, From};
use silkroad_agent_persistence::{CharacterRace as LoadedRace, ServerUser, WorldJoinCharacter};
use silkroad_game_base::{Character, Race, SpawningState, Stats};
use std::time::Duration;

#[derive(Component)]
#[require(crate::game::free_pvp::FreePvp, crate::game::contest::Contests, crate::game::potion::PotionRecovery)]
pub(crate) struct Player {
    pub preferences: crate::game::social::Preferences,
    pub timers:crate::game::hwan::Timers,
    pub user: ServerUser,
    pub character: Character,
    pub return_teleport_id: Option<u16>,
    pub reverse: crate::game::reverse::Points,
}

#[derive(Component, Deref, Copy, Clone, From)]
pub(crate) struct CharacterRace(Race);

impl CharacterRace {
    pub(crate) fn inner(&self) -> Race {
        self.0
    }
}

impl Player {
    // Keep the saved opt-out. A character that has outgrown the mark cannot regain it by losing XP.
    pub(crate) fn beginner_mark(enabled: bool, level: u8, highest: u8) -> bool {
        enabled && level.max(highest) <= 20
    }

    pub fn from_loaded(mut user: ServerUser, loaded: &WorldJoinCharacter) -> Self {
        user.permissions = user.permissions.for_character(loaded.game_master, &loaded.name);
        let race = match loaded.race {
            LoadedRace::Chinese => Race::Chinese,
            LoadedRace::European => Race::European,
        };
        let stats = Stats::new_preallocated(loaded.strength, loaded.intelligence);
        let character = Character {
            id: loaded.id,
            name: loaded.name.clone(),
            race,
            scale: loaded.scale,
            level: loaded.level,
            max_level: loaded.max_level,
            exp: loaded.experience,
            sp: loaded.skill_points,
            sp_exp: loaded.skill_experience,
            stats,
            stat_points: loaded.stat_points,
            current_hp: loaded.current_hp,
            current_mp: loaded.current_mp,
            berserk_points: loaded.berserk_points,
            gold: loaded.gold,
            beginner_mark: Self::beginner_mark(loaded.beginner_mark, loaded.level, loaded.max_level),
            gm: user.permissions.can_open_console(),
            state: SpawningState::Loading,
            masteries: loaded.masteries.clone(),
            skills: loaded.skills.clone(),
        };
        Player {
            preferences: crate::game::social::Preferences::new(loaded.guide_flags),
            timers:default(),
            user,
            character,
            return_teleport_id: loaded.return_teleport_id,
            reverse: crate::game::reverse::Points::load(loaded),
        }
    }
}

#[cfg(test)]
impl Player {
    pub(crate) fn for_test(name: &str) -> Self {
        Player {
            preferences: crate::game::social::Preferences::new(0),
            timers: default(),
            user: ServerUser {
                id: 1,
                username: name.into(),
                permissions: default(),
                job: 0,
                premium_type: 0,
                premium_end: None,
            },
            character: Character {
                id: 1,
                name: name.into(),
                race: Race::Chinese,
                scale: 0,
                level: 1,
                max_level: 1,
                exp: 0,
                sp: 0,
                sp_exp: 0,
                stats: Stats::new_preallocated(20, 20),
                stat_points: 0,
                current_hp: 100,
                current_mp: 100,
                berserk_points: 0,
                gold: 0,
                beginner_mark: false,
                gm: false,
                state: SpawningState::Finished,
                masteries: vec![],
                skills: vec![],
            },
            return_teleport_id: None,
            reverse: default(),
        }
    }
}

#[derive(Component, Default)]
pub(crate) struct Buffed {
    pub(crate) speed_drug: Option<SpeedDrugBuff>,
    pub(crate) flower_buff: Option<FlowerBuff>,
}

impl Buffed {
    pub(crate) fn take_expired_speed_drug(&mut self, now: Duration) -> Option<SpeedDrugBuff> {
        if self.speed_drug.as_ref()?.expires_at > now {
            return None;
        }
        self.speed_drug.take()
    }

    pub(crate) fn take_expired_flower_buff(&mut self, now: Duration) -> Option<FlowerBuff> {
        if self.flower_buff.as_ref()?.expires_at > now {
            return None;
        }
        self.flower_buff.take()
    }
}

pub(crate) struct SpeedDrugBuff {
    pub(crate) skill_id: u32,
    pub(crate) token: u32,
    pub(crate) bonus_percent: u32,
    pub(crate) duration_ms: u32,
    pub(crate) expires_at: Duration,
    pub(crate) expires_at_unix_ms: i64,
    pub(crate) base_run_speed: f32,
}

#[derive(Component)]
pub(crate) struct PendingReturnScroll {
    pub(crate) destination: Position,
    pub(crate) expires_at: Duration,
    pub(crate) kind: ReturnKind,
    /// The swing or step that was running when the item was used may still end.
    pub(crate) settling: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum ReturnKind {
    Town,
    ThiefDen,
    // Reverse returns and guild recalls retain their separate interruption rules.
    Recall { start_hp: u32 },
}

impl PendingReturnScroll {
    pub(crate) fn town(&self) -> bool {
        matches!(self.kind, ReturnKind::Town | ReturnKind::ThiefDen)
    }
}

pub(crate) struct FlowerBuff {
    pub(crate) token: u32,
    pub(crate) skill_id: u32,
    pub(crate) expires_at: Duration,
}

#[derive(Bundle)]
pub(crate) struct PlayerBundle {
    pub(crate) player: Player,
    pub(crate) inventory: PlayerInventory,
    gold: GoldPouch,
    pub(crate) game_entity: GameEntity,
    pub(crate) agent: Agent,
    pub(crate) pos: Position,
    buff: Buffed,
    visibility: Visibility,
    state_queue: AgentStateQueue,
    speed: MovementState,
    damage_receiver: DamageReceiver,
    health: Health,
    mana: Mana,
    level: Leveled,
    sp: SP,
    exp: Experienced,
    goal: GoalTracker,
    persistence: Persistable,
    stat_points: StatPoints,
    masteries: MasteryKnowledge,
    skills: SkillBook,
    race: CharacterRace,
    pub(crate) hotbar: Hotbar,
    status: ActiveStatusEffects,
    natural_recovery: crate::game::natural_recovery::NaturalRecovery,
}

fn login_vitals(character: &mut Character, points: &StatPoints, status: &ActiveStatusEffects) -> (Health, Mana) {
    let (max_health, max_mana) =
        crate::game::combat_stats::vital_limits(character.level, points, status.equipment, Some(status));
    character.current_hp = character.current_hp.min(max_health);
    character.current_mp = character.current_mp.min(max_mana);
    (
        Health { current_health: character.current_hp, max_health, change: None },
        Mana { current_mana: character.current_mp, max_mana, change: None },
    )
}

impl PlayerBundle {
    pub fn new(
        mut player: Player,
        game_entity: GameEntity,
        inventory: PlayerInventory,
        gold: GoldPouch,
        agent: Agent,
        pos: Position,
        visibility: Visibility,
        hotbar: Hotbar,
    ) -> Self {
        let stat_points = StatPoints::new(player.character.stats, player.character.stat_points);
        let level = player.character.level;
        let sp = player.character.sp;
        let sp_exp = player.character.sp_exp;
        let exp = player.character.exp;
        let level = Leveled::new(level, player.character.max_level);
        let master_knowledge = MasteryKnowledge::new(&player.character.masteries);
        let skills = SkillBook::new(&player.character.skills);
        let race = player.character.race.into();
        let status = crate::game::passive::on_login(&skills, &inventory, &level, &stat_points);
        let (health, mana) = login_vitals(&mut player.character, &stat_points, &status);
        Self {
            player,
            game_entity,
            inventory,
            agent,
            pos,
            buff: Buffed::default(),
            visibility,
            gold,
            state_queue: Default::default(),
            speed: MovementState::default_player(),
            damage_receiver: DamageReceiver::default(),
            health,
            mana,
            sp: SP::new(sp),
            level,
            exp: Experienced::new(exp, sp_exp as u64),
            goal: GoalTracker::default(),
            persistence: Persistable,
            stat_points,
            masteries: master_knowledge,
            skills,
            race,
            hotbar,
            status,
            natural_recovery: Default::default(),
        }
    }
}

#[derive(Component)]
pub(crate) struct StatPoints {
    stats: Stats,
    remaining_points: u16,
    has_gained_points: bool,
    has_spent_points: bool,
}

impl StatPoints {
    pub(crate) fn new(stats: Stats, remaining_points: u16) -> Self {
        StatPoints {
            stats,
            remaining_points,
            has_gained_points: false,
            has_spent_points: false,
        }
    }

    pub(crate) fn stats(&self) -> Stats {
        self.stats
    }

    pub(crate) fn remaining_points(&self) -> u16 {
        self.remaining_points
    }

    pub(crate) fn spend_str(&mut self) {
        self.spend_str_points(1);
    }

    pub(crate) fn spend_str_points(&mut self, points: u16) {
        if self.remaining_points < points {
            return;
        }

        self.stats.increase_strength(points);
        self.remaining_points -= points;
        self.has_spent_points = true;
    }

    pub(crate) fn spend_int(&mut self) {
        self.spend_int_points(1);
    }

    pub(crate) fn spend_int_points(&mut self, points: u16) {
        if self.remaining_points < points {
            return;
        }

        self.stats.increase_intelligence(points);
        self.remaining_points -= points;
        self.has_spent_points = true;
    }

    pub(crate) fn gain_points(&mut self, amount: u16) {
        self.remaining_points = self.remaining_points.saturating_add(amount);
        self.has_gained_points = true;
    }

    /// Spent points become free again. A point that was spent meanwhile stays spent.
    pub(crate) fn take_back(&mut self, strength: u16, intelligence: u16) {
        let taken = (strength.min(self.stats.strength()), intelligence.min(self.stats.intelligence()));
        self.stats = Stats::new(self.stats.strength() - taken.0, self.stats.intelligence() - taken.1);
        self.has_spent_points = true;
        self.gain_points(taken.0.saturating_add(taken.1));
    }

    /// Official Silkroad level-up stat award (verified SR_GameServer.exe Phase 1D):
    /// +1 base STR, +1 base INT, and +3 allocatable free stat points.
    pub(crate) fn apply_level_up(&mut self) {
        self.stats.increase_strength(1);
        self.stats.increase_intelligence(1);
        self.remaining_points = self.remaining_points.saturating_add(3);
        self.has_gained_points = true;
        self.has_spent_points = true;
    }

    pub(crate) fn has_spent_points(&self) -> bool {
        self.has_spent_points
    }

    pub(crate) fn has_gained_points(&self) -> bool {
        self.has_gained_points
    }
}

impl Reset for StatPoints {
    fn reset(&mut self) {
        self.has_gained_points = false;
        self.has_spent_points = false;
    }
}

#[cfg(test)]
mod login_tests {
    use super::*;
    use crate::game::status::{build_skill_buff, tests::dummy_skill};
    use silkroad_data::skilldata::{SkillParam, SkillType};

    #[test]
    fn login_preserves_passive_vitals_without_healing_or_reviving() {
        let skill = dummy_skill(
            SkillType::Passive,
            vec![
                SkillParam::IncreaseHP { absolute: 102, percent: 0 },
                SkillParam::IncreaseMP { absolute: 80, percent: 0 },
            ],
        );
        let mut status = ActiveStatusEffects::default();
        status.passives.push(build_skill_buff(&skill, 0, 1277, 1277));
        let mut character = Player::for_test("Passive").character;
        character.level = 40;
        character.stats = Stats::new_preallocated(59, 59);
        let points = StatPoints::new(character.stats, 117);
        for (saved, expected) in [
            ((1379, 1357), (1379, 1357)),
            ((1300, 1290), (1300, 1290)),
            ((1474, 2000), (1379, 1357)),
            ((0, 0), (0, 0)),
        ] {
            (character.current_hp, character.current_mp) = saved;
            let (hp, mp) = login_vitals(&mut character, &points, &status);
            assert_eq!((hp.max_health, mp.max_mana), (1379, 1357));
            assert_eq!((hp.current_health, mp.current_mana), expected);
            assert_eq!((character.current_hp, character.current_mp), expected);
            assert_eq!((hp.change, mp.change), (None, None));
        }
    }

    #[test]
    #[ignore = "requires the local Media pack"]
    fn login_tracks_cheolsam_rank_after_withdrawal() {
        let mut character = Player::for_test("Cheolsam").character;
        character.level = 40;
        let points = StatPoints::new(Stats::new_preallocated(59, 59), 117);
        let inv = PlayerInventory::for_test(22);
        let level = Leveled::new(40, 40);
        for (rank, expected) in [(2, 1474), (1, 1379), (0, 1277)] {
            let skills = if rank == 0 { SkillBook::new(&[]) } else { SkillBook::new(&[(215, rank)]) };
            let status = crate::game::passive::passives_for_test(
                crate::world::packed_test_skills(), &skills, &inv, &level, &points,
            );
            character.current_hp = 1474;
            let (hp, mp) = login_vitals(&mut character, &points, &status);
            assert_eq!((character.current_hp, hp.current_health, hp.max_health), (expected, expected, expected));
            assert_eq!(mp.max_mana, 1277);
        }
    }
}
