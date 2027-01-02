use super::commands::Pending;
use super::pet::{Kind, Pet, FULL_HUNGER};
use super::tests::*;
use super::world::Companions;
use super::*;
use crate::agent::goal::GoalTracker;
use crate::agent::state::{run_transitions, AgentStateQueue, StateTransitionEvent};
use crate::comp::damage::DamageReceiver;
use crate::comp::monster::Monster;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::event::{DamageReceiveEvent, EntityDeath};
use crate::ext::{ActionIdCounter, Navmesh};
use crate::sync::SynchronizationCollector;
use crate::comp::pos::Position;
use crate::world::{monster_data::is_town, EntityLookup, WorldData};
use silkroad_definitions::Region;
use silkroad_game_base::{Heading, LocalLocation, LocalPosition};
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::DataEntry;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_protocol::mounts::{CompanionResponse, COMPANION_FOLLOW};
use skrillax_server::DetachedPeer;
use std::time::Duration;

pub(super) const WOLF: u64 = 99;

pub(crate) fn wolf(level: u8) -> &'static RefCharacterData {
    Box::leak(Box::new(RefCharacterData {
        common: common(902, TypeId(1, 2, 3, 3)),
        level,
        pickup_range: None,
        ..model().clone()
    }))
}

pub(super) fn wolf_scroll() -> Item {
    Item { variance: Some(WOLF), ..item(20, TypeId(3, 2, 1, 1), 1) }
}

fn food(amount: u16) -> Item {
    let mut food = item(21, TypeId(3, 3, 1, 9), amount);
    let mut reference = food.reference.clone();
    reference.params = [10, -1, -1, -1];
    food.reference = Box::leak(Box::new(reference));
    food
}

pub(super) fn command(pet: u32, operation: u8, target: Option<u32>) -> CompanionRequest {
    let payload = target.map_or(vec![], |uid| uid.to_le_bytes().to_vec());
    CompanionRequest { vehicle: pet, operation, payload }
}

/// The reasons of refused commands.
fn refused(peer: &DetachedPeer) -> Vec<u16> {
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| match packet.into_packet::<CompanionResponse>() {
            Ok(CompanionResponse::Failure { operation: COMPANION_ATTACK, reason, item: None, .. }) => Some(reason),
            _ => None,
        })
        .collect()
}

fn changes(peer: &DetachedPeer) -> Vec<CompanionChange> {
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| packet.into_packet::<CompanionUpdate>().ok().map(|update| update.change))
        .collect()
}

impl Game {
    pub(super) fn arena() -> Self {
        let mut game = Self::new();
        game.app
            .add_systems(PreUpdate, super::defence::bodies)
            .init_resource::<ActionIdCounter>()
            .init_resource::<SynchronizationCollector>()
            .init_resource::<crate::game::pulses::Pulses>()
            .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
            .add_message::<DamageReceiveEvent>()
            .add_message::<EntityDeath>()
            .add_message::<StateTransitionEvent>()
            .add_systems(
                Update,
                (run_transitions, combat::fight, health::suffer, crate::game::damage::handle_damage, combat::grow)
                    .chain()
                    .after(world::advance),
            );
        let mut config = GameConfig { max_level: 100, ..GameConfig::default() };
        config.drop.experience = 1.0;
        game.app.insert_resource(config);
        game
    }

    pub(super) fn tamer(&mut self, pet: Pet, position: Position) -> (Entity, DetachedPeer, u32) {
        let (owner, peer) = self.join(1, &[(17, wolf_scroll()), (18, food(3))]);
        self.app.world_mut().entity_mut(owner).insert((
            PetKeeper::new([pet]),
            position,
            AgentStateQueue::default(),
            DamageReceiver::default(),
            ActiveStatusEffects::default(),
            GoalTracker::default(),
        ));
        let type_id = TypeId(3, 2, 1, 1).to_packed_le_bytes();
        self.send(owner, ItemUseRequest { slot: 17, type_id, extra: vec![] });
        let uid = self.wolf(owner).unwrap();
        (owner, peer, uid)
    }

    pub(super) fn wolf(&self, owner: Entity) -> Option<u32> {
        self.app.world().resource::<Companions>().shown_pet(owner, WOLF)
    }

