//! Carries out what a match decides: teleports, sides, messages and results.
use super::matches::{Act, Match, Member, Outcome};
use super::teams::Game;
use super::config::CLAIM;
use super::{desk, maps, records, Arena};
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::{ClientDisconnectedEvent, EntityDeath};
use crate::ext::Navmesh;
use crate::game::companions::PetKeeper;
use crate::game::contest::{ContestKind, Contests, Side, CONTESTS_OPEN};
use crate::game::events::claims::Claim;
use crate::game::exchange::Exchanges;
use crate::game::events::schedule;
use crate::game::free_pvp::FreePvp;
use crate::game::jobs::side_of;
use crate::game::logout::Logout;
#[cfg(feature = "riding-horses")]
use crate::game::mounts::Rides;
use crate::game::recovery::{player_return_point, start_teleport, Recovery, ReturnPointSave};
use crate::game::revival::{Restore, RevivalEffect};
use crate::game::stall::StallBanner;
use crate::game::titles::{catalog::Deed, Achieved};
use crate::world::monster_data::is_town;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_definitions::Region;
use silkroad_game_base::SpawningState;
use silkroad_protocol::battle_arena::{BattleArenaEvent, BattleArenaNotice};
use silkroad_protocol::survival_arena::{codes, SurvivalEvent, SurvivalReply};
use std::time::Duration;

#[derive(Clone, Copy)]
enum Trip {
    /// To a start, alive and with full HP and MP.
    Start(Position),
    Home,
}

/// On everybody whom a match has taken to its arena, until they are back.
#[derive(Component)]
pub(crate) struct Contestant {
    /// Where the player stood when the match began.
    back: Position,
    trip: Option<Trip>,
    /// On the way back. Until the client has arrived, a lost connection must
    /// still not save the arena.
    returning: bool,
}

#[cfg(test)]
impl Contestant {
    pub(crate) fn for_test(back: Position) -> Self {
        Self { back, trip: None, returning: false }
    }
}

/// What keeps a player out of an arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Obstacle {
    Level,
    Dead,
    JobOutfit,
    Riding,
    Trading,
    Situation,
}

#[derive(QueryData)]
pub(super) struct Guest {
    player: &'static Player,
    entity: &'static GameEntity,
    position: &'static Position,
    health: &'static Health,
    level: &'static Leveled,
    pvp: &'static FreePvp,
    bag: Option<&'static PlayerInventory>,
    pets: Option<&'static PetKeeper>,
    stall: Has<StallBanner>,
    scroll: Has<PendingReturnScroll>,
    logout: Has<Logout>,
    loading: Has<Recovery>,
    saving: Has<ReturnPointSave>,
    contestant: Has<Contestant>,
}

#[derive(SystemParam)]
pub(super) struct Guests<'w, 's> {
    players: Query<'w, 's, Guest>,
    exchanges: Res<'w, Exchanges>,
    #[cfg(feature = "riding-horses")]
    rides: Option<Res<'w, Rides>>,
}

impl Guests<'_, '_> {
    pub(super) fn exists(&self, player: Entity) -> bool {
        self.players.contains(player)
    }

    pub(super) fn member(&self, player: Entity) -> Option<Member> {
        let guest = self.players.get(player).ok()?;
        let character = &guest.player.character;
        let uid = guest.entity.unique_id;
        Some(Member::new(player, guest.player.user.id, character.id, uid, character.name.clone()))
    }

    /// Returns the level of a player who may register or enter.
    pub(super) fn check(&self, player: Entity, min_level: u8) -> Result<u8, Obstacle> {
        let guest = self.players.get(player).map_err(|_| Obstacle::Situation)?;
        #[cfg(feature = "riding-horses")]
        let riding = self.rides.as_ref().is_some_and(|rides| rides.mounted(player));
        #[cfg(not(feature = "riding-horses"))]
        let riding = false;
        let level = guest.level.current_level();
        let checks = [
            (guest.player.character.state != SpawningState::Finished, Obstacle::Situation),
            (guest.loading || guest.saving || guest.contestant, Obstacle::Situation),
            (level < min_level, Obstacle::Level),
            (guest.health.is_dead(), Obstacle::Dead),
            (guest.bag.is_some_and(|bag| side_of(bag).is_some()), Obstacle::JobOutfit),
            (riding || guest.pets.is_some_and(PetKeeper::has_cargo), Obstacle::Riding),
            (guest.stall || self.exchanges.busy(player), Obstacle::Trading),
            (guest.bag.is_some_and(|bag| bag.busy()), Obstacle::Trading),
            (guest.scroll || guest.logout || guest.pvp.team() != 0, Obstacle::Situation),
            // Nobody is pulled out of a hunt by the leader of the party.
            (!is_town(guest.position.location().region()) || guest.position.copy_number() != 0, Obstacle::Situation),
        ];
        checks.into_iter().find(|(blocked, _)| *blocked).map_or(Ok(level), |(_, obstacle)| Err(obstacle))
    }

