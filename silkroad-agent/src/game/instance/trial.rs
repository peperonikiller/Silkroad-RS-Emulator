//! The Test Arena and the summoning rituals of the quests for the berserk level: a copy of a small
//! map for one player. See docs/systems/test-arena.md for what the client data says and what not.
use super::data::Arena;
use super::door::{Door, Refusal};
use super::Instances;
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::comp::monster::Monster;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::SpawnMonster;
use crate::ext::Navmesh;
use crate::input::PlayerInputEvent;
use crate::game::quest::{show_message, QuestJournal, QuestSession};
use bevy::prelude::*;
use cgmath::Vector3;
use rand::seq::IndexedRandom;
use serde::Deserialize;
use silkroad_agent_persistence::QuestState;
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, LocalPosition, SpawningState};
use silkroad_protocol::movement::EntityMovementInterrupt;
use silkroad_protocol::quest::{EndScene, PlayScene, QuestNotice};
use silkroad_protocol::world::GateTravelResult;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

/// gameworlddata.txt, worlds 32 to 39.
pub(super) const MAX_COPIES: usize = 100;
/// "You must either defeat the General in 10 minutes or survive for 10 minutes." The texts of a
/// ritual only announce the last five minutes, so its length is inferred.
const TIME: Duration = Duration::from_secs(10 * 60);
const REMINDER: Duration = Duration::from_secs(5 * 60);
/// "You will be teleported to General Sonhyeon in 15 seconds." The texts say it of a failed test.
/// The same time after a passed one is a local choice.
const FAREWELL: Duration = Duration::from_secs(15);
/// How long a test that was survived may wait for the database.
const PATIENCE: Duration = Duration::from_secs(30);
/// Every scene of a ritual ends itself after 12 seconds. One more is a local choice.
const SCENE: Duration = Duration::from_secs(13);
/// How long the loading screen may take to begin.
const ON_THE_WAY: Duration = Duration::from_secs(5);
/// Local choices, in world units around the marker in the middle of the map: where the player
/// arrives and where the soldiers come from. Both maps have a round platform there with a radius of
/// about 150 and an edge that nobody walks over, so everybody has to stand on it.
const ARRIVAL: f32 = 120.;
const RING: f32 = 120.;

#[derive(Debug, PartialEq, Eq)]
enum Foes {
    /// Defeat the captain or survive. The others come on occasion.
    Test { captain: u32, soldier: u32 },
    /// Only a player in the berserk mode can hurt the ghost.
    Ritual { ghost: u32 },
}