    pub(super) fn prey(&mut self, viewer: Entity, uid: u32, ref_id: u32, position: Position, hp: u32) -> EntityReference {
        let object = GameEntity { unique_id: uid, ref_id };
        let monster = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
        let parts = (AgentStateQueue::default(), DamageReceiver::default(), ActiveStatusEffects::default());
        let entity = self.app.world_mut().spawn((object, position, Health::new(hp), monster, parts)).id();
        self.app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
        let reference = EntityReference(entity, object);
        self.app.world_mut().get_mut::<Visibility>(viewer).unwrap().entities_in_radius.insert(reference);
        reference
    }

    pub(super) fn wait(&mut self, ms: u64) {
        self.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        self.app.update();
    }

    pub(super) fn fighting(&mut self, owner: Entity) -> bool {
        self.app.world_mut().resource_mut::<Companions>().get_mut(owner, Kind::Attack).unwrap().fight.prey.is_some()
    }
}

#[test]
fn experience_carries_over_and_stops_before_the_last_limit() {
    let mut pet = Pet::new(WOLF, 20, Kind::Attack, wolf(1), i64::MAX);
    // Level n needs n * 100, and level 3 is the last one.
    let step = |model: &RefCharacterData| {
        Some((u64::from(model.level) * 100, (model.level < 3).then(|| wolf(model.level + 1))))
    };
    assert_eq!(pet.earn(99, step), 99);
    assert_eq!((pet.model.level, pet.experience), (1, 99));
    assert_eq!(pet.earn(1, step), 1);
    assert_eq!((pet.model.level, pet.experience), (2, 0));
    assert_eq!(pet.earn(250, step), 250);
    assert_eq!((pet.model.level, pet.experience), (3, 50));
    assert_eq!(pet.earn(10_000, step), 249);
    assert_eq!(pet.earn(10_000, step), 0);
    assert_eq!((pet.model.level, pet.experience), (3, 299));
    assert_eq!(pet.earn(5, |_| None), 0);
}

#[test]
fn food_fills_up_to_the_limit_of_the_client() {
    let mut pet = Pet::new(WOLF, 20, Kind::Attack, wolf(1), i64::MAX);
    assert!(pet.feed(10).is_none());
    pet.hunger = 9_899;
    assert!(pet.feed(10).is_some());
    assert_eq!(pet.hunger, FULL_HUNGER);
    pet.hunger = 0;
    assert!(pet.feed(10).is_some());
    assert_eq!(pet.hunger, 1_000);
}

#[test]
fn an_attack_pet_shows_its_growth_and_refuses_wrong_targets() {
    let mut game = Game::arena();
    let mut pet = Pet::new(WOLF, 20, Kind::Attack, wolf(7), i64::MAX);
    (pet.experience, pet.hunger) = (55, 4_000);
    let (owner, peer, uid) = game.tamer(pet, place(1000.0));
    let growth = sent(&peer).into_iter().find_map(|message| match message {
        Sent::Window(info) => info.growth.map(|growth| (growth.experience, growth.level, growth.satiety)),
        _ => None,
    });
    assert_eq!(growth, Some((55, 7, 4_000)));

    let (stranger, _other) = game.join(2, &[]);
    // Even opponents in a guild war are no prey for a pet.
    for (player, side) in [(owner, 1), (stranger, 2)] {
        game.app.world_mut().entity_mut(player).insert(crate::game::contest::Contests::at_war(side));
    }
    let object = *game.app.world().get::<GameEntity>(stranger).unwrap();
    let mut view = game.app.world_mut().get_mut::<Visibility>(owner).unwrap();
    view.entities_in_radius.insert(EntityReference(stranger, object));
    let far = game.prey(owner, 9002, 1, place(1700.0), 10);
    let dead = game.prey(owner, 9003, 1, place(1050.0), 0);
    let unseen = game.prey(stranger, 9004, 1, place(1050.0), 10);
    // Another player, nobody, too far, dead, not in sight, and the pet itself.
    for (target, reason) in [(5002, 0x3006), (1, 0x3006), (9002, 0x3007), (9003, 0x3006), (9004, 0x3006), (uid, 0x3006)] {
        game.send(owner, command(uid, COMPANION_ATTACK, Some(target)));
        assert_eq!(refused(&peer), [reason], "{target}");
        assert!(!game.fighting(owner));
    }
    // A pet of somebody else, and commands with a wrong length.
    game.prey(owner, 9005, 1, place(1050.0), 10);
    game.send(stranger, command(uid, COMPANION_ATTACK, Some(9005)));
    game.send(owner, command(uid + 1, COMPANION_ATTACK, Some(9005)));
    game.send(owner, command(uid, COMPANION_ATTACK, None));
    assert!(!game.fighting(owner));
    assert_eq!(game.app.world().resource::<Messages<DamageReceiveEvent>>().len(), 0);
    let _ = (far, dead, unseen);

    game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap().get_mut(WOLF).unwrap().hunger = 0;
    refused(&peer);
    game.send(owner, command(uid, COMPANION_ATTACK, Some(9005)));
    assert_eq!(refused(&peer), [0x3006], "a starving pet does not fight");
}

