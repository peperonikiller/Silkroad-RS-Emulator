//! One match from the call to the way home. It knows no world: it answers
//! events with [`Act`]s, and `world.rs` carries them out.
use super::flag::{Flag, News, Thing};
use super::maps::Spot;
use super::teams::{Game, Rule};
use crate::comp::pos::Position;
use bevy::prelude::Entity;
use silkroad_definitions::Region;
use silkroad_protocol::battle_arena::{BattleArenaEvent, BattleArenaNotice, BattleResult, RankRow, RANK_ROWS};
use silkroad_protocol::capture_flag::{FlagEvent, FlagNotice};
use silkroad_protocol::survival_arena::{FightStart, Standing, SurvivalEvent};
use std::time::Duration;

/// The client announces both teleports with these seconds.
pub(super) const CALL: Duration = Duration::from_secs(10);
/// Fixed by the timer that the client starts in the safe place.
pub(super) const WAITING: Duration = Duration::from_secs(60);
/// Local choice. Time to read the result, and the pause between two rounds.
pub(super) const RESULT: Duration = Duration::from_secs(10);
/// Local choice. Dead players of the battle arena return to their start.
pub(super) const REVIVAL: Duration = Duration::from_secs(10);
/// `MSG_ARENA_JOIN_WINDOW_DESCRIPTION_SCORE` of the client.
const KILL_POINTS: u32 = 6;
/// `MSG_ARENA_JOIN_WINDOW_DESCRIPTION_FLAG` of the client.
const FLAG_KILL_POINTS: u32 = 1;
const FLAG_POINTS: u32 = 1000;
/// "Capture the Flag": back in the camp after 30 seconds (announcement of
/// 2008) and home one minute after the result (`UIIT_MSG_FLAGWAR_GAME_WIN`).
pub(super) const CAMP: Duration = Duration::from_secs(30);
pub(super) const FAREWELL: Duration = Duration::from_secs(60);
/// The timer that the client starts for `FF 0E` (007695D0).
pub(super) const CAPTURE_TIMER: Duration = Duration::from_secs(20 * 60);
/// Local choice. Best of three between parties, a single one in a solo match.
const ROUNDS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Win,
    Draw,
    Loss,
}

impl Outcome {
    pub(super) fn survival(self) -> u8 {
        match self {
            Self::Win => 0,
            Self::Draw => 1,
            Self::Loss => 2,
        }
    }