/// Speech numbers of the quest.
#[derive(Debug, PartialEq, Eq)]
struct Speeches {
    failed: u8,
    five_minutes: u8,
    outfit: Option<u8>,
    transport: Option<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Trial {
    pub(super) quest: u32,
    code: &'static str,
    site: &'static Site,
    foes: Foes,
    speeches: Speeches,
}

/// refregion.txt has one region for each people, `hwanqeust_ch` and `hwanqeust_eu`. The place is
/// that of `level_up_quest.bsr`, the only object of the map with a meaning. That the rituals use
/// the same region is inferred: the data has no other one for them.
#[derive(Debug, PartialEq, Eq)]
struct Site {
    region: u16,
    middle: (u16, u16, u16),
}

static CHINA: Site = Site { region: 22966, middle: (966, 40, 1087) };
static EUROPE: Site = Site { region: 22454, middle: (1149, 78, 654) };

const fn trial(name: &'static str, level: u8, trial: Trial) -> Arena {
    Arena { name, gate: 0, manager: 0, party: false, levels: (level, u8::MAX), tomb: None, trial: Some(trial), hole: None, vault: None, scene: None, shadows: false }
}

const fn first(quest: u32, code: &'static str, site: &'static Site, captain: u32, soldier: u32) -> Trial {
    let speeches = Speeches { failed: 8, five_minutes: 11, outfit: Some(10), transport: None };
    Trial { quest, code, site, foes: Foes::Test { captain, soldier }, speeches }
}

const fn second(quest: u32, code: &'static str, site: &'static Site, captain: u32, soldier: u32) -> Trial {
    let speeches = Speeches { failed: 11, five_minutes: 14, outfit: Some(13), transport: None };
    Trial { quest, code, site, foes: Foes::Test { captain, soldier }, speeches }
}

const fn ritual(quest: u32, code: &'static str, site: &'static Site, ghost: u32, outfit: Option<u8>, transport: Option<u8>) -> Trial {
    let speeches = Speeches { failed: 9, five_minutes: 10, outfit, transport };
    Trial { quest, code, site, foes: Foes::Ritual { ghost }, speeches }
}

/// gameworlddata.txt and characterdata.txt of Media.pk2, and the speeches of the quests.
pub(super) static TRIALS: [Arena; 8] = [
    trial("CH_HWAN_1_1", 95, first(346, "QNO_CH_HWAN_1_1", &CHINA, 23473, 23474)),
    trial("CH_HWAN_1_5", 95, ritual(352, "QNO_CH_HWAN_1_5", &CHINA, 23476, Some(11), None)),
    trial("CH_HWAN_2_1", 100, second(354, "QNO_CH_HWAN_2_1", &CHINA, 23479, 23480)),
    trial("CH_HWAN_2_5", 100, ritual(358, "QNO_CH_HWAN_2_5", &CHINA, 23481, None, Some(11))),
    trial("EU_HWAN_1_1", 95, first(360, "QNO_EU_HWAN_1_1", &EUROPE, 23477, 23478)),
    trial("EU_HWAN_1_5", 95, ritual(366, "QNO_EU_HWAN_1_5", &EUROPE, 23476, Some(11), None)),
    trial("EU_HWAN_2_1", 100, second(368, "QNO_EU_HWAN_2_1", &EUROPE, 23482, 23483)),
    trial("EU_HWAN_2_5", 100, ritual(372, "QNO_EU_HWAN_2_5", &EUROPE, 23481, None, Some(11))),
];

fn of_quest(quest: u32) -> Option<&'static Arena> {
    TRIALS.iter().find(|arena| arena.trial.as_ref().is_some_and(|trial| trial.quest == quest))
}

impl Trial {
    pub(super) fn beside_the_middle(&self, x: f32, z: f32) -> GlobalPosition {
        let (a, b, c) = self.site.middle;
        LocalPosition(self.site.region.into(), Vector3::new(f32::from(a) + x, b.into(), f32::from(c) + z)).to_global()
    }

    pub(super) fn entrance(&self) -> Position {
        Position::new(self.beside_the_middle(0., -ARRIVAL), Heading::from(0u16))
    }

    pub(super) fn holds(&self, region: Region) -> bool {
        region.id() == self.site.region
    }

    #[cfg(test)]
    pub(super) fn monsters(&self) -> Vec<(&'static str, u32)> {
        let people = if self.site.region == CHINA.region { "_CH_" } else { "_EU_" };
        match self.foes {
            Foes::Test { captain, soldier } => vec![(people, captain), (people, soldier)],
            Foes::Ritual { ghost } => vec![("CHARGHOST", ghost)],
        }
    }

    /// Media.pk2 has a scene for each ritual under the code of its quest, and none for a test.
    fn scene(&self) -> Option<String> {
        matches!(self.foes, Foes::Ritual { .. }).then(|| self.code.to_ascii_lowercase())
    }

    fn key(&self, line: u8) -> String {
        format!("SN_TALK_{}_{line:02}", self.code)
    }

    /// What the giver says. The first tests and rituals only have words for the outfit, the second
    /// rituals only for the transport.
    fn refusal(&self, refusal: Refusal) -> Option<String> {
        let Speeches { outfit, transport, .. } = self.speeches;
        let line = match refusal {
            Refusal::JobOutfit => outfit,
            Refusal::Riding => transport,
            _ => None,
        };
        line.map(|line| self.key(line))
    }
}

/// `[game.dungeons.test-arena]`. "Soldiers will appear on occasion": how many and how often is not
/// in the data.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct TestArenaConfig {
    /// They come together, every so many seconds.
    pub(crate) soldiers: usize,
    pub(crate) seconds: u64,
    /// No more come while so many live.
    pub(crate) most: usize,
}

