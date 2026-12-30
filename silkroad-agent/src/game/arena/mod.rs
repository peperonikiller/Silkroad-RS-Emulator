//! Battle arena (74D3, 34D2) and survival arena (7604, 3604, 7605).
//! `teams` forms matches, `matches` runs one, `world` carries it out, `desk`
//! takes registrations and `records` keeps results. See
//! docs/systems/battle-arena.md and docs/systems/survival-arena.md.
use super::contest::CONTESTS_OPEN;
use super::recovery;
use crate::world::WorldData;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::ext::Navmesh;
use crate::input::PlayerInputEvent;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use chrono::{NaiveDateTime, Timelike};
use matches::Match;
use silkroad_protocol::battle_arena::{menu_word, ArenaType, BattleArenaRequest, MENU_NO_ARENA, NPC_MENU_BIT_BATTLE_ARENA};
use silkroad_protocol::capture_flag::{FlagRegistration, MENU_CANCEL, MENU_REGISTER};
use silkroad_protocol::survival_arena::{
    RankingRequest, SurvivalRequest, NPC_MENU_BIT_SURVIVAL_ARENA, PARTY, SOLO,
};
use silkroad_protocol::world::{StandardNpcTargetMenu, SurvivalMenu, SurvivalMenuEntry, SurvivalMenuOpen};
use std::time::Duration;
use teams::{Game, Rule, Unit};

mod config;
mod desk;
mod field;
mod flag;
mod maps;
mod matches;
mod payout;
mod records;
mod teams;
mod scheduler;
mod styria;
mod world;
#[cfg(test)]
mod tests;

pub(crate) use config::{ArenaConfig, CaptureConfig};
pub(crate) use field::{FlagCarrier, FlagClick, FlagObject};
pub(crate) use maps::contains;
pub(crate) use styria::{forbidden, permits};
pub(crate) use world::{Contestant, TeamMarks};

/// `NPC_BATTLE_ARENA_MANAGER` and `NPC_SURVIVAL_ARENA_MANAGER`.
const BATTLE_MANAGER: u32 = 26790;
const SURVIVAL_MANAGER: u32 = silkroad_protocol::world::SURVIVAL_MANAGER_REF;

/// `NPC_CH_EVENT_KISAENG1` and `NPC_CH_EVENT_SANTA_KISAENG1`. The texts of
/// "Capture the Flag" send players to Event So-Ok or Santa So-Ok.
const SO_OK: [u32; 2] = [3861, 3656];

/// The running registration for "Capture the Flag".
struct Capture {
    end: NaiveDateTime,
    /// Minutes left at the last notice.
    told: u8,
}

/// The running registration of the battle arena.
struct Registration {
    kind: ArenaType,
    until: Duration,
    /// Minutes left at the last notice.
    told: u64,
}

#[derive(Resource, Default)]
pub(crate) struct Arena {
    control: scheduler::Control,
    units: Vec<Unit>,
    matches: Vec<Match>,
    last_match: u64,
    battle: Option<Registration>,
    /// Which of the configured teams register next.
    turn: usize,
    capture: Option<Capture>,
    /// The open kind of the survival arena and when it closes.
    survival: Option<(u8, NaiveDateTime)>,
    /// Maps whose regions this server does not load.
    missing: Missing,
}

#[derive(Default)]
struct Missing {
    battle: [bool; 3],
    flag: [bool; 3],
    survival: [bool; 3],
    styria: bool,
    capture: bool,
}

impl Missing {
    fn battle(&self, game: Game, size: usize) -> bool {
        if game.has_flag() { self.flag[size] } else { self.battle[size] }
    }
}

