use super::super::combat_tests::{command, open_ground, wolf, wolf_scroll, WOLF};
use super::super::commands::{Pending, Ticket};
use super::super::tests::{bag_slot, common, item, model, place, Game};
use super::super::world::Companions;
use super::super::{INVALID_ITEM, NOT_HUNGRY, PET_IS_DEAD};
use super::*;
use crate::comp::exp::SP;
use crate::comp::inventory::PlayerInventory;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, Health, Mana};
use crate::event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition};
use crate::persistence::ProgressionWrites;
use crate::world::WorldData;
use silkroad_data::DataEntry;
use silkroad_game_base::{Item, ItemTypeData};
use silkroad_protocol::fellow::{FellowGrowthAction, FellowSkillRemoved, FellowSkillSwitched};
use silkroad_protocol::inventory::InventoryOperation;
use silkroad_protocol::mounts::{CompanionRequest, DismissPet, RidingInfo, COMPANION_ATTACK};
use silkroad_protocol::spawn::{EntityDespawn, EntitySpawn, EntityTypeSpawnData};
use skrillax_server::DetachedPeer;

const DINO: u64 = 55;
const OTHER: u64 = 56;

enum Got {
    Window(RidingInfo),
    Stats(FellowStats),
    Change(CompanionChange),
    Order(Option<u16>),
    Used(Option<u16>),
    Bag(Result<Reply, InventoryOperationError>),
    Growth(FellowGrowthResponse),
    Switch(Option<u16>),
    Removal(u16),
    Repair(Option<u16>),
    Spawn(u32),
    Gone(u32),
    Scroll,
}

fn got(peer: &DetachedPeer) -> Vec<Got> {
    macro_rules! read {
        ($packet:ident, $($kind:ty => $answer:expr),* $(,)?) => {{
            $(let $packet = match $packet.into_packet::<$kind>() {
                Ok(message) => return ($answer)(message),
                Err(packet) => packet,
            };)*
            let _ = $packet;
            None
        }};
    }
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| read!(packet,
            RidingInfo => |info| Some(Got::Window(info)),
            FellowStats => |stats| Some(Got::Stats(stats)),
            CompanionUpdate => |update: CompanionUpdate| Some(Got::Change(update.change)),
            CompanionResponse => |reply| Some(Got::Order(match reply {
                CompanionResponse::Failure { reason, .. } => Some(reason),
                _ => None,
            })),
            ItemUseResponse => |reply| Some(Got::Used(match reply {
                ItemUseResponse::Failure { error_code } => Some(error_code),
                _ => None,
            })),
            InventoryOperationResult => |reply| Some(Got::Bag(match reply {
                InventoryOperationResult::Success(reply) => Ok(reply),
                InventoryOperationResult::Failure(error) => Err(error),
            })),
            FellowGrowthResponse => |reply| Some(Got::Growth(reply)),
            FellowSkillSwitched => |reply| Some(Got::Switch(match reply {
                FellowSkillSwitched::Failure { reason } => Some(reason),
                _ => None,
            })),
            FellowSkillRemoved => |reply| match reply {
                FellowSkillRemoved::Failure { reason } => Some(Got::Removal(reason)),
                _ => None,
            },
            FellowRepairResponse => |reply| Some(Got::Repair(match reply {
                FellowRepairResponse::Failure { reason } => Some(reason),
                _ => None,
            })),
            EntitySpawn => |spawn: EntitySpawn| match spawn.data {
                EntityTypeSpawnData::Companion { unique_id, .. } => Some(Got::Spawn(unique_id)),
                _ => None,
            },
            EntityDespawn => |gone: EntityDespawn| Some(Got::Gone(gone.entity_id)),
            PetScrollUpdate => |_| Some(Got::Scroll),
        ))
        .collect()
}

/// Without the combat values, which come whenever they change.
fn answers(peer: &DetachedPeer) -> Vec<Got> {
    let mut messages = got(peer);
    messages.retain(|message| !matches!(message, Got::Stats(_)));
    messages
}

fn dino() -> &'static RefCharacterData {
    let mut common = common(910, TypeId(1, 2, 3, 9));
    common.id = "COS_PET2_ASS_TEST".into();
    Box::leak(Box::new(RefCharacterData { common, pickup_range: std::num::NonZeroU16::new(14), ..model().clone() }))
}

fn fellow(id: u64, level: u8, model: &'static RefCharacterData, scroll: u32) -> Pet {
    let mut pet = Pet::new(id, scroll, Kind::Fellow, model, i64::MAX);
    pet.fellow.as_mut().unwrap().level = level;
    pet.hp = pet.full_hp();
    pet
}

fn scroll_of(id: u64) -> Item {
    Item { variance: Some(id), ..item(30, TypeId(3, 2, 1, 3), 1) }
}

/// An item with some columns changed.
fn with(mut item: Item, change: impl FnOnce(&mut RefItemData)) -> Item {
    let mut reference = item.reference.clone();
    change(&mut reference);
    item.reference = Box::leak(Box::new(reference));
    item
}

fn supply(ref_id: u32, kind: u8, first: isize) -> Item {
    with(item(ref_id, TypeId(3, 3, 1, kind), 5), |reference| {
        reference.params = [first, -1, -1, -1];
        reference.extra_params = [1, 0, 0, 0];
    })
}

