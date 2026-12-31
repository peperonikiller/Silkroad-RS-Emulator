//! Free PvP: a player joins a team after a countdown and may then fight
//! players of other teams outside towns. `hostile_action_allowed` holds the
//! rule. See docs/systems/free-pvp.md.
use super::arena::Contestant;
use super::attack::{Fighter, hostile_action_allowed};
use super::companions::raid::Cart;
use super::contest::{CONTESTS_OPEN, ContestKind, Contests};
use super::fortress::guards::Guard;
use super::fortress::structures::Structure;
use super::party::Parties;
use super::recovery::Recovery;
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::input::PlayerInputEvent;
use crate::sync::{SynchronizationCollector, Update as Sync};
use crate::world::monster_data::is_town;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::free_pvp::{CountdownCancel, CountdownStart, FreePvpReply, FreePvpRequest};
use silkroad_protocol::world::PvpCape;
use std::time::Duration;

/// Local choice. The client shows whatever number of seconds it receives.
const COUNTDOWN_SECS: u8 = 10;
/// Local choice. Keeps a cancelled countdown from flooding nearby players.
const RETRY_DELAY: Duration = Duration::from_secs(1);
const LAST_TEAM: u8 = 5;

#[derive(Clone, Copy)]
struct Change {
    team: u8,
    due: Duration,
}

/// Not saved. Everyone enters the game with free PvP off.
#[derive(Component, Default)]
pub(crate) struct FreePvp {
    team: u8,
    change: Option<Change>,
    ready_at: Duration,
}

impl FreePvp {
    pub(crate) fn team(&self) -> u8 {
        self.team
    }

    pub(crate) fn cape(&self) -> PvpCape {
        match self.team {
            1 => PvpCape::Red,
            2 => PvpCape::Gray,
            3 => PvpCape::Blue,
            4 => PvpCape::White,
            5 => PvpCape::Yellow,
            _ => PvpCape::None,
        }
    }

    /// The whole seconds that a running countdown still takes, 0 without one.
    pub(crate) fn countdown(&self, now: Duration) -> u8 {
        let left = self.change.map_or(Duration::ZERO, |change| change.due.saturating_sub(now));
        left.as_millis().div_ceil(1000).min(COUNTDOWN_SECS.into()) as u8
    }

    #[cfg(test)]
    pub(crate) fn in_team(team: u8) -> Self {
        Self { team, ..default() }
    }
}

fn fighter(id: Entity, pvp: Option<&FreePvp>, position: Option<&Position>, contestant: bool) -> Fighter {
    Fighter {
        id,
        team: pvp.map_or(0, FreePvp::team),
        // Without a position nobody can tell, so nobody may fight.
        // Players do not fight each other in a copy of a map either.
        in_town: position.is_none_or(|position| is_town(position.location().region()) || position.copy_number() != 0),
        opponent: false,
        contestant,
    }
}

/// Defenders and allied attackers of one fortress are on one side. Neither free
/// PvP nor another fight sets them against each other there.
fn comrades(contests: [Option<&Contests>; 2]) -> bool {
    matches!(contests, [Some(a), Some(b)] if a.shares_side(ContestKind::Fortress, b))
}

/// `None` if neither is a guard of a fortress. Guards and monsters leave each other alone.
fn against_guard(guards: [Option<&Guard>; 2], contests: [Option<&Contests>; 2]) -> Option<bool> {
    match (guards, contests) {
        ([None, None], _) => None,
        ([None, Some(guard)], [player, _]) | ([Some(guard), None], [_, player]) => Some(guard.fights(player)),
        _ => Some(false),
    }
}

fn set_opponents(source: &mut Option<Fighter>, target: &mut Option<Fighter>, contests: [Option<&Contests>; 2]) {
    // A guild war or a job does not make opponents of team mates in an arena.
    let arena = [&*source, &*target].into_iter().flatten().any(|fighter| fighter.contestant);
    let opponents = CONTESTS_OPEN
        && matches!(contests, [Some(a), Some(b)] if if arena { a.opposes_in(ContestKind::Arena, b) } else { a.opposes(b) });
    for fighter in [source, target].into_iter().flatten() {
        fighter.opponent = opponents;
    }
}