#[test]
fn hunger_grows_and_food_is_one_change_with_the_bag() {
    let mut game = Game::arena();
    let (owner, peer, uid) = game.tamer(Pet::new(WOLF, 20, Kind::Attack, wolf(1), i64::MAX), place(1000.0));
    let feed = |pet: u32| {
        let type_id = TypeId(3, 3, 1, 9).to_packed_le_bytes();
        ItemUseRequest { slot: 18, type_id, extra: pet.to_le_bytes().to_vec() }
    };
    sent(&peer);
    game.send(owner, feed(uid));
    assert!(matches!(sent(&peer)[..], [Sent::Used(false)]), "it is full");
    game.wait(60_000);
    assert!(matches!(changes(&peer)[..], [CompanionChange::Hunger(9_980)]));
    game.wait(0);
    game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap().get_mut(WOLF).unwrap().hunger = 500;
    sent(&peer);
    game.send(owner, feed(uid + 1));
    assert!(matches!(sent(&peer)[..], [Sent::Used(false)]), "it is not the pet");
    game.send(owner, feed(uid));
    let pending = &game.app.world().resource::<Pending>().0;
    assert_eq!((pending.len(), pending[0].pet.hunger, pending[0].bag.len()), (1, 1_500, 1));
    assert!(game.keeper(owner).locked);
    assert_eq!(game.keeper(owner).get(WOLF).unwrap().hunger, 500, "nothing changes before the commit");
}

/// Two places in a region outside the towns with nothing between them.
pub(super) fn open_ground(distance: f32) -> (Navmesh, Position, Position) {
    let data =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_DATA_PK2").unwrap(), "169841").unwrap();
    let region = Region::from(25004u16);
    assert!(!is_town(region));
    let nav = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |candidate| candidate == region).unwrap();
    let nav = Navmesh::from(nav);
    let at = |x: f32, z: f32| {
        let height = nav.walkable_height(LocalLocation(region, cgmath::Vector2::new(x, z)).to_global()).unwrap_or(0.0);
        let local = LocalPosition(region, cgmath::Vector3::new(x, height, z));
        Position::new(local.to_global(), Heading::from(0u16))
    };
    let (home, field) = (1..9)
        .flat_map(|x| (1..9).map(move |z| (x as f32 * 200.0, z as f32 * 200.0)))
        .map(|(x, z)| (at(x, z), at(x + distance, z)))
        .find(|(from, to)| nav.clear_segment(from.location(), to.location(), |_| true))
        .unwrap();
    (nav, home, field)
}

