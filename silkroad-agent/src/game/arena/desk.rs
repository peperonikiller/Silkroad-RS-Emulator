//! Opening times, registration and ranking requests.
use super::matches::Match;
use super::teams::{self, Game, Unit};
use super::world::{call_off, Guests, Obstacle};
use super::{records, Arena, Registration, BATTLE_MANAGER, CONTESTS_OPEN, SURVIVAL_MANAGER};
use crate::comp::exp::Leveled;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use crate::config::GameConfig;
use crate::ext::DbPool;
use crate::game::events::schedule;
use crate::game::party::Parties;
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::tasks::TaskCreator;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use cgmath::MetricSpace;
use chrono::{Duration as Span, NaiveDateTime};
use silkroad_game_base::SpawningState;
use silkroad_protocol::battle_arena::{
    ArenaType, BattleArenaEvent, BattleArenaNotice, BattleArenaRequest, REGISTER_SCORE, RULE_SCORE,
};
use silkroad_protocol::survival_arena::{
    codes, CancelResult, JoinResult, RankingRequest, SurvivalEvent, SurvivalReply, SurvivalRequest, PARTY, SOLO,
};
use std::time::Duration;

/// The client offers one kind at a time, so they take turns by the hour,
/// counted back from the end. Parties have the last hour.
pub(super) fn survival_turn(now: NaiveDateTime, end: NaiveDateTime) -> (u8, NaiveDateTime) {
    let hours = ((end - now).num_seconds() - 1).max(0) / 3600;
    (if hours % 2 == 0 { PARTY } else { SOLO }, end - Span::hours(hours))
}

