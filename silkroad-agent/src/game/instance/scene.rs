//! The scenes of the White Viper story for one player (quests 304, 307, 308 and 310): a duel with
//! ShinMoo, the escape with him and the way to him with WalYoung, each in a copy of the fifth level
//! of the tomb. The people, the monsters and all words are those of the client. See
//! docs/systems/white-viper.md for what is not.
use super::data::Arena;
use super::door::{Door, Refusal};
use super::trial::EnterTrial;
use super::vault::{self, FoeFell};
use super::{Instances, MapCopy, Stage};
use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::state::AgentStateQueue;
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::npc::NpcBundle;
use crate::comp::player::Player;
use crate::comp::pos::{Copied, Position};
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::config::GameConfig;
use crate::event::{EntityDeath, SpawnMonster};
use crate::ext::{EntityIdPool, Navmesh};
use crate::game::cutscene::{self, Cutscene, Film};
use crate::game::quest::{QuestJournal, QuestSession};
use crate::input::PlayerInputEvent;
use crate::sync::{SynchronizationCollector, Update};
use crate::world::WorldData;
use bevy::prelude::*;
use cgmath::Vector3;
use silkroad_agent_persistence::QuestState;
use silkroad_definitions::Region;
use silkroad_game_base::{Heading, LocalPosition, SpawningState};
use silkroad_protocol::movement::ChangeSpeed;
use silkroad_protocol::quest::{EndScene, QuestNotice};
use silkroad_protocol::world::{GateTravelResult, NPC_MENU_BIT_TALK_START};
use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

/// gameworlddata.txt, worlds 19 to 24: 100 copies for one player each.
const MAX_COPIES: usize = 100;
/// The fifth level of the tomb.
const REGION: u16 = 32771;
/// NpcPos.txt: where ShinMoo (14838) stands in the field, and the gate to the fourth level
/// (GATE_JINSI_05x01). That the texts mean these places by "Flame Sprite" and "the exit that leads
/// to the 4th level" is inferred. Local x and z.
const FLAME_SPRITE: (i16, i16) = (-1215, -950);
const EXIT: (i16, i16) = (-1335, 642);
/// NPC_CH_QT_FLAMEMASTER, ShinMoo as somebody to talk to.
pub(in crate::game) const SHINMOO: u32 = 23260;

/// Local choices. The texts only announce the last ten and five minutes.
const TIME: Duration = Duration::from_secs(20 * 60);
const WARNINGS: [Duration; 2] = [Duration::from_secs(10 * 60), Duration::from_secs(5 * 60)];
/// Between two lines of a conversation, before the way back, and before it when all is said.
const LINE: Duration = Duration::from_secs(4);
const FAREWELL: Duration = Duration::from_secs(15);
const GOODBYE: Duration = Duration::from_secs(5);
/// How long the loading screen may take to begin.
const ON_THE_WAY: Duration = Duration::from_secs(5);
/// ShinMoo is called again if he is neither there nor dead by then.
const APPEARING: Duration = Duration::from_secs(10);
/// Local choices: how many pursuers come together, how often, and how many live at most.
const CHASERS: usize = 2;
const CHASE: Duration = Duration::from_secs(20);
const MOST_CHASERS: usize = 6;
/// How near the goal of the way has to be, and how far the companion stays behind.
const ARRIVED: f32 = 200.;
const BEHIND: f32 = 20.;