/// A whole fight with the skill, the levels and the models of the client data.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn an_attack_pet_of_the_client_data_fights_and_grows() {
    let media =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let mut families = 0;
    for scroll in WorldData::items().iter().filter(|item| Kind::of_scroll(item) == Some(Kind::Attack)) {
        let model = scroll.linked_skill.as_deref().and_then(|code| WorldData::characters().find_code(code));
        let Some(model) = model.filter(|model| model.common.service) else {
            println!("no model: {}", scroll.common.id);
            continue;
        };
        assert_eq!((Kind::of_model(model), model.level), (Some(Kind::Attack), 1));
        let mut last = model;
        while let Some(next) = combat::next_model(last) {
            assert!(next.hp >= last.hp);
            assert!(crate::game::attack::Attack::find_attack_for_monster(GameEntity {
                unique_id: 1,
                ref_id: next.ref_id()
            })
            .is_some());
            last = next;
        }
        assert_eq!(last.level, 140);
        families += 1;
    }
    println!("{families} attack pet scrolls");
    assert!(families > 0);

    let (nav, home, field) = open_ground(200.0);
    let mut game = Game::arena();
    game.app.insert_resource(nav);
    let model = WorldData::characters().find_code("COS_P_WOLF_001").unwrap();
    let (owner, peer, uid) = game.tamer(Pet::new(WOLF, 20, Kind::Attack, model, i64::MAX), home);
    let monster = WorldData::characters().iter().find(|c| c.common.id == "MOB_CH_MANGNYANG").unwrap();
    let prey = game.prey(owner, 9001, monster.ref_id(), field, 60);
    sent(&peer);
    game.send(owner, command(uid, COMPANION_ATTACK, Some(9001)));
    assert!(game.fighting(owner));
    game.send(owner, command(uid, COMPANION_FOLLOW, None));
    assert!(!game.fighting(owner));
    game.send(owner, command(uid, COMPANION_ATTACK, Some(9001)));
    let mut hits = 0;
    for _ in 0..400 {
        game.wait(100);
        let updates = game.app.world_mut().resource_mut::<SynchronizationCollector>().collect_updates();
        hits += updates.len();
        if !game.fighting(owner) {
            println!("stopped fighting");
            break;
        }
        if game.app.world().get::<Health>(prey.0).unwrap().is_dead() {
            break;
        }
    }
    println!("{hits} updates, {} HP left", game.app.world().get::<Health>(prey.0).unwrap().current_health);
    assert!(hits > 0 && game.app.world().get::<Health>(prey.0).unwrap().is_dead());
    let receiver = game.app.world().get::<DamageReceiver>(prey.0).unwrap();
    assert_eq!(receiver.total_damage_of(5001), 60, "the owner gets the credit");
    game.wait(100);
    game.wait(100);
    assert!(!game.fighting(owner));
    let gained: i64 = changes(&peer)
        .iter()
        .map(|change| if let CompanionChange::Experience { amount, source: 9001 } = change { *amount } else { 0 })
        .sum();
    // One kill gives one gain.
    assert!(gained > 0);
    let pet = game.keeper(owner).get(WOLF).unwrap();
    let level_1 = WorldData::levels().get_exp_for_level(1).unwrap();
    let total = pet.experience + if pet.model.level > 1 { level_1 } else { 0 };
    println!("gained {gained}, level {}, {} of {level_1}", pet.model.level, pet.experience);
    assert_eq!(total, gained as u64);
    assert!(game.wolf(owner).is_some());
    assert_eq!(game.wolf(owner) != Some(uid), pet.model.level > 1, "a new level is a new model");

    // A real monster swing, with the wolf on its last hit point. The character
    // must never be marked dead or lose health along with its companion.
    let uid = game.wolf(owner).unwrap();
    let opponent = game.prey(owner, 9002, monster.ref_id(), home, 100_000);
    game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap().get_mut(WOLF).unwrap().hp = 1;
    let skill = crate::game::attack::Attack::find_attack_for_monster(opponent.1).unwrap();
    let mut companions = game.app.world_mut().resource_mut::<Companions>();
    let active = companions.get_mut(owner, Kind::Attack).unwrap();
    active.position = home;
    active.destination = None;
    active.fight.prey = Some(opponent);
    active.fight.engaged = Some(opponent);
    game.wait(10);
    let world = game.app.world_mut();
    let (body, object) = world.query_filtered::<(Entity, &GameEntity), With<super::CombatPet>>()
        .iter(world).find(|(_, id)| id.unique_id == uid).unwrap();
    let target = EntityReference(body, *object);
    let player = EntityReference(owner, *world.get::<GameEntity>(owner).unwrap());
    world.write_message(DamageReceiveEvent {
        source: opponent, target: player, primary: player, threat_pct: 100,
        attack: crate::event::SkillDefinition {
            origin: crate::event::DamageOrigin::Direct, skill, instance: 42, prepared: false,
        },
        hits: vec![crate::event::DamageHitInstance {
            amount: 5, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false,
        }],
    });
    game.wait(10);
    assert_eq!(game.app.world().get::<Health>(owner).unwrap().current_health, 95);
    assert_eq!(game.keeper(owner).get(WOLF).unwrap().hp, 1);
    sent(&peer);
    for instance in 1..=10 {
        game.app.world_mut().write_message(DamageReceiveEvent {
            source: opponent, target, primary: target, threat_pct: 100,
            attack: crate::event::SkillDefinition {
                origin: crate::event::DamageOrigin::Direct, skill, instance, prepared: false,
            },
            hits: vec![crate::event::DamageHitInstance {
                amount: 1000, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false,
            }],
        });
        game.wait(10);
        if game.wolf(owner).is_none() { break; }
    }
    assert_eq!(game.app.world().get::<Health>(owner).unwrap().current_health, 95);
    assert!(game.wolf(owner).is_none());
    assert_eq!(game.keeper(owner).get(WOLF).unwrap().hp, 0);
    assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Closed(id) if *id == uid)));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn owner_damage_credits_only_the_nearby_summoned_attack_pet_once() {
    let media =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let model = WorldData::characters().find_code("COS_P_WOLF_001").unwrap();
    let monster = WorldData::characters().find_code("MOB_CH_MANGNYANG").unwrap();
    let mut game = Game::arena();
    let (owner, peer, _) = game.tamer(Pet::new(WOLF, 20, Kind::Attack, model, i64::MAX), place(1000.0));
    sent(&peer);
    // The owner kills before the wolf can swing. Another player contributed half.
    for (uid, x, contribution) in [(9001, 1050.0, 30), (9002, 1050.0, 0), (9003, 1800.0, 60), (9004, 1050.0, 60)] {
        let died = game.prey(owner, uid, monster.ref_id(), place(x), 0);
        if uid == 9004 {
            // The bell of a quest woke this one.
            game.app.world_mut().entity_mut(died.0).insert(crate::comp::monster::SpawnedBy::Quest(1));
        }
        let mut damage = game.app.world_mut().get_mut::<DamageReceiver>(died.0).unwrap();
        damage.record_damage(5001, contribution);
        damage.record_damage(5002, 60 - contribution);
        game.app.world_mut().write_message(EntityDeath { died, killer: None });
    }
    game.wait(10);
    game.wait(10);
    let expected = crate::game::exp::calculate_exp_and_sp(monster, 1, 1, 1.0, 0.5, 1.0, 1.0, 1.0).0;
    let gains: Vec<_> = changes(&peer).into_iter().filter_map(|change| match change {
        CompanionChange::Experience { amount, source } => Some((amount, source)),
        _ => None,
    }).collect();
    assert_eq!(gains, [(expected as i64, 9001)]);
    let pet = game.keeper(owner).get(WOLF).unwrap();
    assert!(pet.experience > 0 || pet.model.level > 1);
}