impl Default for TestArenaConfig {
    fn default() -> Self {
        Self { soldiers: 2, seconds: 60, most: 6 }
    }
}

/// Where things stand on the loaded map.
#[derive(Clone)]
pub(super) struct Ground {
    pub(super) arrival: Position,
    middle: GlobalLocation,
    ring: Vec<GlobalLocation>,
}

impl Ground {
    pub(super) fn read(trial: &Trial, navmesh: &Navmesh) -> Result<Self, String> {
        if !navmesh.has_region(trial.site.region.into()) {
            return Err("its map is not loaded".into());
        }
        let stands = |x: f32, z: f32| {
            let place = trial.beside_the_middle(x, z).to_location();
            navmesh.walkable_height(place).map(|height| (place, height))
        };
        let (middle, height) = stands(0., 0.).ok_or("nothing can stand in the middle")?;
        let center = Position::new(middle.with_y(height), Heading::from(0u16));
        let reaches = |(place, height): &(GlobalLocation, f32)| {
            navmesh.clear_segment(&Position::new(place.with_y(*height), Heading::from(0u16)), &center, |_| true)
        };
        let (arrival, height) = stands(0., -ARRIVAL).filter(reaches).ok_or("nobody can arrive")?;
        let ring: Vec<_> = (0..12)
            .map(|step| f32::to_radians(step as f32 * 30.))
            .filter_map(|angle| Some(stands(RING * angle.sin(), RING * angle.cos()).filter(reaches)?.0))
            .collect();
        if ring.is_empty() {
            return Err("there is no place for the soldiers".into());
        }
        Ok(Self { arrival: Position::new(arrival.with_y(height), Heading::from(0u16)), middle, ring })
    }

    /// The number of places for soldiers, and whether all of it has one height.
    #[cfg(test)]
    pub(super) fn survey(&self, navmesh: &Navmesh) -> (usize, bool) {
        let height = |place: GlobalLocation| navmesh.walkable_height(place).unwrap();
        let level = height(self.middle);
        let flat = |place: GlobalLocation| (height(place) - level).abs() < 1.;
        (self.ring.len(), flat(self.arrival.location()) && self.ring.iter().all(|&place| flat(place)))
    }

    #[cfg(test)]
    pub(super) fn flat(trial: &Trial) -> Self {
        let at = |x, z| trial.beside_the_middle(x, z).to_location();
        Self { arrival: trial.entrance(), middle: at(0., 0.), ring: vec![at(0., RING), at(RING, 0.)] }
    }
}

pub(super) fn prepare(mut instances: ResMut<Instances>, settings: Res<GameConfig>, navmesh: Res<Navmesh>) {
    if instances.trials.is_some() {
        return;
    }
    let mut open = BTreeMap::new();
    if settings.systems.test_arena {
        for arena in &TRIALS {
            let Some(trial) = &arena.trial else { continue };
            let ground = if settings.disabled_regions.contains(&trial.site.region) {
                Err("its region is disabled".into())
            } else {
                Ground::read(trial, &navmesh)
            };
            match ground {
                Ok(ground) => {
                    open.insert(trial.quest, Arc::new(ground));
                },
                Err(reason) => tracing::warn!(name = arena.name, %reason, "This part of the Test Arena stays closed"),
            }
        }
    }
    instances.trials = Some(open);
}

/// The player took the way in that the giver of this quest offers.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EnterTrial {
    pub(crate) player: Entity,
    pub(crate) quest: u32,
}

/// Ten minutes are over and the player lives.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TrialSurvived {
    pub(crate) player: Entity,
    pub(crate) quest: u32,
}

/// Nothing hurts this monster at the moment. Unlike `Invincible` the client is not told, because
/// it has no look for it.
#[derive(Component)]
pub(crate) struct Warded;

/// The course of one trial.
pub(super) struct Run {
    player: Entity,
    ground: Arc<Ground>,
    entered: Duration,
    began: Option<Duration>,
    soldiers_at: Duration,
    reminded: bool,
    survived: Option<Duration>,
    home_at: Option<Duration>,
}