#[derive(Debug, PartialEq, Eq)]
enum Act {
    /// What ShinMoo says before he attacks. The end of the duel is the end of the task, whoever wins.
    Duel { foe: u32, greeting: &'static [u8] },
    Walk(Walk),
}

/// A way that the player goes with a companion while others attack.
#[derive(Debug, PartialEq, Eq)]
struct Walk {
    /// The quest that it belongs to, whose speeches these are. It begins as soon as that quest is open.
    quest: u32,
    code: &'static str,
    companion: u32,
    chaser: u32,
    /// From ShinMoo to the exit, or from there to him.
    away: bool,
    begins: &'static [u8],
    warnings: [u8; 2],
    failed: u8,
    /// What is said at the goal. Without it ShinMoo waits there for the player.
    ending: &'static [u8],
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Scene {
    pub(super) quest: u32,
    pub(super) code: &'static str,
    act: Act,
    /// Before the duel, when the player comes with the letter, or after the way to ShinMoo. The
    /// lines in it are those that are said without it.
    pub(super) film: Film,
}

const fn scene(name: &'static str, level: u8, scene: Scene) -> Arena {
    Arena {
        name, gate: 0, manager: 0, party: false, levels: (level, u8::MAX),
        tomb: None, trial: None, hole: None, vault: None, scene: Some(scene), shadows: false,
    }
}

pub(super) static SCENES: [Arena; 3] = [
    scene("TQ_BAEKRYEONG_10", 98, Scene {
        quest: 304, code: "QNO_TQ_BAEKRYEONG_10",
        act: Act::Duel { foe: 22653, greeting: &[5, 6, 7, 8] },
        film: Film { name: "qno_tq_baekryoung_10", seconds: 39 },
    }),
    // Quest 307 ends and 308 begins with ShinMoo in this copy.
    scene("TQ_BAEKRYEONG_13", 99, Scene {
        quest: 307, code: "QNO_TQ_BAEKRYEONG_13",
        act: Act::Walk(Walk {
            quest: 308, code: "QNO_TQ_BAEKRYEONG_14", companion: 22657, chaser: 22655, away: true,
            begins: &[], warnings: [16, 17], failed: 19, ending: &[],
        }),
        film: Film { name: "qno_tq_baekryoung_13", seconds: 30 },
    }),
    // The numbers of the last conversation are not in its order. The order is that of the story.
    scene("TQ_BAEKRYEONG_16", 99, Scene {
        quest: 310, code: "QNO_TQ_BAEKRYEONG_16",
        act: Act::Walk(Walk {
            quest: 310, code: "QNO_TQ_BAEKRYEONG_16", companion: 22658, chaser: 23472, away: false,
            begins: &[9, 40], warnings: [38, 39], failed: 42,
            ending: &[11, 12, 13, 14, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 15, 16, 17, 18, 21, 22, 23, 24],
        }),
        film: Film { name: "qno_tq_baekryoung_16", seconds: 200 },
    }),
];

fn of_quest(quest: u32) -> Option<&'static Arena> {
    SCENES.iter().find(|arena| arena.scene.as_ref().is_some_and(|scene| scene.quest == quest))
}

fn key(code: &str, line: u8) -> String {
    format!("SN_TALK_{code}_{line:02}")
}

impl Scene {
    fn arrives_at_the_exit(&self) -> bool {
        matches!(&self.act, Act::Walk(walk) if !walk.away)
    }

    pub(super) fn entrance(&self) -> Position {
        let (x, z) = if self.arrives_at_the_exit() { EXIT } else { FLAME_SPRITE };
        Position::new(LocalPosition(REGION.into(), Vector3::new(x.into(), 0., z.into())).to_global(), Heading::from(0u16))
    }

    pub(super) fn holds(&self, region: Region) -> bool {
        region.id() == REGION
    }

    pub(super) fn is_duel(&self) -> bool {
        matches!(self.act, Act::Duel { .. })
    }

    /// Everybody who appears, and every speech.
    #[cfg(test)]
    pub(super) fn contents(&self) -> (Vec<u32>, Vec<String>) {
        match &self.act {
            Act::Duel { foe, greeting } => (vec![*foe], greeting.iter().map(|&line| key(self.code, line)).collect()),
            Act::Walk(walk) => {
                let lines = walk.begins.iter().chain(&walk.warnings).chain([&walk.failed]).chain(walk.ending);
                (vec![walk.companion, walk.chaser], lines.map(|&line| key(walk.code, line)).collect())
            },
        }
    }
}

/// Where ShinMoo stands and where the exit is on the loaded map.
#[derive(Clone)]
pub(super) struct Ground {
    pub(super) flame: vault::Ground,
    pub(super) exit: vault::Ground,
}

impl Ground {
    pub(super) fn read(navmesh: &Navmesh) -> Result<Self, String> {
        Ok(Self {
            flame: vault::Ground::around(REGION, FLAME_SPRITE, navmesh)?,
            exit: vault::Ground::around(REGION, EXIT, navmesh)?,
        })
    }

