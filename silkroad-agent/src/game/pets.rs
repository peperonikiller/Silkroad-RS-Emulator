//! Session companions. The player owns the scroll and receives the loot and kill credit.
//! They run only while the `companions` system is off. Otherwise `game::companions`
//! answers every request and handles every scroll.
use super::recovery::Recovery;
use crate::{
    agent::{component::Agent, goal::GoalTracker, state::Dead, AgentSet},
    comp::{
        drop::Drop, gold::GoldPouch, inventory::PlayerInventory, monster::Monster, net::Client, player::Player,
        pos::Position, status::ActiveStatusEffects, visibility::Visibility, EntityReference, GameEntity, Health,
    },
    event::{DamageHitInstance, DamageReceiveEvent, SkillDefinition},
    config::GameConfig,
    ext::{ActionIdCounter, EntityIdPool, Navmesh},
    input::PlayerInputEvent,
    sync::SynchronizationStage,
    world::{monster_data::is_town, WorldData},
};
use bevy::prelude::*;
use silkroad_data::{characterdata::RefCharacterData, itemdata::RefItemData, skilldata::SkillParam, DataMap};
use silkroad_definitions::type_id::TypeId;
use silkroad_game_base::{Item, ItemTypeData, SpawningState};
use silkroad_protocol::{
    mounts::*,
    spawn::{EntityDespawn, EntitySpawn, EntityTypeSpawnData},
    world::{ActionState, AliveState, BodyState, EntityState, InteractOptions},
};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

const INVALID: u16 = 0x1803;

pub(super) fn install(app: &mut App) {
    let enabled = |settings: Res<GameConfig>| !settings.systems.companions;
    app.init_resource::<Pets>()
        .add_message::<PlayerInputEvent<DismissPet>>()
        .add_systems(PreUpdate, dismiss.before(AgentSet::Input).run_if(enabled))
        .add_systems(
            Update,
            (
                attack.after(AgentSet::Execute).before(super::damage::handle_damage),
                collect,
            )
                .run_if(enabled),
        )
        .add_systems(
            PostUpdate,
            replicate
                .after(super::visibility::player_visibility_update)
                .before(SynchronizationStage::Distribution)
                .run_if(enabled),
        );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Attack,
    Pickup,
}

pub(super) fn scroll(item: &RefItemData) -> bool {
    matches!(item.common.type_id, TypeId(3, 2, 1, 1 | 2))
}

// Links verified in the 1.696 item table, column 119. Only admit matching live models.
fn resolve<'a>(item: &Item, models: &'a DataMap<RefCharacterData>) -> Option<(Kind, &'a RefCharacterData)> {
    let r = &item.reference.common;
    // A numbered scroll holds a stored pet of the companion system, maybe with items.
    if super::companions::is_used_scroll(item) || !r.service || !matches!(item.type_data, ItemTypeData::Consumable { amount: 1 }) {
        return None;
    }
    let (kind, code, subtype) = match (r.ref_id, r.id.as_str(), &r.type_id) {
        (7488, "ITEM_COS_P_FLUTE", TypeId(3, 2, 1, 1)) => (Kind::Attack, "COS_P_WOLF_001", 3),
        (7489, "ITEM_COS_P_MYOWON_SCROLL", TypeId(3, 2, 1, 2)) => (Kind::Pickup, "COS_P_MYOWON", 4),
        _ => return None,
    };
    let model = models.find_code(code)?;
    (model.common.service
        && model.hp > 0
        && model.run_speed > 0
        && matches!(model.common.type_id, TypeId(1, 2, 3, k) if k == subtype))
    .then_some((kind, model))
}

struct Pet {
    owner: GameEntity,
    object: GameEntity,
    scroll: u32,
    slot: u8,
    kind: Kind,
    position: Position,
    destination: Option<Position>,
    next_move: Duration,
    next_action: Duration,
    viewers: HashSet<Entity>,
    ending: bool,
}

#[derive(Resource, Default)]
pub(crate) struct Pets(HashMap<(Entity, Kind), Pet>);