/// A transport takes the side of its owner in the job robbery and in nothing
/// else. Free PvP or a guild war does not open it. Monsters leave it alone.
fn may_raid(attacker: Option<Fighter>, target: Entity, cart: &Cart, contests: [Option<&Contests>; 2]) -> bool {
    let opponent = CONTESTS_OPEN && matches!(contests, [Some(a), Some(b)] if a.opposes_in(ContestKind::Job, b));
    let victim = Fighter { id: target, team: 0, in_town: cart.in_town, opponent, contestant: false };
    attacker.is_some_and(|attacker| hostile_action_allowed(Some(Fighter { team: 0, opponent, ..attacker }), Some(victim)))
}

/// Answers the free PvP rule for any two entities.
#[derive(SystemParam)]
pub(crate) struct Fighters<'w, 's> {
    players: Query<'w, 's, (Option<&'static FreePvp>, Option<&'static Position>, Has<Contestant>), With<Player>>,
    contests: Query<'w, 's, &'static Contests, With<Player>>,
    origins: Query<'w, 's, &'static crate::comp::monster::SpawnedBy>,
    monsters: Query<'w, 's, (), With<Monster>>,
    caravans: Query<'w, 's, (&'static super::jobs::caravans::Convoy, &'static Position)>,
    carts: Query<'w, 's, &'static Cart>,
    raiders: Query<'w, 's, &'static super::companions::ambush::Raider>,
    protected: Query<'w, 's, (), With<super::arrival::Untouchable>>,
    carriers: Query<'w, 's, (), With<super::arena::FlagCarrier>>,
    structures: Query<'w, 's, &'static Structure>,
    guards: Query<'w, 's, &'static Guard>,
    stones: Query<'w, 's, (), With<super::instance::stone::GuardianStone>>,
    parties: Option<Res<'w, Parties>>,
    sight: super::stealth::Sight<'w, 's>,
}

impl Fighters<'_, '_> {
    fn get(&self, entity: Entity) -> Option<Fighter> {
        self.players.get(entity).ok().map(|(pvp, position, contestant)| fighter(entity, pvp, position, contestant))
    }

    pub(crate) fn structure(&self, entity: Entity) -> Option<&Structure> {
        self.structures.get(entity).ok()
    }

    /// The point of the target that a swing from here meets.
    pub(crate) fn aim(&self, target: Entity, from: &Position, at: &Position) -> silkroad_game_base::GlobalLocation {
        self.structure(target).map_or_else(|| at.location(), |structure| structure.aim(from, at))
    }

    pub(crate) fn is_stone(&self, entity: Entity) -> bool {
        self.stones.contains(entity)
    }

    pub(crate) fn is_player(&self, entity: Entity) -> bool {
        self.players.contains(entity)
    }

    /// The rule allows it, and the attacker can see the target and carries no flag.
    pub(crate) fn allowed(&self, source: Entity, target: Entity) -> bool {
        !self.carriers.contains(source) && self.sees(source, target) && self.rule_allows(source, target)
    }

    pub(crate) fn sees(&self, viewer: Entity, target: Entity) -> bool {
        self.sight.can_see(viewer, target)
    }

    /// Also asked for damage that a link moves: nobody aims at the carrier, so
    /// hiding must not free the carrier from it.
    pub(crate) fn rule_allows(&self, source: Entity, target: Entity) -> bool {
        if self.protected.contains(source) || self.protected.contains(target) {
            return false;
        }
        if !super::arena::permits(self.origins.get(target).ok(), self.contests.get(source).ok())
            || !super::arena::permits(self.origins.get(source).ok(), self.contests.get(target).ok()) {
            return false;
        }
        if let Ok((convoy,pos))=self.caravans.get(target) {
            return self.get(source).is_some_and(|a| !a.in_town && !a.contestant)
                && convoy.raidable(pos, self.contests.get(source).ok());
        }
        if let Ok(raid) = self.raiders.get(source) {
            return self.carts.get(raid.cart).is_ok_and(|cart|
                !cart.in_town && cart.owner == raid.owner && (target == raid.cart || target == raid.owner));
        }
        if let Some(tower) = self.structure(source) {
            return self.get(target).is_some_and(|victim| !victim.in_town && !victim.contestant)
                && tower.fights(self.contests.get(target).ok());
        }
        if self.is_stone(target) || self.is_stone(source) {
            return self.monsters.contains(source);
        }
        if let Some(structure) = self.structure(target) {
            return self.is_player(source) && structure.attack(self.contests.get(source).ok(), None).is_ok();
        }
        if let Ok(cart) = self.carts.get(target) {
            return may_raid(self.get(source), target, cart, [source, cart.owner].map(|player| self.contests.get(player).ok()));
        }
        let contests = [source, target].map(|player| self.contests.get(player).ok());
        if let Some(allowed) = against_guard([source, target].map(|one| self.guards.get(one).ok()), contests) {
            return allowed;
        }
        if comrades(contests) {
            return false;
        }
        let (mut attacker, mut victim) = (self.get(source), self.get(target));
        set_opponents(&mut attacker, &mut victim, contests);
        // Pets, NPCs and everything else that is no monster cannot be hurt by players.
        (attacker.is_none() || victim.is_some() || self.monsters.contains(target))
            && hostile_action_allowed(attacker, victim)
    }

