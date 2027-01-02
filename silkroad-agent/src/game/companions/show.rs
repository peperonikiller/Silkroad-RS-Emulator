//! Who sees which pet, and the window of its owner.
use super::pet::{Kind, Pet, PetKeeper};
use super::world::{Active, Companions};
use super::*;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::inventory::PlayerInventory;
use crate::comp::{EntityReference, GameEntity};
use crate::ext::EntityIdPool;
use crate::game::free_pvp::FreePvp;
use crate::game::jobs::Dress;
use crate::game::recovery::Recovery;
use silkroad_game_base::SpawningState;
use silkroad_protocol::inventory::{InventoryItemData, PetScrollState};
use silkroad_protocol::mounts::{FellowSource, PetBagItems, PetGrowth, PetInfo, PetSource};
use silkroad_protocol::movement::{EntityMovementState, MovementType};
use silkroad_protocol::spawn::{EntityDespawn, EntitySpawn, EntityTypeSpawnData};
use silkroad_protocol::world::{ActionState, AliveState, BodyState, EntityState, InteractOptions};
use std::collections::HashSet;

type OwnerView<'a> = (
    &'a Position, &'a GameEntity, &'a Player, &'a PlayerInventory, Option<&'a mut PetKeeper>, Has<Recovery>, Dress,
    Option<&'a FreePvp>,
);

/// Show, hide and remove pets. Loading players see nothing: the client builds
/// its world first, and the pet follows once loading is finished.
pub(in crate::game) fn replicate(
    mut companions: ResMut<Companions>,
    nav: Option<Res<crate::ext::Navmesh>>,
    time: Res<Time>,
    mut spots: Local<crate::agent::spacing::Space>,
    mut ids: ResMut<EntityIdPool>,
    mut owners: Query<OwnerView>,
    clients: Viewers,
    mut writes: ResMut<crate::persistence::ProgressionWrites>,
    tasks: Res<crate::tasks::TaskCreator>,
    pool: Res<crate::ext::DbPool>,
) {
    if companions.0.is_empty() {
        return;
    }
    // Hold the places of settled followers first. A player in a crowd
    // needs a place for their own pet even when surrounded by other players.
    spots.clear();
    for pet in companions.0.values().filter(|p| !p.hidden && !p.ending && !p.lost && !p.wrecked() && p.destination.is_none()) {
        spots.reserve(u64::from(pet.object.unique_id), &pet.position, pet.position.position());
    }
    companions.0.retain(|&(entity, kind), active| {
        let owner = owners.get_mut(entity).ok().filter(|(_, object, ..)| **object == active.owner);
        let Some((position, _, player, inventory, mut keeper, recovering, dress, pvp)) = owner else {
            active.hide(&clients);
            let _ = ids.return_id(active.object.unique_id);
            return false;
        };
        let scroll = inventory
            .items()
            .find(|(_, item)| pet_id(item) == Some(active.pet))
            .map(|(slot, _)| u8::from(slot));
        let transport = kind == Kind::Transport;
        let called = transport && active.pet == summons::CALLED;
        // Nobody leads a transport without the outfit.
        active.ending |= transport && dress.side().is_none();
        // UIIT_MSG_COSPETERR_UNSUMMON_FREEBATTLE: no pet fights beside a cape.
        active.ending |= kind.fights() && pvp.is_some_and(|pvp| pvp.team() != 0);
        // A destroyed transport never comes back into view. It stays until the
        // loss of its goods is stored, see `raid::fall`.
        let laden = keeper.as_deref().and_then(|keeper| keeper.get(active.pet)).is_some_and(|pet| pet.bag.items().next().is_some());
        let sunk = active.wrecked() && active.hidden;
        active.ending |= sunk && !laden;
        // Logout handles transport dismissal separately before owner despawn.
        let remember = !active.ending && !active.wrecked() && scroll.is_some()
            && keeper.as_deref().and_then(|k| k.get(active.pet)).is_some_and(|p| !p.expired() && !p.is_dead());
        let selling = keeper.as_deref().is_some_and(|k| k.selling == Some(active.pet));
        if remember != active.remembered && !selling {
            store::remember(&mut writes, &tasks, &pool, player, active.pet, remember);
            active.remembered = remember;
        }
        if let Some(keeper) = keeper.as_deref_mut().filter(|_| transport) {
            keeper.leading = !active.ending && (called || scroll.is_some());
        }
        let pet = keeper.as_deref().and_then(|keeper| keeper.get(active.pet));
        let Some(pet) = pet.filter(|_| called || scroll.is_some()) else {
            active.hide_from_owner(entity, &clients);
            active.hide(&clients);
            let _ = ids.return_id(active.object.unique_id);
            return false;
        };
        if active.ending {
            if let (Some(client), Some(scroll)) = (active.hide_from_owner(entity, &clients), scroll) {
                client.send(PetScrollUpdate::new(scroll, &pet.resting_state()));
            }
            if let Some(keeper) = keeper.as_deref_mut().filter(|_| called) {
                keeper.clear_called_transport();
            }
            active.hide(&clients);
            let _ = ids.return_id(active.object.unique_id);
            return false;
        }
        if sunk {
            return true;
        }
        if recovering || player.character.state != SpawningState::Finished {
            if active.viewers.remove(&entity) {
                active.stale = Some(active.object.unique_id);
            }
            active.hide(&clients);
            return true;
        }
        if active.side != dress.side() {
            active.side = dress.side();
            active.lost |= !active.viewers.is_empty();
        }
        if active.lost {
            active.hide_from_owner(entity, &clients);
            active.hide(&clients);
        }
        if active.hidden {
            if transport && active.side.is_some_and(|side| super::commands::town_blocks_transport(side, position.location().region())) {
                return true;
            }
            // Ask for the new ID first. The old one could come straight back.
            let Some(unique_id) = ids.request_id() else { return true };
            let _ = ids.return_id(active.object.unique_id);
            active.object.unique_id = unique_id;
            active.position = *position;
            active.before_step = None;
            active.spawn_region = position.location().region();
            (active.hidden, active.lost) = (false, false);
        }
        if let Some(nav) = nav.as_deref() {
            active.space_follower(position, &spots, nav, &clients, time.elapsed());
        }
        spots.reserve(u64::from(active.object.unique_id), &active.position, active.position.position());
        let reference = EntityReference(entity, active.owner);
        let mut visible = HashSet::new();
        for (viewer, client, view, viewing) in &clients {
            let sees = viewing.character.state == SpawningState::Finished
                && (viewer == entity || view.entities_in_radius.contains(&reference));
            if sees {
                visible.insert(viewer);
                if !active.viewers.contains(&viewer) {
                    if viewer == entity {
                        active.open_window(client, pet, player, scroll);
                    }
                    client.send(active.spawn(pet, &dress.public_name(&player.character.name)));
                }
            } else if active.viewers.contains(&viewer) {
                client.send(EntityDespawn::new(active.object.unique_id));
            }
        }
        if visible.contains(&entity) {
            active.fresh = false;
        }
        active.viewers = visible;
        true
    });
}