    pub(super) fn battle(self) -> BattleResult {
        match self {
            Self::Win => BattleResult::Win,
            Self::Draw => BattleResult::Draw,
            Self::Loss => BattleResult::Lose,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    Battle(Entity, BattleArenaEvent),
    Jar(Entity),
    Comeback(u64, usize),
    Survival(Entity, SurvivalEvent),
    Capture(Entity, FlagEvent),
    /// The monsters that guard the keys appear.
    Guards,
    /// Take the player to the arena. Who cannot go is dropped from the match.
    Enter { player: Entity, team: Option<usize>, place: usize },
    /// Bring the player back to the start, alive and with full HP and MP.
    Restart { player: Entity, team: Option<usize>, place: usize },
    /// The match cannot take place.
    CalledOff(Entity),
    Home(Entity),
    /// The match is over for this member. `rounds` and `place` are for the
    /// result window of the survival arena.
    Finished { member: Member, outcome: Outcome, rounds: [u8; 2], place: u8, quit: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Member {
    pub player: Entity,
    pub account: i32,
    pub character: u32,
    pub uid: u32,
    pub name: String,
    /// 0 red, 1 blue. Always 0 in a solo match.
    pub team: usize,
    pub place: usize,
    pub score: u32,
    pub alive: bool,
    /// Whether the client has loaded the arena.
    pub loaded: bool,
    revive_at: Option<Duration>,
}

impl Member {
    pub(super) fn new(player: Entity, account: i32, character: u32, uid: u32, name: String) -> Self {
        Self { player, account, character, uid, name, team: 0, place: 0, score: 0, alive: true, loaded: false, revive_at: None }
    }
}

/// Something that players can click on.
#[derive(Clone, Copy)]
pub(super) struct Object {
    pub thing: Thing,
    pub ref_id: u32,
    pub at: Place,
}

#[derive(Clone, Copy)]
pub(super) enum Place {
    /// Of the map.
    Fixed(Spot),
    /// Where somebody fell.
    Here(Position),
}

/// The looks of the objects in the 1.696 data. A pair is without and with the flag.
struct Models {
    poles: [[u32; 2]; 2],
    centre: [u32; 2],
    loose: u32,
}

/// `NPC_BATTLE_ARENA_FLAGWAR_*`
const ARENA_MODELS: Models = Models { poles: [[26785, 26786], [26783, 26784]], centre: [26787, 26788], loose: 26789 };
/// `NPC_EVENT_FLAGWAR_*`
const EVENT_MODELS: Models = Models { poles: [[24138, 24139], [24136, 24137]], centre: [24140, 24141], loose: 24142 };
/// Red first.
const DOORS: [u32; 2] = [24144, 24143];
const KEY: u32 = 24135;

/// What a match about a flag has beyond the others.
struct Field {
    flag: Flag,
    /// Whether the door of each team is open. Always, where there are none.
    open: [bool; 2],
    keys: [Option<Position>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Called,
    Waiting,
    Fighting,
    Pause,
    Result,
}

pub(super) struct Match {
    pub id: u64,
    pub game: Game,
    pub policy: Option<super::scheduler::Profile>,
    pub size: usize,
    pub members: Vec<Member>,
    /// Average of the players at the start.
    pub level: u32,
    stage: Stage,
    until: Duration,
    fight: Duration,
    round: u8,
    wins: [u8; 2],
    field: Option<Field>,
    pub(super) clash: Option<super::styria::Clash>,
}

impl Match {
    /// `fight` is the longest time of the match or, for the survival arena, of
    /// one round.
    pub(super) fn new(
        id: u64, game: Game, size: usize, teams: [Vec<Member>; 2], fight: Duration, now: Duration, acts: &mut Vec<Act>,
    ) -> Self {
        let mut members = Vec::new();
        for (team, list) in teams.into_iter().enumerate() {
            members.extend(list.into_iter().enumerate().map(|(place, member)| Member { team, place, ..member }));
        }
        for member in &members {
            acts.push(match game {
                Game::Battle(kind, _) => {
                    Act::Battle(member.player, BattleArenaEvent::Notice(BattleArenaNotice::MovingSoon { kind }))
                },
                // The client has no text for this.
                Game::Capture => continue,
                _ => Act::Survival(member.player, SurvivalEvent::MovingIn { seconds: CALL.as_secs() as u8 }),
            });
        }
        let field = game.has_flag().then(|| {
            let event = game == Game::Capture;
            Field { flag: Flag::new(event), open: [!event; 2], keys: [None; 2] }
        });
        Self {
            policy: None,
            clash: (game == Game::STYRIA).then(Default::default),
            id,
            game,
            size,
            members,
            level: 0,
            stage: Stage::Called,
            until: now + CALL,
            fight,
            round: 1,
            wins: [0; 2],
            field,
        }
    }

    pub(super) fn at_level(self, level: u32) -> Self {
        Self { level, ..self }
    }

    /// The side for `Contests`. In a solo match everybody is alone.
    pub(super) fn side(&self, member: &Member) -> u64 {
        if self.game.is_solo() { u64::from(member.character) } else { member.team as u64 }
    }

    /// Any place of its arena.
    pub(super) fn place(&self) -> Region {
        self.game.map(self.size).region()
    }

    pub(super) fn is_fighting(&self) -> bool {
        self.stage == Stage::Fighting
    }

    pub(super) fn member(&self, player: Entity) -> Option<&Member> {
        self.members.iter().find(|member| member.player == player)
    }

    fn team(&self, member: &Member) -> Option<usize> {
        (!self.game.is_solo()).then_some(member.team)
    }

    fn alive(&self, team: usize) -> usize {
        self.members.iter().filter(|member| member.alive && member.team == team).count()
    }

    fn left(&self, now: Duration) -> Duration {
        self.until.saturating_sub(now)
    }

    /// Red first.
    fn scores(&self) -> [u32; 2] {
        let departed = self.clash.as_ref().map_or([0; 2], |c| c.departed);
        [0, 1].map(|team| departed[team] + self.members.iter().filter(|member| member.team == team).map(|member| member.score).sum::<u32>())
    }

    pub(super) fn is_called(&self) -> bool {
        self.stage == Stage::Called
    }

    /// Whether anybody has an opponent left.
    fn has_opponents(&self) -> bool {
        if self.game.is_solo() {
            self.members.len() > self.game.target()
        } else {
            [0, 1].into_iter().all(|team| self.members.iter().any(|member| member.team == team))
        }
    }

    /// Returns false once the match is over and everybody is on the way home.
    pub(super) fn step(&mut self, now: Duration, acts: &mut Vec<Act>) -> bool {
        let due = now >= self.until;
        if (self.game == Game::STYRIA || self.policy.is_some())
            && self.round == 1
            && matches!(self.stage, Stage::Called | Stage::Waiting)
        {
            let counts = [0, 1].map(|side| {
                self.members
                    .iter()
                    .filter(|m| m.team == side && (self.stage != Stage::Waiting || !due || m.loaded))
                    .count()
            });
            let ready = if let Some(p) = self.policy {
                if self.game.is_solo() {
                    counts[0] >= p.min.max(2 * self.game.target())
                } else {
                    counts.iter().all(|n| (p.min..=p.max).contains(n))
                }
            } else {
                super::styria::enough(counts)
            };
            if !ready {
                for member in &self.members {
                    acts.push(Act::CalledOff(member.player));
                    if self.stage == Stage::Waiting { acts.push(Act::Home(member.player)); }
                }
                return false;
            }
        }
        match self.stage {
            Stage::Called | Stage::Waiting if !self.has_opponents() && self.round == 1 => {
                for member in &self.members {
                    acts.push(Act::CalledOff(member.player));
                    if self.stage == Stage::Waiting {
                        acts.push(Act::Home(member.player));
                    }
                }
                return false;
            },
            Stage::Called if due => {
                self.wait(now);
                for member in &self.members {
                    acts.push(Act::Enter { player: member.player, team: self.team(member), place: member.place });
                }
            },
            Stage::Waiting | Stage::Pause if !self.has_opponents() => self.finish(now, acts),
            Stage::Waiting if due => self.begin(now, acts),
            Stage::Fighting => self.fight(now, due, acts),
            Stage::Pause if due => {
                self.round += 1;
                self.wait(now);
                for member in &mut self.members {
                    (member.alive, member.loaded) = (true, false);
                }
                for member in &self.members {
                    acts.push(Act::Restart { player: member.player, team: self.team(member), place: member.place });
                }
            },
            Stage::Result if due => {
                acts.extend(self.members.iter().map(|member| Act::Home(member.player)));
                return false;
            },
            _ => {},
        }
        true
    }

    fn wait(&mut self, now: Duration) {
        (self.stage, self.until) = (Stage::Waiting, now + WAITING);
    }

    fn begin(&mut self, now: Duration, acts: &mut Vec<Act>) {
        (self.stage, self.until) = (Stage::Fighting, now + self.fight);
        if self.game == Game::Capture {
            acts.push(Act::Guards);
            self.tell_capture(FlagEvent::Started, acts);
        }
        for member in self.members.iter().filter(|member| member.loaded) {
            self.show_fight(member, now, acts);
        }
        self.show_standing(acts);
    }

    fn show_fight(&self, member: &Member, now: Duration, acts: &mut Vec<Act>) {
        let (player, left) = (member.player, self.left(now));
        let team = member.team as u8;
        let seconds = left.as_secs() as u32;
        acts.push(match self.game {
            Game::Battle(kind, _) => {
                let total_ms = self.fight.as_millis() as u32;
                let elapsed_ms = total_ms.saturating_sub(left.as_millis() as u32);
                Act::Battle(
                    player,
                    if elapsed_ms == 0 {
                        BattleArenaEvent::Started { total_ms, elapsed_ms }
                    } else {
                        BattleArenaEvent::Notice(BattleArenaNotice::State { total_ms, elapsed_ms, kind, team })
                    },
                )
            },
            Game::Party(_) => Act::Survival(player, SurvivalEvent::Fight(FightStart::Party { team, seconds })),
            Game::Solo(_) => Act::Survival(player, SurvivalEvent::Fight(FightStart::Solo { seconds })),
            Game::Capture => {
                let elapsed_ms = CAPTURE_TIMER.saturating_sub(left).as_millis() as u32;
                Act::Capture(player, FlagEvent::Notice(FlagNotice::Timer { elapsed_ms }))
            },
        });
    }

    fn show_standing(&self, acts: &mut Vec<Act>) {
        if self.game == Game::Capture {
            return;
        }
        if self.game.is_battle() {
            let [red, blue] = self.scores();
            let mut best: Vec<_> = self.members.iter().collect();
            best.sort_by_key(|member| std::cmp::Reverse(member.score));
            let rows: Vec<_> = best
                .into_iter()
                .take(RANK_ROWS)
                // This list alone counts red as 1.
                .map(|member| RankRow { team: u8::from(member.team == 0), name: member.name.clone(), score: member.score })
                .collect();
            let score = BattleArenaEvent::Notice(BattleArenaNotice::Score { blue, red, rows });
            acts.extend(self.loaded().map(|member| Act::Battle(member.player, score.clone())));
            return;
        }
        let survivors = [0, 1].map(|team| self.alive(team) as u8);
        let standing = if self.game.is_solo() {
            Standing::Solo { survivors: survivors[0] }
        } else {
            Standing::Party { round: self.round, wins: self.wins, survivors }
        };
        self.tell(SurvivalEvent::Standing(standing), acts);
    }

    fn loaded(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|member| member.loaded)
    }

    fn tell(&self, event: SurvivalEvent, acts: &mut Vec<Act>) {
        acts.extend(self.loaded().map(|member| Act::Survival(member.player, event.clone())));
    }

    fn tell_capture(&self, event: FlagEvent, acts: &mut Vec<Act>) {
        acts.extend(self.loaded().map(|member| Act::Capture(member.player, event.clone())));
    }

    /// After this time the dead return to their start. `None` where nobody does.
    fn revival(&self) -> Option<Duration> {
        match self.game {
            Game::Battle(..) => Some(REVIVAL),
            Game::Capture => Some(CAMP),
            _ => None,
        }
    }

    /// Everything that stands or lies in the arena now.
    pub(super) fn objects(&self) -> Vec<Object> {
        if let Some(clash) = &self.clash {
            return if self.is_fighting() { clash.objects() } else { Vec::new() };
        }
        let Some(field) = self.field.as_ref().filter(|_| self.stage != Stage::Called) else { return Vec::new() };
        let Some(places) = self.game.map(self.size).flag else { return Vec::new() };
        let event = self.game == Game::Capture;
        let models = if event { &EVENT_MODELS } else { &ARENA_MODELS };
        let fixed = |thing, ref_id, spot| Object { thing, ref_id, at: Place::Fixed(spot) };
        let mut objects =
            vec![fixed(Thing::Centre, models.centre[usize::from(field.flag.in_centre())], places.centre)];
        for team in [0, 1] {
            let planted = usize::from(field.flag.planted() == Some(team));
            objects.push(fixed(Thing::Pole(team), models.poles[team][planted], places.poles[team]));
            if let (Some(doors), false) = (places.doors, field.open[team]) {
                objects.push(fixed(Thing::Door(team), DOORS[team], doors[team]));
            }
            if let Some(at) = field.keys[team] {
                objects.push(Object { thing: Thing::Key(team), ref_id: KEY, at: Place::Here(at) });
            }
        }
        if let Some(at) = field.flag.lies_at() {
            objects.push(Object { thing: Thing::Loose, ref_id: models.loose, at: Place::Here(at) });
        }
        objects
    }

    /// Doors that nobody can pass now.
    pub(super) fn closed_doors(&self) -> impl Iterator<Item = Spot> + '_ {
        let doors = self.game.map(self.size).flag.and_then(|places| places.doors);
        let open = self.field.as_ref().map_or([true; 2], |field| field.open);
        doors.into_iter().flatten().zip(open).filter(|(_, open)| !open).map(|(door, _)| door)
    }

    pub(super) fn carrier(&self) -> Option<Entity> {
        self.field.as_ref().filter(|_| self.is_fighting())?.flag.carrier()
    }

    /// Where a member stands now.
    pub(super) fn track(&mut self, player: Entity, here: Position) {
        if let Some(clash) = &mut self.clash { clash.track(player, here); }
        if let Some(field) = &mut self.field {
            field.flag.track(player, here);
        }
    }

    /// A member beside this object has clicked on it.
    pub(super) fn click(&mut self, player: Entity, thing: Thing, here: Position, now: Duration, acts: &mut Vec<Act>) {
        let fighting = self.is_fighting();
        let Some(member) = self.members.iter().find(|member| member.player == player) else { return };
        if let (Some(clash), Thing::Treasure(id)) = (&mut self.clash, thing) {
            if fighting && member.alive && member.loaded && now < self.until && clash.open(id, player, here, now) {
                let opening = BattleArenaNotice::Opening { uid: member.uid };
                acts.push(Act::Battle(player, BattleArenaEvent::Notice(opening)));
            }
            return;
        }
        let Some(field) = self.field.as_mut().filter(|_| fighting && member.alive && member.loaded) else { return };
        match thing {
            Thing::Door(team) if !field.open[team] => {
                acts.push(Act::Capture(player, FlagEvent::Notice(FlagNotice::DoorLocked)));
            },
            Thing::Key(team) if team == member.team && field.keys[team].take().is_some() => {
                field.open[team] = true;
                let taken = FlagNotice::KeyTaken { player: member.uid, team: team as u8, name: member.name.clone() };
                let mates = self.members.iter().filter(|mate| mate.loaded && mate.team == team);
                acts.extend(mates.map(|mate| Act::Capture(mate.player, FlagEvent::Notice(taken.clone()))));
            },
            Thing::Door(_) | Thing::Key(_) => {},
            _ => {
                let news = field.flag.click(thing, player, member.team, here, now);
                self.tell_flag(news, acts);
            },
        }
    }

    /// A monster that guards the key of this team has died here. `drops` says
    /// whether it had the key.
    pub(super) fn guard_fell(&mut self, team: usize, drops: bool, here: Position) {
        if let Some(field) = self.field.as_mut().filter(|field| drops && !field.open[team]) {
            field.keys[team].get_or_insert(here);
        }
    }

    fn tell_flag(&mut self, news: Option<News>, acts: &mut Vec<Act>) {
        let Some(news) = news else { return };
        let capture = self.game == Game::Capture;
        let one = |player, battle, event| {
            if capture { Act::Capture(player, event) } else { Act::Battle(player, BattleArenaEvent::Notice(battle)) }
        };
        match news {
            News::Busy(player) => {
                let uid = self.member(player).map_or(0, |member| member.uid);
                acts.push(one(player, BattleArenaNotice::Busy, FlagEvent::Busy { player: uid }));
            },
            // The event has no words of its own for these.
            News::HasFlag(player) if !capture => acts.push(one(player, BattleArenaNotice::HasFlag, FlagEvent::HideTimer)),
            News::PlacingElsewhere(player) if !capture => {
                acts.push(one(player, BattleArenaNotice::PlacingElsewhere, FlagEvent::HideTimer));
            },
            News::HasFlag(_) | News::PlacingElsewhere(_) => {},
            News::TakingElsewhere(player) => {
                let event = FlagEvent::Notice(FlagNotice::TakenElsewhere);
                acts.push(one(player, BattleArenaNotice::TakingElsewhere, event));
            },
            News::Taken(player) => {
                let Some(taker) = self.member(player) else { return };
                acts.extend(self.loaded().map(|member| {
                    let name = taker.name.clone();
                    if member.team == taker.team {
                        let battle = BattleArenaNotice::FlagTaken { name: name.clone() };
                        one(member.player, battle, FlagEvent::Notice(FlagNotice::FlagTaken { name }))
                    } else {
                        one(member.player, BattleArenaNotice::FlagLost, FlagEvent::Notice(FlagNotice::FlagLost))
                    }
                }));
            },
            News::Dropped => {
                acts.extend(self.loaded().map(|member| {
                    one(member.player, BattleArenaNotice::FlagDropped, FlagEvent::Notice(FlagNotice::FlagDropped))
                }));
            },
            News::Planted(player) => {
                let Some(owner) = self.members.iter_mut().find(|member| member.player == player) else { return };
                let (team, name) = (owner.team as u8, owner.name.clone());
                if !capture {
                    owner.score += FLAG_POINTS;
                    let gained = BattleArenaNotice::PointsGained { points: FLAG_POINTS };
                    acts.push(Act::Battle(player, BattleArenaEvent::Notice(gained)));
                }
                acts.extend(self.loaded().map(|member| {
                    let battle = BattleArenaNotice::FlagPlaced { team, name: name.clone() };
                    let event = FlagEvent::Notice(FlagNotice::FlagPlaced { team, name: name.clone() });
                    one(member.player, battle, event)
                }));
                self.show_standing(acts);
            },
        }
    }

    /// The client of this player has loaded the arena, for the first time or
    /// after a revival. It has forgotten its timer and its windows.
    pub(super) fn arrived(&mut self, player: Entity, now: Duration, acts: &mut Vec<Act>) {
        let Some(index) = self.members.iter().position(|member| member.player == player) else { return };
        self.members[index].loaded = true;
        let member = &self.members[index];
        let team = member.team as u8;
        match (self.stage, self.game) {
            (Stage::Waiting, Game::Battle(kind, _)) => {
                acts.push(Act::Battle(player, BattleArenaEvent::Entered { kind, team }));
            },
            (Stage::Waiting, Game::Capture) => {},
            (Stage::Waiting, _) => {
                acts.push(Act::Survival(player, SurvivalEvent::Waiting { team }));
                let millis = self.left(now).as_millis() as u32;
                acts.push(Act::Survival(player, SurvivalEvent::Timer { unknown: 0, millis }));
            },
            (Stage::Fighting, _) => {
                self.show_fight(member, now, acts);
                self.show_standing(acts);
            },
            _ => {},
        }
    }

    /// Count a destroyed enemy transport at most once.
    pub(super) fn transport_fell(&mut self, cart: Entity, owner: Entity, killer: Option<Entity>, acts: &mut Vec<Act>) {
        if !self.is_fighting() { return; }
        let Some(team) = self.member(owner).map(|m| m.team) else { return };
        let Some(clash) = &mut self.clash else { return };
        let Some(m) = self.members.iter_mut().find(|m| Some(m.player) == killer && m.team != team && m.loaded) else { return };
        if !clash.lost.insert(cart) { return; }
        m.score += 20;
        acts.push(Act::Battle(m.player, BattleArenaEvent::Notice(BattleArenaNotice::PointsGained {points:20})));
        self.show_standing(acts);
    }

    /// A member died. `killer` counts only if it plays for the other side.
    pub(super) fn fell(&mut self, player: Entity, killer: Option<Entity>, now: Duration, acts: &mut Vec<Act>) {
        // Before the teleport everybody still lives their own life. Entry asks
        // whether they are alive then.
        if self.stage == Stage::Called {
            return;
        }
        let fighting = self.stage == Stage::Fighting;
        let Some(index) = self.members.iter().position(|member| member.player == player && member.alive) else { return };
        self.members[index].alive = false;
        let team = self.members[index].team;
        if fighting {
            self.lose_flag(player, now, acts);
        }
        if let Some(revival) = self.revival() {
            self.members[index].revive_at = Some(now + revival);
            let scorer = self.members.iter_mut().find(|member| Some(member.player) == killer && member.team != team);
            if let (Some(scorer), Game::Battle(_, rule)) = (scorer.filter(|_| fighting), self.game) {
                let points = match rule { Rule::Flag => FLAG_KILL_POINTS, Rule::Score => KILL_POINTS, Rule::Styria => 20 };
                scorer.score += points;
                let gained = BattleArenaNotice::PointsGained { points };
                acts.push(Act::Battle(scorer.player, BattleArenaEvent::Notice(gained)));
                self.show_standing(acts);
            }
        } else if self.stage == Stage::Waiting {
            let member = &mut self.members[index];
            (member.alive, member.loaded) = (true, false);
            let team = (!self.game.is_solo()).then_some(team);
            acts.push(Act::Restart { player, team, place: self.members[index].place });
        } else if fighting {
            let place = self.alive(0) as u8 + 1;
            let fallen = &self.members[index];
            for member in self.loaded() {
                let own = self.game.is_solo() && member.player == player;
                let (entity, name) = (fallen.uid, fallen.name.clone());
                acts.push(Act::Survival(member.player, SurvivalEvent::Fallen { entity, name, rank: own.then_some(place) }));
            }
            self.show_standing(acts);
        }
    }

    /// The player has gone or was taken out. Once a match has begun, that is a
    /// loss, and what happens to the others is decided by the next step.
    pub(super) fn drop_out(&mut self, player: Entity, now: Duration, acts: &mut Vec<Act>) {
        if self.stage == Stage::Fighting {
            self.lose_flag(player, now, acts);
        }
        let Some(index) = self.members.iter().position(|member| member.player == player) else { return };
        let member = self.members.remove(index);
        if let Some(clash) = &mut self.clash {
            clash.departed[member.team] += member.score;
            clash.disrupt(player);
        }
        let begun = matches!(self.stage, Stage::Fighting | Stage::Pause) || (self.stage == Stage::Waiting && self.round > 1);
        if begun {
            let place = if self.game.is_solo() { self.alive(0) as u8 + 1 } else { 0 };
            acts.push(Act::Finished { member, outcome: Outcome::Loss, rounds: self.wins, place, quit: true });
            self.show_standing(acts);
        }
    }

    fn lose_flag(&mut self, player: Entity, now: Duration, acts: &mut Vec<Act>) {
        let news = self.field.as_mut().and_then(|field| field.flag.lose(player, now));
        self.tell_flag(news, acts);
    }

    fn fight(&mut self, now: Duration, due: bool, acts: &mut Vec<Act>) {
        if !due && self.clash.is_some() {
            let scores = self.scores();
            let elapsed = self.fight.saturating_sub(self.left(now));
            let clash = self.clash.as_mut().unwrap();
            if clash.advance(self.id, now, elapsed, scores, &mut self.members, acts) { self.show_standing(acts); }
        }
        let news = self.field.as_mut().and_then(|field| field.flag.step(now));
        self.tell_flag(news, acts);
        match self.game {
            Game::Battle(..) | Game::Capture => {
                if due || (self.game != Game::STYRIA && !self.has_opponents()) {
                    return self.finish(now, acts);
                }
                for index in 0..self.members.len() {
                    let member = &mut self.members[index];
                    if member.revive_at.is_some_and(|at| at <= now) {
                        (member.revive_at, member.alive, member.loaded) = (None, true, false);
                        let (player, team, place) = (member.player, Some(member.team), member.place);
                        acts.push(Act::Restart { player, team, place });
                    }
                }
            },
            Game::Solo(_) => {
                if due || self.alive(0) <= self.game.target() {
                    self.finish(now, acts);
                }
            },
            Game::Party(_) => {
                let [red, blue] = [self.alive(0), self.alive(1)];
                if !(due || red == 0 || blue == 0) {
                    return;
                }
                let winner = match red.cmp(&blue) {
                    std::cmp::Ordering::Greater => Some(0),
                    std::cmp::Ordering::Less => Some(1),
                    std::cmp::Ordering::Equal => None,
                };
                if let Some(winner) = winner {
                    self.wins[winner] += 1;
                }
                self.tell(
                    SurvivalEvent::RoundWinner { team: winner.map_or(SurvivalEvent::NOBODY, |team| team as u8) },
                    acts,
                );
                if self.round >= ROUNDS || self.wins.contains(&(ROUNDS / 2 + 1)) || !self.has_opponents() {
                    self.finish(now, acts);
                } else {
                    (self.stage, self.until) = (Stage::Pause, now + RESULT);
                    self.show_standing(acts);
                }
            },
        }
    }

    fn outcome(&self, member: &Member) -> Outcome {
        if self.game.is_solo() {
            return match (member.alive, self.alive(0) <= self.game.target()) {
                (true, true) => Outcome::Win,
                // The time ran out before the field was small enough.
                (true, false) => Outcome::Draw,
                _ => Outcome::Loss,
            };
        }
        let marks = match self.game {
            Game::Battle(..) => self.scores(),
            Game::Capture => {
                let planted = self.field.as_ref().and_then(|field| field.flag.planted());
                [0, 1].map(|team| u32::from(planted == Some(team)))
            },
            _ => self.wins.map(u32::from),
        };
        let others = 1 - member.team;
        if self.game != Game::STYRIA && !self.members.iter().any(|other| other.team == others) {
            return Outcome::Win;
        }
        match marks[member.team].cmp(&marks[others]) {
            std::cmp::Ordering::Greater => Outcome::Win,
            std::cmp::Ordering::Equal => Outcome::Draw,
            std::cmp::Ordering::Less => Outcome::Loss,
        }
    }

    fn finish(&mut self, now: Duration, acts: &mut Vec<Act>) {
        let pause = if self.game == Game::Capture { FAREWELL } else { RESULT };
        (self.stage, self.until) = (Stage::Result, now + pause);
        if self.game == Game::Capture {
            self.tell_capture(FlagEvent::Ended, acts);
        }
        for member in &self.members {
            let outcome = self.outcome(member);
            match self.game {
                Game::STYRIA => {}, // Send actual amounts only after checkout.
                Game::Battle(kind, _) => {
                    let result = outcome.battle();
                    use silkroad_protocol::battle_arena::{ArenaPayout, ArenaType};
                    let event = BattleArenaEvent::Finished(match kind {
                        ArenaType::Random => ArenaPayout::Random { result, coins: 0, skill_exp: 0 },
                        ArenaType::Party => ArenaPayout::Party { result, coins: 0, skill_exp: 0 },
                        ArenaType::Guild => ArenaPayout::Guild { result, coins: 0, skill_exp: 0 },
                        ArenaType::Job => ArenaPayout::Job { result, coins: 0, skill_exp: 0 },
                        ArenaType::Styria => unreachable!("Styria settles through inventory checkout"),
                    });
                    acts.push(Act::Battle(member.player, event));
                },
                Game::Capture => {
                    let text = match outcome {
                        Outcome::Win => FlagNotice::Won,
                        Outcome::Draw => FlagNotice::Draw,
                        Outcome::Loss => FlagNotice::Lost,
                    };
                    acts.push(Act::Capture(member.player, FlagEvent::Notice(text)));
                },
                _ => {},
            }
            // 0 lets the client show the place of its own fall.
            let place = if member.alive { 1 } else { 0 };
            acts.push(Act::Finished { member: member.clone(), outcome, rounds: self.wins, place, quit: false });
        }
    }
}

#[cfg(test)]
#[path = "matches_tests.rs"]
mod tests;
