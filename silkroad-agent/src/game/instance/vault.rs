//! The fights of a whole party that the quests 141, 276, 287, 294 and 311 lead to: a copy of a map
//! where strong monsters come one after another. The monsters, their words, the size of the party
//! and the conditions are those of the client. See docs/systems/quest-fights.md for what is not.
use super::data::Arena;
use super::door::{Door, Refusal};
use super::{Instances, MapCopy, Stage};
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::{Copied, Position};
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::event::{EntityDeath, SpawnMonster};
use crate::ext::Navmesh;
use crate::game::party::PARTY_RANGE_SQUARED;
use crate::game::quest::{show_message, QuestJournal};
use super::trial::EnterTrial;
use bevy::prelude::*;
use cgmath::Vector3;
use rand::seq::IndexedRandom;
use silkroad_agent_persistence::QuestState;
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalLocation, Heading, LocalPosition, SpawningState};
use silkroad_protocol::quest::QuestNotice;
use silkroad_protocol::world::GateTravelResult;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

/// gameworlddata.txt, worlds 10, 16 to 18 and 25 to 27: 100 copies for 8 players each.
const MAX_COPIES: usize = 100;
/// Local choices. The texts only announce the last ten and five minutes.
const ONE_FOE: Duration = Duration::from_secs(20 * 60);
const FOUR_FOES: Duration = Duration::from_secs(60 * 60);
const WARNINGS: [Duration; 2] = [Duration::from_secs(10 * 60), Duration::from_secs(5 * 60)];
/// Local choices. The last foe leaves its loot, so there is time to pick it up.
const FAREWELL: Duration = Duration::from_secs(60);
const DEFEAT: Duration = Duration::from_secs(15);
const BETWEEN: Duration = Duration::from_secs(3);
/// How long the others may take on the loading screen before the fight begins without them.
const LOADING: Duration = Duration::from_secs(30);
/// How long the loading screens may take to begin.
const ON_THE_WAY: Duration = Duration::from_secs(5);
/// A foe that is neither there nor dead by then is called again.
const APPEARING: Duration = Duration::from_secs(10);
/// How far from the middle the party arrives, and how far the middle may lie from the marker.
const ARRIVAL: f32 = 150.;
const SEARCH: i32 = 12;

/// What it says when it comes, when it falls and when the time is over.
#[derive(Debug, PartialEq, Eq)]
struct Foe {
    monster: u32,
    comes: u8,
    falls: u8,
    wins: u8,
}

const fn foe(monster: u32, comes: u8) -> Foe {
    Foe { monster, comes, falls: comes + 1, wins: comes + 2 }
}