fn gear_piece(ref_id: u32, kind: u8, level: u8, line: RefBiologicalType) -> Item {
    let mut piece = with(item(ref_id, TypeId(3, 5, kind, 0), 1), |reference| {
        reference.required_level = std::num::NonZeroU8::new(level);
        reference.biological_type = line;
        reference.durability_range = [50, 50];
        reference.repair_cost = 10;
    });
    piece.type_data = ItemTypeData::Equipment { upgrade_level: 0, durability: None };
    piece
}

fn kennel() -> Game {
    let mut game = Game::arena();
    super::install(&mut game.app);
    game
}

impl Game {
    fn master(&mut self, pets: Vec<Pet>, items: &[(u8, Item)], position: Position) -> (Entity, DetachedPeer) {
        let (owner, peer) = self.join(1, items);
        self.app.world_mut().entity_mut(owner).insert((
            PetKeeper::new(pets),
            position,
            SP::new(10),
            Mana::with_max(100),
            crate::agent::state::AgentStateQueue::default(),
            crate::comp::damage::DamageReceiver::default(),
            ActiveStatusEffects::default(),
            crate::agent::goal::GoalTracker::default(),
        ));
        (owner, peer)
    }

    fn use_slot(&mut self, player: Entity, slot: u8, extra: Vec<u8>) {
        let bag = self.app.world().get::<PlayerInventory>(player).unwrap();
        let type_id = bag.get_item_at(bag_slot(bag, slot)).unwrap().reference.common.type_id.to_packed_le_bytes();
        self.send(player, ItemUseRequest { slot, type_id, extra });
    }

    /// Give every waiting change this answer of the database.
    fn reply_with(&mut self, outcome: fn() -> crate::persistence::WriteOutcome) {
        for change in &mut self.app.world_mut().resource_mut::<Pending>().0 {
            let (answer, result) = tokio::sync::oneshot::channel();
            answer.send(outcome()).ok();
            change.result = Ticket::Bag(result);
        }
        self.app.insert_resource(ProgressionWrites::default());
        self.app.update();
    }

    /// The database stays silent.
    fn hold(&mut self) {
        for change in &mut self.app.world_mut().resource_mut::<Pending>().0 {
            let (answer, result) = tokio::sync::oneshot::channel();
            std::mem::forget(answer);
            change.result = Ticket::Bag(result);
        }
    }

    fn stored(&mut self) {
        self.reply_with(|| crate::persistence::WriteOutcome::Stored);
    }

    fn waiting(&self) -> usize {
        self.app.world().resource::<Pending>().0.len()
    }

    fn out(&self, owner: Entity) -> Option<u32> {
        let pets = self.app.world().resource::<Companions>();
        pets.active(owner, Kind::Fellow).and_then(|id| pets.shown_pet(owner, id))
    }

    fn call(&mut self, owner: Entity) -> u32 {
        self.use_slot(owner, 17, vec![]);
        self.app.insert_resource(ProgressionWrites::default());
        self.out(owner).expect("the pet is out")
    }

    fn pet(&mut self, owner: Entity, id: u64) -> Mut<'_, Pet> {
        self.app.world_mut().get_mut::<PetKeeper>(owner).unwrap().map_unchanged(|keeper| keeper.get_mut(id).unwrap())
    }

    fn amount(&self, owner: Entity, slot: u8) -> u16 {
        let bag = self.app.world().get::<PlayerInventory>(owner).unwrap();
        bag.get_item_at(bag_slot(bag, slot)).map_or(0, Item::stack_size)
    }
}

#[test]
fn a_fellow_pet_is_shown_to_two_players_and_rests_after_it() {
    let mut game = kennel();
    let mut pet = fellow(DINO, 5, dino(), 30);
    pet.name = "Rex".into();
    pet.experience = 7;
    pet.fellow.as_mut().unwrap().satiety = 20_000;
    let growth_pet = Pet::new(WOLF, 20, Kind::Attack, wolf(1), i64::MAX);
    let (owner, peer) = game.master(vec![pet, growth_pet], &[(17, scroll_of(DINO)), (18, wolf_scroll())], place(1000.0));
    let (viewer, viewer_peer) = game.join(2, &[]);
    let object = *game.app.world().get::<GameEntity>(owner).unwrap();
    let watch = |game: &mut Game, viewer: Entity| {
        let mut view = game.app.world_mut().get_mut::<Visibility>(viewer).unwrap();
        view.entities_in_radius.insert(EntityReference(owner, object));
    };
    watch(&mut game, viewer);
    let uid = game.call(owner);
    let messages = got(&peer);
    let window = messages.iter().position(|m| matches!(m, Got::Window(_))).unwrap();
    let Got::Window(info) = &messages[window] else { unreachable!() };
    let growth = info.growth.as_ref().unwrap();
    assert_eq!((info.vehicle, growth.level, growth.experience, growth.satiety), (uid, 5, 7, 20_000));
    assert_eq!((info.inventory_slots, info.fellow_source.as_ref().unwrap().slot), (14, 17));
    assert_eq!(info.fellow.as_ref().unwrap().auto_skills, 0x3F);
    assert!(info.source.is_none() && info.cargo_owner.is_none());
    // The client drops combat values of a pet that it does not know yet.
    let stats = messages.iter().position(|m| matches!(m, Got::Stats(stats) if stats.pet == uid)).unwrap();
    assert!(window < stats);
    let messages = got(&viewer_peer);
    assert!(matches!(messages[..], [Got::Spawn(id)] if id == uid), "no window for others");

    // Somebody who comes later.
    let (late, late_peer) = game.join(3, &[]);
    watch(&mut game, late);
    game.app.update();
    assert!(matches!(got(&late_peer)[..], [Got::Spawn(id)] if id == uid));

    // An attack pet cannot join it.
    game.use_slot(owner, 18, vec![]);
    assert!(got(&peer).iter().any(|m| matches!(m, Got::Used(Some(ONE_FIGHTER)))));

    game.send(owner, DismissPet { unique_id: uid });
    assert!(game.out(owner).is_none());
    assert!(got(&viewer_peer).iter().any(|m| matches!(m, Got::Gone(id) if *id == uid)));
    got(&peer);
    game.use_slot(owner, 17, vec![]);
    assert!(matches!(got(&peer)[..], [Got::Used(Some(TIRED))]));
    game.pet(owner, DINO).fellow.as_mut().unwrap().rested_at = 0;
    // The owner has level 20.
    game.pet(owner, DINO).fellow.as_mut().unwrap().level = 21;
    game.use_slot(owner, 17, vec![]);
    assert!(matches!(got(&peer)[..], [Got::Used(Some(LEVEL_TOO_HIGH))]));
    game.pet(owner, DINO).fellow.as_mut().unwrap().level = 20;
    game.call(owner);
}