impl Run {
    pub(super) fn new(player: Entity, ground: Arc<Ground>, entered: Duration) -> Self {
        Self {
            player, ground, entered,
            began: None, soldiers_at: Duration::ZERO, reminded: false, survived: None, home_at: None,
        }
    }
}

/// Somebody who watches the scene in front of a ritual. The way in opens after it.
pub(super) struct Watching {
    player: Entity,
    arena: &'static Arena,
    until: Duration,
}

pub(super) fn enter(
    mut requests: MessageReader<EnterTrial>,
    mut skips: MessageReader<PlayerInputEvent<EndScene>>,
    mut watching: Local<Vec<Watching>>,
    mut door: Door,
) {
    let now = door.now();
    let skipped: Vec<_> = skips.read().map(|event| event.player).collect();
    // Whoever is on a loading screen or gone has no scene any more, and does not enter either.
    let mut over = Vec::new();
    watching.retain(|watch| {
        let Ok(row) = door.players.get(watch.player) else { return false };
        if row.recovering || row.player.character.state != SpawningState::Finished {
            return false;
        }
        let skip = skipped.contains(&watch.player);
        if !skip && !row.health.is_dead() && now < watch.until {
            return true;
        }
        // Also at its end, in case it began late. Without a scene the client does nothing.
        row.client.send(EndScene);
        over.push((watch.player, watch.arena));
        false
    });
    for (player, arena) in over {
        if let Err(refusal) = door.enter_trial(player, arena) {
            refuse(&door, player, arena, refusal);
            // The scene moved the character on the player's screen.
            if let Ok(row) = door.players.get(player) {
                row.client.send(EntityMovementInterrupt {
                    entity_id: row.object.unique_id,
                    position: row.position.as_protocol(),
                });
            }
        }
    }
    for request in requests.read() {
        let Some(arena) = of_quest(request.quest) else { continue };
        if watching.iter().any(|watch| watch.player == request.player) {
            continue;
        }
        let scene = arena.trial.as_ref().and_then(Trial::scene).filter(|_| door.settings.systems.scenes);
        let answer = match scene {
            // Nobody watches a scene in front of a closed door.
            Some(name) => door.trial_ground(request.player, arena).map(|_| {
                if let Ok(row) = door.players.get(request.player) {
                    row.client.send(PlayScene { name, unused: 0 });
                    watching.push(Watching { player: request.player, arena, until: now + SCENE });
                }
            }),
            None => door.enter_trial(request.player, arena),
        };
        if let Err(refusal) = answer {
            refuse(&door, request.player, arena, refusal);
        }
    }
}

fn refuse(door: &Door, player: Entity, arena: &Arena, refusal: Refusal) {
    tracing::info!(name = arena.name, ?refusal, "The Test Arena refuses a player");
    let Ok(row) = door.players.get(player) else { return };
    match arena.trial.as_ref().and_then(|trial| trial.refusal(refusal)) {
        Some(key) => show_message(row.client, key),
        // The receiver at 00DC86D0 shows the text of the code without asking for a request.
        None => row.client.send(GateTravelResult::Failure { code: refusal.enter_code() }),
    }
}

type Foe<'a> = (Entity, &'a GameEntity, &'a Position, &'a Health, &'a mut GoalTracker, Has<Warded>);