type Viewers<'w, 's> =
    Query<'w, 's, (Entity, &'static Client, &'static Visibility, &'static Player), Without<Recovery>>;

impl Active {
    // Run after player movement and before publishing a spawn or recall.
    // Leave ridden animals, roots, combat and pickup interactions alone.
    fn space_follower(&mut self, owner: &Position, spots: &crate::agent::spacing::Space,
        nav: &crate::ext::Navmesh, clients: &Viewers, now: std::time::Duration) {
        if self.fellow.ridden || self.wrecked() || self.body.rooted() || self.job.is_some() || self.fight.prey.is_some() {
            self.way.clear_crowd();
            return;
        }
        let id = u64::from(self.object.unique_id);
        let here = self.position.position();
        let distance = self.position.distance_to(owner);
        if distance <= super::world::FOLLOW_FROM.powi(2) {
            self.way.clear_crowd();
        }
        if distance >= 12. * 12. && spots.free(id, &self.position, here) {
            return;
        }
        let near = distance <= super::world::FOLLOW_FROM.powi(2) && !nav.separated(&self.position, owner);
        if !near && self.in_dungeon() && self.kind != Kind::Transport
            && self.way.crowded(owner.position(), distance.sqrt(), now) {
            // Reuse the normal recall and ID renewal. Never move cargo.
            self.lost = true;
            return;
        }
        let start = self.before_step.as_ref().unwrap_or(&self.position);
        let allowed = |p| !self.blocks_town(self.position.location(), p);
        // On arrival, search around the owner so each side step still
        // finishes inside the follow radius. Otherwise stay on the leg.
        let beside = if near {
            spots.nearby(id, start, owner.position(), 3, nav, allowed)
        } else if let Some(leg) = self.destination {
            // At choke points choose a free spot further along this leg.
            // A fixed lateral shove can push a queue back forever.
            let forward = leg.to_location().0 - here.to_location().0;
            spots.along(id, start, here, forward, nav, allowed)
        } else {
            spots.nearby(id, start, here, 2, nav, allowed)
        };
        let Some(end) = beside else { return };
        let onward = self.destination.filter(|goal| !near && nav.clear_segment(end, *goal, allowed));
        let source = if onward.is_some() { end } else { start.position() };
        self.position.step(source, self.position.rotation());
        if !self.viewers.is_empty() {
            let movement = self.head_to(onward.unwrap_or(end));
            for viewer in &self.viewers {
                if let Ok((_, client, ..)) = clients.get(*viewer) {
                    client.send(movement.clone());
                }
            }
        } else {
            self.spawn_region = end.region();
        }
        self.position.step(end, self.position.rotation());
        self.destination = onward;
    }

    fn hide(&mut self, clients: &Viewers) {
        for viewer in self.viewers.drain() {
            if let Ok((_, client, ..)) = clients.get(viewer) {
                client.send(EntityDespawn::new(self.object.unique_id));
            }
        }
        self.job = None;
        self.destination = None;
        self.way = Default::default();
        self.hidden = true;
    }

    /// Close the pet window, then remove the model.
    fn hide_from_owner<'c>(&mut self, owner: Entity, clients: &'c Viewers) -> Option<&'c Client> {
        if !self.viewers.remove(&owner) {
            return None;
        }
        let (_, client, ..) = clients.get(owner).ok()?;
        let companion = self.object.unique_id;
        client.send(CompanionUpdate { companion, change: CompanionChange::Removed });
        client.send(EntityDespawn::new(companion));
        Some(client)
    }

    fn open_window(&mut self, client: &Client, pet: &Pet, owner: &Player, scroll_slot: Option<u8>) {
        if let Some(companion) = self.stale.take() {
            client.send(CompanionUpdate { companion, change: CompanionChange::Removed });
        }
        if let Some(slot) = scroll_slot {
            client.send(PetScrollUpdate::new(slot, &PetScrollState::Summoned(pet.record())));
        }
        let items = pet.bag.items().map(|(slot, item)| {
            let mut content = crate::game::chest::build_item_content_data(item);
            if let Some(name) = &mut content.trade_owner {
                name.clone_from(&owner.character.name);
            }
            InventoryItemData::new(slot, crate::game::devil::rent(item), content)
        });
        self.body.shown_again();
        let named = pet.kind != Kind::Transport;
        let (owner, size) = (self.owner.unique_id, pet.bag.size());
        client.send(RidingInfo {
            growth: pet.kind.fights().then_some(PetGrowth {
                experience: pet.experience,
                level: pet.level(),
                satiety: pet.fellow.as_ref().map_or(pet.hunger, |fellow| fellow.satiety),
            }),
            fellow: pet.fellow.as_ref().map(|fellow| fellow.shown()),
            fellow_source: scroll_slot.filter(|_| pet.fellow.is_some())
                .map(|slot| FellowSource { owner, unused: 0, slot }),
            pet: named.then(|| PetInfo { settings: pet.settings, name: pet.name.clone() }),
            inventory_slots: size,
            items: (size != 0).then(|| PetBagItems { items: items.collect() }),
            source: scroll_slot.filter(|_| named && pet.fellow.is_none()).map(|slot| PetSource { owner, slot }),
            cargo_owner: (!named).then_some(owner),
            ..RidingInfo::vehicle(self.object.unique_id, self.object.ref_id, self.health(pet), pet.full_hp())
        });
        self.fellow.opened(client, self.object.unique_id, pet);
    }

    fn spawn(&self, pet: &Pet, owner_name: &str) -> EntitySpawn {
        let movement = match self.destination {
            Some(target) => crate::comp::pos::seen_moving(MovementType::Running, target.to_local()),
            None => self.position.as_standing(),
        };
        let entity_state = EntityState {
            alive: if self.health(pet) == 0 { AliveState::Dead } else { AliveState::Alive },
            unknown1: 0,
            action_state: ActionState::None,
            body_state: BodyState::None,
            unknown2: 0,
            walk_speed: self.speed.walking_speed,
            run_speed: self.speed.running_speed,
            berserk_speed: self.speed.berserk_speed,
            active_buffs: self.fellow.shown_buffs(),
        };
        let GameEntity { ref_id, unique_id } = self.object;
        let position = self.position.as_protocol();
        let interaction_options = InteractOptions::None;
        let owner_name = owner_name.to_owned();
        let owner_job = self.side.map_or(0, |side| side as u8);
        let owner = self.owner.unique_id;
        let spawn_event = u8::from(self.fresh);
        EntitySpawn::new(match self.kind {
            Kind::Pickup | Kind::Attack | Kind::Fellow => EntityTypeSpawnData::Companion {
                ref_id, unique_id, position, movement, entity_state, interaction_options,
                name: pet.name.clone(), owner_name, job_type: owner_job,
                attack_state: self.kind.fights().then_some(0), owner, spawn_event,
            },
            Kind::Transport => EntityTypeSpawnData::Transport {
                ref_id, unique_id, position, movement, entity_state, interaction_options,
                owner_name, owner_job, state: 0, owner, spawn_event,
            },
        })
    }
}