#[test]
fn a_fellow_pet_returns_after_login_and_only_with_the_switch() {
    for on in [true, false] {
        let mut game = kennel();
        game.app.world_mut().resource_mut::<GameConfig>().systems.fellow_pets = on;
        let (owner, peer) = game.master(vec![fellow(DINO, 5, dino(), 30)], &[(17, scroll_of(DINO))], place(1000.0));
        game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap().resume.push(DINO);
        game.app.update();
        assert_eq!(game.out(owner).is_some(), on);
        if !on {
            got(&peer);
            game.use_slot(owner, 17, vec![]);
            assert!(matches!(got(&peer)[..], [Got::Used(Some(INVALID_ITEM))]));
        }
    }
}

#[test]
fn a_dead_fellow_pet_needs_its_revival_item() {
    let mut game = kennel();
    let mut pet = fellow(DINO, 5, dino(), 30);
    pet.hp = 0;
    let items = [(17, scroll_of(DINO)), (18, supply(31, 6, 30))];
    let (owner, peer) = game.master(vec![pet], &items, place(1000.0));
    game.use_slot(owner, 17, vec![]);
    assert!(matches!(answers(&peer)[..], [Got::Used(Some(PET_IS_DEAD))]));
    // The scroll of nothing.
    game.use_slot(owner, 18, vec![19]);
    assert!(matches!(answers(&peer)[..], [Got::Used(Some(INVALID_ITEM))]));
    game.use_slot(owner, 18, vec![17]);
    assert_eq!((game.waiting(), game.pet(owner, DINO).hp), (1, 0));
    game.stored();
    assert!(matches!(answers(&peer)[..], [Got::Used(None), Got::Scroll]));
    assert_eq!((game.amount(owner, 18), game.pet(owner, DINO).hp), (4, growth::plain_full_hp(5)));
    game.call(owner);
}

#[test]
fn supplies_change_the_pet_only_with_the_bag() {
    let mut game = kennel();
    let mut pet = fellow(DINO, 5, dino(), 30);
    pet.name = "Rex".into();
    let grown = with(supply(33, 9, 20), |reference| reference.required_level = std::num::NonZeroU8::new(10));
    let mut rename = item(34, TypeId(3, 3, 16, 3), 1);
    rename.variance = None;
    let items = [
        (17, scroll_of(DINO)), (18, supply(31, 9, 20)), (19, supply(32, 12, 3600)), (20, grown), (21, rename),
        (22, with(supply(35, 4, -1), |reference| reference.params = [-1, 20, -1, -1])),
    ];
    let (owner, peer) = game.master(vec![pet], &items, place(1000.0));
    let uid = game.call(owner);
    answers(&peer);
    let refused = |game: &mut Game, slot: u8, target: u32, reason: u16| {
        game.use_slot(owner, slot, target.to_le_bytes().to_vec());
        assert!(matches!(answers(&peer)[..], [Got::Used(Some(code))] if code == reason), "slot {slot}");
        assert_eq!(game.waiting(), 0);
    };
    refused(&mut game, 18, uid, NOT_HUNGRY);
    refused(&mut game, 18, uid + 1, INVALID_ITEM);
    refused(&mut game, 22, uid, INVALID_ITEM);
    game.pet(owner, DINO).fellow.as_mut().unwrap().satiety = 1000;
    refused(&mut game, 20, uid, super::super::LEVEL_TOO_LOW);

    // A change that the database refuses leaves everything as it was.
    game.use_slot(owner, 18, uid.to_le_bytes().to_vec());
    game.reply_with(|| crate::persistence::WriteOutcome::Rejected);
    assert!(matches!(answers(&peer)[..], [Got::Used(Some(super::super::BUSY))]));
    assert_eq!((game.amount(owner, 18), game.pet(owner, DINO).fellow.as_ref().unwrap().satiety), (5, 1000));
    // The pause between two of them.
    refused(&mut game, 18, uid, super::super::REUSE_DELAY);
    game.wait(1000);
    game.use_slot(owner, 18, uid.to_le_bytes().to_vec());
    game.stored();
    assert!(matches!(answers(&peer)[..], [Got::Used(None), Got::Change(CompanionChange::Hunger(8200))]));
    assert_eq!(game.amount(owner, 18), 4);

    game.use_slot(owner, 19, uid.to_le_bytes().to_vec());
    game.stored();
    assert!(matches!(answers(&peer)[..], [Got::Used(None), Got::Change(CompanionChange::Hunger(36_000))]));
    let until = game.pet(owner, DINO).fellow.as_ref().unwrap().full_until;
    assert!((unix_now() + 3590..=unix_now() + 3600).contains(&until));
    game.wait(6 * 60 * 1000);
    assert_eq!(game.pet(owner, DINO).fellow.as_ref().unwrap().satiety, 36_000);

    game.pet(owner, DINO).hp = 1;
    game.use_slot(owner, 22, uid.to_le_bytes().to_vec());
    game.stored();
    let full = growth::plain_full_hp(5);
    assert_eq!(game.pet(owner, DINO).hp, 1 + full / 5);

    game.use_slot(owner, 21, uid.to_le_bytes().to_vec());
    answers(&peer);
    game.stored();
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Change(CompanionChange::Renamed(name)) if name.is_empty())));
    assert!(game.pet(owner, DINO).name.is_empty());
}

