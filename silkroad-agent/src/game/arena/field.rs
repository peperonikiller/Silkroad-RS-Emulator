//! What stands in the arena of a match about a flag: poles, doors, keys and
//! the monsters that guard them. Also the mark on whoever carries the flag.
use super::flag::Thing;
use super::matches::{Object, Place};
use super::teams::Game;
use super::{maps, Arena};
use crate::agent::component::Agent;
use crate::agent::goal::GoalTracker;
use crate::comp::monster::SpawnedBy;
use crate::comp::npc::NpcBundle;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{GameEntity, Health};
use crate::event::SpawnMonster;
use crate::ext::{ActionIdCounter, Door, EntityIdPool, Gates, Navmesh};
use crate::game::action::apply_buff;
use crate::game::status::build_skill_buff;
use crate::game::toggles;
use crate::sync::SynchronizationCollector;
use crate::world::WorldData;
use bevy::prelude::*;
use rand::RngExt;

/// The client goes this close before it sends the click, plus some room for
/// what the server does not know yet. Squared.
const REACH: f32 = 300. * 300.;
/// The way between the rooms is 50 wide here. The door reaches into both walls.
const DOOR: [f32; 4] = [-40., 40., -12., 12.];
/// `MOB_EVENT_FLAGWAR_*` by level.
const GUARDS: [(u32, u32); 6] = [(25, 24344), (45, 24345), (60, 24346), (75, 24347), (85, 24348), (95, 24349)];
/// The buffs that show the flag on its carrier, in the battle arena and in the event.
const BUFFS: [u32; 2] = [31201, 30611];

/// On every object of a match.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FlagObject {
    game: u64,
    thing: Thing,
}

/// `player_update_target` has seen a click on an object.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct FlagClick {
    pub player: Entity,
    pub object: Entity,
}

/// Has the flag and cannot attack. The value tells which buff shows it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FlagCarrier {
    capture: bool,
}

pub(super) fn click(
    arena: &mut Arena, clicks: &mut MessageReader<FlagClick>, objects: &Query<(&FlagObject, &Position)>,
    players: &Query<&Position>, now: std::time::Duration, acts: &mut Vec<super::matches::Act>,
) {
    for click in clicks.read() {
        let (Ok((object, there)), Ok(here)) = (objects.get(click.object), players.get(click.player)) else { continue };
        if here.gap_to(there) > REACH {
            continue;
        }
        if let Some(current) = arena.matches.iter_mut().find(|current| current.id == object.game) {
            current.click(click.player, object.thing, *here, now, acts);
        }
    }
}

fn stands_at(object: &Object, navmesh: &Navmesh) -> Position {
    match object.at {
        Place::Fixed(spot) => maps::ground(spot, navmesh),
        Place::Here(position) => position,
    }
}

/// Lets every match have exactly the objects that it names.
pub(super) fn furnish(
    arena: Res<Arena>, standing: Query<(Entity, &FlagObject, &GameEntity)>, navmesh: Res<Navmesh>,
    mut ids: ResMut<EntityIdPool>, mut commands: Commands,
) {
    let mut missing: Vec<(u64, Object)> =
        arena.matches.iter().flat_map(|m| m.objects().into_iter().map(move |object| (m.id, object))).collect();
    for (entity, object, identity) in &standing {
        let same = |(game, wanted): &(u64, Object)| {
            (*game, wanted.thing, wanted.ref_id) == (object.game, object.thing, identity.ref_id)
        };
        match missing.iter().position(same) {
            Some(index) => {
                missing.swap_remove(index);
            },
            None => commands.entity(entity).despawn(),
        }
    }
    for (game, object) in missing {
        let Some(uid) = ids.request_id() else { return };
        let agent = Agent::default();
        let place = stands_at(&object, &navmesh);
        let npc = NpcBundle::in_copy(uid, object.ref_id, 0, 0, agent, place);
        commands.spawn((npc, FlagObject { game, thing: object.thing }));
    }
}

pub(super) fn barriers(doors: &[maps::Spot], navmesh: &Navmesh) -> Vec<Door> {
    doors.iter().map(|&spot| Door::new(maps::ground(spot, navmesh).position(), 0., DOOR)).collect()
}