impl Pets {
    pub(super) fn activate(
        &mut self,
        entity: Entity,
        owner: GameEntity,
        slot: u8,
        item: &Item,
        position: Position,
        models: &DataMap<RefCharacterData>,
        ids: &mut EntityIdPool,
        now: Duration,
    ) -> Result<u32, u16> {
        let (kind, model) = resolve(item, models).ok_or(INVALID)?;
        if slot < 17 || self.0.contains_key(&(entity, kind)) {
            return Err(INVALID);
        }
        let unique_id = ids.request_id().ok_or(INVALID)?;
        self.0.insert(
            (entity, kind),
            Pet {
                owner,
                object: GameEntity {
                    unique_id,
                    ref_id: model.common.ref_id,
                },
                scroll: item.reference.common.ref_id,
                slot,
                kind,
                position,
                destination: None,
                next_move: now,
                next_action: now + Duration::from_millis(700),
                viewers: HashSet::new(),
                ending: false,
            },
        );
        Ok(unique_id)
    }

    fn dismiss(&mut self, owner: Entity, uid: u32) -> bool {
        for kind in [Kind::Pickup, Kind::Attack] {
            if let Some(pet) = self
                .0
                .get_mut(&(owner, kind))
                .filter(|pet| pet.object.unique_id == uid && !pet.ending)
            {
                pet.ending = true;
                return true;
            }
        }
        false
    }
}

fn dismiss(mut pets: ResMut<Pets>, mut requests: MessageReader<PlayerInputEvent<DismissPet>>, clients: Query<&Client>) {
    for event in requests.read() {
        let Ok(client) = clients.get(event.player) else {
            continue;
        };
        let uid = event.input.unique_id;
        let ok = pets.dismiss(event.player, uid);
        tracing::info!(uid, ok, "7116 companion dismissal");
        client.send(if ok {
            DismissPetResult::Success
        } else {
            DismissPetResult::Failure { reason: INVALID }
        });
    }
}

impl Pet {
    fn still_owned(&self, bag: &PlayerInventory) -> bool {
        bag.slot_from_raw(self.slot)
            .ok()
            .and_then(|slot| bag.get_item_at(slot))
            .is_some_and(|item| item.reference.common.ref_id == self.scroll && item.stack_size() == 1)
    }

    fn show(&self, client: &Client, owner_name: &str, model: &RefCharacterData, mine: bool) {
        let wolf = self.kind == Kind::Attack;
        let name = if wolf { "Grey Wolf" } else { "Monkey" }.to_owned();
        if mine {
            client.send(RidingInfo {
                growth: wolf.then_some(PetGrowth {
                    experience: 0,
                    level: model.level,
                    satiety: 10_000,
                }),
                pet: Some(PetInfo {
                    settings: 0,
                    name: name.clone(),
                }),
                source: Some(PetSource {
                    owner: self.owner.unique_id,
                    slot: self.slot,
                }),
                ..RidingInfo::vehicle(self.object.unique_id, self.object.ref_id, model.hp, model.hp)
            });
        }
        let speeds = Agent::from_character_data(model);
        client.send(EntitySpawn::new(EntityTypeSpawnData::Companion {
            ref_id: self.object.ref_id,
            unique_id: self.object.unique_id,
            position: self.position.as_protocol(),
            movement: self.position.as_standing(),
            entity_state: EntityState {
                alive: AliveState::Alive,
                unknown1: 0,
                action_state: ActionState::None,
                body_state: BodyState::None,
                unknown2: 0,
                walk_speed: speeds.walking_speed,
                run_speed: speeds.running_speed,
                berserk_speed: speeds.berserk_speed,
                active_buffs: vec![],
            },
            interaction_options: InteractOptions::None,
            name,
            owner_name: owner_name.to_owned(),
            job_type: 0,
            attack_state: wolf.then_some(0),
            owner: self.owner.unique_id,
            spawn_event: 0,
        }));
    }
}