#[test]
fn gear_moves_between_the_bags_and_wears_out() {
    let mut game = kennel();
    let mine = RefBiologicalType::Pet1;
    let items = [
        (17, scroll_of(DINO)), (18, gear_piece(40, 1, 5, mine)), (19, gear_piece(41, 1, 6, mine)),
        (20, gear_piece(42, 2, 1, RefBiologicalType::Pet2)), (21, gear_piece(43, 7, 1, mine)),
        (22, with(gear_piece(44, 3, 1, mine), |reference| reference.combat.ride_speed = [45, 95])),
    ];
    let (owner, peer) = game.master(vec![fellow(DINO, 5, dino(), 30)], &items, place(1000.0));
    let uid = game.call(owner);
    answers(&peer);
    let put = |inventory_slot: u8, pet_slot: u8| InventoryOperation {
        data: Operation::EquipFellow { pet: uid, inventory_slot, pet_slot },
    };
    use InventoryOperationError as Error;
    for (from, to, wanted) in [
        (19, 0, Error::TooLowLevel), (20, 1, Error::InvalidTarget), (18, 1, Error::InvalidTarget),
        (21, 0, Error::InvalidTarget), (18, 14, Error::InvalidTarget), (30, 0, Error::InvalidTarget),
        (17, 8, Error::InvalidTarget),
    ] {
        game.send(owner, put(from, to));
        assert!(matches!(&answers(&peer)[..], [Got::Bag(Err(error))] if std::mem::discriminant(error) == std::mem::discriminant(&wanted)), "{from} to {to}");
        assert_eq!(game.waiting(), 0);
    }
    // Somebody else's request does nothing.
    let (stranger, other_peer) = game.join(2, &[(18, gear_piece(40, 1, 5, mine))]);
    game.send(stranger, put(18, 0));
    assert!(matches!(answers(&other_peer)[..], [Got::Bag(Err(_))]));

    let before = growth::stats(&game.pet(owner, DINO), &Default::default());
    game.send(owner, put(18, 0));
    assert!(game.pet(owner, DINO).bag.get(0).is_none(), "nothing changes before the commit");
    game.stored();
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Bag(Ok(Reply::EquipFellow { pet_slot: 0, .. })))));
    assert_eq!((game.amount(owner, 18), game.pet(owner, DINO).bag.get(0).is_some()), (0, true));
    let _ = before;

    // A saddle makes it a mount.
    let ride = |game: &Game| {
        let pets = game.app.world().resource::<Companions>();
        pets.rideable(owner, uid, Some(&place(1000.0))).map(|ride| ride.2.running_speed)
    };
    #[cfg(feature = "riding-horses")]
    assert_eq!(ride(&game), None);
    game.send(owner, put(22, 2));
    game.stored();
    #[cfg(feature = "riding-horses")]
    assert_eq!(ride(&game), Some(95.0));
    let _ = ride;

    answers(&peer);
    for _ in 0..crate::game::damage::HITS_PER_POINT {
        let client = Client(game.app.world().get::<Client>(owner).unwrap().0.clone());
        gear::wear(uid, &mut game.pet(owner, DINO), true, Some(&client));
    }
    assert_eq!(game.pet(owner, DINO).bag.get(0).unwrap().durability(), 49);
    assert!(matches!(&answers(&peer)[..], [Got::Change(CompanionChange::Slots { size: 14, items })] if items.items.len() == 2));
    // No smith is open.
    game.send(owner, FellowRepairRequest { npc: 1, pet: uid, slot: 0 });
    assert!(matches!(answers(&peer)[..], [Got::Repair(Some(_))]));

    game.send(owner, InventoryOperation {
        data: Operation::UnequipFellow { pet: uid, pet_slot: 0, inventory_slot: 18 },
    });
    game.stored();
    assert_eq!((game.amount(owner, 18), game.pet(owner, DINO).bag.get(0).is_some()), (1, false));
}