#[derive(Debug, PartialEq, Eq)]
struct Lines {
    share: u8,
    leader: u8,
    transport: u8,
    /// The party has a fight already. 0 without a text.
    taken: u8,
    begun: u8,
    warnings: [u8; 2],
    /// The giver says why not. Otherwise it is a notice after the use of an item.
    spoken: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Vault {
    pub(super) quest: u32,
    code: &'static str,
    region: u16,
    /// Local x and z.
    middle: (i16, i16),
    foes: &'static [Foe],
    time: Duration,
    lines: Lines,
}

const fn vault(name: &'static str, level: u8, vault: Vault) -> Arena {
    Arena {
        name, gate: 0, manager: 0, party: true, levels: (level, u8::MAX),
        tomb: None, trial: None, hole: None, vault: Some(vault), scene: None, shadows: false,
    }
}

/// The tomb has the regions -32761 (its first level) to -32766.
const TOMB: [u16; 5] = [32775, 32774, 32773, 32772, 32771];

pub(super) static VAULTS: [Arena; 5] = [
    // regioncode.txt calls this region the room of Shaitan. The middle of it is a local choice.
    vault("RM_OLDWOMAN_6", 89, Vault {
        quest: 141, code: "QNO_RM_OLDWOMAN_6", region: 25789, middle: (960, 960), time: ONE_FOE,
        foes: &[Foe { monster: 5951, comes: 14, falls: 16, wins: 17 }],
        lines: Lines { share: 6, leader: 26, transport: 35, taken: 23, begun: 34, warnings: [30, 31], spoken: true },
    }),
    // "Near the statue in the middle of the 1st level."
    vault("TQ_STONEBOARD_4", 90, Vault {
        quest: 276, code: "QNO_TQ_STONEBOARD_4", region: TOMB[0], middle: (-37, 5608), time: FOUR_FOES,
        foes: &[foe(22640, 8), foe(22641, 11), foe(22642, 14), foe(22643, 17)],
        lines: Lines { share: 23, leader: 24, transport: 29, taken: 0, begun: 28, warnings: [26, 27], spoken: false },
    }),
    // "In the central cavern of the 3rd floor."
    vault("TQ_ORNAMENT_4", 95, Vault {
        quest: 287, code: "QNO_TQ_ORNAMENT_4", region: TOMB[2], middle: (0, 0), time: FOUR_FOES,
        foes: &[foe(22644, 6), foe(22645, 9), foe(22646, 12), foe(22647, 15)],
        lines: Lines { share: 21, leader: 22, transport: 27, taken: 0, begun: 26, warnings: [24, 25], spoken: false },
    }),
    // "A secret passageway that leads to where JeonUk the Black Tortoise is": the place of the
    // northern guardian on the fifth level. The others come to it, in the order of the texts.
    vault("TQ_GENERALORDER_4", 99, Vault {
        quest: 294, code: "QNO_TQ_GENERALORDER_4", region: TOMB[4], middle: (268, 15841), time: FOUR_FOES,
        foes: &[foe(22648, 6), foe(22649, 9), foe(22651, 12), foe(22650, 15)],
        lines: Lines { share: 26, leader: 30, transport: 31, taken: 0, begun: 24, warnings: [22, 23], spoken: true },
    }),
    // The client has a world for each of the three. Here all of them come to the place where ShinMoo
    // stands in the field, which is a local choice.
    vault("TQ_BAEKRYEONG_17", 100, Vault {
        quest: 311, code: "QNO_TQ_BAEKRYEONG_17", region: TOMB[4], middle: (-1215, -950), time: FOUR_FOES,
        foes: &[foe(22653, 7), foe(22652, 10), foe(22654, 13)],
        lines: Lines { share: 25, leader: 26, transport: 28, taken: 0, begun: 21, warnings: [19, 20], spoken: true },
    }),
];

fn of_quest(quest: u32) -> Option<(&'static Arena, &'static Vault)> {
    VAULTS.iter().find_map(|arena| Some((arena, arena.vault.as_ref().filter(|vault| vault.quest == quest)?)))
}

fn beside(region: u16, marker: (i16, i16), x: f32, z: f32) -> LocalPosition {
    LocalPosition(region.into(), Vector3::new(f32::from(marker.0) + x, 0., f32::from(marker.1) + z))
}

impl Vault {
    fn at(&self, x: f32, z: f32) -> LocalPosition {
        beside(self.region, self.middle, x, z)
    }

    pub(super) fn entrance(&self) -> Position {
        Position::new(self.at(0., 0.).to_global(), Heading::from(0u16))
    }

    pub(super) fn holds(&self, region: Region) -> bool {
        region.id() == self.region
    }

    fn key(&self, line: u8) -> String {
        format!("SN_TALK_{}_{line:02}", self.code)
    }

    fn refusal(&self, refusal: Refusal) -> Option<String> {
        let line = match refusal {
            Refusal::PartyMustShare => self.lines.share,
            Refusal::NotLeader => self.lines.leader,
            Refusal::Riding => self.lines.transport,
            Refusal::Elsewhere => self.lines.taken,
            _ => 0,
        };
        (line != 0).then(|| self.key(line))
    }

    #[cfg(test)]
    pub(super) fn monsters(&self) -> impl Iterator<Item = u32> + '_ {
        self.foes.iter().map(|foe| foe.monster)
    }

    /// Every speech of the fight.
    #[cfg(test)]
    pub(super) fn keys(&self) -> Vec<String> {
        let Lines { share, leader, transport, taken, begun, warnings, .. } = self.lines;
        let foes = self.foes.iter().flat_map(|foe| [foe.comes, foe.falls, foe.wins]);
        [share, leader, transport, taken, begun].into_iter().chain(warnings).chain(foes)
            .filter(|&line| line != 0).map(|line| self.key(line)).collect()
    }
}