pub(super) fn run(
    mut door: Door,
    mut students: Query<(&QuestJournal, &mut QuestSession, &ActiveStatusEffects)>,
    mut monsters: Query<Foe, (With<Monster>, Without<Player>)>,
    mut spawns: MessageWriter<SpawnMonster>,
    mut survivors: MessageWriter<TrialSurvived>,
    mut commands: Commands,
) {
    if !door.instances.copies.values().any(|copy| copy.trial.is_some()) {
        return;
    }
    let now = door.now();
    let rhythm = door.settings.dungeons.test_arena.clone();
    let mut foes: HashMap<u32, Vec<Entity>> = HashMap::new();
    for (entity, _, place, health, ..) in &monsters {
        if place.copy_number() != 0 && !health.is_dead() {
            foes.entry(place.copy_number()).or_default().push(entity);
        }
    }
    let mut leaving = Vec::new();
    for (&number, copy) in &mut door.instances.copies {
        let (Some(trial), Some(run)) = (&copy.arena.trial, &mut copy.trial) else { continue };
        let Ok(row) = door.players.get(run.player) else {
            copy.closes_at = now;
            continue;
        };
        if !row.stays_in(number) {
            // Out by a scroll, a revival in the town or the end of the trial.
            if run.began.is_some() || now >= run.entered + ON_THE_WAY {
                copy.closes_at = now;
            }
            continue;
        }
        if row.recovering || row.player.character.state != SpawningState::Finished {
            continue;
        }
        if let Some(at) = run.home_at {
            if now >= at {
                leaving.push(run.player);
            }
            continue;
        }
        let Ok((journal, mut session, status)) = students.get_mut(run.player) else { continue };
        let order = |ref_id, location| SpawnMonster {
            ref_id, location, beside: Some(copy.anchor), spawner: None, rarity: None,
        };
        let here = foes.get(&number).map_or(&[][..], Vec::as_slice);
        let began = *run.began.get_or_insert_with(|| {
            let (Foes::Test { captain: first, .. } | Foes::Ritual { ghost: first }) = trial.foes;
            spawns.write(order(first, run.ground.middle));
            run.soldiers_at = now + Duration::from_secs(rhythm.seconds.max(1));
            now
        });
        let elapsed = now.saturating_sub(began);
        let state = journal.state(trial.quest);
        let too_long = match trial.foes {
            Foes::Test { .. } => run.survived.is_some_and(|since| now >= since + PATIENCE),
            Foes::Ritual { .. } => elapsed >= TIME,
        };
        let passed = matches!(state, Some(QuestState::Ready | QuestState::Completed));
        let over = row.health.is_dead() || too_long;
        if over && !passed && state.is_some() && session.busy() {
            // The success can still be on its way into the database.
            continue;
        }
        if passed || state.is_none() || over {
            for &foe in here {
                commands.entity(foe).try_despawn();
            }
            if run.survived.is_some() {
                if !passed {
                    tracing::warn!(quest = trial.quest, "A test that was survived was not stored");
                }
            } else if !passed && state.is_some() {
                session.trial_failed(trial.quest);
                row.client.send(QuestNotice { text_key: trial.key(trial.speeches.failed) });
            }
            run.home_at = Some(if state.is_none() { now } else { now + FAREWELL });
            continue;
        }
        if !run.reminded && elapsed + REMINDER >= TIME {
            run.reminded = true;
            row.client.send(QuestNotice { text_key: trial.key(trial.speeches.five_minutes) });
        }
        for &foe in here {
            let Ok((_, body, _, _, mut goal, warded)) = monsters.get_mut(foe) else { continue };
            // Everybody in here came for the player.
            if !goal.has_goal() {
                goal.switch_goal(AgentGoal::attacking(run.player));
            }
            if matches!(trial.foes, Foes::Ritual { ghost } if ghost == body.ref_id) && warded == status.is_berserk() {
                if warded {
                    commands.entity(foe).try_remove::<Warded>();
                } else {
                    commands.entity(foe).try_insert(Warded);
                }
            }
        }
        let Foes::Test { soldier, .. } = trial.foes else { continue };
        if elapsed >= TIME {
            if run.survived.is_none() {
                run.survived = Some(now);
                for &foe in here {
                    commands.entity(foe).try_despawn();
                }
                survivors.write(TrialSurvived { player: run.player, quest: trial.quest });
            }
        } else if now >= run.soldiers_at {
            run.soldiers_at = now + Duration::from_secs(rhythm.seconds.max(1));
            let room = rhythm.most.min(50).saturating_sub(here.len());
            for _ in 0..rhythm.soldiers.min(room) {
                if let Some(&place) = run.ground.ring.choose(&mut rand::rng()) {
                    spawns.write(order(soldier, place));
                }
            }
        }
    }
    for player in leaving {
        door.send_home_alive(player);
    }
}