/// Everybody who can see the messages of the arenas.
type Audience<'w, 's> = Query<'w, 's, (&'static Client, &'static Player, &'static Leveled)>;

fn announce(audience: &Audience, level: u8, send: impl Fn(&Client)) {
    for (client, player, reached) in audience {
        if player.character.state == SpawningState::Finished && reached.current_level() >= level {
            send(client);
        }
    }
}

pub(super) fn open_and_close(
    mut arena: ResMut<Arena>, settings: Res<GameConfig>, time: Res<Time>, audience: Audience, clients: Query<&Client>,
    clock: Option<Res<Clock>>,
) {
    let config = &settings.arena;
    let now = time.elapsed();
    let local = clock.map_or_else(|| schedule::now(), |clock| clock.0);
    let open = config.open_until(local).filter(|_| CONTESTS_OPEN);

    let survival = open.filter(|_| settings.systems.survival_arena).map(|end| survival_turn(local, end));
    if survival.map(|(kind, _)| kind) != arena.survival.map(|(kind, _)| kind) {
        if let Some((kind, _)) = arena.survival {
            announce(&audience, config.min_level, |client| client.send(SurvivalEvent::Closed { kind }));
            let (closed, kept) = std::mem::take(&mut arena.units).into_iter().partition(|unit| unit.game.wire().is_some());
            arena.units = kept;
            for (unit, player) in closed.iter().flat_map(|unit: &Unit| unit.members.iter().map(move |p| (unit, *p))) {
                if let (Ok(client), Some((kind, matching))) = (clients.get(player), unit.game.wire()) {
                    client.send(SurvivalReply::CalledOff { kind, matching, error: codes::ENTRY_CANCELLED });
                }
            }
        }
        if let Some((kind, _)) = survival {
            announce(&audience, config.min_level, |client| client.send(SurvivalEvent::Opened { kind }));
        }
    }
    arena.survival = survival;

    if !settings.systems.battle_arena {
        return;
    }
    let rules = RULE_SCORE;
    let Some(registration) = &mut arena.battle else {
        let length = Duration::from_secs(config.registration_minutes * 60);
        let fits = open.is_some_and(|end| local + Span::minutes(config.registration_minutes as i64) <= end);
        if fits && !arena.matches.iter().any(|m| m.game.wire().is_none()) {
            let kind = if arena.parties_next { ArenaType::Party } else { ArenaType::Random };
            arena.parties_next = !arena.parties_next;
            arena.battle = Some(Registration { kind, until: now + length, told: config.registration_minutes });
            let event = BattleArenaEvent::RegistrationOpen { kind, rules };
            announce(&audience, config.min_level, |client| client.send(event.clone()));
        }
        return;
    };
    let kind = registration.kind;
    let left = registration.until.saturating_sub(now);
    if !left.is_zero() {
        for (minutes, event) in [
            (5, BattleArenaEvent::FiveMinutesLeft { kind, rules }),
            (1, BattleArenaEvent::OneMinuteLeft { kind, rules }),
        ] {
            if registration.told > minutes && left <= Duration::from_secs(minutes * 60) {
                registration.told = minutes;
                announce(&audience, config.min_level, |client| client.send(event.clone()));
            }
        }
        return;
    }
    arena.battle = None;
    let event = BattleArenaEvent::RegistrationEnded { kind, rules };
    announce(&audience, config.min_level, |client| client.send(event.clone()));
    // Units leave the list in `world::run`, which knows the players.
}

/// A fixed local time for tests.
#[derive(Resource)]
pub(super) struct Clock(#[allow(dead_code)] pub NaiveDateTime);

#[derive(SystemParam)]
pub(super) struct Desk<'w, 's> {
    arena: ResMut<'w, Arena>,
    settings: Res<'w, GameConfig>,
    time: Res<'w, Time>,
    parties: Res<'w, Parties>,
    guests: Guests<'w, 's>,
    clients: Query<'w, 's, &'static Client>,
    positions: Query<'w, 's, &'static Position>,
    npcs: Query<'w, 's, (&'static GameEntity, &'static Position), With<NPC>>,
}

/// Why a registration was refused.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    Far,
    NoParty,
    NotLeader,
    Size,
    Member(Obstacle),
}

impl Desk<'_, '_> {
    fn at_manager(&self, player: Entity, manager: u32) -> bool {
        self.positions.get(player).is_ok_and(|here| {
            self.npcs.iter().any(|(npc, there)| {
                npc.ref_id == manager && here.position().distance2(there.position().0) < MAX_TARGET_DISTANCE
            })
        })
    }

    /// Everybody who enters together, or why nobody may.
    fn unit(&self, player: Entity, game: Game, manager: u32) -> Result<Unit, Refusal> {
        if !self.at_manager(player, manager) {
            return Err(Refusal::Far);
        }
        let members = if game.needs_party() {
            let (_, members, _) = self.parties.formed(player).ok_or(Refusal::NoParty)?;
            if members[0] != player {
                return Err(Refusal::NotLeader);
            }
            let room = game.map(game.wire().map_or(0, |(_, matching)| matching.into())).team_size;
            let least = if game.wire().is_none() { self.settings.arena.party_size } else { 1 };
            if members.len() < least || members.len() > room {
                return Err(Refusal::Size);
            }
            members.to_vec()
        } else {
            vec![player]
        };
        let mut levels = 0;
        for &member in &members {
            if self.arena.game_of(member).is_some() {
                return Err(Refusal::Member(Obstacle::Situation));
            }
            let level = self.guests.check(member, self.settings.arena.min_level).map_err(Refusal::Member)?;
            levels += u32::from(level);
        }
        Ok(Unit { game, members, levels, since: self.time.elapsed() })
    }

    /// Any member may take the whole registration back. A match that has been
    /// called, but not entered, goes on without this player.
    fn cancel(&mut self, player: Entity, survival: bool) -> Option<(Game, Vec<Entity>)> {
        let ours = |game: Game| game.wire().is_some() == survival;
        if let Some(index) =
            self.arena.units.iter().position(|unit| ours(unit.game) && unit.members.contains(&player))
        {
            let unit = self.arena.units.remove(index);
            return Some((unit.game, unit.members));
        }
        let called = |m: &&mut Match| ours(m.game) && m.is_called() && m.member(player).is_some();
        let found = self.arena.matches.iter_mut().find(called)?;
        found.drop_out(player, &mut Vec::new());
        Some((found.game, vec![player]))
    }

    fn tell(&self, players: &[Entity], send: impl Fn(&Client)) {
        self.clients.iter_many(players).for_each(send);
    }
}

pub(super) fn battle(mut requests: MessageReader<PlayerInputEvent<BattleArenaRequest>>, mut desk: Desk) {
    if !desk.settings.systems.battle_arena {
        return requests.clear();
    }
    for request in requests.read() {
        let player = request.player;
        let notice = |notice| BattleArenaEvent::Notice(notice);
        let (kind, rule) = match request.input {
            BattleArenaRequest::Register { kind, rule, .. } => (kind, rule),
            BattleArenaRequest::Cancel => {
                match desk.cancel(player, false) {
                    Some((Game::Battle(kind), members)) => {
                        let action = BattleArenaNotice::CANCELLED;
                        desk.tell(&members, |c| c.send(notice(BattleArenaNotice::Registration { action, kind })));
                    },
                    _ => desk.tell(&[player], |c| c.send(notice(BattleArenaNotice::NotRegistered))),
                }
                continue;
            },
        };
        let Some(open) = desk.arena.battle.as_ref().map(|registration| registration.kind) else {
            desk.tell(&[player], |c| c.send(notice(BattleArenaNotice::Closed)));
            continue;
        };
        let answer = if let Some(Game::Battle(kind)) = desk.arena.game_of(player) {
            Err(BattleArenaNotice::AlreadyRegistered { kind })
        } else if kind != open as u8 || rule != REGISTER_SCORE {
            Err(BattleArenaNotice::Closed)
        } else {
            desk.unit(player, Game::Battle(open), BATTLE_MANAGER).map_err(|refusal| match refusal {
                Refusal::Far => BattleArenaNotice::Situation,
                Refusal::NoParty | Refusal::NotLeader => BattleArenaNotice::Party,
                Refusal::Size => BattleArenaNotice::TooFewPlayers { kind: open },
                Refusal::Member(Obstacle::Level) => BattleArenaNotice::Level,
                Refusal::Member(Obstacle::JobOutfit) => BattleArenaNotice::JobOutfit,
                Refusal::Member(_) => BattleArenaNotice::Situation,
            })
        };
        match answer {
            Ok(unit) => {
                let action = BattleArenaNotice::REGISTERED;
                let text = BattleArenaNotice::Registration { action, kind: open };
                desk.tell(&unit.members, |c| c.send(notice(text.clone())));
                desk.arena.units.push(unit);
            },
            Err(text) => desk.tell(&[player], |c| c.send(notice(text.clone()))),
        }
    }
}

fn survival_error(refusal: Refusal) -> u16 {
    match refusal {
        Refusal::NoParty => codes::NO_PARTY,
        Refusal::NotLeader => codes::NEED_LEADER,
        Refusal::Size => codes::PARTY_SIZE,
        Refusal::Member(Obstacle::Level) => codes::LEVEL,
        Refusal::Member(Obstacle::Dead) => codes::DEAD,
        Refusal::Member(Obstacle::JobOutfit) => codes::JOB_OUTFIT,
        Refusal::Member(Obstacle::Riding) => codes::RIDING,
        Refusal::Member(Obstacle::Trading) => codes::TRADING,
        Refusal::Far | Refusal::Member(Obstacle::Situation) => codes::SITUATION,
    }
}

pub(super) fn survival(mut requests: MessageReader<PlayerInputEvent<SurvivalRequest>>, mut desk: Desk) {
    if !desk.settings.systems.survival_arena {
        return requests.clear();
    }
    for request in requests.read() {
        let player = request.player;
        let SurvivalRequest { action, kind, matching } = request.input;
        match action {
            SurvivalRequest::CANCEL => match desk.cancel(player, true) {
                Some((game, members)) => {
                    let (kind, matching) = game.wire().unwrap_or((kind, matching));
                    let reply = SurvivalReply::Cancel(CancelResult::Success { kind, matching });
                    desk.tell(&members, |c| c.send(reply));
                },
                None => {
                    let error = codes::SITUATION;
                    desk.tell(&[player], |c| c.send(SurvivalReply::Cancel(CancelResult::Failure { error })));
                },
            },
            SurvivalRequest::JOIN => {
                let loaded = desk.arena.missing.survival.get(usize::from(matching)) == Some(&false);
                let open = loaded && desk.arena.survival.is_some_and(|(open, _)| open == kind);
                let result = match Game::survival(kind, matching) {
                    Some(game) if open => desk.unit(player, game, SURVIVAL_MANAGER).map_err(survival_error),
                    _ => Err(codes::NOT_OPEN),
                };
                match result {
                    Ok(unit) => {
                        // Every client needs this reply, not only the leader's. It alone
                        // sets the kind by which the later messages are read.
                        let members = unit.members.clone();
                        desk.arena.units.push(unit);
                        let waiting = desk.arena.waiting_for(kind, matching);
                        let joined = JoinResult::Success { kind, matching, running: 1, waiting };
                        desk.tell(&members, |c| c.send(SurvivalReply::Join(joined)));
                    },
                    Err(error) => {
                        desk.tell(&[player], |c| c.send(SurvivalReply::Join(JoinResult::Failure { error })));
                    },
                }
            },
            // Action 4 of menu entry 0x61 has an unknown purpose.
            _ => {},
        }
    }
}

pub(super) fn rankings(
    mut requests: MessageReader<PlayerInputEvent<RankingRequest>>, settings: Res<GameConfig>,
    players: Query<(&Client, &Player)>, tasks: Res<TaskCreator>, pool: Res<DbPool>,
    mut results: ResMut<records::Results>,
) {
    if !settings.systems.survival_arena {
        return requests.clear();
    }
    for request in requests.read() {
        let Ok((client, player)) = players.get(request.player) else { continue };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        match request.input {
            RankingRequest::Current { kind: kind @ (PARTY | SOLO) } if !results.asks(request.player) => {
                let work = records::ranking((**pool).clone(), player.character.id as i32, kind);
                results.rankings.push((request.player, kind, tasks.create_task(work)));
            },
            RankingRequest::Season { season, kind: kind @ (PARTY | SOLO) } => {
                client.send(records::no_season(season, kind));
            },
            _ => {},
        }
    }
}

/// A party registration belongs to the leader who made it. Whoever has left
/// that party since is not taken along and has no say in it.
pub(super) fn recheck_parties(mut arena: ResMut<Arena>, parties: Res<Parties>, clients: Query<&Client>) {
    for unit in arena.units.iter_mut().filter(|unit| unit.game.needs_party()) {
        let party = parties.members(unit.members[0]).unwrap_or_default();
        let (stay, gone) = std::mem::take(&mut unit.members).into_iter().partition(|player| party.contains(player));
        unit.members = stay;
        let gone: Vec<Entity> = gone;
        gone.into_iter().for_each(|player| call_off(&clients, player, unit.game));
    }
    arena.units.retain(|unit| !unit.members.is_empty());
}

/// Turn the waiting list into matches.
pub(super) fn matchmaking(arena: &mut Arena, settings: &GameConfig, now: Duration, guests: &Guests, acts: &mut Vec<super::matches::Act>) {
    use super::matches::Act;
    for unit in &mut arena.units {
        unit.members.retain(|&player| guests.exists(player));
    }
    arena.units.retain(|unit| !unit.members.is_empty());
    let mut lineups = Vec::new();
    if arena.battle.is_none() && arena.units.iter().any(|unit| unit.game.wire().is_none()) {
        let free = [0, 1, 2].map(|size| !arena.missing.battle[size] && !arena.matches.iter().any(|m| m.game.wire().is_none() && m.size == size));
        lineups = teams::battles(&arena.units, free);
    }
    if let Some((kind, _)) = arena.survival {
        let patience = Duration::from_secs(settings.arena.fill_seconds);
        for game in (0..3).filter_map(|matching| Game::survival(kind, matching)) {
            let busy = arena.matches.iter().any(|m| m.game.same_map(m.size, game, game.wire().map_or(0, |w| w.1.into())));
            if !busy {
                lineups.extend(teams::survival(&arena.units, game, now, patience));
            }
        }
    }
    let mut taken = Vec::new();
    for lineup in lineups {
        let index = lineup.teams[0][0];
        let game = arena.units[index].game;
        let minutes = if game.wire().is_none() { settings.arena.battle_minutes } else { settings.arena.round_minutes };
        taken.extend(lineup.teams.iter().flatten().copied());
        let members = lineup.teams.map(|units| {
            units.iter().flat_map(|&unit| &arena.units[unit].members).filter_map(|&p| guests.member(p)).collect()
        });
        arena.last_match += 1;
        let fight = Duration::from_secs(minutes.max(1) * 60);
        arena.matches.push(Match::new(arena.last_match, game, lineup.size, members, fight, now, acts));
    }
    let mut index = 0;
    let open = arena.battle.is_some();
    arena.units.retain(|unit| {
        index += 1;
        if taken.contains(&(index - 1)) {
            return false;
        }
        if let (Game::Battle(kind), false) = (unit.game, open) {
            let text = BattleArenaEvent::Notice(BattleArenaNotice::TooFewPlayers { kind });
            acts.extend(unit.members.iter().map(|&player| Act::Battle(player, text.clone())));
            return false;
        }
        true
    });
}