/// `configs/cluster/region_bind_assoc.toml` can leave regions out.
fn find_missing_maps(mut arena: ResMut<Arena>, navmesh: Res<Navmesh>) {
    arena.missing = Missing {
        battle: [0, 1, 2].map(|size| !maps::BATTLE[size].is_loaded(&navmesh)),
        flag: [0, 1, 2].map(|size| !maps::FLAG[size].is_loaded(&navmesh)),
        survival: [0, 1, 2].map(|size| !maps::SURVIVAL[size].is_loaded(&navmesh)),
        styria: !maps::STYRIA.is_loaded(&navmesh) || [31986, 32241].iter().any(|&id|
            navmesh.mesh_ref_for(silkroad_definitions::Region::new(id)).is_none()),
        capture: !maps::CAVE.is_loaded(&navmesh),
    };
    let Missing { battle, flag, survival, capture, .. } = &arena.missing;
    if [battle, flag, survival].into_iter().flatten().chain([capture]).any(|missing| *missing) {
        tracing::warn!(?battle, ?flag, ?survival, capture, "Some arena maps are not loaded and stay closed");
    }
}

impl Arena {
    /// The rules that the battle arena offers. Both register at the same time.
    fn rules(&self) -> u16 {
        if self.battle.as_ref().is_some_and(|r| r.kind == ArenaType::Styria) {
            return Rule::Styria.mask();
        }
        let open = |rule: &Rule| (0..3).any(|size| !self.missing.battle(Game::Battle(ArenaType::Random, *rule), size));
        let mask = self
            .battle
            .as_ref()
            .and_then(|r| self.control.live[scheduler::battle(r.kind)].custom())
            .map_or(3, |p| p.rules);
        Rule::ALL
            .iter()
            .enumerate()
            .filter(|(i, rule)| mask & (1 << i) != 0 && open(rule))
            .map(|(_, rule)| rule.mask())
            .sum()
    }

    /// Players on the waiting list of this survival match.
    fn waiting_for(&self, kind: u8, matching: u8) -> u8 {
        let units = self.units.iter().filter(|unit| unit.game.wire() == Some((kind, matching)));
        units.map(|unit| unit.members.len()).sum::<usize>().min(u8::MAX.into()) as u8
    }

    /// The registration or match of a player. Nobody has more than one.
    fn game_of(&self, player: Entity) -> Option<Game> {
        let waiting = self.units.iter().find(|unit| unit.members.contains(&player)).map(|unit| unit.game);
        waiting.or_else(|| self.matches.iter().find(|m| m.member(player).is_some()).map(|m| m.game))
    }
}

pub(super) fn install(app: &mut App) {
    let running = |settings: Res<GameConfig>| {
        let systems = &settings.systems;
        systems.battle_arena || systems.survival_arena || systems.capture_the_flag
    };
    app.init_resource::<Arena>()
        .init_resource::<records::Results>()
        .add_systems(Update, scheduler::poll.before(desk::open_and_close))
        .add_systems(Update, desk::tell_newcomers.before(desk::open_and_close).run_if(running))
        .add_message::<PlayerInputEvent<BattleArenaRequest>>()
        .add_message::<PlayerInputEvent<SurvivalRequest>>()
        .add_message::<PlayerInputEvent<FlagRegistration>>()
        .add_message::<FlagClick>()
        .add_message::<PlayerInputEvent<RankingRequest>>()
        .add_systems(
            Update,
            (
                (
                    desk::open_and_close, desk::recheck_parties, desk::battle, desk::survival, desk::capture,
                    desk::rankings, world::run, records::start, records::settle, styria::settle, field::bless, field::furnish, field::bar_doors,
                    field::mark_carriers, field::dismiss_guards,
                )
                    .chain()
                    .run_if(running),
                world::travel,
            )
                .chain()
                .after(super::damage::handle_damage)
                .after(recovery::expire_recovery)
                .before(super::visibility::visibility_update),
        )
        .add_systems(Startup, find_missing_maps.run_if(running))
        .add_systems(PostUpdate, world::leave_game.before(crate::persistence::LastSave));
}