    /// `None` while loading, then whether the player is in this arena.
    fn inside(&self, player: Entity, arena: Region) -> Option<bool> {
        let guest = self.players.get(player).ok()?;
        let here = guest.position.location().region();
        (guest.player.character.state == SpawningState::Finished && !guest.loading)
            .then(|| maps::same_arena(here, arena))
    }
}

/// Whoever leaves early gets nothing.
fn entry(game: Game, member: &Member, outcome: Outcome, quit: bool, settings: &GameConfig) -> Option<records::Entry> {
    let config = &settings.arena;
    let list = if outcome == Outcome::Win { &config.win_rewards } else { &config.other_rewards };
    let reward = (!quit && config.daily_rewards > 0).then(|| list.draw(&mut rand::rng())).flatten();
    let prize = reward
        .and_then(records::Prize::of)
        .map(|prize| (prize, Claim::daily(CLAIM, config.daily_rewards, schedule::now())));
    (game.wire().is_some() || prize.is_some()).then(|| records::Entry {
        account: member.account,
        character: member.character,
        game: game.wire(),
        outcome,
        prize,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    mut arena: ResMut<Arena>,
    settings: Res<GameConfig>,
    time: Res<Time>,
    navmesh: Res<Navmesh>,
    guests: Guests,
    clients: Query<&Client>,
    mut contestants: Query<&mut Contestant>,
    mut contests: Query<&mut Contests>,
    mut deaths: MessageReader<EntityDeath>,
    mut results: ResMut<records::Results>,
    mut commands: Commands,
) {
    let arena = &mut *arena;
    let now = time.elapsed();
    let mut acts = Vec::new();
    desk::matchmaking(arena, &settings, now, &guests, &mut acts);
    for death in deaths.read() {
        let killer = death.killer.map(|killer| killer.0);
        for current in &mut arena.matches {
            current.fell(death.died.0, killer, now, &mut acts);
        }
    }
    let mut over = Vec::new();
    perform(None, acts, &settings, &navmesh, &guests, &clients, &mut contestants, &mut results, &mut commands);
    for current in &mut arena.matches {
        let mut acts = Vec::new();
        for (player, loaded) in current.members.iter().map(|member| (member.player, member.loaded)).collect::<Vec<_>>() {
            if !guests.exists(player) {
                current.drop_out(player, &mut acts);
                continue;
            }
            let Ok(contestant) = contestants.get(player) else { continue };
            if contestant.trip.is_some() {
                continue;
            }
            match guests.inside(player, current.place()) {
                Some(true) if !loaded => current.arrived(player, now, &mut acts),
                Some(false) => {
                    current.drop_out(player, &mut acts);
                    commands.entity(player).remove::<Contestant>();
                    release(player, &mut contests);
                },
                _ => {},
            }
        }
        if !current.step(now, &mut acts) {
            over.push(current.id);
        }
        perform(
            Some(current), acts, &settings, &navmesh, &guests, &clients, &mut contestants, &mut results, &mut commands,
        );
        let fighting = CONTESTS_OPEN && current.is_fighting() && !over.contains(&current.id);
        for member in &current.members {
            let Ok(mut contests) = contests.get_mut(member.player) else { continue };
            if fighting {
                contests.join(Side { kind: ContestKind::Arena, id: current.id, side: current.side(member) });
            } else {
                contests.leave_all(ContestKind::Arena);
            }
        }
    }
    arena.matches.retain(|current| !over.contains(&current.id));
}

fn release(player: Entity, contests: &mut Query<&mut Contests>) {
    if let Ok(mut contests) = contests.get_mut(player) {
        contests.leave_all(ContestKind::Arena);
    }
}

/// `current` is the match that asks. Only it may lose a player here.
#[allow(clippy::too_many_arguments)]
fn perform(
    mut current: Option<&mut Match>,
    acts: Vec<Act>,
    settings: &GameConfig,
    navmesh: &Navmesh,
    guests: &Guests,
    clients: &Query<&Client>,
    contestants: &mut Query<&mut Contestant>,
    results: &mut records::Results,
    commands: &mut Commands,
) {
    let restore = |player: Entity, trip: Trip, contestants: &mut Query<&mut Contestant>| {
        if let Ok(mut contestant) = contestants.get_mut(player) {
            contestant.trip = Some(trip);
        }
    };
    for act in acts {
        match act {
            Act::Battle(player, event) => send(clients, player, |client| client.send(event.clone())),
            Act::Survival(player, event) => send(clients, player, |client| client.send(event.clone())),
            Act::Enter { player, team, place } => {
                let Some(current) = current.as_deref_mut() else { continue };
                match guests.check(player, settings.arena.min_level) {
                    Ok(_) => {
                        let Ok(guest) = guests.players.get(player) else { continue };
                        let start = current.game.map(current.size).start(team, place, navmesh);
                        let trip = Some(Trip::Start(start));
                        commands.entity(player).insert(Contestant { back: *guest.position, trip, returning: false });
                    },
                    Err(_) => {
                        current.drop_out(player, &mut Vec::new());
                        call_off(clients, player, current.game);
                    },
                }
            },
            Act::Restart { player, team, place } => {
                let Some(current) = current.as_deref() else { continue };
                let start = current.game.map(current.size).start(team, place, navmesh);
                restore(player, Trip::Start(start), contestants);
            },
            Act::CalledOff(player) => {
                if let Some(current) = current.as_deref() {
                    call_off(clients, player, current.game);
                }
            },
            Act::Home(player) => {
                if current.as_deref().is_some_and(|current| current.game.wire().is_some()) {
                    send(clients, player, |client| client.send(SurvivalEvent::Reset));
                }
                restore(player, Trip::Home, contestants);
            },
            Act::Finished { member, outcome, rounds, place, quit } => {
                let Some(current) = current.as_deref() else { continue };
                if matches!(current.game, Game::Battle(_)) && outcome == Outcome::Win {
                    commands.write_message(Achieved { player: member.player, deed: Deed::BattleArenaWin });
                }
                results.waiting.extend(entry(current.game, &member, outcome, quit, settings).map(|e| (member.player, e)));
                if current.game.wire().is_some() && !quit {
                    let result = records::Shown { solo: current.game.is_solo(), outcome, rounds, place };
                    results.shown.push((member.player, result));
                }
            },
        }
    }
}

fn send(clients: &Query<&Client>, player: Entity, send: impl Fn(&Client)) {
    if let Ok(client) = clients.get(player) {
        send(client);
    }
}

pub(super) fn call_off(clients: &Query<&Client>, player: Entity, game: Game) {
    send(clients, player, |client| match (game, game.wire()) {
        (Game::Battle(kind), _) => {
            client.send(BattleArenaEvent::Notice(BattleArenaNotice::EntryFailed { kind }));
        },
        (_, Some((kind, matching))) => {
            client.send(SurvivalReply::CalledOff { kind, matching, error: codes::ENTRY_CANCELLED });
        },
        _ => {},
    });
}

const WHOLE: RevivalEffect = RevivalEffect { vitals: Restore(0, 100, 0, 100), experience: 0, followup: None };

/// Starts the teleports, and sends away whoever has no match in an arena.
#[allow(clippy::type_complexity)]
pub(super) fn travel(
    mut players: Query<
        (
            Entity, &Client, &mut Player, &Position, &mut Visibility, &mut GoalTracker, &mut AgentStateQueue,
            Option<&mut Contestant>,
        ),
        (Without<Recovery>, Without<ReturnPointSave>),
    >,
    navmesh: Res<Navmesh>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    for (entity, client, mut player, position, mut visibility, mut goals, mut queue, contestant) in &mut players {
        if player.character.state != SpawningState::Finished {
            continue;
        }
        let destination = match contestant {
            Some(mut contestant) => match contestant.trip.take() {
                Some(Trip::Start(start)) => start,
                Some(Trip::Home) => {
                    contestant.returning = true;
                    contestant.back
                },
                None if contestant.returning => {
                    commands.entity(entity).remove::<Contestant>();
                    continue;
                },
                None => continue,
            },
            None if maps::contains(position.location().region()) && !player.character.gm => {
                let Some(point) = player_return_point(player.character.race, player.return_teleport_id, &navmesh) else {
                    continue;
                };
                point
            },
            None => continue,
        };
        let deadline = time.elapsed() + Duration::from_secs(settings.client_timeout.into());
        start_teleport(
            entity, client, &mut player, &mut visibility, &mut goals, &mut queue, destination, Some(WHOLE), deadline,
            &mut commands,
        );
    }
}

/// The last save of a contestant must not store the arena or an arena death.
pub(super) fn leave_game(
    mut disconnected: MessageReader<ClientDisconnectedEvent>,
    mut players: Query<(&Contestant, &mut Position, &mut Health)>,
) {
    for event in disconnected.read() {
        let Ok((contestant, mut position, mut health)) = players.get_mut(event.0) else { continue };
        *position = contestant.back;
        if health.is_dead() {
            health.current_health = health.max_health;
        }
    }
}