/// Where the party and its foes stand on the loaded map.
#[derive(Clone)]
pub(super) struct Ground {
    pub(super) arrival: Position,
    pub(super) middle: GlobalLocation,
    pub(super) height: f32,
}

impl Ground {
    pub(super) fn read(vault: &Vault, navmesh: &Navmesh) -> Result<Self, String> {
        Self::around(vault.region, vault.middle, navmesh)
    }

    pub(super) fn around(region: u16, marker: (i16, i16), navmesh: &Navmesh) -> Result<Self, String> {
        if !navmesh.has_region(region.into()) {
            return Err("its map is not loaded".into());
        }
        let stands = |x: f32, z: f32| {
            let place = beside(region, marker, x, z).to_global();
            let height = navmesh.walkable_height(place.to_location())?;
            (place.region().id() == region).then(|| Position::new(place.to_location().with_y(height), Heading::from(0u16)))
        };
        // The nearest place to the marker with room around it.
        let around = |x: f32, z: f32| {
            let middle = stands(x, z)?;
            (0..12)
                .map(|step| f32::to_radians(step as f32 * 30. + 180.))
                .filter_map(|angle| stands(x + ARRIVAL * angle.sin(), z + ARRIVAL * angle.cos()))
                .find(|arrival| navmesh.clear_segment(arrival, &middle, |_| true))
                .map(|arrival| Self { arrival, middle: middle.location(), height: middle.position().y })
        };
        let mut steps: Vec<(i32, i32)> = (-SEARCH..=SEARCH).flat_map(|x| (-SEARCH..=SEARCH).map(move |z| (x, z))).collect();
        steps.sort_by_key(|(x, z)| x * x + z * z);
        steps.into_iter().find_map(|(x, z)| around(x as f32 * 50., z as f32 * 50.)).ok_or("nobody can stand there".into())
    }

    #[cfg(test)]
    pub(super) fn flat(vault: &Vault) -> Self {
        let arrival = Position::new(vault.at(0., -ARRIVAL).to_global(), Heading::from(0u16));
        Self { arrival, middle: vault.entrance().location(), height: 0. }
    }
}

pub(super) fn prepare(mut instances: ResMut<Instances>, settings: Res<GameConfig>, navmesh: Res<Navmesh>) {
    if instances.vaults.is_some() {
        return;
    }
    let mut open = BTreeMap::new();
    for arena in &VAULTS {
        let Some(vault) = &arena.vault else { continue };
        let ground = if settings.disabled_regions.contains(&vault.region) {
            Err("its region is disabled".into())
        } else {
            Ground::read(vault, &navmesh)
        };
        match ground {
            Ok(ground) => {
                open.insert(vault.quest, Arc::new(ground));
            },
            Err(reason) => tracing::warn!(name = arena.name, %reason, "This quest fight stays closed"),
        }
    }
    instances.vaults = Some(open);
}

/// One of the foes fell while this player was in the fight, dead or alive.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FoeFell {
    pub(crate) player: Entity,
    pub(crate) quest: u32,
    /// Its place in the order, from 0.
    pub(crate) number: u8,
}

/// The course of one fight.
pub(super) struct Run {
    ground: Arc<Ground>,
    entered: Duration,
    began: Option<Duration>,
    foe: usize,
    next_at: Option<Duration>,
    called: Duration,
    warned: usize,
    home_at: Option<Duration>,
}

/// "Teleport available to players who are currently playing the quest and those who have completed it."
fn may_come(journal: Option<&QuestJournal>, quest: u32) -> bool {
    let state = journal.and_then(|journal| journal.state(quest));
    matches!(state, Some(QuestState::Hunting | QuestState::Ready | QuestState::Completed))
}

