//! Carries out what a match decides: teleports, sides, messages and results.
use super::matches::{Act, Match, Member, Outcome};
use super::teams::Game;
use super::config::{CAPTURE_CLAIM, CLAIM};
use super::{desk, field, maps, payout, records, Arena};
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
use crate::event::{ClientDisconnectedEvent, EntityDeath, SpawnMonster};
use crate::ext::Navmesh;
use crate::game::companions::PetKeeper;
use crate::game::contest::{ContestKind, Contests, Side, CONTESTS_OPEN};
use crate::game::events::claims::Claim;
use crate::game::exchange::Exchanges;
use crate::game::events::schedule;
use crate::game::free_pvp::FreePvp;
use crate::game::jobs::{side_of, Dress};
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
use silkroad_protocol::battle_arena::{ArenaType, BattleArenaEvent, BattleArenaNotice};
use silkroad_protocol::capture_flag::{FlagEvent, FlagNotice};
use silkroad_protocol::spawn::NO_TEAM;
use silkroad_protocol::world::JobType;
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
    marks: TeamMarks,
}

/// Two bytes in the spawn of a player. The client lets players attack each
/// other, and colours their names, if these differ (00A0D860, 009E20B0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TeamMarks {
    pub battle: u8,
    pub capture: u8,
}

impl Default for TeamMarks {
    fn default() -> Self {
        Self { battle: NO_TEAM, capture: NO_TEAM }
    }
}

impl TeamMarks {
    /// Whoever is on the way home has no team.
    pub(crate) fn of(contestant: Option<&Contestant>) -> Self {
        contestant.filter(|contestant| !contestant.returning).map(|contestant| contestant.marks).unwrap_or_default()
    }

    fn new(game: Game, team: Option<usize>) -> Self {
        let team = team.map_or(NO_TEAM, |team| team as u8);
        match game {
            Game::Capture => Self { capture: team, ..Self::default() },
            _ => Self { battle: team, ..Self::default() },
        }
    }
}

#[cfg(test)]
impl Contestant {
    pub(crate) fn for_test(back: Position) -> Self {
        Self { back, trip: None, returning: false, marks: TeamMarks::default() }
    }
}

/// What keeps a player out of an arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Obstacle {
    Level,
    Dead,
    JobOutfit,
    /// Hunters and thieves come in their outfit.
    NoOutfit,
    Riding,
    Trading,
    Situation,
}

/// Somebody who may register or enter.
pub(super) struct Fit {
    pub level: u8,
    /// The team of a hunter or thief.
    pub side: Option<usize>,
}

pub(super) fn min_level(game: Game, settings: &GameConfig) -> u8 {
    if game == Game::STYRIA {
        return 70;
    }
    if game == Game::Capture {
        settings.capture_the_flag.min_level
    } else {
        settings.arena.min_level
    }
}