    /// Whether an area effect of `source` leaves this monster out: a guard of the own side.
    pub(crate) fn spares(&self, source: Entity, target: Entity) -> bool {
        self.guards.contains(target) && !self.rule_allows(source, target)
    }

    /// Both are players and may fight. Hiding does not end what an opponent already caused.
    pub(crate) fn duel_allowed(&self, source: Entity, target: Entity) -> bool {
        self.is_player(source) && self.is_player(target) && self.rule_allows(source, target)
    }

    /// Area effects choose their own victims, so they spare the party.
    pub(crate) fn splash_allowed(&self, source: Entity, target: Entity) -> bool {
        self.duel_allowed(source, target)
            && self.sees(source, target)
            && !self
                .parties
                .as_ref()
                .and_then(|parties| parties.members(source))
                .is_some_and(|members| members.contains(&target))
    }
}

/// For the action handler, which already borrows every position mutably.
pub(crate) type Kinds<'w, 's> = Query<'w, 's, (Has<Player>, Has<Monster>, Option<&'static FreePvp>, Option<&'static Contests>, Option<&'static Cart>, Has<Contestant>, Option<&'static Structure>, Option<&'static Guard>, Option<&'static crate::comp::monster::SpawnedBy>, Option<&'static super::jobs::caravans::Convoy>, Has<super::arrival::Untouchable>)>;

/// `None` if this is no structure. Otherwise whether this player may hit it.
pub(crate) fn may_besiege(
    source: Entity,
    target: Entity,
    skill: Option<&silkroad_data::skilldata::RefSkillData>,
    kinds: &Kinds,
) -> Option<Result<(), silkroad_protocol::combat::PerformActionError>> {
    let structure = kinds.get(target).ok()?.6?;
    Some(structure.attack(kinds.get(source).ok().and_then(|kind| kind.3), skill))
}

pub(super) fn untouchable(kinds: &Kinds, entity: Entity) -> bool {
    kinds.get(entity).is_ok_and(|(.., protected)| protected)
}

pub(crate) fn may_attack(source: Entity, target: Entity, kinds: &Kinds, positions: &Query<&mut Position>) -> bool {
    let get = |entity| {
        let (player, monster, pvp, contests, _, contestant, ..) = kinds.get(entity).ok()?;
        Some((player.then(|| fighter(entity, pvp, positions.get(entity).ok(), contestant)), monster, contests))
    };
    let copy = |entity| positions.get(entity).ok().map(Position::copy_number);
    if untouchable(kinds, source) || untouchable(kinds, target) || copy(source) != copy(target) {
        return false;
    }
    if !super::arena::permits(kinds.get(target).ok().and_then(|k| k.8), get(source).and_then(|k| k.2))
        || !super::arena::permits(kinds.get(source).ok().and_then(|k| k.8), get(target).and_then(|k| k.2)) {
        return false;
    }
    if let Ok((..,Some(convoy),_))=kinds.get(target){
        return get(source).is_some_and(|(fighter,_,side)| fighter.is_some_and(|a| !a.in_town && !a.contestant)
            && positions.get(target).is_ok_and(|pos| convoy.raidable(pos,side)));
    }
    if let Ok((_, _, _, _, Some(cart), ..)) = kinds.get(target) {
        let sides = [source, cart.owner].map(|player| kinds.get(player).ok().and_then(|(_, _, _, contests, ..)| contests));
        return may_raid(get(source).and_then(|(attacker, ..)| attacker), target, cart, sides);
    }
    let guards = [source, target].map(|one| kinds.get(one).ok().and_then(|kind| kind.7));
    let contests = [source, target].map(|one| kinds.get(one).ok().and_then(|kind| kind.3));
    if let Some(allowed) = against_guard(guards, contests) {
        return allowed;
    }
    match (get(source), get(target)) {
        // Pets, NPCs and structures are neither.
        (Some((Some(_), ..)), Some((None, false, _))) => false,
        (Some((.., a)), Some((.., b))) if comrades([a, b]) => false,
        (Some((mut source, _, a)), Some((mut target, _, b))) => {
            set_opponents(&mut source, &mut target, [a, b]);
            hostile_action_allowed(source, target)
        }
        _ => false,
    }
}

fn enabled(config: Res<GameConfig>) -> bool {
    config.systems.free_pvp
}

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<FreePvpRequest>>()
        .add_systems(Update, (request, advance).chain().before(super::action::handle_action).run_if(enabled));
}