fn open(door: &mut Door, journals: &Query<&QuestJournal>, leader: Entity, quest: u32) -> Result<(), Refusal> {
    let (arena, vault) = of_quest(quest).ok_or(Refusal::Closed)?;
    if let Some(refusal) = door.unfit(leader, arena) {
        return Err(refusal);
    }
    let (party, members, settings) = door.parties.formed(leader).ok_or(Refusal::PartyMustShare)?;
    if settings & 3 != 3 {
        return Err(Refusal::PartyMustShare);
    }
    if members.first() != Some(&leader) {
        return Err(Refusal::NotLeader);
    }
    if door.instances.copies.values().any(|copy| copy.party == Some(party)) {
        return Err(Refusal::Elsewhere);
    }
    if journals.get(leader).ok().and_then(|journal| journal.state(quest)) != Some(QuestState::Hunting) {
        return Err(Refusal::Closed);
    }
    let place = *door.players.get(leader).map_err(|_| Refusal::Busy)?.position;
    let near = |member: Entity| door.players.get(member).is_ok_and(|row| row.position.gap_to(&place) <= PARTY_RANGE_SQUARED);
    let party_members: Vec<Entity> = members.iter().copied()
        .filter(|&member| {
            member == leader || near(member) && may_come(journals.get(member).ok(), quest) && door.unfit(member, arena).is_none()
        })
        .take(arena.capacity())
        .collect();
    if door.instances.admissions.iter().any(|admission| party_members.contains(&admission.player())) {
        return Err(Refusal::Busy);
    }
    let ground = door.instances.vaults.as_ref().and_then(|grounds| grounds.get(&quest)).cloned().ok_or(Refusal::Closed)?;
    if door.instances.copies_of(arena) >= MAX_COPIES {
        return Err(Refusal::Full);
    }
    let number = door.instances.last_number.checked_add(1).and_then(NonZeroU32::new).ok_or(Refusal::Closed)?;
    let characters: BTreeSet<u32> =
        party_members.iter().filter_map(|&member| Some(door.players.get(member).ok()?.player.character.id)).collect();
    let now = door.now();
    let arrival = ground.arrival;
    door.instances.last_number = number.get();
    door.instances.copies.insert(number.get(), MapCopy {
        arena,
        fight: None,
        trial: None,
        shadows: None,
        scene: None,
        vault: Some(Run {
            ground, entered: now, began: None, foe: 0, next_at: None, called: now, warned: 0, home_at: None,
        }),
        party: Some(party),
        entered: characters,
        anchor: arrival.inside(Copied::new(number, arrival.position())),
        stage: Stage::Waiting, news: Default::default(),
        // `run` ends it before.
        closes_at: now + vault.time + LOADING + FAREWELL * 2,
        warned: 0,
        empty_since: None,
    });
    for member in party_members {
        door.teleport(member, false, |place| arrival.inside(Copied::new(number, place.position())), |_| {});
    }
    Ok(())
}

pub(super) fn enter(mut requests: MessageReader<EnterTrial>, journals: Query<&QuestJournal>, mut door: Door) {
    for request in requests.read() {
        let Some((_, vault)) = of_quest(request.quest) else { continue };
        let Err(refusal) = open(&mut door, &journals, request.player, request.quest) else { continue };
        tracing::info!(quest = request.quest, ?refusal, "A quest fight refuses a player");
        let Ok(row) = door.players.get(request.player) else { continue };
        match vault.refusal(refusal) {
            Some(key) if vault.lines.spoken => show_message(row.client, key),
            Some(text_key) => row.client.send(QuestNotice { text_key }),
            // The receiver at 00DC86D0 shows the text of the code without asking for a request.
            None => row.client.send(GateTravelResult::Failure { code: refusal.enter_code() }),
        }
    }
}

struct Guest {
    player: Entity,
    ready: bool,
    alive: bool,
}