/// Closes the doors for movement on the server.
pub(super) fn bar_doors(arena: Res<Arena>, mut navmesh: ResMut<Navmesh>, mut closed: Local<Vec<maps::Spot>>) {
    let now: Vec<_> = arena.matches.iter().flat_map(|current| current.closed_doors()).collect();
    if *closed != now {
        let doors = barriers(&now, &navmesh);
        navmesh.close(Gates::FlagGame, doors);
        *closed = now;
    }
}

/// Puts the mark on whoever has the flag, with the buff that all others see.
pub(super) fn mark_carriers(
    arena: Res<Arena>, marked: Query<(Entity, &FlagCarrier)>,
    mut players: Query<(&GameEntity, &Health, &mut ActiveStatusEffects, &mut GoalTracker)>,
    ids: Res<ActionIdCounter>, collector: Res<SynchronizationCollector>, mut commands: Commands,
) {
    let carriers: Vec<(Entity, FlagCarrier)> = arena
        .matches
        .iter()
        .filter_map(|current| Some((current.carrier()?, FlagCarrier { capture: current.game == Game::Capture })))
        .collect();
    for (entity, mark) in &marked {
        if !carriers.contains(&(entity, *mark)) {
            commands.entity(entity).remove::<FlagCarrier>();
            if let Ok((_, _, mut status, _)) = players.get_mut(entity) {
                let tokens = toggles::end(&mut status, |buff| BUFFS.contains(&buff.skill_id));
                toggles::ended(entity, tokens, &collector);
            }
        }
    }
    for (entity, mark) in carriers {
        if marked.contains(entity) {
            continue;
        }
        let Ok((identity, health, mut status, mut goals)) = players.get_mut(entity) else { continue };
        commands.entity(entity).insert(mark);
        goals.reset();
        if let Some(skill) = WorldData::skill(BUFFS[usize::from(mark.capture)]) {
            let mut buff = build_skill_buff(skill, toggles::next_token(&ids), health.max_health, 0);
            buff.origin.skill = Some(skill);
            apply_buff(entity, identity.unique_id, &mut status, buff, &collector);
        }
    }
}

/// One monster for each place, with the level that is closest to the players.
pub(super) fn guards(game: u64, level: u32, navmesh: &Navmesh) -> Vec<SpawnMonster> {
    let (_, ref_id) = *GUARDS.iter().min_by_key(|(own, _)| own.abs_diff(level)).expect("there are guards");
    let Some(places) = &maps::CAVE.flag else { return Vec::new() };
    let of = |team: usize| {
        places.guards[team].iter().map(move |&spot| {
            let at = maps::ground(spot, navmesh);
            SpawnMonster {
                ref_id,
                location: at.location(),
                beside: Some(at),
                spawner: Some(SpawnedBy::KeyGuard { game, team: team as u8 }),
                rarity: None,
            }
        })
    };
    [0, 1].into_iter().flat_map(of).collect()
}

pub(super) type Guards<'w, 's> = Query<'w, 's, (Entity, &'static SpawnedBy, &'static Health, &'static Position)>;

/// Any guard can have the key, the last one surely has it.
pub(super) fn guard_fell(arena: &mut Arena, died: Entity, guards: &Guards) {
    let Ok((_, &SpawnedBy::KeyGuard { game, team }, _, here)) = guards.get(died) else { return };
    let mine = |by: &SpawnedBy| matches!(by, SpawnedBy::KeyGuard { game: g, team: t } if (*g, *t) == (game, team));
    let left = guards.iter().filter(|(other, by, health, _)| *other != died && mine(by) && !health.is_dead()).count();
    let drops = rand::rng().random_range(0..=left) == 0;
    if let Some(current) = arena.matches.iter_mut().find(|current| current.id == game) {
        current.guard_fell(team.into(), drops, *here);
    }
}

/// The monsters of a match leave with it.
pub(super) fn dismiss_guards(arena: Res<Arena>, guards: Query<(Entity, &SpawnedBy)>, mut commands: Commands) {
    for (entity, by) in &guards {
        let SpawnedBy::KeyGuard { game, .. } = by else { continue };
        if !arena.matches.iter().any(|current| current.id == *game) {
            commands.entity(entity).despawn();
        }
    }
}