#[test]
fn a_level_moves_from_one_resting_pet_to_another() {
    let mut game = kennel();
    let items = [(17, scroll_of(DINO)), (18, scroll_of(OTHER)), (19, item(50, TypeId(3, 3, 16, 4), 2))];
    let pets = vec![fellow(DINO, 12, dino(), 30), fellow(OTHER, 3, dino(), 30)];
    let (owner, peer) = game.master(pets, &items, place(1000.0));
    let request = |item_slot: u8, source_slot: u8, target_slot: u8| FellowGrowthRequest {
        origin: 0,
        action: FellowGrowthAction::TransferLevel { item_slot, source_slot, target_slot },
    };
    for (request, wanted) in [
        (request(19, 18, 17), LEVEL_NOT_HIGHER), (request(19, 17, 17), LEVEL_NOT_HIGHER),
        (request(17, 17, 18), WRONG_STATE), (request(19, 17, 30), WRONG_STATE),
    ] {
        game.send(owner, request);
        assert!(matches!(&answers(&peer)[..], [Got::Growth(FellowGrowthResponse::Transfer {
            result: TransferResult::Failed { reason },
        })] if *reason == wanted));
    }
    game.send(owner, request(19, 17, 18));
    game.stored();
    assert!(matches!(answers(&peer)[..], [
        Got::Growth(FellowGrowthResponse::Transfer { result: TransferResult::Done { level: 12, .. } }),
        Got::Scroll, Got::Scroll,
    ]));
    assert_eq!((game.pet(owner, DINO).level(), game.pet(owner, OTHER).level()), (1, 12));
    assert_eq!(game.amount(owner, 19), 1);
    // A pet that is out cannot give its level.
    game.call(owner);
    answers(&peer);
    game.send(owner, request(19, 18, 17));
    assert!(matches!(answers(&peer)[..], [Got::Growth(_)]));
    assert_eq!(game.waiting(), 0);
}

fn load() {
    let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
}

fn scrolls() -> impl Iterator<Item = (&'static RefItemData, &'static RefCharacterData)> {
    WorldData::items().iter().filter(|item| Kind::of_scroll(item) == Some(Kind::Fellow)).filter_map(|item| {
        let model = WorldData::characters().find_code(item.linked_skill.as_deref()?)?;
        (item.common.service && model.common.service).then_some((item, model))
    })
}

fn of_line(wanted: RefBiologicalType) -> (&'static RefItemData, &'static RefCharacterData) {
    scrolls().find(|(scroll, model)| line(model) == Some(wanted) && scroll.processing.is_some()).unwrap()
}

