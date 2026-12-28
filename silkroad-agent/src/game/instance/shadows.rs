//! The Dungeon of Vicious Shadows: a party pays with tickets, starts the clock and releases bosses
//! at the stones (766A, B66A and 366A). See docs/systems/vicious-shadows.md.
use super::data::Arena;
use super::door::{Door, Refusal};
use super::{Instances, MapCopy, Stage};
use crate::agent::component::Agent;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NpcBundle;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::event::SpawnMonster;
use crate::ext::{EntityIdPool, Navmesh, NpcPositionList};
use crate::game::inventory::checkout::{Draft, Receipt, Store};
use crate::game::party::{self, Parties, PartyPeer};
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::world::spawning::{npc_headings, npc_spawn_key};
use crate::world::WorldData;
use bevy::prelude::*;
use cgmath::{Vector2, Vector3};
use silkroad_definitions::Region;
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, Inventory, LocalPosition, MainInventorySlot, SpawningState};
use silkroad_protocol::dungeon::{codes::shadows as codes, menu, ShadowsNotice, ShadowsReply, ShadowsRequest};
use silkroad_protocol::world::NPC_MENU_BIT_TALK_END;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot::Sender;

/// GATE_BOSS_DUNGEON in teleportdata.txt, the gate of the priest.
pub(super) const PRIEST_GATE: u16 = 340;
/// The Mysterious Priest in seven towns.
pub(super) const PRIEST: u32 = 42398;
const REGION: u16 = 0x801a;
/// Gate 341 in teleportdata.txt.
const ENTRANCE: Vector3<f32> = Vector3::new(958., -134., 1213.);
/// itemdata.txt: the tickets of the Item Mall, of its bonus shop and of events.
pub(super) const TICKETS: [u32; 3] = [42254, 42255, 42422];

/// gameworlddata.txt and gameworldconfigdata.txt, world 128 (INS_BOSS_DUNGEON).
const WORLD: u16 = 128;
pub(super) const MAX_COPIES: usize = 100;
const PLAY: Duration = Duration::from_secs(30 * 60);
const WAIT: Duration = Duration::from_secs(140 * 60);
const MOST_RELEASES: u8 = 5;
const START_WARNINGS: [u64; 5] = [30, 20, 10, 5, 1];
const END_WARNINGS: [u64; 3] = [10, 5, 1];
/// UIIT_MSG_BOSS_DUNGEON_SUMMON_COUNT: "After five seconds, %s will appear".
const APPEARING: Duration = Duration::from_secs(5);

/// The sealing stones, each with its boss.
pub(super) const STONES: [(u32, u32); 5] =
    [(42400, 42388), (42401, 42389), (42402, 42390), (42403, 42391), (42404, 42392)];
/// The Sacrificed Slave, whose speech is about the start.
pub(super) const SLAVE: u32 = 42399;
/// The stone back to the town.
pub(super) const EXIT: u32 = 42469;

/// teleportlink.txt: level 70 and more.
pub(super) static DUNGEON: Arena = Arena {
    name: "vicious-shadows", gate: 341, manager: PRIEST, party: true, levels: (70, u8::MAX), tomb: None, trial: None,
    hole: None,
    vault: None, scene: None, shadows: true,
};

pub(super) fn entrance() -> Position {
    Position::new(LocalPosition(REGION.into(), ENTRANCE).to_global(), Heading::from(0u16))
}

/// Whether this region is only there in copies.
pub(crate) fn in_shadows(region: Region) -> bool {
    region.id() == REGION
}

/// Nobody leaves the party in there, and nobody is put out of it.
pub(crate) fn binds_party(position: &Position) -> bool {
    position.copy_number() != 0 && (in_shadows(position.position().region()) || super::on_battlefield(position))
}

/// Something that stands in every copy, with its options.
pub(super) struct Stand {
    pub(super) ref_id: u32,
    pub(super) place: GlobalPosition,
    pub(super) heading: u16,
    pub(super) option: u8,
    pub(super) agent: Agent,
}