fn contest(game: Game) -> ContestKind {
    if game == Game::Capture { ContestKind::Flag } else { ContestKind::Arena }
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
    dress: Dress,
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
        // Everybody in the arena reads this name, so an alias stays one.
        let name = guest.dress.public_name(&character.name);
        Some(Member::new(player, guest.player.user.id, character.id, uid, name))
    }

    /// Whether a player may register or enter.
    pub(super) fn check(&self, player: Entity, game: Game, minimum: u8) -> Result<Fit, Obstacle> {
        let guest = self.players.get(player).map_err(|_| Obstacle::Situation)?;
        #[cfg(feature = "riding-horses")]
        let riding = self.rides.as_ref().is_some_and(|rides| rides.mounted(player));
        #[cfg(not(feature = "riding-horses"))]
        let riding = false;
        let level = guest.level.current_level();
        let outfit = guest.bag.and_then(|bag| side_of(bag));
        let for_job = game == Game::STYRIA || matches!(game, Game::Battle(ArenaType::Job, _));
        // Local choice: hunters are red.
        let side = match outfit {
            Some(JobType::Hunter) => Some(0),
            Some(JobType::Thief) => Some(1),
            _ => None,
        };
        let checks = [
            (guest.player.character.state != SpawningState::Finished, Obstacle::Situation),
            (guest.loading || guest.saving || guest.contestant, Obstacle::Situation),
            (level < minimum, Obstacle::Level),
            (guest.health.is_dead(), Obstacle::Dead),
            (!for_job && outfit.is_some(), Obstacle::JobOutfit),
            (for_job && side.is_none(), Obstacle::NoOutfit),
            (riding || guest.pets.is_some_and(PetKeeper::has_cargo), Obstacle::Riding),
            (guest.stall || self.exchanges.busy(player), Obstacle::Trading),
            (guest.bag.is_some_and(|bag| bag.busy()), Obstacle::Trading),
            (game == Game::STYRIA && guest.bag.is_none_or(|bag| bag.empty_slot().is_none()), Obstacle::Situation),
            (guest.scroll || guest.logout || guest.pvp.team() != 0, Obstacle::Situation),
            // Nobody is pulled out of a hunt by the leader of the party.
            (!is_town(guest.position.location().region()) || guest.position.copy_number() != 0, Obstacle::Situation),
        ];
        match checks.into_iter().find(|(blocked, _)| *blocked) {
            Some((_, obstacle)) => Err(obstacle),
            None => Ok(Fit { level, side: side.filter(|_| for_job) }),
        }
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
    let (arena, event) = (&settings.arena, &settings.capture_the_flag);
    let (win, other, limit, claim) = match game {
        Game::Capture => (&event.win_rewards, &event.other_rewards, event.daily_rewards, CAPTURE_CLAIM),
        _ => (&arena.win_rewards, &arena.other_rewards, arena.daily_rewards, CLAIM),
    };
    let list = if outcome == Outcome::Win { win } else { other };
    let rewarded = !quit && limit > 0;
    let mut prizes: Vec<_> =
        rewarded.then(|| list.draw(&mut rand::rng())).flatten().and_then(records::Prize::of).into_iter().collect();
    if rewarded && arena.coins {
        prizes.extend(payout::coins(game, outcome).and_then(|(code, amount)| records::Prize::coins(code, amount)));
    }
    let prize = (!prizes.is_empty()).then(|| (prizes, Claim::daily(claim, limit, schedule::now())));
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
    mut hits: MessageReader<crate::event::DamageReceiveEvent>,
    carts: Query<(&GameEntity, &crate::game::companions::raid::Cart, &Health)>,
    (mut clicks, objects, guards, positions): (
        MessageReader<field::FlagClick>, Query<(&field::FlagObject, &Position)>, field::Guards, Query<&Position>,
    ),
    mut results: ResMut<records::Results>,
    mut commands: Commands,
) {
    let arena = &mut *arena;
    let now = time.elapsed();
    let mut acts = Vec::new();
    desk::matchmaking(arena, &settings, now, &guests, &mut acts);
    for current in &mut arena.matches {
        for player in current.members.iter().map(|member| member.player).collect::<Vec<_>>() {
            if let Ok(here) = positions.get(player) {
                current.track(player, *here);
            }
        }
    }
    for hit in hits.read() {
        if hit.hits.iter().any(|h| !h.is_blocked && h.amount > 0) {
            for clash in arena.matches.iter_mut().filter_map(|m| m.clash.as_mut()) {
                clash.disrupt(hit.target.0);
            }
        }
    }
    field::click(arena, &mut clicks, &objects, &positions, now, &mut acts);
    for death in deaths.read() {
        field::guard_fell(arena, death.died.0, &guards);
        let killer = death.killer.map(|killer| killer.0);
        for current in &mut arena.matches {
            if current.game == Game::STYRIA {
                if let Ok((object, cart, hp)) = carts.get(death.died.0) {
                    if *object == death.died.1 && hp.is_dead() && !cart.in_town {
                        current.transport_fell(death.died.0, cart.owner, killer, &mut acts);
                    }
                    continue;
                }
            }
            current.fell(death.died.0, killer, now, &mut acts);
        }
    }
    let mut over = Vec::new();
    let mut completed = Vec::new();
    perform(None, acts, &settings, &navmesh, &guests, &clients, &mut contestants, &mut results, &mut commands);
    for current in &mut arena.matches {
        let mut acts = Vec::new();
        for (player, loaded) in current.members.iter().map(|member| (member.player, member.loaded)).collect::<Vec<_>>() {
            if !guests.exists(player) {
                current.drop_out(player, now, &mut acts);
                continue;
            }
            let Ok(contestant) = contestants.get(player) else { continue };
            if contestant.trip.is_some() {
                continue;
            }
            match guests.inside(player, current.place()) {
                Some(true) if !loaded => current.arrived(player, now, &mut acts),
                Some(false) => {
                    current.drop_out(player, now, &mut acts);
                    commands.entity(player).remove::<Contestant>();
                    release(player, current.game, &mut contests);
                    clear(&clients, player, current.game);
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
        if let Some(summary) = current.summary.take() {
            completed.push(summary);
        }
        let fighting = CONTESTS_OPEN && current.is_fighting() && !over.contains(&current.id);
        for member in &current.members {
            let Ok(mut contests) = contests.get_mut(member.player) else { continue };
            let safe = current.game == Game::STYRIA && (!member.loaded || !member.alive ||
                positions.get(member.player).map_or(true, |p| super::styria::safe(p.location())));
            if fighting && !safe {
                contests.join(Side { kind: contest(current.game), id: current.id, side: current.side(member) });
            } else {
                contests.leave_all(contest(current.game));
            }
        }
    }
    for summary in completed { arena.control.record(summary); }
    arena.matches.retain(|current| !over.contains(&current.id));
}

fn release(player: Entity, game: Game, contests: &mut Query<&mut Contests>) {
    if let Ok(mut contests) = contests.get_mut(player) {
        contests.leave_all(contest(game));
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
            Act::Capture(player, event) => send(clients, player, |client| client.send(event.clone())),
            Act::Jar(player) => { commands.entity(player).try_insert(super::styria::Jar); },
            Act::Comeback(game, side) => {
                let at = maps::ground(super::styria::CAMPS[side], navmesh);
                commands.write_message(SpawnMonster {
                    ref_id: [40461, 40462][side],
                    location: at.location(), beside: Some(at),
                    spawner: Some(crate::comp::monster::SpawnedBy::Styria { game, team: side as u8 }),
                    rarity: None,
                });
            }
            Act::Guards => {
                let Some(current) = current.as_deref() else { continue };
                for guard in field::guards(current.id, current.level, navmesh) {
                    commands.write_message::<SpawnMonster>(guard);
                }
            },
            Act::Enter { player, team, place } => {
                let Some(current) = current.as_deref_mut() else {
                    continue;
                };
                match guests.check(
                    player,
                    current.game,
                    current
                        .policy
                        .map_or_else(|| min_level(current.game, settings), |p| p.level),
                ) {
                    // Nobody changes the side of their job on the way.
                    Ok(fit) if fit.side.is_none() || fit.side == team => {
                        let Ok(guest) = guests.players.get(player) else { continue };
                        let start = current.game.map(current.size).start(team, place, navmesh);
                        let trip = Some(Trip::Start(start));
                        commands.entity(player).insert(Contestant { back: *guest.position, trip, returning: false, marks: TeamMarks::new(current.game, team) });
                    },
                    _ => {
                        // It has not begun, so nobody has a flag.
                        current.drop_out(player, Duration::ZERO, &mut Vec::new());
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
                if let Some(current) = current.as_deref() {
                    clear(clients, player, current.game);
                }
                restore(player, Trip::Home, contestants);
            },
            Act::Finished { member, outcome, rounds, place, quit } => {
                let Some(current) = current.as_deref() else { continue };
                if current.game == Game::STYRIA {
                    if !quit && member.loaded {
                        commands.entity(member.player).try_insert(super::styria::Prize { outcome, team: member.team });
                    }
                    continue;
                }
                if current.game.is_battle() && outcome == Outcome::Win {
                    commands.write_message(Achieved { player: member.player, deed: Deed::BattleArenaWin });
                }
                results.waiting.extend(entry(current.game, &member, outcome, quit, settings).map(|e| (member.player, e)));
                if quit || current.game == Game::Capture {
                    continue;
                }
                let window = match current.game {
                    Game::Battle(kind, _) => {
                        let kills = payout::kills(current.game, current.size, outcome);
                        records::Window::Battle { kind, kills: if settings.arena.experience { kills } else { 0. } }
                    },
                    Game::Solo(_) => records::Window::Solo { place },
                    _ => records::Window::Party { rounds },
                };
                results.shown.push((member.player, records::Shown { outcome, window }));
            },
        }
    }
}

fn send(clients: &Query<&Client>, player: Entity, send: impl Fn(&Client)) {
    if let Ok(client) = clients.get(player) {
        send(client);
    }
}

/// Takes the windows and the timer of the match off the screen. The client
/// keeps them in town otherwise.
fn clear(clients: &Query<&Client>, player: Entity, game: Game) {
    send(clients, player, |client| match game {
        Game::Battle(kind, _) => client.send(BattleArenaEvent::Left { kind }),
        Game::Capture => client.send(FlagEvent::HideTimer),
        _ => client.send(SurvivalEvent::Reset),
    });
}

pub(super) fn call_off(clients: &Query<&Client>, player: Entity, game: Game) {
    send(clients, player, |client| match (game, game.wire()) {
        (Game::Battle(kind, _), _) => {
            client.send(BattleArenaEvent::Notice(BattleArenaNotice::EntryFailed { kind }));
        },
        (Game::Capture, _) => {
            client.send(FlagEvent::Notice(FlagNotice::TooFewPlayers));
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