    #[cfg(test)]
    pub(super) fn flat() -> Self {
        let spot = |(x, z): (i16, i16)| {
            let at = |z: f32| LocalPosition(REGION.into(), Vector3::new(x.into(), 0., z)).to_global();
            let arrival = Position::new(at(f32::from(z) - 150.), Heading::from(0u16));
            vault::Ground { arrival, middle: at(z.into()).to_location(), height: 0. }
        };
        Self { flame: spot(FLAME_SPRITE), exit: spot(EXIT) }
    }
}

pub(super) fn prepare(mut instances: ResMut<Instances>, settings: Res<GameConfig>, navmesh: Res<Navmesh>) {
    if instances.scenes.is_some() {
        return;
    }
    let ground = if settings.disabled_regions.contains(&REGION) {
        Err("its region is disabled".into())
    } else {
        Ground::read(&navmesh)
    };
    let ground = ground.inspect_err(|reason| tracing::warn!(%reason, "The scenes with ShinMoo stay closed"));
    instances.scenes = Some(ground.ok().map(Arc::new));
}

/// Somebody who goes with a player for a quest.
#[derive(Component)]
pub(crate) struct Escort {
    pub(crate) owner: EntityReference,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Arriving,
    /// The film of the scene. What it shows is not said again.
    Watching(Cutscene),
    /// ShinMoo speaks before the duel. The next line and its time.
    Greeting { line: usize, at: Duration },
    /// The player can speak to ShinMoo and has not begun.
    Waiting,
    Fighting { since: Duration, called: Duration },
    Walking { since: Duration, chased: Duration, warned: usize },
    Ending { line: usize, at: Duration },
    /// ShinMoo waits at the goal.
    Reached,
    Leaving { at: Duration },
}

/// The course of one scene.
pub(super) struct Run {
    player: Entity,
    ground: Arc<Ground>,
    entered: Duration,
    phase: Phase,
    host: Option<Entity>,
    companion: Option<Entity>,
}

/// Whether this scene is open to somebody with this journal.
fn may_come(quest: u32, journal: &QuestJournal) -> bool {
    match quest {
        307 => journal.meets_shinmoo(),
        _ => journal.state(quest) == Some(QuestState::Hunting),
    }
}

fn open(door: &mut Door, journals: &Query<&QuestJournal>, player: Entity, arena: &'static Arena) -> Result<(), Refusal> {
    if let Some(refusal) = door.unfit(player, arena) {
        return Err(refusal);
    }
    let quest = arena.scene.as_ref().map(|scene| scene.quest).ok_or(Refusal::Closed)?;
    if !journals.get(player).is_ok_and(|journal| may_come(quest, journal)) {
        return Err(Refusal::Closed);
    }
    if door.instances.admissions.iter().any(|admission| admission.player() == player) {
        return Err(Refusal::Busy);
    }
    let ground = door.instances.scenes.clone().flatten().ok_or(Refusal::Closed)?;
    if door.instances.copies_of(arena) >= MAX_COPIES {
        return Err(Refusal::Full);
    }
    let number = door.instances.last_number.checked_add(1).and_then(NonZeroU32::new).ok_or(Refusal::Closed)?;
    let character = door.players.get(player).map_err(|_| Refusal::Busy)?.player.character.id;
    let now = door.now();
    let exit = arena.scene.as_ref().is_some_and(Scene::arrives_at_the_exit);
    let arrival = if exit { ground.exit.arrival } else { ground.flame.arrival };
    door.instances.last_number = number.get();
    door.instances.copies.insert(number.get(), MapCopy {
        arena,
        fight: None,
        trial: None,
        vault: None,
        news: Default::default(),
        scene: Some(Run { player, ground, entered: now, phase: Phase::Arriving, host: None, companion: None }),
        shadows: None,
        party: None,
        entered: BTreeSet::from([character]),
        anchor: arrival.inside(Copied::new(number, arrival.position())),
        stage: Stage::Waiting,
        // `run` ends it before, unless the player only stands there.
        closes_at: now + TIME * 3,
        warned: 0,
        empty_since: None,
    });
    door.teleport(player, false, |place| arrival.inside(Copied::new(number, place.position())), |_| {});
    Ok(())
}

pub(super) fn enter(mut requests: MessageReader<EnterTrial>, journals: Query<&QuestJournal>, mut door: Door) {
    for request in requests.read() {
        let Some(arena) = of_quest(request.quest) else { continue };
        let Err(refusal) = open(&mut door, &journals, request.player, arena) else { continue };
        tracing::info!(quest = request.quest, ?refusal, "A quest scene refuses a player");
        let Ok(row) = door.players.get(request.player) else { continue };
        // The client has no words of its own for these.
        row.client.send(GateTravelResult::Failure { code: refusal.enter_code() });
    }
}

fn speeds(model: u32) -> Agent {
    #[cfg(test)]
    if !WorldData::loaded() {
        return Agent::default();
    }
    WorldData::characters().find_id(model).map(Agent::from_character_data).unwrap_or_default()
}

fn shinmoo(commands: &mut Commands, ids: &mut EntityIdPool, at: Position) -> Option<Entity> {
    let talks = 1 << NPC_MENU_BIT_TALK_START;
    let uid = ids.request_id()?;
    Some(commands.spawn(NpcBundle::in_copy(uid, SHINMOO, 0, talks, speeds(SHINMOO), at)).id())
}

fn follow(commands: &mut Commands, ids: &mut EntityIdPool, model: u32, owner: EntityReference, at: &Position) -> Option<Entity> {
    let unique_id = ids.request_id()?;
    let mut goal = GoalTracker::default();
    goal.switch_goal(AgentGoal::follow(owner.0, BEHIND));
    let body = (
        GameEntity { unique_id, ref_id: model }, *at, speeds(model), AgentStateQueue::default(),
        MovementState::default_player(), goal, Visibility::of_a_body(), Escort { owner },
    );
    Some(commands.spawn(body).id())
}

/// The client data gives WalYoung a running speed of 20 and ShinMoo one of 55, and a player has 50
/// without a speed potion. So whoever goes along is at least this much faster than the player.
/// Local choice.
const HURRY: f32 = 1.1;

pub(crate) fn keep_pace(
    mut escorts: Query<(Entity, &GameEntity, Ref<Escort>, &mut Agent)>,
    owners: Query<&Agent, Without<Escort>>,
    collector: Res<SynchronizationCollector>,
) {
    for (entity, body, escort, mut agent) in &mut escorts {
        let Ok(owner) = owners.get(escort.owner.0) else { continue };
        let speed = agent.base_run_speed.max(owner.running_speed * HURRY);
        if speed == agent.running_speed {
            continue;
        }
        agent.running_speed = speed;
        // The spawn message of a new companion already carries it.
        if !escort.is_added() {
            collector.send_update(Update::update_all(entity, ChangeSpeed {
                entity: body.unique_id, walk_speed: agent.walking_speed, running_speed: speed,
            }));
        }
    }
}

type Others = (With<Monster>, Without<Player>, Without<Escort>);

#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    mut door: Door,
    mut deaths: MessageReader<EntityDeath>,
    mut skips: MessageReader<PlayerInputEvent<EndScene>>,
    journals: Query<&QuestJournal>,
    clients: Query<&Client>,
    mut sessions: Query<&mut QuestSession>,
    mut monsters: Query<(Entity, &GameEntity, &Position, &Health, &mut GoalTracker), Others>,
    mut escorts: Query<(&Position, &mut GoalTracker), (With<Escort>, Without<Player>)>,
    mut spawns: MessageWriter<SpawnMonster>,
    mut done: MessageWriter<FoeFell>,
    mut commands: Commands,
) {
    let deaths: Vec<Entity> = deaths.read().map(|death| death.died.0).collect();
    let skipped: Vec<Entity> = skips.read().map(|event| event.player).collect();
    if !door.instances.copies.values().any(|copy| copy.scene.is_some()) {
        return;
    }
    let now = door.now();
    let films = door.settings.systems.scenes;
    let stray = door.settings.max_follow_distance * door.settings.max_follow_distance;
    let mut leaving = Vec::new();
    for (&number, copy) in &mut door.instances.copies {
        let (Some(scene), Some(run)) = (&copy.arena.scene, &mut copy.scene) else { continue };
        let Ok(row) = door.players.get(run.player) else {
            copy.closes_at = now;
            continue;
        };
        if !row.stays_in(number) {
            // Out by a scroll, a revival in the town or the end of the scene.
            if run.phase != Phase::Arriving || now >= run.entered + ON_THE_WAY {
                copy.closes_at = now;
            }
            continue;
        }
        if row.recovering || row.player.character.state != SpawningState::Finished {
            continue;
        }
        if let Phase::Leaving { at } = run.phase {
            if now >= at {
                leaving.push(run.player);
            }
            continue;
        }
        let (Ok(journal), Ok(client)) = (journals.get(run.player), clients.get(run.player)) else { continue };
        let owner = EntityReference(run.player, *row.object);
        let here = |spot: &vault::Ground| copy.anchor.beside(spot.middle.with_y(spot.height), copy.anchor.rotation());
        let order = |ref_id, location| SpawnMonster {
            ref_id, location, beside: Some(copy.anchor), spawner: None, rarity: None,
        };
        let living: Vec<Entity> = monsters.iter()
            .filter(|(_, _, place, health, _)| place.copy_number() == number && !health.is_dead())
            .map(|(entity, ..)| entity).collect();
        let say = |code: &str, line: u8| client.send(QuestNotice { text_key: key(code, line) });
        let dead = row.health.is_dead();

        // Once in each session. Later tries have the spoken lines, if there are any.
        let mut film = || {
            let new = films && !dead && sessions.get_mut(run.player).map_or(true, |mut session| session.sees(scene.quest));
            new.then(|| Phase::Watching(Cutscene::play(client, scene.film.name, scene.film.seconds, now)))
        };

        if run.phase == Phase::Arriving {
            run.host = shinmoo(&mut commands, &mut door.ids, here(&run.ground.flame));
            run.phase = match &scene.act {
                Act::Duel { .. } => film().unwrap_or(Phase::Greeting { line: 0, at: now + LINE }),
                // Not for somebody who brought the letter before and tries the way again.
                Act::Walk(walk) if walk.away && journal.state(scene.quest) == Some(QuestState::Ready) => film().unwrap_or(Phase::Waiting),
                Act::Walk(_) => Phase::Waiting,
            };
        }
        if let Phase::Watching(film) = run.phase {
            if film.lasts(now) && !dead && !skipped.contains(&run.player) && journal.state(scene.quest).is_some() {
                continue;
            }
            Cutscene::end(client);
            cutscene::put_back(client, row.object, row.position);
            run.phase = match &scene.act {
                Act::Duel { greeting, .. } => Phase::Greeting { line: greeting.len(), at: now },
                Act::Walk(walk) if walk.away => Phase::Waiting,
                Act::Walk(walk) => Phase::Ending { line: walk.ending.len(), at: now },
            };
        }
        // Everybody who came for the player goes with the end.
        let clear = |run: &mut Run, commands: &mut Commands, host: bool| {
            for &foe in &living {
                commands.entity(foe).try_despawn();
            }
            if let Some(companion) = run.companion.take() {
                commands.entity(companion).try_despawn();
            }
            if let Some(shinmoo) = run.host.take_if(|_| host) {
                commands.entity(shinmoo).try_despawn();
            }
        };
        let quest = match &scene.act {
            Act::Duel { .. } => scene.quest,
            Act::Walk(walk) => walk.quest,
        };
        let state = journal.state(quest);
        let end = |run: &mut Run, commands: &mut Commands, after: Duration| {
            clear(run, commands, false);
            run.phase = Phase::Leaving { at: now + after };
        };

        match (&scene.act, run.phase) {
            (Act::Duel { .. }, Phase::Greeting { .. } | Phase::Fighting { .. }) if state != Some(QuestState::Hunting) => {
                end(run, &mut commands, Duration::ZERO);
            },
            (Act::Duel { foe, greeting }, Phase::Greeting { line, at }) => {
                if dead {
                    // Something from outside. The duel has not begun.
                    end(run, &mut commands, FAREWELL);
                } else if now >= at {
                    if let Some(&number) = greeting.get(line) {
                        say(scene.code, number);
                        run.phase = Phase::Greeting { line: line + 1, at: now + LINE };
                    } else {
                        clear(run, &mut commands, true);
                        spawns.write(order(*foe, run.ground.flame.middle));
                        run.phase = Phase::Fighting { since: now, called: now };
                    }
                }
            },
            (Act::Duel { foe, .. }, Phase::Fighting { since, called }) => {
                let fell = deaths.iter().filter_map(|&entity| monsters.get(entity).ok())
                    .any(|(_, body, place, ..)| place.copy_number() == number && body.ref_id == *foe);
                if dead || fell {
                    done.write(FoeFell { player: run.player, quest, number: 0 });
                    end(run, &mut commands, FAREWELL);
                } else if now >= since + TIME {
                    end(run, &mut commands, FAREWELL);
                } else if living.is_empty() && now >= called + APPEARING {
                    spawns.write(order(*foe, run.ground.flame.middle));
                    run.phase = Phase::Fighting { since, called: now };
                }
            },
            (Act::Walk(walk), Phase::Waiting) => {
                if dead {
                    end(run, &mut commands, FAREWELL);
                } else if state == Some(QuestState::Hunting) {
                    clear(run, &mut commands, walk.away);
                    run.companion = follow(&mut commands, &mut door.ids, walk.companion, owner, row.position);
                    for &line in walk.begins {
                        say(walk.code, line);
                    }
                    run.phase = Phase::Walking { since: now, chased: now, warned: 0 };
                } else if state == Some(QuestState::Completed) || walk.quest == scene.quest {
                    end(run, &mut commands, if state == Some(QuestState::Completed) { GOODBYE } else { Duration::ZERO });
                }
            },
            (Act::Walk(walk), Phase::Walking { since, chased, warned }) => {
                let goal = if walk.away { &run.ground.exit } else { &run.ground.flame };
                let left = (since + TIME).saturating_sub(now);
                if state != Some(QuestState::Hunting) {
                    end(run, &mut commands, Duration::ZERO);
                } else if dead || left.is_zero() {
                    say(walk.code, walk.failed);
                    // The giver is shorter the next time.
                    if let Ok(mut session) = sessions.get_mut(run.player) {
                        session.trial_failed(quest);
                    }
                    end(run, &mut commands, FAREWELL);
                } else if row.position.gap_to(&here(goal)) <= ARRIVED * ARRIVED {
                    done.write(FoeFell { player: run.player, quest, number: 0 });
                    for &foe in &living {
                        commands.entity(foe).try_despawn();
                    }
                    if walk.ending.is_empty() {
                        let at = here(goal);
                        clear(run, &mut commands, true);
                        run.host = shinmoo(&mut commands, &mut door.ids, at);
                        run.phase = Phase::Reached;
                    } else {
                        run.phase = film().unwrap_or(Phase::Ending { line: 0, at: now + LINE });
                    }
                } else {
                    let passed = WARNINGS.iter().filter(|&&warning| left <= warning).count();
                    if passed > warned {
                        say(walk.code, walk.warnings[passed - 1]);
                    }
                    let beside = run.companion.and_then(|companion| escorts.get_mut(companion).ok());
                    let mut from = row.position.location();
                    match beside {
                        // Nobody can follow that far, and the client cannot move the old body there.
                        Some((place, _)) if place.gap_to(row.position) >= stray => {
                            commands.entity(run.companion.take().unwrap_or(Entity::PLACEHOLDER)).try_despawn();
                            run.companion = follow(&mut commands, &mut door.ids, walk.companion, owner, row.position);
                        },
                        Some((place, mut goal)) => {
                            from = place.location();
                            if !goal.has_goal() {
                                goal.switch_goal(AgentGoal::follow(run.player, BEHIND));
                            }
                        },
                        None => {},
                    }
                    let come = now >= chased + CHASE;
                    if come {
                        for _ in 0..CHASERS.min(MOST_CHASERS.saturating_sub(living.len())) {
                            // Out of the way behind the player, where one can surely stand.
                            spawns.write(order(walk.chaser, from));
                        }
                    }
                    run.phase = Phase::Walking { since, chased: if come { now } else { chased }, warned: passed.max(warned) };
                }
            },
            (Act::Walk(walk), Phase::Ending { line, at }) => {
                if dead || state.is_none() {
                    end(run, &mut commands, FAREWELL);
                } else if now >= at {
                    if let Some(&number) = walk.ending.get(line) {
                        say(walk.code, number);
                        run.phase = Phase::Ending { line: line + 1, at: now + LINE };
                    } else {
                        end(run, &mut commands, Duration::ZERO);
                    }
                }
            },
            // The reward is here, so there is time until the copy closes.
            (Act::Walk(_), Phase::Reached) if dead || matches!(state, None | Some(QuestState::Completed)) => {
                end(run, &mut commands, GOODBYE);
            },
            _ => {},
        }
        if matches!(run.phase, Phase::Fighting { .. } | Phase::Walking { .. }) && !dead {
            for &foe in &living {
                let Ok((.., mut goal)) = monsters.get_mut(foe) else { continue };
                if !goal.has_goal() {
                    goal.switch_goal(AgentGoal::attacking(run.player));
                }
            }
        }
    }
    for player in leaving {
        door.send_home_alive(player);
    }
}
