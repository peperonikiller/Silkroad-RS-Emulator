//! Opening times, registration and ranking requests.
use super::matches::Match;
use super::scheduler::{self, KINDS};
use super::teams::{self, Game, Rule, Unit};
use super::world::{call_off, Guests, Obstacle};
use super::{records, Arena, Capture, Registration, BATTLE_MANAGER, CONTESTS_OPEN, SO_OK, SURVIVAL_MANAGER};
use crate::chat::guild::{Directory, Queue};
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
use chrono::{Duration as Span, NaiveDateTime};
use silkroad_game_base::SpawningState;
use silkroad_protocol::battle_arena::{
    ArenaType, BattleArenaEvent, BattleArenaNotice, BattleArenaRequest,
};
use silkroad_protocol::capture_flag::{FlagEvent, FlagNotice, FlagRegistration};
use silkroad_protocol::survival_arena::{
    codes, CancelResult, JoinResult, RankingRequest, SurvivalEvent, SurvivalInProgress, SurvivalReply, SurvivalRequest, PARTY,
    SOLO,
};
use std::time::Duration;

/// The client offers one kind at a time, so they take turns by the hour,
/// counted back from the end. Parties have the last hour.
pub(super) fn survival_turn(now: NaiveDateTime, end: NaiveDateTime) -> (u8, NaiveDateTime) {
    let hours = ((end - now).num_seconds() - 1).max(0) / 3600;
    (if hours % 2 == 0 { PARTY } else { SOLO }, end - Span::hours(hours))
}

/// "Up to 16 members", a text of the client.
const GUILD_LIMIT: usize = 16;