// Keep companions beside their owner, including while crossing a sector boundary.
fn beside(owner: &Position, kind: Kind, nav: &Navmesh) -> Position {
    let mut pos = owner.position();
    pos.0.x += if kind == Kind::Pickup { -14. } else { 14. };
    pos.0.z -= 9.;
    let candidate = Position::new(pos, owner.rotation());
    if nav.clear_segment(owner.location(), candidate.location(), |_| true) {
        candidate
    } else {
        *owner
    }
}

fn replicate(
    mut pets: ResMut<Pets>,
    mut ids: ResMut<EntityIdPool>,
    time: Res<Time>,
    nav: Res<Navmesh>,
    owners: Query<(&Position, &Health, &GameEntity, &Player, &PlayerInventory), (With<Client>, Without<Recovery>)>,
    clients: Query<(Entity, &Client, &Visibility), Without<Recovery>>,
) {
    let now = time.elapsed();
    pets.0.retain(|&(entity, _), pet| {
        let owner = owners.get(entity).ok().filter(|(pos, hp, obj, player, bag)| {
            !pet.ending
                && !hp.is_dead()
                && **obj == pet.owner
                && pet.still_owned(bag)
                && player.character.state == SpawningState::Finished
                && !pos.position().region().is_dungeon()
        });
        let model = WorldData::characters().find_id(pet.object.ref_id);
        let live = owner.zip(model);
        let mut motion = None;
        let mut reset = false;
        if let Some(((pos, ..), _)) = live.filter(|_| now >= pet.next_move) {
            pet.next_move = now + Duration::from_millis(300);
            let target = pet.destination.take().unwrap_or_else(|| beside(pos, pet.kind, &nav));
            reset = pet.position.distance_to(&target) > 400.0_f32.powi(2);
            if reset || pet.viewers.is_empty() || pet.position.distance_to(&target) > 12.0_f32.powi(2) {
                let from = pet.position.position().to_local();
                pet.position = target;
                motion = Some(crate::sync::companion_move(
                    &pet.object,
                    from,
                    target.position().to_local(),
                ));
            }
        }
        let mut visible = HashSet::new();
        for (viewer, client, view) in &clients {
            let mine = entity == viewer;
            let known = mine || view.entities_in_radius.contains(&EntityReference(entity, pet.owner));
            let was = pet.viewers.contains(&viewer);
            if was && (reset || live.is_none() || !known) {
                if mine {
                    client.send(RidingRemoved {
                        vehicle: pet.object.unique_id,
                        operation: 1,
                    });
                }
                client.send(EntityDespawn::new(pet.object.unique_id));
            }
            if let Some(((_, _, _, player, _), model)) = live.filter(|_| known) {
                visible.insert(viewer);
                if !was || reset {
                    pet.show(client, &player.character.name, model, mine);
                } else if let Some(movement) = &motion {
                    client.send(movement.clone());
                }
            }
        }
        pet.viewers = visible;
        if live.is_none() {
            let _ = ids.return_id(pet.object.unique_id);
        }
        live.is_some()
    });
}

