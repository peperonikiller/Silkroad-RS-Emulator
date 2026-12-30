//! Who may enter a copy, and the way in and out.
use super::data::{Arena, MAX_COPIES};
use super::forgotten::HoleGate;
use super::stone::StoneBundle;
use super::{arabia, cave, entries, forgotten, shadows, trial, Instances, MapCopy, Stage, TOWN_MANAGER};
use crate::agent::component::Agent;
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::{NpcBundle, NPC};
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::{Copied, Position};
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::ext::{DbPool, EntityIdPool};
use crate::game::companions::PetKeeper;
use crate::game::exchange::Exchanges;
use crate::game::free_pvp::FreePvp;
use crate::game::jobs::side_of;
use crate::game::party::Parties;
use crate::game::recovery::{start_teleport, Recovery, ReturnGate, ReturnPointSave};
use crate::game::stall::Stalls;
use crate::game::arena::Contestant;
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use bevy::ecs::query::QueryData;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_game_base::{Heading, SpawningState};
use silkroad_protocol::dungeon::{codes, menu, CallAnswerReply};
use silkroad_protocol::world::{GameNotification, GateTravel, GateTravelResult, GateTravelTarget};
use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    Dead,
    Busy,
    Level,
    JobOutfit,
    /// The same, in the words of the Dungeon of Vicious Shadows.
    OutfitForbidden,
    Riding,
    NotInTown,
    /// Already in a copy, or the party has one of another battlefield.
    Elsewhere,
    PartyNotAllowed,
    PartyMustShare,
    NotLeader,
    Full,
    NoEntryLeft,
    Over,
    Closed,
    TooFar,
    /// The tomb is only for a party.
    NoParty,
    /// The party leader enters the tomb first and chooses the depth for all.
    LeaderChooses,
    /// The same as `NoEntryLeft`, in the words of the tomb.
    TombEntriesUsed,
    /// A Dimension Hole needs a party.
    HoleNeedsParty,
    TooEarly,
    InvalidItem,
    /// The Dungeon of Vicious Shadows costs a ticket.
    NoTicket,
}

impl Refusal {
    /// B05A and B51C.
    pub(super) fn enter_code(self) -> u16 {
        use codes::enter::*;
        match self {
            Self::Dead => DEAD,
            Self::Level => LEVEL,
            Self::Riding => RIDING,
            Self::Elsewhere => ELSEWHERE,
            Self::PartyNotAllowed => PARTY_NOT_ALLOWED,
            Self::PartyMustShare => PARTY_MUST_SHARE,
            Self::NotLeader => NOT_LEADER,
            Self::Full => FULL,
            Self::NoEntryLeft => NO_ENTRY_LEFT,
            Self::Over => OVER,
            Self::Closed => UNAVAILABLE,
            Self::TooFar => TOO_FAR,
            Self::NoParty => PARTY_OF_TWO,
            Self::LeaderChooses => LEADER_CHOOSES,
            Self::TombEntriesUsed => TOMB_ENTRIES_USED,
            Self::HoleNeedsParty => HOLE_NEEDS_PARTY,
            Self::OutfitForbidden => JOB_OUTFIT,
            Self::NoTicket => NO_TICKET,
            Self::Busy | Self::JobOutfit | Self::NotInTown | Self::TooEarly | Self::InvalidItem => BUSY,
        }
    }

    /// B04C.
    pub(super) fn item_code(self) -> u16 {
        use codes::hole::*;
        match self {
            Self::Dead => DEAD,
            Self::Busy => BUSY,
            Self::Level => LEVEL,
            Self::JobOutfit | Self::Riding => UNFIT,
            Self::NotInTown => NOT_IN_TOWN,
            Self::NotLeader => NOT_LEADER,
            Self::HoleNeedsParty => NO_PARTY,
            Self::TooEarly => TOO_EARLY,
            Self::InvalidItem => INVALID_ITEM,
            _ => UNAVAILABLE,
        }
    }