fn real(reference: &'static RefItemData, amount: u16) -> Item {
    let base = item(1, TypeId(3, 3, 1, 1), amount);
    let gear = matches!(reference.common.type_id, TypeId(3, 5, ..));
    let type_data = if gear { ItemTypeData::Equipment { upgrade_level: 0, durability: None } } else { base.type_data };
    Item { reference, type_data, variance: None, ..base }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn every_fellow_pet_of_the_client_data_can_be_called_and_fights() {
    load();
    let (mut pets, mut dressed) = (0, 0);
    for (scroll, model) in scrolls() {
        assert_eq!(Kind::of_model(model), Some(Kind::Fellow), "{}", model.common.id);
        assert!(line(model).is_some(), "{}", model.common.id);
        let mut pet = fellow(DINO, 1, model, scroll.ref_id());
        assert_eq!(pet.bag.size(), SLOTS);
        gear::outfit(&mut pet, scroll);
        for (slot, piece) in pet.bag.items() {
            assert!(slot < 5 && piece.reference.required_level.is_none_or(|level| level.get() == 1), "{}", scroll.common.id);
        }
        dressed += usize::from(pet.bag.items().count() == 5);
        pets += 1;
        for level in [1, 20, 60, 100, 140] {
            pet.fellow.as_mut().unwrap().level = level;
            let known: Vec<_> = skills::all(&pet).collect();
            assert!(known.iter().any(|&(place, skill)| place == 0 && skills::attacks(skill)), "{} {level}", model.common.id);
            if level == 140 {
                assert_eq!(known.len(), 6, "{}", model.common.id);
            }
            let stats = growth::stats(&pet, &Default::default());
            assert!(stats.phy_atk_max > 0.0 && stats.phy_def > 0.0 && pet.full_hp() > 0);
        }
    }
    println!("{pets} scrolls, {dressed} with five pieces of gear");
    assert!(pets > 10 && dressed > 0);
    for skill in WorldData::skills().iter().filter(|skill| skill.id.starts_with("P2SKILL_") && !skills::attacks(skill)) {
        assert!(skills::condition(skill).is_some() || skill.id.contains("SOCKET"), "{} has no condition", skill.id);
    }
    let mut kinds = std::collections::BTreeMap::<_, usize>::new();
    for item in WorldData::items().iter().filter(|item| is_supply(item) && item.common.service) {
        let TypeId(.., group, kind) = item.common.type_id;
        *kinds.entry((group, kind)).or_default() += 1;
    }
    println!("supplies {kinds:?}");
    assert_eq!(kinds.len(), 5);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn an_evolution_potion_turns_an_attack_pet_into_a_fellow_pet() {
    load();
    let potion = WorldData::items().iter()
        .find(|item| item.common.type_id == TypeId(3, 3, 16, 5) && item.common.service).unwrap();
    for choice in 0..3 {
        let mut game = kennel();
        let mut old = Pet::new(WOLF, 20, Kind::Attack, wolf(9), i64::MAX);
        old.name = "Rex".into();
        let (owner, peer) = game.master(vec![old], &[(17, wolf_scroll()), (18, real(potion, 1))], place(1000.0));
        let ask = |scroll_slot: u8, choice: u8| FellowGrowthRequest {
            origin: 0, action: FellowGrowthAction::Evolve { item_slot: 18, scroll_slot, choice },
        };
        game.send(owner, ask(17, 3));
        game.send(owner, ask(18, choice));
        assert_eq!((answers(&peer).len(), game.waiting()), (2, 0));
        game.send(owner, ask(17, choice));
        game.stored();
        let messages = answers(&peer);
        let [Got::Growth(FellowGrowthResponse::Evolution { result: EvolutionResult::Done { scroll, model, .. } }), Got::Scroll] =
            messages[..]
        else {
            panic!("choice {choice}: {} messages", messages.len());
        };
        let bag = game.app.world().get::<PlayerInventory>(owner).unwrap();
        let new = *bag.get_item_at(bag_slot(bag, 17)).unwrap();
        assert_eq!((new.reference.ref_id(), game.amount(owner, 18)), (scroll, 0));
        let keeper = game.app.world().get::<PetKeeper>(owner).unwrap();
        assert!(keeper.get(WOLF).is_none());
        let pet = keeper.of_scroll(&new).ok().flatten().unwrap();
        assert_eq!((pet.model.ref_id(), pet.level(), pet.name.as_str()), (model, 9, "Rex"));
        assert_eq!(line(pet.model).unwrap() as u8, RefBiologicalType::Pet1 as u8 + choice);
        game.call(owner);
    }
}

fn strike_at(game: &mut Game, source: EntityReference, owner: Entity, amount: u32, instance: u32) {
    let object = *game.app.world().get::<GameEntity>(owner).unwrap();
    let target = EntityReference(owner, object);
    let skill = crate::game::attack::Attack::find_attack_for_monster(source.1).unwrap();
    game.app.world_mut().write_message(DamageReceiveEvent {
        source, target, primary: target, threat_pct: 100,
        attack: SkillDefinition { origin: DamageOrigin::Direct, skill, instance, prepared: false },
        hits: vec![DamageHitInstance {
            amount, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false,
        }],
    });
    game.wait(10);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn a_fellow_pet_fights_grows_and_dies() {
    load();
    let (nav, home, field) = open_ground(200.0);
    let mut game = kennel();
    game.app.insert_resource(nav);
    let (scroll, model) = of_line(RefBiologicalType::Pet1);
    let item = Item { variance: Some(DINO), ..real(scroll, 1) };
    let (owner, peer) = game.master(vec![fellow(DINO, 1, model, scroll.ref_id())], &[(17, item)], home);
    let uid = game.call(owner);
    let monster = WorldData::characters().find_code("MOB_CH_MANGNYANG").unwrap();
    let prey = game.prey(owner, 9001, monster.ref_id(), field, 60);
    answers(&peer);
    game.send(owner, command(uid, COMPANION_ATTACK, Some(5001)));
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Order(Some(0x3006)))));
    game.send(owner, command(uid, COMPANION_ATTACK, Some(9001)));
    for _ in 0..600 {
        game.wait(100);
        if game.app.world().get::<Health>(prey.0).unwrap().is_dead() {
            break;
        }
    }
    assert!(game.app.world().get::<Health>(prey.0).unwrap().is_dead());
    game.wait(100);
    let changes = answers(&peer);
    let gained: i64 = changes.iter().map(|m| match m {
        Got::Change(CompanionChange::Experience { amount, source: 9001 }) => *amount,
        _ => 0,
    }).sum();
    assert!(gained > 0);
    assert!(changes.iter().any(|m| matches!(m, Got::Change(CompanionChange::Hunger(_)))), "an attack costs satiety");
    let pet = game.pet(owner, DINO);
    assert!(pet.level() > 1 || pet.experience == gained as u64);

    // Other shapes of the same order.
    let first = model.skills[0];
    let order = |skill: u32, target: u32| CompanionRequest {
        vehicle: uid, operation: COMPANION_SKILL,
        payload: [skill.to_le_bytes(), target.to_le_bytes()].concat(),
    };
    game.wait(5000);
    answers(&peer);
    game.send(owner, order(1, 9001));
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Order(Some(CANNOT_FIND_SKILL)))));
    let next = game.prey(owner, 9002, monster.ref_id(), field, 1_000_000);
    game.send(owner, order(first, 9002));
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Order(None))));
    game.wait(100);
    game.send(owner, FellowSkillSwitch { pet: uid, skill: first, on: false });
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Switch(None))));
    assert_eq!(game.pet(owner, DINO).fellow.as_ref().unwrap().auto_skills & 1, 0);
    game.send(owner, FellowSkillSwitch { pet: uid + 1, skill: first, on: false });
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Switch(Some(CANNOT_FIND_SKILL)))));
    game.send(owner, FellowSkillRemoval { pet: uid, unknown: 0, item_slot: 18, place: 0 });
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Removal(CANNOT_FIND_SKILL))));

    // The monster that it fights strikes back until it dies. Its owner stays whole.
    game.pet(owner, DINO).hp = 1;
    for instance in 1..=30 {
        {
            let mut pets = game.app.world_mut().resource_mut::<Companions>();
            let active = pets.get_mut(owner, Kind::Fellow).unwrap();
            (active.position, active.destination) = (field, None);
            (active.fight.prey, active.fight.engaged) = (Some(next), Some(next));
        }
        strike_at(&mut game, next, owner, 1000, instance);
        if game.out(owner).is_none() {
            break;
        }
    }
    assert!(game.out(owner).is_none() && game.pet(owner, DINO).is_dead());
    assert_eq!(game.app.world().get::<Health>(owner).unwrap().current_health, 100);
    answers(&peer);
    game.use_slot(owner, 17, vec![]);
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Used(Some(PET_IS_DEAD)))));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn a_fellow_pet_supports_its_master() {
    load();
    for (kind, level) in [(RefBiologicalType::Pet1, 140), (RefBiologicalType::Pet2, 140), (RefBiologicalType::Pet3, 140)] {
        let (nav, home, field) = open_ground(200.0);
        let mut game = kennel();
        game.app.insert_resource(nav);
        let (scroll, model) = of_line(kind);
        let item = Item { variance: Some(DINO), ..real(scroll, 1) };
        let mut pet = fellow(DINO, level, model, scroll.ref_id());
        pet.fellow.as_mut().unwrap().auto_skills = u32::MAX;
        let (owner, peer) = game.master(vec![pet], &[(17, item)], home);
        game.app.world_mut().entity_mut(owner).insert(crate::comp::exp::Leveled::new(140, 140));
        let uid = game.call(owner);
        answers(&peer);
        {
            let mut health = game.app.world_mut().get_mut::<Health>(owner).unwrap();
            (health.max_health, health.current_health) = (100_000, 20_000);
        }
        // What it did at any time. A buff ends before the pause of its skill.
        let (mut own, mut helped, mut guarded) = (0, std::collections::BTreeSet::new(), false);
        for _ in 0..600 {
            game.wait(200);
            let status = game.app.world().get::<ActiveStatusEffects>(owner).unwrap();
            for buff in status.buffs.iter().filter(|buff| buff.origin.caster == uid) {
                helped.insert(WorldData::skills().find_id(buff.skill_id).unwrap().id.clone());
            }
            if game.app.world().get::<Health>(owner).unwrap().current_health > 20_000 {
                helped.insert("heal".into());
            }
            let mut pets = game.app.world_mut().resource_mut::<Companions>();
            let live = &pets.get_mut(owner, Kind::Fellow).unwrap().fellow;
            own += live.status.buffs.len();
            guarded = live.guard.is_some();
            // The guard has to stand for the hits below.
            if guarded {
                break;
            }
        }
        println!("{}: {helped:?}, own {own}, guard {guarded}", model.common.id);
        // The aggressive line has only a buff for itself.
        assert_eq!(helped.is_empty(), kind == RefBiologicalType::Pet1, "{}", model.common.id);
        assert!(!helped.is_empty() || own > 0, "{}", model.common.id);
        assert_eq!(guarded, kind == RefBiologicalType::Pet2);
        if guarded {
            let monster = WorldData::characters().find_code("MOB_CH_MANGNYANG").unwrap();
            let source = game.prey(owner, 9001, monster.ref_id(), field, 1000);
            let before = game.pet(owner, DINO).hp;
            strike_at(&mut game, source, owner, 1000, 1);
            strike_at(&mut game, source, owner, 1000, 2);
            assert!(game.pet(owner, DINO).hp < before);
        }
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn stored_skill_points_go_to_the_master_once() {
    load();
    let amulet = WorldData::items().iter().find(|item| {
        item.common.service && item.required_level.is_none_or(|level| level.get() <= 20)
            && item.linked_skill.as_deref().is_some_and(|code| code.contains("_SP_SAVE_"))
            && item.biological_type == RefBiologicalType::Pet1
    }).unwrap();
    let (scroll, model) = of_line(RefBiologicalType::Pet1);
    let mut pet = fellow(DINO, 20, model, scroll.ref_id());
    pet.bag.set(4, Some(real(amulet, 1)));
    pet.fellow.as_mut().unwrap().stored_sp = 7;
    assert_eq!(skills::kept_sp(&pet), Some(80));
    let recall = amulet.linked_skill.as_deref().unwrap().replace("_SAVE_", "_GET_");
    let recall = WorldData::skills().find_code(&recall).unwrap();
    let mut game = kennel();
    let item = Item { variance: Some(DINO), ..real(scroll, 1) };
    let (owner, peer) = game.master(vec![pet], &[(17, item)], place(1000.0));
    let uid = game.call(owner);
    answers(&peer);
    let order = || CompanionRequest {
        vehicle: uid, operation: COMPANION_SKILL, payload: [recall.ref_id.to_le_bytes(), [0; 4]].concat(),
    };
    game.send(owner, order());
    game.hold();
    // The same request again, before the answer of the database.
    game.send(owner, order());
    assert_eq!(game.waiting(), 1);
    assert_eq!(game.app.world().get::<SP>(owner).unwrap().current(), 10);
    game.stored();
    assert_eq!(game.app.world().get::<SP>(owner).unwrap().current(), 17);
    assert_eq!(game.pet(owner, DINO).fellow.as_ref().unwrap().stored_sp, 0);
    game.app.update();
    let messages = answers(&peer);
    assert!(messages.iter().any(|m| matches!(m, Got::Order(None))));
    assert!(messages.iter().any(|m| matches!(m, Got::Window(info) if info.fellow.as_ref().unwrap().stored_sp == 0)));
    let fresh = game.out(owner).unwrap();
    game.send(owner, CompanionRequest { vehicle: fresh, ..order() });
    assert!(answers(&peer).iter().any(|m| matches!(m, Got::Order(Some(_)))));
    assert_eq!(game.waiting(), 0);
}

/// Runs in temporary tables on one connection, so no stored data changes.
#[tokio::test]
#[ignore = "needs DATABASE_URL with a migrated development database"]
async fn a_fellow_pet_and_its_other_changes_are_stored_together() {
    use super::super::store::{commit, load, Payment, PetWrite};
    use crate::persistence::WriteOutcome;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let temporary = |migration: &str| migration.replace("CREATE TABLE", "CREATE TEMP TABLE");
    let tables = format!(
        "CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING ALL);
         CREATE TEMP TABLE characters (id integer PRIMARY KEY, gold bigint NOT NULL DEFAULT 100, sp integer NOT NULL DEFAULT 5);
         INSERT INTO characters (id) VALUES (1), (2);
         {} {} {} {} {}",
        temporary(include_str!("../../../../../migrations/20261227000003_companions.sql")),
        include_str!("../../../../../migrations/20261227000006_pet_growth.sql"),
        include_str!("../../../../../migrations/20261227000019_pet_health.sql"),
        include_str!("../../../../../migrations/20261229000030_pet_resume.sql"),
        temporary(include_str!("../../../../../migrations/20261231000100_fellow_pets.sql")),
    );
    sqlx::raw_sql(&tables).execute(&pool).await.unwrap();
    let rows = "SELECT f.pet_id, f.level::int, f.stored_sp FROM character_fellows f ORDER BY f.pet_id";
    let read = || sqlx::query_as::<_, (i64, i32, i64)>(rows).fetch_all(&pool);
    let points = || sqlx::query_scalar::<_, i32>("SELECT sp FROM characters WHERE id = 1").fetch_one(&pool);

    let mut pet = fellow(DINO, 12, dino(), 30);
    let state = pet.fellow.as_mut().unwrap();
    (state.satiety, state.stored_sp, state.sp_rest, state.auto_skills, state.full_until) = (900, 7, 399, 0xFFF, 1 << 40);
    let kept = pet.fellow.clone();
    let write = PetWrite::of(1, &mut pet);
    assert!(commit(&pool, &write, &[], None, None).await == WriteOutcome::Stored);
    assert_eq!(super::store::load(&pool, 1).await.unwrap().remove(&(DINO as i64)), kept);
    assert!(super::store::load(&pool, 2).await.unwrap().is_empty());
    assert_eq!(load(&pool, 1).await.unwrap().len(), 1);

    // The points of the master, together with the pet or not at all.
    pet.fellow.as_mut().unwrap().stored_sp = 0;
    let mut write = PetWrite::of(1, &mut pet);
    write.also = Act::Recall { gained: 7, points: 12 }.also(1);
    let wrong = Some(Payment { before: 1, after: 0 });
    assert!(commit(&pool, &write, &[], wrong, None).await != WriteOutcome::Stored);
    assert_eq!((points().await.unwrap(), read().await.unwrap()[0].2), (5, 7));
    assert!(commit(&pool, &write, &[], None, None).await == WriteOutcome::Stored);
    assert_eq!((points().await.unwrap(), read().await.unwrap()[0].2), (12, 0));

    // A level transfer writes both pets.
    let mut target = fellow(OTHER, 3, dino(), 30);
    assert!(commit(&pool, &PetWrite::of(1, &mut target), &[], None, None).await == WriteOutcome::Stored);
    pet.fellow.as_mut().unwrap().level = 1;
    target.fellow.as_mut().unwrap().level = 12;
    let mut write = PetWrite::of(1, &mut target);
    write.also = super::store::Also::other(1, &pet);
    assert!(commit(&pool, &write, &[], None, None).await == WriteOutcome::Stored);
    assert_eq!(read().await.unwrap(), [(DINO as i64, 1, 0), (OTHER as i64, 12, 0)]);

    // An evolution deletes the old pet. Without one nothing is stored.
    let mut old = Pet::new(WOLF, 20, Kind::Attack, wolf(9), i64::MAX);
    assert!(commit(&pool, &PetWrite::of(1, &mut old), &[], None, None).await == WriteOutcome::Stored);
    for (character, wanted) in [(2, false), (1, true), (1, false)] {
        let mut new = fellow(57 + u64::from(wanted), 9, dino(), 30);
        let mut write = PetWrite::of(character, &mut new);
        write.also = super::store::Also { retired: Some(WOLF), ..Default::default() };
        assert_eq!(commit(&pool, &write, &[], None, None).await == WriteOutcome::Stored, wanted);
    }
    let ids: Vec<i64> = read().await.unwrap().into_iter().map(|row| row.0).collect();
    assert_eq!(ids, [DINO as i64, OTHER as i64, 58]);
    assert_eq!(load(&pool, 1).await.unwrap().len(), 3);
}