fn attack(
    mut pets: ResMut<Pets>,
    time: Res<Time>,
    nav: Res<Navmesh>,
    ids: Res<ActionIdCounter>,
    owners: Query<
        (
            &Position,
            &Health,
            &GoalTracker,
            &Visibility,
            &PlayerInventory,
            &ActiveStatusEffects,
            &Player,
        ),
        (With<Client>, Without<Dead>, Without<Recovery>),
    >,
    enemies: Query<(&GameEntity, &Position, &Health), (With<Monster>, Without<Dead>)>,
    mut damage: MessageWriter<DamageReceiveEvent>,
) {
    let now = time.elapsed();
    for (&(entity, kind), pet) in &mut pets.0 {
        if kind != Kind::Attack || pet.ending {
            continue;
        }
        pet.destination = None;
        let Ok((from, hp, goal, view, bag, status, player)) = owners.get(entity) else {
            continue;
        };
        let Some(target_id) = goal.attack_target() else {
            continue;
        };
        let Ok((enemy, to, health)) = enemies.get(target_id) else {
            continue;
        };
        let target = EntityReference(target_id, *enemy);
        if hp.is_dead()
            || health.is_dead()
            || status.is_action_blocked()
            || !pet.still_owned(bag)
            || player.character.state != SpawningState::Finished
            || !view.entities_in_radius.contains(&target)
            || from.distance_to(to) > 150.0_f32.powi(2)
            || is_town(from.location().region())
            || is_town(to.location().region())
            || !nav.clear_segment(from.location(), to.location(), |_| true)
        {
            continue;
        }
        let Some(model) = WorldData::characters().find_id(pet.object.ref_id) else {
            continue;
        };
        let Some(skill) = model.skills.iter().find_map(|id| WorldData::skills().find_id(*id)) else {
            continue;
        };
        pet.destination = Some(beside(to, kind, &nav));
        if now < pet.next_action || pet.position.distance_to(to) > 32.0_f32.powi(2) {
            continue;
        }
        let Some(amount) = skill.params.iter().find_map(|p| match *p {
            SkillParam::Attack { min, max, .. } if max >= min && min > 0 => {
                use rand::RngExt;
                Some(rand::rng().random_range(min..=max))
            },
            SkillParam::FixedDamage(n) if n != 0 => Some(n),
            _ => None,
        }) else {
            continue;
        };
        let delay = skill
            .timings
            .next_delay
            .max(skill.timings.cooldown)
            .max(skill.timings.cast_time)
            .max(1000);
        pet.next_action = now + Duration::from_millis(delay.into());
        // As with a hawk, use the owner for threat, quest credit and shared rewards.
        damage.write(DamageReceiveEvent {
            source: EntityReference(entity, pet.owner),
            target,
            primary: target,
            threat_pct: 100,
            attack: SkillDefinition {
                skill,
                instance: ids.next(),
                prepared: false,
                origin: crate::event::DamageOrigin::Companion(pet.object.unique_id),
            },
            hits: vec![DamageHitInstance {
                amount,
                is_crit: false,
                is_blocked: false,
                is_knockdown: false,
                is_knockback: false,
            }],
        });
    }
}

// Match ordinary solo loot. Never take free player drops or bypass quest and party routing.
fn can_collect(drop: &Drop, owner: EntityReference) -> bool {
    !drop.claimed
        && drop.owner == Some(owner)
        && drop.quest_id.is_none()
        && drop.shared_party.is_none()
        && !super::quest::is_quest_item(&drop.item)
}