#[test]
fn revival_is_atomic_and_only_targets_a_dead_owned_attack_scroll() {
    use crate::persistence::WriteOutcome;
    let mut game = Game::arena();
    let mut wolf = Pet::new(WOLF, 20, Kind::Attack, wolf(3), i64::MAX);
    wolf.hp = 0;
    wolf.hunger = 6800;
    wolf.experience = 511;
    let revival = TypeId(3, 3, 1, 6);
    let (owner, peer) = game.join(1, &[(17, wolf_scroll()), (18, item(7552, revival, 2))]);
    game.app.world_mut().entity_mut(owner).insert(PetKeeper::new([wolf]));
    let summon = || ItemUseRequest { slot: 17, type_id: TypeId(3, 2, 1, 1).to_packed_le_bytes(), extra: vec![] };
    let revive = |extra| ItemUseRequest { slot: 18, type_id: revival.to_packed_le_bytes(), extra };
    for request in [summon(), revive(vec![]), revive(vec![19]), revive(vec![17, 0])] {
        game.send(owner, request);
        assert!(matches!(sent(&peer)[..], [Sent::Used(false)]));
    }
    for outcome in [WriteOutcome::Rejected, WriteOutcome::Stored] {
        game.send(owner, revive(vec![17]));
        assert_eq!(game.keeper(owner).get(WOLF).unwrap().hp, 0);
        let mut pending = game.app.world_mut().resource_mut::<Pending>();
        assert_eq!(pending.0.len(), 1);
        assert_eq!(pending.0[0].bag.len(), 1);
        pending.0[0].outcome = Some(outcome);
        game.wait(0);
    }
    let pet = game.keeper(owner).get(WOLF).unwrap();
    assert_eq!((pet.hp, pet.experience, pet.hunger), (100, 511, 6800));
    assert!(game.wolf(owner).is_none());
    sent(&peer);
    game.send(owner, revive(vec![17]));
    assert!(matches!(sent(&peer)[..], [Sent::Used(false)]));
    game.send(owner, summon());
    assert!(game.wolf(owner).is_some());
}