pub(super) fn run(
    mut door: Door,
    mut deaths: MessageReader<EntityDeath>,
    clients: Query<&Client>,
    mut monsters: Query<(Entity, &GameEntity, &Position, &Health, &mut GoalTracker), (With<Monster>, Without<Player>)>,
    mut spawns: MessageWriter<SpawnMonster>,
    mut fallen: MessageWriter<FoeFell>,
    mut commands: Commands,
) {
    let deaths: Vec<Entity> = deaths.read().map(|death| death.died.0).collect();
    if !door.instances.copies.values().any(|copy| copy.vault.is_some()) {
        return;
    }
    let now = door.now();
    let dead: Vec<(u32, u32)> = deaths.into_iter()
        .filter_map(|entity| monsters.get(entity).ok())
        .map(|(_, body, place, ..)| (place.copy_number(), body.ref_id))
        .collect();
    let mut living: HashMap<u32, Vec<Entity>> = HashMap::new();
    for (entity, _, place, health, _) in &monsters {
        if place.copy_number() != 0 && !health.is_dead() {
            living.entry(place.copy_number()).or_default().push(entity);
        }
    }
    let mut leaving = Vec::new();
    for (&number, copy) in &mut door.instances.copies {
        let (Some(vault), Some(run)) = (&copy.arena.vault, &mut copy.vault) else { continue };
        let guests: Vec<Guest> = door.players.iter().filter(|row| row.stays_in(number))
            .map(|row| Guest {
                player: row.entity,
                ready: !row.recovering && row.player.character.state == SpawningState::Finished,
                alive: !row.health.is_dead(),
            })
            .collect();
        if guests.is_empty() {
            // All of them left by a scroll, a revival in the town or the end of the fight.
            if run.began.is_some() || now >= run.entered + ON_THE_WAY {
                copy.closes_at = now;
            }
            continue;
        }
        if let Some(at) = run.home_at {
            if now >= at {
                leaving.extend(guests.iter().filter(|guest| guest.ready).map(|guest| guest.player));
            }
            continue;
        }
        let tell = |line: u8| {
            for client in guests.iter().filter_map(|guest| clients.get(guest.player).ok()) {
                client.send(QuestNotice { text_key: vault.key(line) });
            }
        };
        let here = living.get(&number).map_or(&[][..], Vec::as_slice);
        let Some(began) = run.began else {
            let all = guests.iter().all(|guest| guest.ready);
            if all || guests.iter().any(|guest| guest.ready) && now >= run.entered + LOADING {
                run.began = Some(now);
                run.next_at = Some(now);
                copy.closes_at = now + vault.time + FAREWELL * 2;
                tell(vault.lines.begun);
            }
            continue;
        };
        let Some(foe) = vault.foes.get(run.foe) else { continue };
        if run.next_at.is_none() && dead.contains(&(number, foe.monster)) {
            tell(foe.falls);
            let fell = |guest: &Guest| FoeFell { player: guest.player, quest: vault.quest, number: run.foe as u8 };
            fallen.write_batch(guests.iter().map(fell).collect::<Vec<_>>());
            run.foe += 1;
            if run.foe == vault.foes.len() {
                run.home_at = Some(now + FAREWELL);
            } else {
                run.next_at = Some(now + BETWEEN);
            }
            continue;
        }
        let left = (began + vault.time).saturating_sub(now);
        if left.is_zero() {
            tell(foe.wins);
            for &foe in here {
                commands.entity(foe).try_despawn();
            }
            run.home_at = Some(now + DEFEAT);
            continue;
        }
        let passed = WARNINGS.iter().filter(|&&warning| left <= warning).count();
        if passed > run.warned {
            run.warned = passed;
            tell(vault.lines.warnings[passed - 1]);
        }
        let lost = run.next_at.is_none() && here.is_empty() && now >= run.called + APPEARING;
        if lost || run.next_at.is_some_and(|at| now >= at) {
            run.next_at = None;
            run.called = now;
            spawns.write(SpawnMonster {
                ref_id: foe.monster, location: run.ground.middle, beside: Some(copy.anchor), spawner: None, rarity: None,
            });
            if !lost {
                tell(foe.comes);
            }
        }
        // It looks for the party by itself.
        let targets: Vec<Entity> = guests.iter().filter(|guest| guest.ready && guest.alive).map(|guest| guest.player).collect();
        for &foe in here {
            let Ok((.., mut goal)) = monsters.get_mut(foe) else { continue };
            if let Some(&target) = targets.choose(&mut rand::rng()).filter(|_| !goal.has_goal()) {
                goal.switch_goal(AgentGoal::attacking(target));
            }
        }
    }
    for player in leaving {
        door.send_home_alive(player);
    }
}