fn collect(
    mut pets: ResMut<Pets>,
    time: Res<Time>,
    nav: Res<Navmesh>,
    mut cmd: Commands,
    mut owners: Query<
        (
            &Player,
            &Client,
            &Health,
            &Position,
            &Visibility,
            &mut PlayerInventory,
            &mut GoldPouch,
        ),
        (Without<Dead>, Without<Recovery>),
    >,
    mut drops: Query<(&mut Drop, &Position)>,
    mut writes: ResMut<crate::persistence::ProgressionWrites>,
    mut vitals: ResMut<crate::persistence::VitalWrites>,
    tasks: Res<crate::tasks::TaskCreator>,
    pool: Res<crate::ext::DbPool>,
) {
    let now = time.elapsed();
    for (&(entity, kind), pet) in &mut pets.0 {
        if kind != Kind::Pickup || pet.ending || now < pet.next_action {
            continue;
        }
        pet.next_action = now + Duration::from_millis(600);
        let Ok((player, client, hp, from, view, mut bag, mut gold)) = owners.get_mut(entity) else {
            continue;
        };
        if hp.is_dead() || bag.busy() || !pet.still_owned(&bag) || player.character.state != SpawningState::Finished {
            continue;
        }
        let owner = EntityReference(entity, pet.owner);
        for candidate in &view.entities_in_radius {
            let Ok((mut drop, to)) = drops.get_mut(candidate.0) else {
                continue;
            };
            if !can_collect(&drop, owner)
                || from.distance_to(to) > 100.0_f32.powi(2)
                || !nav.clear_segment(from.location(), to.location(), |_| true)
            {
                continue;
            }
            let received = if let ItemTypeData::Gold { amount } = drop.item.type_data {
                let Some(after) = gold.amount().checked_add(amount.into()) else {
                    continue;
                };
                writes.ground_gold(
                    &mut vitals,
                    &tasks,
                    &pool,
                    player.user.id,
                    player.character.id,
                    &mut gold,
                    after,
                )
            } else {
                crate::agent::receive_pickup(client, &mut bag, drop.item)
            };
            if received {
                drop.claimed = true;
                pet.destination = Some(*to);
                cmd.entity(candidate.0).despawn();
                tracing::info!(
                    pet = pet.object.unique_id,
                    drop = candidate.1.unique_id,
                    "companion pickup"
                );
                break;
            }
        }
    }
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 for 1.696"]
fn companion_scrolls_match_packed_data_and_enforce_ownership() {
    let archive =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
            .unwrap();
    let models = silkroad_data::characterdata::load_character_map(&archive).unwrap();
    let items = crate::world::packed_test_items();
    let owner = Entity::from_bits(1);
    let other = Entity::from_bits(2);
    let object = GameEntity {
        unique_id: 900,
        ref_id: 1907,
    };
    let mut ids = EntityIdPool::default();
    let mut pets = Pets::default();
    let mut bag = PlayerInventory::for_test(20);
    let position = Position::new(
        silkroad_game_base::GlobalPosition(cgmath::Vector3::new(10., 0., 20.)),
        silkroad_game_base::Heading(0.),
    );
    for (slot, id, model) in [(17, 7489, 7493), (18, 7488, 6106)] {
        let item = Item {
            reference: items.find_id(id).unwrap(),
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            variance: None,
            type_data: ItemTypeData::Consumable { amount: 1 },
        };
        let (kind, row) = resolve(&item, &models).unwrap();
        assert_eq!(row.common.ref_id, model);
        if kind == Kind::Attack {
            let skill = crate::world::packed_test_skills().find_id(row.skills[0]).unwrap();
            assert_eq!((row.skills[0], skill.timings.next_delay), (3824, 4000));
            assert!(skill
                .params
                .iter()
                .any(|p| matches!(p, SkillParam::Attack { min: 23, max: 25, .. })));
        }
        let uid = pets
            .activate(owner, object, slot, &item, position, &models, &mut ids, Duration::ZERO)
            .unwrap();
        let pet = &pets.0[&(owner, kind)];
        assert!(!pet.still_owned(&bag));
        let source = bag.slot_from_raw(slot).unwrap();
        bag.set_item(source, item).unwrap();
        assert!(pet.still_owned(&bag));
        if kind == Kind::Pickup {
            let me = EntityReference(owner, object);
            let mut drop = Drop {
                owner: Some(me),
                owner_character: None,
                item,
                shared_party: None,
                quest_id: None,
                claimed: false,
            };
            assert!(can_collect(&drop, me));
            assert!(!can_collect(&drop, EntityReference(other, object)));
            drop.claimed = true;
            assert!(!can_collect(&drop, me));
            drop.claimed = false;
            drop.quest_id = Some(1);
            assert!(!can_collect(&drop, me));
            drop.quest_id = None;
            drop.shared_party = Some(1);
            assert!(!can_collect(&drop, me));
            drop.shared_party = None;
            drop.owner = None;
            assert!(!can_collect(&drop, me));
        }
        assert!(pets
            .activate(owner, object, slot, &item, position, &models, &mut ids, Duration::ZERO)
            .is_err());
        assert!(!pets.dismiss(other, uid));
        assert_eq!(item.stack_size(), 1);
    }
    assert_eq!(pets.0.len(), 2);
    let uid = pets.0[&(owner, Kind::Pickup)].object.unique_id;
    assert!(pets.dismiss(owner, uid));
    assert!(!pets.dismiss(owner, uid));
    assert!(!pets.0[&(owner, Kind::Attack)].ending);
}