/// Nobody enters the game inside an arena, whatever happened to the last match.
pub(crate) fn rescue(position: Position, player: &Player, navmesh: &Navmesh) -> Position {
    if !contains(position.location().region()) {
        return position;
    }
    recovery::player_return_point(player.character.race, player.return_teleport_id, navmesh).unwrap_or(position)
}

/// The parts of an NPC menu that depend on the kind of NPC.
#[derive(SystemParam)]
pub(crate) struct Menus<'w, 's> {
    clicks: Option<ResMut<'w, Messages<FlagClick>>>,
    objects: Query<'w, 's, (), With<FlagObject>>,
    arena: Option<Res<'w, Arena>>,
    instances: Option<Res<'w, super::instance::Instances>>,
    settings: Res<'w, GameConfig>,
    entities: Query<'w, 's, &'static GameEntity>,
}

impl Menus<'_, '_> {
    /// Whether this is an object of a match about a flag. It has no menu. The
    /// match hears of the click.
    pub(crate) fn takes_click(&mut self, player: Entity, object: Entity) -> bool {
        let ours = self.objects.contains(object);
        if let (true, Some(clicks)) = (ours, &mut self.clicks) {
            clicks.write(FlagClick { player, object });
        }
        ours
    }

    pub(crate) fn menu(&self, player: Entity, npc: Entity, mask: u64) -> StandardNpcTargetMenu {
        let mut menu = StandardNpcTargetMenu::new(mask);
        let systems = &self.settings.systems;
        let game = self.arena.as_ref().and_then(|arena| arena.game_of(player));
        let reference = self.entities.get(npc).map(|npc| npc.ref_id);
        if let (Ok(BATTLE_MANAGER), Some(instances)) = (reference, &self.instances) {
            menu.battlefields = instances.open_battlefields();
            if menu.battlefields != 0 {
                menu.option_mask |= 1 << NPC_MENU_BIT_BATTLE_ARENA;
                menu.battle_arena = MENU_NO_ARENA;
            }
        }
        match reference {
            Ok(BATTLE_MANAGER) if systems.battle_arena => {
                let registration = self.arena.as_ref().and_then(|arena| arena.battle.as_ref());
                let kind = registration.map_or(ArenaType::Random, |registration| registration.kind);
                menu.option_mask |= 1 << NPC_MENU_BIT_BATTLE_ARENA;
                menu.battle_arena = match game {
                    Some(Game::Battle(kind, rule)) => menu_word(kind, rule.mask(), true),
                    _ => menu_word(kind, self.arena.as_ref().map_or(0, |arena| arena.rules()), false),
                };
            },
            Ok(npc) if SO_OK.contains(&npc) && systems.capture_the_flag => {
                menu.flag_war = if game == Some(Game::Capture) { MENU_CANCEL } else { MENU_REGISTER };
            },
            Ok(SURVIVAL_MANAGER) => {
                let open = self.arena.as_ref().and_then(|arena| arena.survival).filter(|_| systems.survival_arena);
                if systems.survival_arena {
                    menu.option_mask |= 1 << NPC_MENU_BIT_SURVIVAL_ARENA;
                }
                let taking_part = game.is_some_and(|game| game.wire().is_some());
                // The client reads this block for the NPC even without the bit.
                let entries = [PARTY, SOLO].map(|kind| SurvivalMenuEntry {
                    kind,
                    open: open.filter(|(open, _)| *open == kind).map(|(_, closes)| SurvivalMenuOpen {
                        state: taking_part.into(),
                        closes: Some(closes.num_seconds_from_midnight()),
                    }),
                    first_season: 0,
                    last_season: 0,
                });
                menu.survival_arena = Some(SurvivalMenu { entries: entries.to_vec() });
            },
            Ok(npc) if WorldData::character_code(npc).is_some_and(silkroad_protocol::world::is_specialty_trader) => {
                menu.trader = Some(0);
            },
            _ => {},
        }
        menu
    }
}