/// Everybody who can see the messages of the arenas.
type Audience<'w, 's> = Query<'w, 's, (&'static Client, &'static Player, &'static Leveled)>;

fn announce(audience: &Audience, level: u8, send: impl Fn(&Client)) {
    for (client, player, reached) in audience {
        if player.character.state == SpawningState::Finished && reached.current_level() >= level {
            send(client);
        }
    }
}

/// The player has been in the world since signing in. A trip keeps it.
#[derive(Component)]
pub(super) struct Arrived;

/// Whoever signs in while the survival arena is open missed its announcement.
/// Runs before [`open_and_close`], so that nobody hears of an opening twice.
pub(super) fn tell_newcomers(
    mut commands: Commands, arena: Res<Arena>, settings: Res<GameConfig>, clock: Option<Res<Clock>>,
    newcomers: Query<(Entity, &Client, &Player, &Leveled), Without<Arrived>>,
) {
    let local = clock.map_or_else(|| schedule::now(), |clock| clock.0);
    let open = arena.survival.filter(|(_, end)| local < *end).map(|(kind, _)| (kind, arena.survival_level(kind, &settings)));
    for (entity, client, player, reached) in &newcomers {
        if player.character.state != SpawningState::Finished {
            continue;
        }
        commands.entity(entity).insert(Arrived);
        if let Some((kind, _)) = open.filter(|(_, level)| reached.current_level() >= *level) {
            client.send(SurvivalInProgress { kind });
        }
    }
}

impl Arena {
    fn survival_level(&self, kind: u8, settings: &GameConfig) -> u8 {
        self.control.live[if kind == SOLO { 6 } else { 7 }].custom().map_or(settings.arena.min_level, |p| p.level)
    }
}

/// Registration for "Capture the Flag" lasts as long as a window of its schedule.
fn open_and_close_capture(arena: &mut Arena, settings: &GameConfig, local: NaiveDateTime, audience: &Audience) {
    let config = &settings.capture_the_flag;
    let wanted = CONTESTS_OPEN && settings.systems.capture_the_flag && !arena.missing.capture;
    let profile = arena.control.live[5];
    let planned = if profile.inherited() {
        config.schedule.current(local).map(|w| w.end)
    } else {
        arena.control.opening(5..6, local).map(|(_, end)| end)
    };
    let end = arena.capture.as_ref().map(|c| c.end).or(planned);
    let Some(end) = end.filter(|end| wanted && local < *end) else {
        // `matchmaking` forms the teams once this is gone.
        arena.capture = None;
        return;
    };
    let current = arena.capture.get_or_insert(Capture { end, told: u8::MAX });
    current.end = end;
    let left = (end - local).num_seconds();
    for (minutes, event) in
        [(10, FlagEvent::TenMinutesLeft), (5, FlagEvent::FiveMinutesLeft), (1, FlagEvent::OneMinuteLeft)]
    {
        if current.told <= minutes || left > i64::from(minutes) * 60 {
            continue;
        }
        current.told = minutes;
        // Not when the server starts in the middle of a window.
        if left > (i64::from(minutes) - 1) * 60 {
            announce(
                audience,
                profile.custom().map_or(config.min_level, |p| p.level),
                |client| client.send(event.clone()),
            );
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
    let keep = (
        arena.battle.is_some(),
        arena.capture.is_some(),
        arena.survival.is_some_and(|(_, end)| local < end),
    );
    arena.control.sync(keep.0, keep.1, keep.2);
    open_and_close_capture(&mut arena, &settings, local, &audience);

    let custom = arena.control.survival(local);
    let stock = open
        .map(|end| survival_turn(local, end))
        .filter(|(k, _)| arena.control.live[if *k == SOLO { 6 } else { 7 }].inherited());
    let survival = if !CONTESTS_OPEN || !settings.systems.survival_arena {
        None
    } else if keep.2 && arena.control.survival_custom {
        arena.survival
    } else {
        custom.or(stock)
    };
    arena.control.survival_custom = custom.is_some();
    if survival.map(|(kind, _)| kind) != arena.survival.map(|(kind, _)| kind)
        || arena.survival.is_some_and(|(_, end)| local >= end)
    {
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
            announce(&audience, arena.survival_level(kind, &settings), |client| {
                client.send(SurvivalEvent::Opened { kind })
            });
        }
    }
    arena.survival = survival;

    if !settings.systems.battle_arena {
        return;
    }
    // Custom slots take precedence. Keep the advertised closing time on a mid-window start.
    if arena.battle.is_none() && CONTESTS_OPEN {
        if let Some((i, end)) = arena.control.opening(0..5, local) {
            if arena.matches.iter().any(|m| m.game.is_battle())
                || (i >= 3 && !settings.systems.jobs)
                || (i == 4 && arena.missing.styria)
            {
                return;
            }
            let kind = KINDS[i];
            let seconds = (end - local).num_seconds().max(1) as u64;
            arena.battle = Some(Registration {
                kind,
                until: now + Duration::from_secs(seconds),
                told: seconds.div_ceil(60),
            });
            let rules = arena.rules();
            if rules == 0 {
                arena.battle = None;
                return;
            }
            announce(&audience, arena.control.live[i].level, |client| {
                client.send(BattleArenaEvent::RegistrationOpen { kind, rules })
            });
            return;
        }
    }
    // A separate window reserves the manager. Never turn ordinary job registrations into Styria.
    if arena.battle.is_none()
        && arena.control.live[4].inherited()
        && CONTESTS_OPEN
        && settings.systems.jobs
        && !arena.missing.styria
        && !arena.matches.iter().any(|m| m.game.is_battle())
    {
        if let Some(window) = config.styria.current(local) {
            let remaining = (window.end - local).num_seconds().clamp(1, 3600) as u64;
            let kind = ArenaType::Styria;
            arena.battle = Some(Registration { kind, until: now + Duration::from_secs(remaining), told: remaining.div_ceil(60) });
            announce(&audience, 70, |client| client.send(BattleArenaEvent::RegistrationOpen { kind, rules: Rule::Styria.mask() }));
            return;
        }
    }
    let rules = arena.rules();
    let notice_level = arena.battle.as_ref().map_or(config.min_level, |reg| {
        arena.control.live[scheduler::battle(reg.kind)].custom().map_or(
            if reg.kind == ArenaType::Styria {
                70
            } else {
                config.min_level
            },
            |p| p.level,
        )
    });
    let Some(registration) = &mut arena.battle else {
        let length = Duration::from_secs(config.registration_minutes * 60);
        let fits = open.is_some_and(|end| local + Span::minutes(config.registration_minutes as i64) <= end);
        if fits && rules != 0 && !arena.matches.iter().any(|m| m.game.is_battle()) {
            // Do not start an inherited battle just before a scheduled desk reservation.
            let reserved = config
                .registration_minutes
                .saturating_add(config.battle_minutes)
                .saturating_add(2)
                .min(1440);
            if arena.control.live[..5].iter().any(|p| p.custom().is_some())
                && (1..reserved).any(|m| arena.control.opening(0..5, local + Span::minutes(m as i64)).is_some())
            {
                return;
            }
            let turns: Vec<_> = config
                .teams
                .iter()
                .map(|teams| teams.kind())
                .filter(|k| arena.control.live[scheduler::battle(*k)].inherited())
                .collect();
            // Without outfits nobody can come for a job.
            let possible = |kind: &ArenaType| *kind != ArenaType::Job || settings.systems.jobs;
            let Some(index) = (0..turns.len()).map(|step| (arena.turn + step) % turns.len()).find(|&i| possible(&turns[i]))
            else {
                return;
            };
            let kind = turns[index];
            arena.turn = index + 1;
            arena.battle = Some(Registration { kind, until: now + length, told: config.registration_minutes });
            let event = BattleArenaEvent::RegistrationOpen { kind, rules };
            announce(&audience, notice_level, |client| client.send(event.clone()));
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
                announce(&audience, notice_level, |client| client.send(event.clone()));
            }
        }
        return;
    }
    arena.battle = None;
    let event = BattleArenaEvent::RegistrationEnded { kind, rules };
    announce(&audience, notice_level, |client| client.send(event.clone()));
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
    guilds: Option<Res<'w, Directory>>,
    ranks: Option<Res<'w, Queue>>,
    people: Query<'w, 's, (Entity, &'static Player)>,
}

/// Why a registration was refused.
#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    Far,
    NoParty,
    NotLeader,
    NoGuild,
    NotMaster,
    Size,
    Member(Obstacle),
}

impl Desk<'_, '_> {
    fn at_manager(&self, player: Entity, managers: &[u32]) -> bool {
        self.positions.get(player).is_ok_and(|here| {
            self.npcs.iter().any(|(npc, there)| {
                managers.contains(&npc.ref_id) && here.gap_to(there) < MAX_TARGET_DISTANCE
            })
        })
    }

    /// The guild and the members that its master has chosen (74D3), the master
    /// first. An ID that is not online in the guild is left out.
    fn guild_team(&self, master: Entity, game: Game, chosen: &[u32]) -> Result<(u32, Vec<Entity>), Refusal> {
        let guilds = self.guilds.as_ref().ok_or(Refusal::NoGuild)?;
        let guild = guilds.0.get(&master).ok_or(Refusal::NoGuild)?.0;
        if !self.ranks.as_ref().is_some_and(|ranks| ranks.is_master(master)) {
            return Err(Refusal::NotMaster);
        }
        let mut members = vec![master];
        members.extend(self.people.iter().filter_map(|(entity, player)| {
            let mate = entity != master && guilds.0.get(&entity).is_some_and(|own| own.0 == guild);
            (mate && chosen.contains(&player.character.id)).then_some(entity)
        }));
        let sizes = (0..3)
            .filter(|&size| !self.arena.missing.battle(game, size))
            .map(|size| game.map(size).team_size);
        let policy = self.arena.control.get(game);
        let most = sizes.max().unwrap_or(0).min(policy.map_or(GUILD_LIMIT, |p| p.max));
        if members.len() < policy.map_or(self.settings.arena.guild_size, |p| p.group) || members.len() > most {
            return Err(Refusal::Size);
        }
        Ok((guild, members))
    }

    /// Everybody who enters together, or why nobody may.
    fn unit(&self, player: Entity, game: Game, managers: &[u32], chosen: &[u32]) -> Result<Unit, Refusal> {
        if !self.at_manager(player, managers) {
            return Err(Refusal::Far);
        }
        if game == Game::STYRIA && (self.parties.formed(player).is_some() || !chosen.is_empty()) {
            return Err(Refusal::NoParty);
        }
        let policy = self.arena.control.get(game);
        if let Some(p) = policy {
            let size = game.wire().map_or(2, |(_, s)| usize::from(s));
            let room = if game.is_solo() {
                game.map(size).solo_size()
            } else {
                game.map(size).team_size
            };
            if room < p.min || (game.is_solo() && p.max < 2 * game.target()) {
                return Err(Refusal::Size);
            }
        }
        let mut guild = None;
        let members = if let Game::Battle(ArenaType::Guild, _) = game {
            let (id, members) = self.guild_team(player, game, chosen)?;
            guild = Some(id);
            members
        } else if game.needs_party() {
            let (_, members, _) = self.parties.formed(player).ok_or(Refusal::NoParty)?;
            if members[0] != player {
                return Err(Refusal::NotLeader);
            }
            let room = game
                .map(game.wire().map_or(0, |(_, matching)| matching.into()))
                .team_size;
            let least = if game.wire().is_none() {
                self.settings.arena.party_size
            } else {
                1
            };
            let (least, room) = policy.map_or((least, room), |p| (p.group, room.min(p.max)));
            if members.len() < least || members.len() > room {
                return Err(Refusal::Size);
            }
            members.to_vec()
        } else {
            vec![player]
        };
        let (mut levels, mut side) = (0, None);
        for &member in &members {
            if self.arena.game_of(member).is_some() {
                return Err(Refusal::Member(Obstacle::Situation));
            }
            let guest = self
                .guests
                .check(
                    member,
                    game,
                    policy.map_or_else(|| super::world::min_level(game, &self.settings), |p| p.level),
                )
                .map_err(Refusal::Member)?;
            levels += u32::from(guest.level);
            side = guest.side;
        }
        if game == Game::STYRIA
            && self
                .arena
                .units
                .iter()
                .filter(|u| u.game == game && u.side == side)
                .count()
                >= policy.map_or(100, |p| p.max)
        {
            return Err(Refusal::Member(Obstacle::Situation));
        }
        Ok(Unit { game, members, levels, since: self.time.elapsed(), side, guild })
    }

    /// Any member may take the whole registration back. A match that has been
    /// called, but not entered, goes on without this player.
    fn cancel(&mut self, player: Entity, ours: impl Fn(Game) -> bool) -> Option<(Game, Vec<Entity>)> {
        if let Some(index) =
            self.arena.units.iter().position(|unit| ours(unit.game) && unit.members.contains(&player))
        {
            let unit = self.arena.units.remove(index);
            return Some((unit.game, unit.members));
        }
        let called = |m: &&mut Match| ours(m.game) && m.is_called() && m.member(player).is_some();
        let found = self.arena.matches.iter_mut().find(called)?;
        found.drop_out(player, self.time.elapsed(), &mut Vec::new());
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
        let (kind, rule, chosen) = match &request.input {
            BattleArenaRequest::Register { kind, rule, members } => (*kind, Rule::of(*rule), members),
            BattleArenaRequest::Cancel => {
                match desk.cancel(player, Game::is_battle) {
                    Some((Game::Battle(kind, _), members)) => {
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
        let offered = rule.filter(|rule| kind == open as u8 && desk.arena.rules() & rule.mask() != 0);
        let answer = if let Some(Game::Battle(kind, _)) = desk.arena.game_of(player) {
            Err(BattleArenaNotice::AlreadyRegistered { kind })
        } else if let Some(rule) = offered {
            desk.unit(player, Game::Battle(open, rule), &[BATTLE_MANAGER], chosen).map_err(|refusal| match refusal {
                Refusal::Far => BattleArenaNotice::Situation,
                Refusal::NoParty | Refusal::NotLeader => BattleArenaNotice::Party,
                Refusal::NoGuild => BattleArenaNotice::NoGuild,
                Refusal::NotMaster | Refusal::Member(Obstacle::NoOutfit) => BattleArenaNotice::Conditions,
                Refusal::Size => BattleArenaNotice::TooFewPlayers { kind: open },
                Refusal::Member(Obstacle::Level) => BattleArenaNotice::Level,
                Refusal::Member(Obstacle::JobOutfit) => BattleArenaNotice::JobOutfit,
                Refusal::Member(_) => BattleArenaNotice::Situation,
            })
        } else {
            Err(BattleArenaNotice::Closed)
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

/// "Capture the Flag". The same request registers and takes it back.
pub(super) fn capture(mut requests: MessageReader<PlayerInputEvent<FlagRegistration>>, mut desk: Desk) {
    if !desk.settings.systems.capture_the_flag {
        return requests.clear();
    }
    for request in requests.read() {
        let player = request.player;
        let text = if desk.cancel(player, |game| game == Game::Capture).is_some() {
            FlagNotice::Registration
        } else if desk.arena.capture.is_none() {
            FlagNotice::Closed
        } else {
            match desk.unit(player, Game::Capture, &SO_OK, &[]) {
                Ok(unit) => {
                    desk.arena.units.push(unit);
                    FlagNotice::Registration
                },
                Err(Refusal::Member(Obstacle::Level)) => FlagNotice::Level,
                Err(_) => FlagNotice::Situation,
            }
        };
        desk.tell(&[player], |c| c.send(FlagEvent::Notice(text.clone())));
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
        Refusal::Far
        | Refusal::NoGuild
        | Refusal::NotMaster
        | Refusal::Member(Obstacle::Situation | Obstacle::NoOutfit) => codes::SITUATION,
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
            SurvivalRequest::CANCEL => match desk.cancel(player, |game| game.wire().is_some()) {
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
                    Some(game) if open => desk.unit(player, game, &[SURVIVAL_MANAGER], &[]).map_err(survival_error),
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
/// The same holds for a guild and its master.
pub(super) fn recheck_parties(
    mut arena: ResMut<Arena>, parties: Res<Parties>, guilds: Option<Res<Directory>>, clients: Query<&Client>,
) {
    let of = |player: &Entity| guilds.as_ref().and_then(|guilds| guilds.0.get(player)).map(|guild| guild.0);
    arena.units.retain(|unit| {
        let removed = unit.game == Game::STYRIA && parties.formed(unit.members[0]).is_some();
        if removed { call_off(&clients, unit.members[0], unit.game); }
        !removed
    });
    for unit in arena.units.iter_mut().filter(|unit| unit.guild.is_some()) {
        let guild = unit.guild;
        let left = |player: &Entity| of(player) != guild;
        let gone: Vec<Entity> = unit.members.iter().copied().filter(left).collect();
        unit.members.retain(|player| !left(player));
        gone.into_iter().for_each(|player| call_off(&clients, player, unit.game));
    }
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
    if arena.battle.is_none() {
        if !arena.missing.styria && !arena.matches.iter().any(|m| m.game == Game::STYRIA) {
            let (min, max, level) = arena
                .control
                .get(Game::STYRIA)
                .map_or((10, 100, 70), |p| (p.min, p.max, p.level));
            let teams = [0, 1].map(|side| {
                arena
                    .units
                    .iter()
                    .enumerate()
                    .filter(|(_, unit)| {
                        unit.game == Game::STYRIA
                            && unit.side == Some(side)
                            && guests
                                .check(unit.members[0], unit.game, level)
                                .is_ok_and(|fit| fit.side == Some(side))
                    })
                    .map(|(index, _)| index)
                    .take(max)
                    .collect::<Vec<_>>()
            });
            if teams.iter().all(|t| t.len() >= min) {
                lineups.push(teams::Lineup { size: 0, teams });
            }
        }
        for rule in Rule::ALL {
            let any = Game::Battle(ArenaType::Random, rule);
            let busy = |size| arena.matches.iter().any(|m| m.game.same_map(m.size, any, size));
            let free = [0, 1, 2].map(|size| !arena.missing.battle(any, size) && !busy(size));
            let (min, max) = arena
                .units
                .iter()
                .find(|u| matches!(u.game,Game::Battle(_,r) if r==rule))
                .and_then(|u| arena.control.get(u.game))
                .map_or((1, usize::MAX), |p| (p.min, p.max));
            lineups.extend(teams::limited_battles(&arena.units, rule, free, min, max));
        }
    }
    if arena.capture.is_none() && !arena.matches.iter().any(|m| m.game == Game::Capture) {
        let players = arena.units.iter().filter(|unit| unit.game == Game::Capture).count();
        let (min, max) = arena
            .control
            .get(Game::Capture)
            .map_or((settings.capture_the_flag.min_players, 8), |p| (2 * p.min, p.max));
        if players >= min {
            lineups.extend(teams::limited_capture(&arena.units, max));
        }
    }
    if let Some((kind, _)) = arena.survival {
        let patience = Duration::from_secs(settings.arena.fill_seconds);
        for game in (0..3).filter_map(|matching| Game::survival(kind, matching)) {
            let busy = arena.matches.iter().any(|m| m.game.same_map(m.size, game, game.wire().map_or(0, |w| w.1.into())));
            if !busy {
                let (least, most, delay) = arena.control.get(game).map_or((1, usize::MAX, patience), |p| {
                    (p.min, p.max, Duration::from_secs(p.wait.into()))
                });
                lineups.extend(teams::limited_survival(&arena.units, game, now, delay, least, most));
            }
        }
    }
    let mut taken = Vec::new();
    for lineup in lineups {
        let index = lineup.teams[0][0];
        let game = arena.units[index].game;
        let minutes = match game {
            Game::STYRIA => 20,
            Game::Battle(..) => settings.arena.battle_minutes,
            Game::Capture => settings.capture_the_flag.match_minutes,
            Game::Party(_) | Game::Solo(_) => settings.arena.round_minutes,
        };
        let playing: Vec<_> = lineup.teams.iter().flatten().map(|&unit| &arena.units[unit]).collect();
        let level = playing.iter().map(|unit| unit.levels).sum::<u32>()
            / playing.iter().map(|unit| unit.members.len() as u32).sum::<u32>().max(1);
        taken.extend(lineup.teams.iter().flatten().copied());
        let members = lineup.teams.map(|units| {
            units.iter().flat_map(|&unit| &arena.units[unit].members).filter_map(|&p| guests.member(p)).collect()
        });
        arena.last_match += 1;
        let policy = arena.control.get(game);
        let fight = Duration::from_secs(policy.map_or(minutes.max(1), |p| p.minutes.into()) * 60);
        let mut current = Match::new(arena.last_match, game, lineup.size, members, fight, now, acts).at_level(level);
        current.policy = policy;
        arena.matches.push(current);
    }
    let mut index = 0;
    let (open, event_open) = (arena.battle.is_some(), arena.capture.is_some());
    arena.units.retain(|unit| {
        index += 1;
        if taken.contains(&(index - 1)) {
            return false;
        }
        if unit.game == Game::Capture && !event_open {
            let text = FlagEvent::Notice(FlagNotice::TooFewPlayers);
            acts.extend(unit.members.iter().map(|&player| Act::Capture(player, text.clone())));
            return false;
        }
        if let (Game::Battle(kind, _), false) = (unit.game, open) {
            let text = BattleArenaEvent::Notice(BattleArenaNotice::TooFewPlayers { kind });
            acts.extend(unit.members.iter().map(|&player| Act::Battle(player, text.clone())));
            return false;
        }
        true
    });
}