fn request(
    mut requests: MessageReader<PlayerInputEvent<FreePvpRequest>>,
    mut players: Query<(&Client, &GameEntity, &Player, &Health, &mut FreePvp, Has<Contestant>), Without<Recovery>>,
    time: Res<Time>,
    collector: Res<SynchronizationCollector>,
) {
    let now = time.elapsed();
    for event in requests.read() {
        let Ok((client, identity, player, health, mut pvp, contestant)) = players.get_mut(event.player) else {
            continue;
        };
        let team = event.input.team;
        let error = if team == 0 {
            FreePvpReply::CANNOT_EXIT
        } else if pvp.team == 0 {
            FreePvpReply::CANNOT_ENTER
        } else {
            FreePvpReply::CANNOT_CHANGE_TEAM
        };
        if team > LAST_TEAM || contestant || health.is_dead() || player.character.state != SpawningState::Finished {
            client.send(FreePvpReply::Failure { error });
            continue;
        }
        // The client locks its buttons during a countdown. Any further request takes it back.
        if pvp.change.take().is_some() {
            pvp.ready_at = now + RETRY_DELAY;
            collector.send_update(Sync::update_all(event.player, CountdownCancel::free_pvp(identity.unique_id)));
            continue;
        }
        if team == pvp.team || now < pvp.ready_at {
            client.send(FreePvpReply::Failure { error });
            continue;
        }
        pvp.change = Some(Change { team, due: now + Duration::from_secs(COUNTDOWN_SECS.into()) });
        collector
            .send_update(Sync::update_all(event.player, CountdownStart::free_pvp(identity.unique_id, COUNTDOWN_SECS)));
    }
}

/// Finishes countdowns. The old state counts until then, so nobody can leave a
/// fight at once. Death and teleports take a countdown back.
fn advance(
    mut players: Query<(Entity, &GameEntity, &Player, &Health, &mut FreePvp, Has<Recovery>)>,
    time: Res<Time>,
    collector: Res<SynchronizationCollector>,
) {
    for (entity, identity, player, health, mut pvp, travelling) in &mut players {
        let Some(change) = pvp.change else { continue };
        if travelling || player.character.state != SpawningState::Finished {
            // The client is loading. The new world starts without a countdown.
            pvp.change = None;
        } else if health.is_dead() {
            pvp.change = None;
            collector.send_update(Sync::update_all(entity, CountdownCancel::free_pvp(identity.unique_id)));
        } else if time.elapsed() >= change.due {
            pvp.change = None;
            pvp.team = change.team;
            // B516 does not clear the client's countdown byte, which blocks its buttons.
            collector.send_update(Sync::update_all(entity, CountdownStart::free_pvp(identity.unique_id, 0)));
            collector.send_update(Sync::update_all(
                entity,
                FreePvpReply::Success { entity: identity.unique_id, team: change.team },
            ));
        }
    }
}

#[cfg(test)]
#[path = "free_pvp_tests.rs"]
mod tests;