    /// B51A.
    pub(super) fn call_code(self) -> u16 {
        use codes::call::*;
        match self {
            Self::Dead => DEAD,
            Self::Level => LEVEL,
            Self::JobOutfit => JOB_OUTFIT,
            Self::Riding => RIDING,
            Self::NotInTown => NOT_IN_TOWN,
            Self::Full => FULL,
            _ => BUSY,
        }
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(super) struct Visitor {
    pub(super) entity: Entity,
    pub(super) client: &'static Client,
    pub(super) object: &'static GameEntity,
    pub(super) player: &'static mut Player,
    pub(super) position: &'static Position,
    pub(super) health: &'static Health,
    pub(super) level: &'static Leveled,
    pub(super) bag: &'static PlayerInventory,
    visibility: &'static mut Visibility,
    goals: &'static mut GoalTracker,
    queue: &'static mut AgentStateQueue,
    pvp: Option<&'static FreePvp>,
    pets: Option<&'static PetKeeper>,
    pub(super) recovering: Has<Recovery>,
    trip: Option<&'static Recovery>,
    returning: Has<PendingReturnScroll>,
    saving: Has<ReturnPointSave>,
    contestant: Has<Contestant>,
}

impl VisitorReadOnlyItem<'_, '_> {
    /// In this copy, or on a loading screen on the way into it.
    pub(super) fn stays_in(&self, copy: u32) -> bool {
        match self.trip.and_then(Recovery::destination) {
            Some(destination) => destination.copy_number() == copy,
            None => self.position.copy_number() == copy,
        }
    }
}

pub(super) enum Origin {
    Gate,
    Call { copy: u32 },
    Hole { gate: Entity },
}

/// An entry that the database is counting. The player enters after that.
pub(super) struct Admission {
    player: Entity,
    account: i32,
    character: u32,
    arena: &'static Arena,
    origin: Origin,
    taken: Receiver<Result<bool, sqlx::Error>>,
}

fn at_once<T>(answer: T) -> Receiver<Result<T, sqlx::Error>> {
    let (reply, waiting) = tokio::sync::oneshot::channel();
    let _ = reply.send(Ok(answer));
    waiting
}

#[derive(SystemParam)]
pub(super) struct Door<'w, 's> {
    pub(super) players: Query<'w, 's, Visitor>,
    pub(super) npcs: Query<'w, 's, (&'static GameEntity, &'static NPC, &'static Position, &'static Agent)>,
    gates: Query<'w, 's, (&'static ReturnGate, &'static Position)>,
    pub(super) holes: Query<'w, 's, (Entity, &'static mut HoleGate, &'static Position)>,
    pub(super) instances: ResMut<'w, Instances>,
    pub(super) parties: Res<'w, Parties>,
    pub(super) settings: Res<'w, GameConfig>,
    stalls: Res<'w, Stalls>,
    exchanges: Res<'w, Exchanges>,
    #[cfg(feature = "riding-horses")]
    rides: Res<'w, crate::game::mounts::Rides>,
    lookup: Res<'w, EntityLookup>,
    time: Res<'w, Time<Real>>,
    writes: ResMut<'w, ProgressionWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
    pub(super) ids: ResMut<'w, EntityIdPool>,
    commands: Commands<'w, 's>,
}

impl Door<'_, '_> {
    pub(super) fn now(&self) -> Duration {
        self.time.elapsed()
    }

    /// The NPC with this unique ID, if the player stands next to it.
    pub(super) fn npc_near(&self, player: Entity, uid: u32) -> Option<&NPC> {
        let (_, npc, place, _) = self.npcs.get(self.lookup.get_entity_for_id(uid)?).ok()?;
        (self.players.get(player).ok()?.position.gap_to(place) < MAX_TARGET_DISTANCE).then_some(npc)
    }

    /// Whether the player stands next to the building in front of the tomb or the temple, or next to Kerim.
    fn front_gate_near(&self, player: Entity, uid: u32, front: u16) -> bool {
        if front == arabia::KERIM_GATE {
            return self.npc_near(player, uid).is_some()
                && self.npcs.iter().any(|(object, ..)| (object.unique_id, object.ref_id) == (uid, arabia::KERIM));
        }
        let gate = self.lookup.get_entity_for_id(uid).and_then(|gate| self.gates.get(gate).ok());
        self.players.get(player).ok().zip(gate).is_some_and(|(row, (gate, place))| {
            gate.teleport_id == front && row.position.gap_to(place) < MAX_TARGET_DISTANCE
        })
    }

    pub(super) fn hole_gate_near(&self, player: Entity, uid: u32) -> Option<(Entity, &HoleGate)> {
        let (entity, gate, place) = self.holes.get(self.lookup.get_entity_for_id(uid)?).ok()?;
        (self.players.get(player).ok()?.position.gap_to(place) < MAX_TARGET_DISTANCE).then_some((entity, gate))
    }

    /// The state of the player alone, without party and entries.
    pub(super) fn unfit(&self, player: Entity, arena: &Arena) -> Option<Refusal> {
        let Ok(row) = self.players.get(player) else { return Some(Refusal::Busy) };
        #[cfg(feature = "riding-horses")]
        let riding = self.rides.mounted(player);
        #[cfg(not(feature = "riding-horses"))]
        let riding = false;
        if row.health.is_dead() {
            Some(Refusal::Dead)
        } else if row.position.copy_number() != 0 {
            Some(Refusal::Elsewhere)
        } else if row.recovering
            || row.returning
            || row.saving
            || row.contestant
            || row.player.character.state != SpawningState::Finished
            || row.bag.busy()
            || self.exchanges.busy(player)
            || self.stalls.others_inside(player).is_some()
            || row.pvp.is_some_and(|pvp| pvp.team() != 0)
        {
            Some(Refusal::Busy)
        } else if riding || row.pets.is_some_and(|pets| pets.has_cargo() || pets.leads_transport()) {
            Some(Refusal::Riding)
        } else if side_of(row.bag).is_some() {
            Some(if arena.shadows { Refusal::OutfitForbidden } else { Refusal::JobOutfit })
        } else if arena.tomb.is_none() && arena.trial.is_none() && arena.vault.is_none() && arena.scene.is_none() && !arena.shadows && !arena.is_cave()
            && !crate::world::monster_data::is_town(row.position.location().region()) {
            Some(Refusal::NotInTown)
        } else if !arena.admits(row.level) {
            Some(Refusal::Level)
        } else {
            None
        }
    }

    /// Whether another copy of this part of the tomb, the temple or the Vicious Shadows can open.
    fn has_room(&self, arena: &Arena) -> bool {
        let instances = &self.instances;
        let (open, most) = match &arena.tomb {
            Some(depth) => (instances.tombs.as_ref().is_some_and(|tombs| tombs.contains_key(&arena.gate)), depth.copies),
            None => (matches!(instances.shadows, Some(Some(_))), shadows::MAX_COPIES),
        };
        open && instances.copies_of(arena) < most
    }

    /// The open copy that this player would join, or None for a new one.
    pub(super) fn admit(&self, player: Entity, arena: &Arena) -> Result<Option<u32>, Refusal> {
        if let Some(refusal) = self.unfit(player, arena) {
            return Err(refusal);
        }
        let instances = &self.instances;
        if instances.admissions.iter().any(|admission| admission.player == player) {
            return Err(Refusal::Busy);
        }
        let party = self.parties.formed(player);
        if arena.tomb.is_some() || arena.shadows {
            let front = |arena: &Arena| arena.tomb.as_ref().map(|depth| depth.front);
            if party.is_none() && arena.tomb.as_ref().is_some_and(|depth| depth.alone) {
                // Whoever goes without a party has a copy of their own, and may come back to it.
                let character = self.players.get(player).map_err(|_| Refusal::Busy)?.player.character.id;
                let own = instances.copies.iter().find(|(_, copy)| {
                    copy.arena == arena && copy.party.is_none() && copy.entered.contains(&character) && copy.closes_at > self.now()
                });
                return match own {
                    Some((&number, _)) => Ok(Some(number)),
                    None if self.has_room(arena) => Ok(None),
                    None => Err(Refusal::Closed),
                };
            }
            let (id, members, _) = party.ok_or(Refusal::NoParty)?;
            if let Some((&number, copy)) = instances.copies.iter().find(|(_, copy)| copy.party == Some(id)) {
                return if (front(copy.arena), copy.arena.shadows) != (front(arena), arena.shadows) {
                    Err(Refusal::Elsewhere)
                } else if copy.arena != arena {
                    Err(Refusal::LeaderChooses)
                } else if copy.closes_at <= self.now() {
                    Err(Refusal::Over)
                } else if self.players.iter().filter(|row| row.stays_in(number)).count() >= arena.capacity() {
                    Err(Refusal::Full)
                } else {
                    // Whoever left may come back, for another entry.
                    Ok(Some(number))
                };
            }
            if members.first() != Some(&player) {
                return Err(Refusal::LeaderChooses);
            }
            return if self.has_room(arena) { Ok(None) } else { Err(Refusal::Closed) };
        }
        if let Some(hole) = &arena.hole {
            let (id, members, _) = party.ok_or(Refusal::HoleNeedsParty)?;
            if let Some((&number, copy)) = instances.copies.iter().find(|(_, copy)| copy.party == Some(id)) {
                return if copy.arena != arena {
                    Err(Refusal::Elsewhere)
                } else if copy.closes_at <= self.now() {
                    Err(Refusal::Over)
                } else if self.players.iter().filter(|row| row.stays_in(number)).count() >= arena.capacity() {
                    Err(Refusal::Full)
                } else {
                    Ok(Some(number))
                };
            }
            if members.first() != Some(&player) {
                return Err(Refusal::NotLeader);
            }
            let open = instances.grounds.as_ref().is_some_and(|grounds| grounds.contains_key(&hole.item));
            let space = instances.copies_of(arena) < forgotten::MAX_COPIES;
            return if open && space { Ok(None) } else { Err(Refusal::Closed) };
        }
        if arena.party {
            let (id, members, settings) = party.ok_or(Refusal::PartyMustShare)?;
            if settings & 3 != 3 {
                return Err(Refusal::PartyMustShare);
            }
            if let Some((&number, copy)) = instances.copies.iter().find(|(_, copy)| copy.party == Some(id)) {
                let character = self.players.get(player).map_err(|_| Refusal::Busy)?.player.character.id;
                return if copy.arena != arena {
                    Err(Refusal::Elsewhere)
                } else if copy.entered.contains(&character) {
                    Err(Refusal::NoEntryLeft)
                } else if copy.stage == Stage::Over || copy.closes_at <= self.now() {
                    Err(Refusal::Over)
                } else if copy.entered.len() >= arena.capacity() {
                    Err(Refusal::Full)
                } else {
                    Ok(Some(number))
                };
            }
            if members.first() != Some(&player) {
                return Err(Refusal::NotLeader);
            }
        } else if party.is_some() {
            return Err(Refusal::PartyNotAllowed);
        }
        let open = instances.fights.as_ref().is_some_and(|fights| fights.contains_key(&arena.gate));
        let copies = instances.copies.values().filter(|copy| copy.arena == arena).count();
        let manager = self.npcs.iter().any(|(object, _, place, _)| {
            object.ref_id == arena.manager && place.copy_number() == 0
        });
        if open && copies < MAX_COPIES && manager { Ok(None) } else { Err(Refusal::Closed) }
    }

    /// Count the entry. `settle` lets the player in or tells them why not.
    pub(super) fn count_entry(&mut self, player: Entity, arena: &'static Arena, origin: Origin) {
        let Ok(row) = self.players.get(player) else { return };
        let (account, character) = (row.player.user.id, row.player.character.id);
        if arena.hole.is_some() {
            // The item was the price. Nothing in the data counts these entries.
            let taken = at_once(true);
            self.instances.admissions.push(Admission { player, account, character, arena, origin, taken });
            return;
        }
        if arena.shadows {
            let taken = if self.instances.prepaid.remove(&character) {
                at_once(true)
            } else {
                let (paid, taken) = tokio::sync::oneshot::channel();
                self.instances.payments.push(shadows::Payment::new(player, paid));
                taken
            };
            self.instances.admissions.push(Admission { player, account, character, arena, origin, taken });
            return;
        }
        let (pool, gate) = ((**self.pool).clone(), arena.gate);
        let taken = self.writes.enqueue(&self.tasks, account, async move { entries::take(&pool, character, gate).await });
        self.instances.admissions.push(Admission { player, account, character, arena, origin, taken });
    }

    /// One piece for the item chest of the account.
    pub(super) fn send_item(&mut self, account: i32, (id, code): (i32, &'static str)) {
        let pool = (**self.pool).clone();
        let _ = self.writes.enqueue(&self.tasks, account, async move {
            let stored = sqlx::query(
                "INSERT INTO account_item_chest (user_id, item_ref_id, item_code, amount, source_type)
                 VALUES ($1, $2, $3, 1, $4)",
            )
            .bind(account)
            .bind(id)
            .bind(code)
            .bind(silkroad_protocol::item_chest::ITEM_CHEST_SOURCE_EVENT as i32)
            .execute(&pool)
            .await;
            if let Err(error) = stored {
                tracing::error!(account, code, %error, "Could not store an item for the item chest");
            }
        });
    }

    /// Entries left today for these characters.
    pub(super) fn read_entries(
        &mut self, characters: Vec<i32>, arena: &Arena,
    ) -> Receiver<Result<std::collections::HashMap<u32, u8>, sqlx::Error>> {
        if arena.hole.is_some() {
            return at_once(characters.into_iter().map(|character| (character as u32, 1)).collect());
        }
        let gate = arena.gate;
        let pool = (**self.pool).clone();
        self.tasks.create_task(async move { entries::left(&pool, characters, gate).await })
    }

    fn give_back(&mut self, admission: &Admission) {
        if admission.arena.hole.is_some() {
            return;
        }
        if admission.arena.shadows {
            self.instances.prepaid.insert(admission.character);
            return;
        }
        let (pool, character, gate) = ((**self.pool).clone(), admission.character, admission.arena.gate);
        let _ = self.writes.enqueue(&self.tasks, admission.account, async move {
            if let Err(error) = entries::give_back(&pool, character, gate).await {
                tracing::warn!(character, gate, %error, "Could not give a dungeon entry back");
            }
        });
    }

    fn open(&mut self, player: Entity, arena: &'static Arena) -> Option<u32> {
        if arena.tomb.is_some() {
            return self.open_tomb(player, arena);
        }
        if arena.shadows {
            return self.open_shadows(player);
        }
        if let Some(hole) = &arena.hole {
            return self.open_forgotten(player, arena, hole.item);
        }
        let entrance = arena.entrance();
        let fight = self.instances.fights.as_ref()?.get(&arena.gate)?.clone();
        let (object, npc, place, agent) = self.npcs.iter().find(|(object, _, place, _)| {
            object.ref_id == arena.manager && place.copy_number() == 0
        })?;
        let number = NonZeroU32::new(self.instances.last_number.checked_add(1)?)?;
        let here = Copied::new(number, entrance.position());
        let mut mask = 1u64 << menu::BEGIN_BATTLE;
        if self.settings.systems.dungeon_calls {
            mask |= 1 << menu::LEAVE;
            if arena.party {
                mask |= 1 << menu::CALL_PARTY;
            }
        }
        let uid = self.ids.request_id()?;
        self.commands.spawn(NpcBundle::in_copy(uid, object.ref_id, npc.raw_heading, mask, *agent, place.inside(here)));
        for &(stone, place) in &fight.morph_stones {
            let uid = self.ids.request_id()?;
            let place = Position::new(place, entrance.rotation()).inside(here);
            self.commands.spawn(NpcBundle::in_copy(uid, stone, 0, 1 << menu::TRANSFORM, Agent::default(), place));
        }
        let uid = self.ids.request_id()?;
        let place = Position::new(fight.stone.place, Heading(0.)).inside(here);
        self.commands.spawn(StoneBundle::new(uid, fight.stone.ref_id, fight.stone.health, place));
        let now = self.time.elapsed();
        self.instances.last_number = number.get();
        self.instances.copies.insert(number.get(), MapCopy {
            arena,
            party: arena.party.then(|| self.parties.formed(player).map(|(id, ..)| id)).flatten(),
            entered: BTreeSet::new(),
            anchor: entrance.inside(here),
            stage: Stage::Waiting,
            news: super::fight::News::new(now),
            closes_at: now + fight.lifetime,
            warned: fight.lifetime.as_secs() / 60,
            empty_since: None,
            fight: Some(fight),
            trial: None,
            vault: None,
            scene: None,
            shadows: None,
        });
        Some(number.get())
    }

    fn open_tomb(&mut self, player: Entity, arena: &'static Arena) -> Option<u32> {
        let tomb = self.instances.tombs.as_ref()?.get(&arena.gate)?.clone();
        let depth = arena.tomb.as_ref()?;
        let (party, members) = match self.parties.formed(player) {
            Some((party, members, _)) => (Some(party), members),
            None => (None, Default::default()),
        };
        let number = NonZeroU32::new(self.instances.last_number.checked_add(1)?)?;
        let anchor = arena.entrance().inside(Copied::new(number, arena.entrance().position()));
        tomb.furnish(anchor, &self.settings, &mut self.ids, &mut self.commands)?;
        let closes_at = self.time.elapsed() + tomb.lifetime;
        self.instances.last_number = number.get();
        self.instances.copies.insert(number.get(), MapCopy {
            arena,
            party,
            entered: BTreeSet::new(),
            anchor,
            stage: Stage::Waiting, news: Default::default(),
            closes_at,
            warned: tomb.lifetime.as_secs() / 60,
            empty_since: None,
            fight: None,
            trial: None,
            vault: None,
            scene: None,
            shadows: None,
        });
        // "Party master chooses %s difficulty."
        let world = depth.world;
        for &member in members.iter().filter(|&&member| member != player && depth.named) {
            if let Ok(row) = self.players.get(member) {
                row.client.send(GameNotification::TombDepthChosen { world });
            }
        }
        Some(number.get())
    }

    fn open_forgotten(&mut self, player: Entity, arena: &'static Arena, item: u32) -> Option<u32> {
        let ground = self.instances.grounds.as_ref()?.get(&item)?.clone();
        let (party, ..) = self.parties.formed(player)?;
        let number = NonZeroU32::new(self.instances.last_number.checked_add(1)?)?;
        let anchor = arena.entrance().inside(Copied::new(number, arena.entrance().position()));
        ground.furnish(anchor, &self.settings, &mut self.ids, &mut self.commands)?;
        let closes_at = self.time.elapsed() + ground.lifetime;
        self.instances.last_number = number.get();
        self.instances.copies.insert(number.get(), MapCopy {
            arena,
            party: Some(party),
            entered: BTreeSet::new(),
            anchor,
            stage: Stage::Waiting, news: Default::default(),
            closes_at,
            warned: ground.lifetime.as_secs() / 60,
            empty_since: None,
            fight: None,
            trial: None,
            vault: None,
            scene: None,
            shadows: None,
        });
        Some(number.get())
    }

    /// A Cave of Discipline with nobody in it yet.
    pub(super) fn open_cave(&mut self, ground: &cave::Ground) -> Option<u32> {
        let arena = &cave::CAVE;
        if self.instances.copies_of(arena) >= cave::MAX_COPIES {
            return None;
        }
        let number = NonZeroU32::new(self.instances.last_number.checked_add(1)?)?;
        let anchor = arena.entrance().inside(Copied::new(number, arena.entrance().position()));
        ground.furnish(anchor, &self.settings, &mut self.ids, &mut self.commands)?;
        self.instances.last_number = number.get();
        self.instances.copies.insert(number.get(), MapCopy {
            arena,
            party: None,
            entered: BTreeSet::new(),
            anchor,
            stage: Stage::Waiting, news: Default::default(),
            closes_at: self.time.elapsed() + ground.lifetime,
            warned: ground.lifetime.as_secs() / 60,
            empty_since: None,
            fight: None,
            trial: None,
            shadows: None,
            vault: None,
            scene: None,
        });
        Some(number.get())
    }

    /// Why this player cannot enter this cave now.
    pub(super) fn cave_refusal(&self, player: Entity, copy: u32) -> Option<Refusal> {
        if let Some(refusal) = self.unfit(player, &cave::CAVE) {
            return Some(refusal);
        }
        if self.instances.copies.get(&copy).is_none_or(|copy| copy.closes_at <= self.now()) {
            return Some(Refusal::Over);
        }
        (self.players.iter().filter(|row| row.stays_in(copy)).count() >= cave::PLAYERS).then_some(Refusal::Full)
    }

    pub(super) fn enter_cave(&mut self, player: Entity, character: u32, copy: u32) {
        let Some(number) = NonZeroU32::new(copy) else { return };
        if let Some(copy) = self.instances.copies.get_mut(&copy) {
            copy.entered.insert(character);
        }
        self.teleport(player, false, |place| cave::entrance().inside(Copied::new(number, place.position())), |_| {});
    }

    fn open_shadows(&mut self, player: Entity) -> Option<u32> {
        let ground = self.instances.shadows.as_ref()?.clone()?;
        let (party, members, _) = self.parties.formed(player)?;
        let number = NonZeroU32::new(self.instances.last_number.checked_add(1)?)?;
        let entrance = shadows::entrance();
        let anchor = entrance.inside(Copied::new(number, entrance.position()));
        let copy = shadows::Run::open(ground, party, anchor, self.time.elapsed(), &mut self.ids, &mut self.commands)?;
        self.instances.last_number = number.get();
        self.instances.copies.insert(number.get(), copy);
        for &member in members.iter().filter(|&&member| member != player) {
            if let Ok(row) = self.players.get(member) {
                row.client.send(shadows::OPENED);
            }
        }
        Some(number.get())
    }

    /// Whether this player may enter the Test Arena now, and its ground.
    pub(super) fn trial_ground(&self, player: Entity, arena: &Arena) -> Result<std::sync::Arc<trial::Ground>, Refusal> {
        if let Some(refusal) = self.unfit(player, arena) {
            return Err(refusal);
        }
        let instances = &self.instances;
        if instances.admissions.iter().any(|admission| admission.player == player) {
            return Err(Refusal::Busy);
        }
        let grounds = arena.trial.as_ref().zip(instances.trials.as_ref());
        let ground = grounds.and_then(|(trial, grounds)| grounds.get(&trial.quest)).cloned().ok_or(Refusal::Closed)?;
        if instances.copies.values().filter(|copy| copy.arena == arena).count() >= trial::MAX_COPIES {
            return Err(Refusal::Full);
        }
        Ok(ground)
    }

    /// A copy of the Test Arena for this player alone. Nobody counts these entries.
    pub(super) fn enter_trial(&mut self, player: Entity, arena: &'static Arena) -> Result<(), Refusal> {
        let ground = self.trial_ground(player, arena)?;
        let now = self.now();
        let instances = &mut *self.instances;
        let number = instances.last_number.checked_add(1).and_then(NonZeroU32::new).ok_or(Refusal::Closed)?;
        let character = self.players.get(player).map_err(|_| Refusal::Busy)?.player.character.id;
        let arrival = ground.arrival;
        instances.last_number = number.get();
        instances.copies.insert(number.get(), MapCopy {
            arena,
            fight: None,
            trial: Some(trial::Run::new(player, ground, now)),
            vault: None,
            scene: None,
            shadows: None,
            party: None,
            entered: BTreeSet::from([character]),
            anchor: arrival.inside(Copied::new(number, arrival.position())),
            stage: Stage::Waiting, news: Default::default(),
            // `trial::run` ends it long before.
            closes_at: now + Duration::from_secs(60 * 60),
            warned: 0,
            empty_since: None,
        });
        self.teleport(player, false, |place| arrival.inside(Copied::new(number, place.position())), |_| {});
        Ok(())
    }

    /// Through the same steps as a scroll, so any later teleport leaves the copy. Without `risen` a
    /// dead player stays dead.
    pub(super) fn teleport(
        &mut self, player: Entity, risen: bool, to: impl FnOnce(&Position) -> Position, before: impl FnOnce(&Client),
    ) {
        let (timeout, now) = (self.settings.client_timeout, self.time.elapsed());
        let Ok(mut row) = self.players.get_mut(player) else { return };
        let destination = to(row.position);
        row.player.reverse.recall(*row.position);
        before(row.client);
        // A scroll that still runs would start a second teleport later.
        self.commands.entity(player).try_remove::<PendingReturnScroll>();
        let vitals = (risen && row.health.is_dead()).then_some(crate::game::boosters::RISEN);
        start_teleport(
            player, row.client, &mut row.player, &mut row.visibility, &mut row.goals, &mut row.queue,
            destination, vitals, now + Duration::from_secs(timeout.into()), &mut self.commands,
        );
    }

    /// Back to where the player entered.
    pub(super) fn send_home(&mut self, player: Entity, before: impl FnOnce(&Client)) {
        self.teleport(player, false, |place| Position::new(place.saved(), place.rotation()), before);
    }

    /// The same, and whoever died in the Test Arena lives again. The texts only speak of the way
    /// back, so this is a local choice.
    pub(super) fn send_home_alive(&mut self, player: Entity) {
        self.teleport(player, true, |place| Position::new(place.saved(), place.rotation()), |_| {});
    }

    /// Back into the middle of the same copy.
    pub(super) fn send_to_entrance(&mut self, player: Entity, arena: &Arena) {
        self.teleport(player, false, |place| place.beside(arena.entrance().position(), place.rotation()), |_| {});
    }

    fn let_in(&mut self, admission: &Admission) -> Result<(), Refusal> {
        let target = self.admit(admission.player, admission.arena)?;
        let number = match (target, &admission.origin) {
            (Some(number), Origin::Gate) => number,
            (Some(number), Origin::Call { copy }) if number == *copy => number,
            (None, Origin::Gate) => self.open(admission.player, admission.arena).ok_or(Refusal::Closed)?,
            (target, &Origin::Hole { gate }) => {
                let copy = self.holes.get(gate).map_err(|_| Refusal::Over)?.1.copy;
                match (target, copy) {
                    (Some(number), Some(copy)) if number == copy => number,
                    (None, None) => {
                        let number = self.open(admission.player, admission.arena).ok_or(Refusal::Closed)?;
                        self.holes.get_mut(gate).map_err(|_| Refusal::Over)?.1.copy = Some(number);
                        number
                    },
                    _ => return Err(Refusal::Over),
                }
            },
            _ => return Err(Refusal::Over),
        };
        let copy = self.instances.copies.get_mut(&number).ok_or(Refusal::Over)?;
        copy.entered.insert(admission.character);
        copy.empty_since = None;
        let number = NonZeroU32::new(number).ok_or(Refusal::Closed)?;
        self.teleport(
            admission.player,
            false,
            |place| admission.arena.entrance().inside(Copied::new(number, place.position())),
            |client| match admission.origin {
                Origin::Gate | Origin::Hole { .. } => client.send(GateTravelResult::Success),
                Origin::Call { .. } => client.send(CallAnswerReply::Success),
            },
        );
        Ok(())
    }
}

/// 705A from the window of the arena manager, of the priest or the building in front of the tomb.
pub(super) fn enter(mut requests: MessageReader<PlayerInputEvent<GateTravel>>, mut door: Door) {
    for request in requests.read() {
        let GateTravelTarget::City(gate) = request.input.target else { continue };
        let Some(arena) = Arena::of_gate(gate).filter(|arena| arena.enabled(&door.settings)) else { continue };
        let Ok(row) = door.players.get(request.player) else { continue };
        if row.recovering {
            continue;
        }
        let uid = request.input.unique_id;
        let keeper = if arena.shadows { shadows::PRIEST } else { TOWN_MANAGER };
        let checked = if arena.tomb.is_some() {
            if door.front_gate_near(request.player, uid, arena.tomb.as_ref().map_or(0, |depth| depth.front)) { Ok(()) } else { Err(Refusal::TooFar) }
        } else if door.npc_near(request.player, uid).is_some()
            && door.npcs.iter().any(|(object, ..)| (object.unique_id, object.ref_id) == (uid, keeper))
        {
            Ok(())
        } else {
            Err(Refusal::Closed)
        };
        let checked = checked.and_then(|()| door.admit(request.player, arena)).and_then(|_| {
            if arena.shadows { shadows::can_pay(&door.instances, row.player.character.id, row.bag) } else { Ok(()) }
        });
        match checked {
            Ok(()) => door.count_entry(request.player, arena, Origin::Gate),
            Err(refusal) => row.client.send(GateTravelResult::Failure { code: refusal.enter_code() }),
        }
    }
}

pub(super) fn settle(mut door: Door) {
    for mut admission in std::mem::take(&mut door.instances.admissions) {
        let refusal = match admission.taken.try_recv() {
            Err(TryRecvError::Empty) => {
                door.instances.admissions.push(admission);
                continue;
            },
            // The player can have changed everything since the request.
            Ok(Ok(true)) => match door.let_in(&admission) {
                Ok(()) => continue,
                Err(refusal) => {
                    door.give_back(&admission);
                    refusal
                },
            },
            Ok(Ok(false)) if admission.arena.tomb.is_some() => Refusal::TombEntriesUsed,
            Ok(Ok(false)) => Refusal::NoEntryLeft,
            failed => {
                tracing::warn!(character = admission.character, ?failed, "Could not count a dungeon entry");
                Refusal::Closed
            },
        };
        let Ok(row) = door.players.get(admission.player) else { continue };
        let code = refusal.enter_code();
        match admission.origin {
            Origin::Gate | Origin::Hole { .. } => row.client.send(GateTravelResult::Failure { code }),
            Origin::Call { .. } => row.client.send(CallAnswerReply::Failure { code }),
        }
    }
}

impl Admission {
    pub(super) fn player(&self) -> Entity {
        self.player
    }
}

#[cfg(test)]
impl Admission {
    pub(super) fn answer_for_test(&mut self, taken: Receiver<Result<bool, sqlx::Error>>) {
        self.taken = taken;
    }
}