pub(super) struct Ground {
    pub(super) stands: Vec<Stand>,
    /// Where the boss of each stone appears.
    pub(super) bosses: [GlobalPosition; STONES.len()],
}

/// Local choice, because the data has no place: the first spot this far away that has the same floor.
fn beside(place: GlobalPosition, distance: f32, navmesh: &Navmesh) -> Option<GlobalPosition> {
    (0..8).find_map(|eighth| {
        let angle = eighth as f32 * std::f32::consts::FRAC_PI_4;
        let spot = GlobalLocation(place.to_location().0 + Vector2::new(angle.sin(), angle.cos()) * distance);
        if spot.region() != place.region() {
            return None;
        }
        let floor = navmesh.dungeon_floor(spot.with_y(place.0.y))?;
        let there = spot.with_y(floor);
        let level = (floor - place.0.y).abs() < 20.;
        (level && navmesh.clear_segment(&Position::new(place, Heading(0.)), &Position::new(there, Heading(0.)), |_| true))
            .then_some(there)
    })
}

const SLAVE_DISTANCE: f32 = 40.;
const BOSS_DISTANCE: f32 = 40.;

impl Ground {
    pub(super) fn read(npcs: &NpcPositionList, navmesh: &Navmesh) -> Result<Self, String> {
        if !navmesh.has_region(REGION.into()) {
            return Err("its map is not loaded".into());
        }
        let headings = npc_headings();
        let stand = |ref_id: u32, option: u8| -> Result<Stand, String> {
            let model = WorldData::characters().find_id(ref_id).filter(|model| model.common.service);
            let model = model.ok_or_else(|| format!("{ref_id} is not in the client data"))?;
            let spawn = npcs.iter().find(|spawn| spawn.npc_id == ref_id && spawn.region == REGION);
            let spawn = spawn.ok_or_else(|| format!("{ref_id} has no place"))?;
            let key = npc_spawn_key(ref_id, spawn.region, spawn.x, spawn.y, spawn.z);
            Ok(Stand {
                ref_id,
                place: LocalPosition(REGION.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global(),
                heading: headings.get(&key).copied().unwrap_or_default(),
                option,
                agent: Agent::from_character_data(model),
            })
        };
        let mut stands = vec![stand(EXIT, menu::LEAVE_SHADOWS)?];
        let arrival = entrance().position();
        let mut bosses = [arrival; STONES.len()];
        for (spot, (stone, boss)) in bosses.iter_mut().zip(STONES) {
            let stone = stand(stone, menu::RELEASE_SHADOW)?;
            if WorldData::characters().find_id(boss).is_none_or(|model| !model.common.service || model.hp == 0) {
                return Err(format!("{boss} is not in the client data"));
            }
            *spot = beside(stone.place, BOSS_DISTANCE, navmesh).ok_or_else(|| format!("{boss} has no floor"))?;
            stands.push(stone);
        }
        let slave = WorldData::characters().find_id(SLAVE).ok_or("the slave is not in the client data")?;
        stands.push(Stand {
            ref_id: SLAVE,
            place: beside(arrival, SLAVE_DISTANCE, navmesh).ok_or("the slave has no floor")?,
            heading: 0,
            option: menu::START_SHADOWS,
            agent: Agent::from_character_data(slave),
        });
        Ok(Self { stands, bosses })
    }

    /// Puts everything into the copy of this position. None if no unique ID is left.
    fn furnish(&self, anchor: Position, ids: &mut EntityIdPool, commands: &mut Commands) -> Option<()> {
        let mut free = Vec::new();
        for _ in &self.stands {
            free.push(ids.request_id()?);
        }
        for (stand, uid) in self.stands.iter().zip(free) {
            let mask = 1 << NPC_MENU_BIT_TALK_END | 1 << stand.option;
            let place = anchor.beside(stand.place, Heading(0.));
            commands.spawn(NpcBundle::in_copy(uid, stand.ref_id, stand.heading, mask, stand.agent, place));
        }
        Some(())
    }
}

pub(super) fn prepare(
    mut instances: ResMut<Instances>, navmesh: Res<Navmesh>, npcs: Option<Res<NpcPositionList>>,
) {
    if instances.shadows.is_some() {
        return;
    }
    let ground = npcs.ok_or_else(|| "the places of the NPCs are not loaded".to_owned())
        .and_then(|npcs| Ground::read(&npcs, &navmesh));
    if let Err(reason) = &ground {
        tracing::warn!(%reason, "The Dungeon of Vicious Shadows stays closed");
    }
    instances.shadows = Some(ground.ok().map(Arc::new));
}

/// The state of one copy, beside its stage.
pub(super) struct Run {
    ground: Arc<Ground>,
    released: u8,
    /// Released bosses that have not appeared yet, as time and stone.
    coming: Vec<(Duration, usize)>,
}

impl Run {
    /// A new copy and its furniture.
    pub(super) fn open(
        ground: Arc<Ground>, party: u32, anchor: Position, now: Duration, ids: &mut EntityIdPool, commands: &mut Commands,
    ) -> Option<MapCopy> {
        ground.furnish(anchor, ids, commands)?;
        Some(MapCopy {
            arena: &DUNGEON,
            fight: None,
            trial: None,
            vault: None,
            scene: None,
            shadows: Some(Self { ground, released: 0, coming: Vec::new() }),
            party: Some(party),
            entered: Default::default(),
            anchor,
            stage: Stage::Waiting, news: Default::default(),
            // The time of play begins later, at the latest when the wait is over.
            closes_at: now + WAIT + PLAY,
            warned: u64::MAX,
            empty_since: None,
        })
    }
}

/// "Party members can enter now", in the words of the client for this world.
pub(super) const OPENED: silkroad_protocol::world::GameNotification =
    silkroad_protocol::world::GameNotification::TombDepthChosen { world: WORLD };

/// A ticket on its way out of the bag.
pub(super) struct Payment {
    player: Entity,
    reply: Reply,
}

/// Resolves the admission when the ticket is really gone. The admission has the answer for the
/// player, also when nothing could be stored.
pub(in crate::game) struct Reply(Option<Sender<Result<bool, sqlx::Error>>>);

impl Reply {
    /// Also for a player who left while the ticket was taken.
    pub(in crate::game) fn paid(&mut self) {
        if let Some(paid) = self.0.take() {
            let _ = paid.send(Ok(true));
        }
    }
}

impl Payment {
    pub(super) fn new(player: Entity, paid: Sender<Result<bool, sqlx::Error>>) -> Self {
        Self { player, reply: Reply(Some(paid)) }
    }
}

fn ticket(bag: &Inventory) -> Option<MainInventorySlot> {
    bag.items()
        .find(|(slot, item)| matches!(slot, MainInventorySlot::Bag(_)) && TICKETS.contains(&item.reference.common.ref_id))
        .map(|(slot, _)| slot)
}

/// Whether this player can pay. A paid entry that failed is still open.
pub(super) fn can_pay(instances: &Instances, character: u32, bag: &Inventory) -> Result<(), Refusal> {
    if instances.prepaid.contains(&character) || ticket(bag).is_some() { Ok(()) } else { Err(Refusal::NoTicket) }
}

/// Takes the ticket like every other item, with the row in the database. Whatever fails here drops
/// the sender, and `door::settle` refuses the entry.
pub(super) fn pay(
    mut instances: ResMut<Instances>,
    mut players: Query<(&Client, &Player, &mut PlayerInventory, &GoldPouch)>,
    mut store: Store,
) {
    for Payment { player: entity, reply } in instances.payments.drain(..) {
        let Ok((client, player, mut bag, gold)) = players.get_mut(entity) else { continue };
        let mut draft = Draft::new(&bag, *gold);
        let Some(slot) = ticket(&bag).filter(|&slot| draft.inventory.take_from_slot(slot, 1).is_ok()) else { continue };
        draft.show_rest(slot);
        store.submit(entity, player, &mut bag, draft, Receipt::Ticket(reply), client);
    }
}

/// Who has the window of the dungeon.
pub(super) struct Window {
    copy: u32,
    /// False during a loading screen, where the client drops messages.
    open: bool,
}

fn tell(door: &Door, number: u32, notice: &ShadowsNotice) {
    for (&player, window) in &door.instances.windows {
        if window.open && window.copy == number {
            if let Ok(row) = door.players.get(player) {
                row.client.send(notice.clone());
            }
        }
    }
}

/// Whether the player stands next to this thing in the same copy.
fn near(door: &Door, player: Entity, reference: u32) -> bool {
    door.players.get(player).is_ok_and(|row| {
        door.npcs.iter().any(|(object, _, place, _)| {
            object.ref_id == reference && row.position.gap_to(place) < MAX_TARGET_DISTANCE
        })
    })
}

impl MapCopy {
    fn begin(&mut self, now: Duration) {
        self.stage = Stage::Fighting { wave: 0, since: now };
        self.closes_at = now + PLAY;
        self.warned = u64::MAX;
    }
}

/// The client has no word for "only the leader", so everybody inside may start.
fn start(door: &mut Door, player: Entity, number: u32) -> Result<(), u16> {
    let (now, close) = (door.now(), near(door, player, SLAVE));
    let copy = door.instances.copies.get_mut(&number).ok_or(codes::NO_WORLD)?;
    if !close || copy.stage != Stage::Waiting {
        return Err(codes::CANNOT_START);
    }
    copy.begin(now);
    tell(door, number, &ShadowsNotice::Started);
    Ok(())
}

fn release(door: &mut Door, player: Entity, number: u32, stone: u32) -> Result<(), u16> {
    let now = door.now();
    let index = STONES.iter().position(|&(reference, _)| reference == stone).ok_or(codes::NO_MONSTER)?;
    if !near(door, player, stone) {
        return Err(codes::NO_MONSTER);
    }
    let name = door.players.get(player).map_err(|_| codes::NOT_INSIDE)?.player.character.name.clone();
    let copy = door.instances.copies.get_mut(&number).ok_or(codes::NO_WORLD)?;
    let playing = matches!(copy.stage, Stage::Fighting { .. }) && now < copy.closes_at;
    let run = copy.shadows.as_mut().ok_or(codes::NO_WORLD)?;
    if !playing {
        return Err(codes::NOT_PLAYING);
    }
    if run.released >= MOST_RELEASES {
        return Err(codes::NO_RELEASE_LEFT);
    }
    run.released += 1;
    run.coming.push((now + APPEARING, index));
    tell(door, number, &ShadowsNotice::Released { player: name, monster: STONES[index].1 });
    Ok(())
}

/// 766A.
pub(super) fn requests(mut requests: MessageReader<PlayerInputEvent<ShadowsRequest>>, mut door: Door) {
    let mut left = HashSet::new();
    for request in requests.read() {
        let player = request.player;
        let Ok(row) = door.players.get(player) else { continue };
        if row.recovering || row.health.is_dead() || left.contains(&player) {
            continue;
        }
        let number = row.position.copy_number();
        let inside = door.instances.copies.get(&number).is_some_and(|copy| copy.shadows.is_some());
        let (kind, outcome) = match request.input {
            ShadowsRequest::Start if inside => (ShadowsReply::START, start(&mut door, player, number)),
            ShadowsRequest::Release { stone } if inside => {
                (ShadowsReply::RELEASE, release(&mut door, player, number, stone))
            },
            ShadowsRequest::Leave if inside && near(&door, player, EXIT) => {
                left.insert(player);
                // "You will leave your party automatically."
                door.instances.deserters.push(player);
                door.send_home(player, |client| client.send(ShadowsReply::success(ShadowsReply::LEAVE)));
                continue;
            },
            ShadowsRequest::Start => (ShadowsReply::START, Err(codes::NOT_INSIDE)),
            ShadowsRequest::Release { .. } => (ShadowsReply::RELEASE, Err(codes::NOT_INSIDE)),
            ShadowsRequest::Leave => (ShadowsReply::LEAVE, Err(codes::NOT_INSIDE)),
        };
        if let Ok(row) = door.players.get(player) {
            row.client.send(match outcome {
                Ok(()) => ShadowsReply::success(kind),
                Err(code) => ShadowsReply::failure(kind, code),
            });
        }
    }
}

pub(super) fn desert(mut instances: ResMut<Instances>, mut parties: ResMut<Parties>, players: Query<PartyPeer>) {
    for player in instances.deserters.drain(..) {
        party::remove(&mut parties, &players, player, 2);
    }
}

/// The shortest warning that is due, so that nobody reads four at once.
fn due(warnings: &[u64], left: Duration, warned: &mut u64) -> Option<u32> {
    let minutes = warnings.iter().copied().rfind(|&minutes| left <= Duration::from_secs(minutes * 60))?;
    (minutes < *warned).then(|| {
        *warned = minutes;
        minutes as u32
    })
}

/// The clock of every copy: the start by itself, the warnings and the bosses that appear.
pub(super) fn run(mut door: Door, mut spawns: MessageWriter<SpawnMonster>) {
    let now = door.now();
    let mut notices = Vec::new();
    for (&number, copy) in &mut door.instances.copies {
        if copy.shadows.is_none() || now >= copy.closes_at {
            continue;
        }
        let left = copy.closes_at - now;
        if copy.stage == Stage::Waiting {
            let wait = left.saturating_sub(PLAY);
            if wait.is_zero() {
                copy.begin(now);
                notices.push((number, ShadowsNotice::Started));
            } else if let Some(minutes) = due(&START_WARNINGS, wait, &mut copy.warned) {
                notices.push((number, ShadowsNotice::StartsIn { minutes }));
            }
        } else if let Some(minutes) = due(&END_WARNINGS, left, &mut copy.warned) {
            notices.push((number, ShadowsNotice::ClosesIn { minutes }));
        }
        let anchor = copy.anchor;
        let Some(run) = &mut copy.shadows else { continue };
        let ground = &run.ground;
        run.coming.retain(|&(at, index)| {
            if now < at {
                return true;
            }
            let place = ground.bosses[index];
            spawns.write(SpawnMonster {
                ref_id: STONES[index].1, location: place.to_location(), beside: Some(anchor.beside(place, Heading(0.))),
                spawner: None, rarity: None,
            });
            false
        });
    }
    for (number, notice) in notices {
        tell(&door, number, &notice);
    }
}

/// Opens the window for everybody who arrives, and closes it for everybody who is gone, whichever
/// way they took.
pub(super) fn inform(mut door: Door) {
    let now = door.now();
    let Door { players, instances, .. } = &mut door;
    let Instances { copies, windows, .. } = &mut **instances;
    if windows.is_empty() && !copies.values().any(|copy| copy.shadows.is_some()) {
        return;
    }
    let mut known: HashMap<Entity, Window> = std::mem::take(windows);
    for row in players.iter() {
        let mut window = known.remove(&row.entity);
        if row.recovering || row.player.character.state != SpawningState::Finished {
            if let Some(window) = &mut window {
                window.open = false;
            }
        } else {
            let number = row.position.copy_number();
            let inside = copies.get(&number).and_then(|copy| Some((copy, copy.shadows.as_ref()?)));
            if window.as_ref().is_some_and(|window| !window.open || window.copy != number || inside.is_none()) {
                row.client.send(ShadowsNotice::Closed);
                window = None;
            }
            if let (Some((copy, run)), None) = (inside, &window) {
                let running = copy.stage != Stage::Waiting;
                let left = if running { copy.closes_at.saturating_sub(now) } else { PLAY };
                row.client.send(ShadowsNotice::State {
                    seconds: left.as_secs() as u32,
                    running: running.into(),
                    max_releases: MOST_RELEASES,
                    released: run.released,
                });
                window = Some(Window { copy: number, open: true });
            }
        }
        if let Some(window) = window {
            windows.insert(row.entity, window);
        }
    }
}
