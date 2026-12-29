use super::super::tests::{game, holding, inside};
use super::super::{Applicant, Entrance};
use super::*;
use crate::chat::fixture::{join, received};
use crate::comp::gold::GoldPouch;
use crate::config::FortressName;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::EntityReference;
use crate::event::{DamageOrigin, DamageHitInstance, DamageReceiveEvent, EntityDeath, SkillDefinition};
use crate::game::companions::PetKeeper;
use crate::game::free_pvp::{may_besiege, Fighters, Kinds};
use crate::game::status::tests::dummy_skill;
use bevy::ecs::system::RunSystemOnce;
use silkroad_data::skilldata::{RefSkillData, SkillType};
use silkroad_protocol::combat::PerformActionError;
use silkroad_protocol::fortress::WarSide;
use silkroad_protocol::spawn::STRUCTURE_OPEN;
use super::super::structures::places;
use crate::chat::guild::Queue;
use crate::input::PlayerInputEvent;
use silkroad_protocol::local_guild::GuildState;
use silkroad_protocol::fortress::codes;
use silkroad_data::common::{RefCommon, RefOrigin};
use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Item, ItemTypeData};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::world::RebirthRequest;
use skrillax_server::DetachedPeer;
use std::sync::Arc;
use tokio::runtime::Runtime;

const BANDIT: u32 = 6;
const HEART: u32 = 137;

const TOWN: u16 = 25000;
const FIELD: u16 = 25001;
const GATE: u16 = 17488;

pub(in super::super) fn field(fortress: &Fortress, _: &Navmesh) -> Option<Position> {
    assert_eq!(fortress.id == BANDIT, fortress.field_gate() == 142);
    Some(inside(FIELD))
}

pub(in super::super) fn inner(fortress: &Fortress, _: &Navmesh) -> Option<Position> {
    assert_eq!((fortress.id, fortress.return_gate()), (BANDIT, 144));
    Some(inside(GATE))
}

pub(in super::super) fn home(_: &Player, _: &Navmesh) -> Option<Position> {
    Some(inside(TOWN))
}

fn at(time: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(&format!("2026-12-27 {time}"), "%Y-%m-%d %H:%M:%S").unwrap()
}

/// Guild 7 owns the fortress, its ally 8 defends it. 9 attacks, and so do the
/// allies 10 and 11.
fn known(taken: Option<Option<Holding>>) -> Snapshot {
    let applicant = |guild, side, alliance| Applicant { guild, fortress: BANDIT, side, alliance };
    Snapshot {
        owned: [(BANDIT, holding(7, 0))].into(),
        taken: taken.map(|holder| (BANDIT, holder)).into_iter().collect(),
        applicants: vec![
            applicant(8, WarSide::Defence, 5),
            applicant(9, WarSide::Siege, 0),
            applicant(10, WarSide::Siege, 3),
            applicant(11, WarSide::Siege, 3),
        ],
        ..default()
    }
}

fn over(time: &str) -> BTreeMap<u32, NaiveDateTime> {
    [(BANDIT, at(time))].into()
}

fn accepts(app: &App) -> bool {
    app.world().resource::<Wars>().takes_applications(&default(), app.world().resource::<Fortresses>(), BANDIT)
}

fn held_by(guild: u32) -> Holding {
    Holding { guild, name: "Dusk".into(), master: "P9".into(), allies: [guild].into(), ..default() }
}

fn answered<T>(value: Option<T>) -> Errand<T> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let _ = sender.send(value);
    Errand { answer: Some(receiver), again: None }
}

fn battle() -> (App, Arc<Runtime>) {
    let (mut app, runtime) = game(true);
    app.init_resource::<EntityLookup>();
    let next = Duration::MAX;
    app.insert_resource(Fortresses { next, ..default() });
    app.world_mut().resource_mut::<Fortresses>().adopt(known(None));
    clock(&mut app, "19:00:00");
    app.update();
    (app, runtime)
}

fn clock(app: &mut App, time: &str) {
    app.world_mut().resource_mut::<Wars>().clock = Some(at(time));
}

fn pass(app: &mut App, time: &str) {
    clock(app, time);
    app.update();
}

/// The war runs and the database knew this at its beginning.
fn begin(app: &mut App, snapshot: Snapshot) {
    pass(app, "20:00:00");
    let mut wars = app.world_mut().resource_mut::<Wars>();
    let Phase::Opening(_, errand) = &mut wars.phase else { panic!("no war") };
    *errand = answered(Some(snapshot));
    app.update();
    assert!(app.world().resource::<Wars>().rages(BANDIT));
}

/// Came through the gate if a war runs.
fn person(app: &mut App, id: u32, guild: Option<u32>, region: u16) -> (Entity, DetachedPeer) {
    let (entity, peer) = login(app, id, guild, region);
    if let Some(front) = app.world_mut().resource_mut::<Wars>().fronts.get_mut(&BANDIT) {
        front.arriving().push(entity);
    }
    (entity, peer)
}

fn login(app: &mut App, id: u32, guild: Option<u32>, region: u16) -> (Entity, DetachedPeer) {
    let (entity, peer) = join(app, id, &format!("P{id}"));
    app.world_mut().entity_mut(entity).insert((
        (Health::new(100), inside(region), GoldPouch::new(0), PlayerInventory::for_test(49), Contests::default()),
        (GameEntity { unique_id: id, ref_id: 1907 }, Visibility::with_radius(100.), GoalTracker::default()),
        (AgentStateQueue::default(), ActiveStatusEffects::default(), DamageReceiver::default()),
    ));
    app.world_mut().resource_mut::<EntityLookup>().add_entity(id, entity);
    if let Some(guild) = guild {
        app.world_mut().resource_mut::<Directory>().0.insert(entity, (guild, "Dawn".into()));
    }
    (entity, peer)
}

fn news(peer: &DetachedPeer) -> Vec<FortressNews> {
    received::<FortressNews>(peer).into_iter().filter(|news| !matches!(news, FortressNews::List { .. })).collect()
}

fn building(app: &mut App, id: u32) -> (Entity, u32, Structure) {
    let mut query = app.world_mut().query::<(Entity, &GameEntity, &Structure)>();
    let found: Vec<_> = query.iter(app.world()).filter(|(.., structure)| structure.id == id).collect();
    let [(entity, model, structure)] = found[..] else { panic!("{} times {id}", found.len()) };
    (entity, model.unique_id, structure.clone())
}

fn buildings(app: &mut App) -> usize {
    app.world_mut().query::<&Structure>().iter(app.world()).count()
}

fn destroy(app: &mut App, id: u32) {
    let (entity, ..) = building(app, id);
    app.world_mut().get_mut::<Health>(entity).unwrap().current_health = 0;
}

fn side(app: &App, player: Entity) -> Option<u64> {
    app.world().get::<Contests>(player).unwrap().side(ContestKind::Fortress, BANDIT.into())
}

fn way(app: &App, player: Entity) -> Option<Evicted> {
    let trip = app.world().get::<Recovery>(player)?.destination()?;
    match trip.location().region().id() {
        TOWN => Some(Evicted::Town),
        FIELD => Some(Evicted::Field),
        region => panic!("sent to {region}"),
    }
}

fn refusal(app: &mut App, player: Entity) -> Option<u16> {
    app.world_mut()
        .run_system_once(move |entrance: Entrance| entrance.refusal(player, &PlayerInventory::for_test(49), None, 144))
        .unwrap()
}

/// What a click on the structure says.
fn click(app: &mut App, player: Entity, id: u32, skill: Option<&'static RefSkillData>) -> Result<(), PerformActionError> {
    let (target, ..) = building(app, id);
    app.world_mut().run_system_once(move |kinds: Kinds| may_besiege(player, target, skill, &kinds).unwrap()).unwrap()
}

/// Takes the towers and waits for the seal.
fn open_the_heart(app: &mut App, time: &str) {
    destroy(app, 138);
    destroy(app, 139);
    app.update();
    pass(app, time);
}

/// `ranking` is what the server asks the database.
fn conquer(app: &mut App, winner: Option<u32>, snapshot: Snapshot) -> Vec<u32> {
    let mut wars = app.world_mut().resource_mut::<Wars>();
    let front = wars.fronts.get_mut(&BANDIT).unwrap();
    let (ranking, errand) = front.conquest.as_mut().expect("the heart fell");
    let ranking = ranking.clone();
    *errand = answered(Some((winner, snapshot)));
    app.update();
    app.update();
    ranking
}

#[test]
fn the_war_begins_when_it_is_stored() {
    let (mut app, _runtime) = battle();
    let (own, seen) = person(&mut app, 1, Some(7), 17487);
    let (ally, _b) = person(&mut app, 2, Some(8), 17487);
    let (attacker, _c) = person(&mut app, 3, Some(9), 17487);
    let (far, told) = person(&mut app, 4, None, 25000);
    pass(&mut app, "19:59:59");
    assert_eq!((news(&seen), side(&app, own)), (vec![], None));
    pass(&mut app, "20:00:00");
    pass(&mut app, "20:00:01");
    assert!(news(&seen).is_empty() && buildings(&mut app) == 0, "not stored yet");
    // The answer is lost. The server asks again.
    let mut wars = app.world_mut().resource_mut::<Wars>();
    let Phase::Opening(opening, errand) = &mut wars.phase else { panic!("no war") };
    assert_eq!((opening.start, opening.end), (at("20:00:00"), at("22:00:00")));
    *errand = answered(None);
    pass(&mut app, "20:00:02");
    let wars = app.world().resource::<Wars>();
    let Phase::Opening(_, Errand { answer: None, again: Some(again) }) = &wars.phase else { panic!("gave up") };
    assert_eq!(*again, at("20:00:07"));
    pass(&mut app, "20:00:07");
    let mut wars = app.world_mut().resource_mut::<Wars>();
    let Phase::Opening(_, errand) = &mut wars.phase else { panic!("no war") };
    assert!(errand.answer.is_some());
    *errand = answered(Some(known(None)));
    app.update();

    assert_eq!(buildings(&mut app), 5);
    assert_eq!(news(&told), [FortressNews::WarBegins]);
    let all = news(&seen);
    let [FortressNews::WarBegins, FortressNews::Defenders { fortress: 6, guilds }, FortressNews::Structures { fortress: 6, structures }] =
        &all[..]
    else {
        panic!("{all:?}")
    };
    assert_eq!(guilds, &[7, 8]);
    assert_eq!(structures.iter().map(|row| (row.structure, row.state)).collect::<Vec<_>>(), [
        (137, 0),
        (138, 0),
        (139, 0),
        (140, 0),
        (141, 0)
    ]);
    // Only the owner stays. The others come back through a gate.
    assert_eq!([own, ally, attacker, far].map(|one| way(&app, one)), [None, Some(Evicted::Town), Some(Evicted::Town), None]);
    app.update();
    assert!(news(&seen).is_empty(), "told once");
}

#[test]
fn allies_fight_together_and_only_inside() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let people: Vec<_> = [Some(7), Some(8), Some(9), Some(10), Some(11), Some(12), None]
        .into_iter()
        .zip(1..)
        .map(|(guild, id)| person(&mut app, id, guild, 17488).0)
        .collect();
    let (outside, _p) = person(&mut app, 20, Some(9), 25000);
    app.update();
    let sides: Vec<_> = people.iter().map(|one| side(&app, *one)).collect();
    let union = Some(1 << 32 | 3);
    assert_eq!(sides, [Some(DEFENDERS), Some(DEFENDERS), Some(9), union, union, None, None]);
    assert_eq!(side(&app, outside), None);
    // Leaving the guild ends the part in the war, and so does the alliance.
    app.world_mut().resource_mut::<Directory>().0.remove(&people[2]);
    app.world_mut().resource_mut::<Fortresses>().owned.as_mut().unwrap().get_mut(&BANDIT).unwrap().allies.remove(&8);
    app.world_mut().entity_mut(people[3]).insert(crate::game::recovery::Recovery::for_test());
    app.update();
    assert_eq!([1, 2, 3].map(|one| side(&app, people[one])), [None; 3]);
    // Whoever has no part leaves after a while.
    assert_eq!(way(&app, people[2]), None);
    pass(&mut app, "20:00:06");
    let ways: Vec<_> = people.iter().map(|one| way(&app, *one)).collect();
    let town = Some(Evicted::Town);
    assert_eq!(ways, [None, town, town, None, None, town, town]);
}

#[test]
fn towers_seal_and_heart_fall_in_this_order() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let (own, _a) = person(&mut app, 1, Some(7), 17487);
    let (attacker, seen) = person(&mut app, 2, Some(9), 17487);
    let (stranger, _c) = person(&mut app, 3, None, 17487);
    app.update();
    app.update();
    news(&seen);
    assert_eq!(click(&mut app, attacker, 138, None), Ok(()));
    assert_eq!(click(&mut app, attacker, HEART, None), Err(PerformActionError::TowersStand));
    assert_eq!(click(&mut app, own, 138, None), Err(PerformActionError::OwnStructure));
    assert_eq!(click(&mut app, stranger, 138, None), Err(PerformActionError::NotInWar));
    let mut skill = dummy_skill(SkillType::Action, vec![]);
    skill.mastery = std::num::NonZeroU16::new(257);
    let skill: &'static _ = Box::leak(Box::new(skill));
    assert_eq!(click(&mut app, attacker, 138, Some(skill)), Err(PerformActionError::InvalidTarget));

    let (_, unique_id, _) = building(&mut app, 138);
    let fell = |unique_id, structure| FortressNews::Structure { fortress: BANDIT, unique_id, structure, state: 1, guild: None };
    destroy(&mut app, 138);
    app.update();
    app.update();
    assert_eq!(news(&seen), [fell(unique_id, 138)], "once");
    assert_eq!(click(&mut app, attacker, 138, None), Err(PerformActionError::InvalidTarget));
    let (_, unique_id, _) = building(&mut app, 139);
    destroy(&mut app, 139);
    pass(&mut app, "20:10:00");
    assert_eq!(news(&seen), [fell(unique_id, 139), FortressNews::SealBroken { fortress: BANDIT }]);
    assert_eq!(click(&mut app, attacker, HEART, None), Err(PerformActionError::SealHolds));
    assert_eq!(app.world().resource::<Wars>().countdowns(BANDIT), (None, Some(180)));
    pass(&mut app, "20:12:59");
    assert_eq!(click(&mut app, attacker, HEART, None), Err(PerformActionError::SealHolds));
    pass(&mut app, "20:13:00");
    assert_eq!(click(&mut app, attacker, HEART, None), Ok(()));
    assert!(news(&seen).is_empty());
}

#[test]
fn the_guild_with_the_most_damage_holds_the_fortress() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let (own, _a) = person(&mut app, 1, Some(7), 17487);
    let (winner, seen) = person(&mut app, 2, Some(9), 17487);
    let (loser, _c) = person(&mut app, 3, Some(10), 17487);
    let (_far, told) = person(&mut app, 4, None, 25000);
    open_the_heart(&mut app, "20:05:00");
    let (heart, ..) = building(&mut app, HEART);
    let hit = |app: &mut App, from, amount| {
        app.world_mut().get_mut::<DamageReceiver>(heart).unwrap().record_damage(from, amount);
        app.update();
    };
    hit(&mut app, 3, 100);
    hit(&mut app, 2, 300);
    hit(&mut app, 3, 100);
    // What somebody did stays with the guild of that time.
    app.world_mut().resource_mut::<Directory>().0.get_mut(&winner).unwrap().0 = 10;
    app.update();
    app.world_mut().resource_mut::<Directory>().0.get_mut(&winner).unwrap().0 = 9;
    destroy(&mut app, HEART);
    app.update();
    news(&told);
    // A lost answer changes nothing. The server asks again with the same ranking.
    app.world_mut().resource_mut::<Wars>().fronts.get_mut(&BANDIT).unwrap().conquest.as_mut().unwrap().1 = answered(None);
    app.update();
    assert_eq!((news(&told), side(&app, own)), (vec![], Some(DEFENDERS)));
    pass(&mut app, "20:05:10");
    news(&seen);
    assert_eq!(conquer(&mut app, Some(9), known(Some(Some(held_by(9))))), [9, 10]);

    let [FortressNews::NewOwner { fortress: 6, guild_id: 9, .. }] = &news(&told)[..] else { panic!("nobody told") };
    let all = news(&seen);
    let [FortressNews::NewOwner { .. }, FortressNews::Defenders { guilds, .. }, FortressNews::Structures { structures, .. }] = &all[..]
    else {
        panic!("{all:?}")
    };
    assert_eq!(guilds, &[9]);
    assert!(structures.len() == 5 && structures.iter().all(|row| row.state == 0 && row.health == 1_000));
    assert_eq!([own, winner, loser].map(|one| side(&app, one)), [None, Some(DEFENDERS), None], "on the way out");
    let sides = [7, 9, 10].map(|guild| app.world().resource::<Fortresses>().side(BANDIT, guild));
    assert_eq!(sides, [Some(1 << 32 | 5), Some(DEFENDERS), Some(1 << 32 | 3)]);
    assert_eq!([own, winner, loser].map(|one| way(&app, one)), [Some(Evicted::Field), None, Some(Evicted::Field)]);
    // The fight begins anew, but only the new holder enters for five minutes.
    pass(&mut app, "20:10:09");
    assert_eq!(refusal(&mut app, own), Some(codes::GATE_FIVE_MINUTES));
    assert_eq!(refusal(&mut app, winner), None);
    pass(&mut app, "20:10:10");
    assert_eq!(refusal(&mut app, own), None);
    app.world_mut().entity_mut(own).remove::<Recovery>();
    app.world_mut().get_mut::<Player>(own).unwrap().character.state = SpawningState::Finished;
    app.update();
    assert_eq!((side(&app, own), way(&app, own)), (Some(1 << 32 | 5), None));
    assert_eq!(click(&mut app, own, HEART, None), Err(PerformActionError::TowersStand));
}

#[test]
fn a_heart_without_an_heir_is_only_restored() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let (_far, told) = person(&mut app, 4, None, 25000);
    open_the_heart(&mut app, "20:05:00");
    destroy(&mut app, HEART);
    app.update();
    news(&told);
    assert!(conquer(&mut app, None, known(None)).is_empty());
    assert!(news(&told).is_empty());
    assert_eq!(building(&mut app, HEART).2.state, 0);
    assert_eq!(app.world().resource::<Wars>().countdowns(BANDIT), (None, None));
}

#[test]
fn equal_damage_goes_to_the_guild_that_was_first() {
    let mut tally = Tally::default();
    tally.count(1, 50, Some(9));
    tally.count(2, 100, Some(10));
    tally.count(1, 100, Some(9));
    assert_eq!(tally.ranking(), [10, 9]);
    // Without a guild nothing counts, and after a logout the last one does.
    tally.count(3, 500, None);
    tally.count(1, 101, None);
    assert_eq!(tally.ranking(), [9, 10]);
}

#[test]
fn the_end_stores_the_owner_once() {
    use crate::game::titles::{catalog::Deed, Achieved};
    let (mut app, _runtime) = battle();
    app.add_message::<Achieved>();
    begin(&mut app, known(Some(Some(held_by(9)))));
    let (own, _a) = person(&mut app, 1, Some(7), 17487);
    let (holder, seen) = person(&mut app, 2, Some(9), 17487);
    pass(&mut app, "21:59:30");
    news(&seen);
    pass(&mut app, "22:00:00");
    assert_eq!((news(&seen), buildings(&mut app)), (vec![FortressNews::WarEnds], 0));
    assert_eq!([own, holder].map(|one| side(&app, one)), [None; 2]);
    let wars = app.world().resource::<Wars>();
    assert!(wars.settling(BANDIT) && !accepts(&app));
    for reply in [None, Some(Snapshot { owned: [(BANDIT, held_by(9))].into(), over: over("20:00:00"), ..default() })] {
        let mut wars = app.world_mut().resource_mut::<Wars>();
        let Phase::Closing(_, errand) = &mut wars.phase else { panic!("too early") };
        *errand = answered(reply);
        app.update();
        let time = at("22:00:10");
        app.world_mut().resource_mut::<Wars>().clock = Some(time);
    }
    let victories = app.world_mut().resource_mut::<Messages<Achieved>>()
        .drain().map(|event| (event.player, event.deed)).collect::<Vec<_>>();
    assert_eq!(victories, [(holder, Deed::FortressWin)]);
    assert_eq!(news(&seen), [FortressNews::ApplicationBegins]);
    assert_eq!([own, holder].map(|one| way(&app, one)), [Some(Evicted::Town), None]);
    assert!(accepts(&app));
    app.update();
    assert!(!app.world().resource::<Wars>().busy(), "one war for one opening");
}

#[test]
fn a_heart_that_fell_in_the_last_second_counts() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    open_the_heart(&mut app, "21:59:59");
    destroy(&mut app, HEART);
    app.update();
    pass(&mut app, "22:00:00");
    app.update();
    let wars = app.world().resource::<Wars>();
    assert!(matches!(&wars.phase, Phase::Closing(_, errand) if errand.answer.is_none()), "the conquest comes first");
    conquer(&mut app, Some(9), known(Some(Some(held_by(9)))));
    let wars = app.world().resource::<Wars>();
    assert!(matches!(&wars.phase, Phase::Closing(_, errand) if errand.answer.is_some()));
    assert_eq!(buildings(&mut app), 0);
}

#[test]
fn the_gate_counts_and_asks_for_a_part_in_the_war() {
    let (mut app, _runtime) = battle();
    let (ally, _a) = person(&mut app, 1, Some(8), 25000);
    let (attacker, _b) = person(&mut app, 2, Some(9), 25000);
    let (stranger, _c) = person(&mut app, 3, Some(12), 25000);
    assert_eq!([ally, attacker, stranger].map(|one| refusal(&mut app, one)), [None, Some(codes::GATE_NOT_OWNER), Some(codes::GATE_NOT_OWNER)]);
    begin(&mut app, known(None));
    assert_eq!([ally, attacker, stranger].map(|one| refusal(&mut app, one)), [None, None, Some(codes::GATE_NOT_IN_WAR)]);
    app.update();
    // Two come at the same moment for the last place.
    app.world_mut().resource_mut::<Wars>().crowd_for_test(BANDIT, 199);
    assert_eq!([ally, attacker].map(|one| refusal(&mut app, one)), [None, Some(codes::GATE_NOT_IN_WAR)]);
    app.update();
    assert_eq!(refusal(&mut app, attacker), None, "counted again");
}

#[test]
fn a_restart_goes_on_with_the_same_holder() {
    let (mut app, _runtime) = game(true);
    app.init_resource::<EntityLookup>();
    app.insert_resource(Fortresses { next: Duration::MAX, ..default() });
    let (holder, _a) = person(&mut app, 1, Some(9), 17487);
    clock(&mut app, "21:00:00");
    app.update();
    assert!(!app.world().resource::<Wars>().busy(), "the owners are not read yet");
    app.world_mut().resource_mut::<Fortresses>().adopt(known(Some(Some(held_by(9)))));
    app.update();
    let mut wars = app.world_mut().resource_mut::<Wars>();
    let Phase::Opening(opening, errand) = &mut wars.phase else { panic!("no war") };
    assert_eq!(opening.start, at("20:00:00"), "the same war");
    *errand = answered(Some(known(Some(Some(held_by(9))))));
    app.update();
    app.update();
    assert_eq!((side(&app, holder), way(&app, holder)), (Some(DEFENDERS), None));
}

#[test]
fn strangers_leave_in_peace_too() {
    let (mut app, _runtime) = battle();
    let (own, _a) = person(&mut app, 1, Some(8), 17487);
    let (other, _b) = person(&mut app, 2, Some(9), 17487);
    let (elsewhere, _c) = person(&mut app, 3, Some(9), 17990);
    app.update();
    pass(&mut app, "19:00:05");
    assert_eq!([own, other, elsewhere].map(|one| way(&app, one)), [None, Some(Evicted::Town), None]);
}

#[test]
fn the_clock_tells_every_moment_once() {
    let settings = FortressConfig { application_ends_minutes: 60, ..default() };
    let war = Opening { start: at("20:00:00"), end: at("22:00:00") };
    let told = |last, now, war| notices(at(last), at(now), &settings, &default(), war);
    assert_eq!(told("18:59:59", "19:00:00", None), [FortressNews::ApplicationEnds]);
    assert_eq!(told("19:29:59", "19:30:00", None), [FortressNews::WarSoon]);
    assert!(told("19:30:00", "19:30:01", None).is_empty());
    for (minute, text) in [
        ("21:30", FortressNews::WarEndsIn30),
        ("21:40", FortressNews::WarEndsIn20),
        ("21:50", FortressNews::WarEndsIn10),
        ("21:59", FortressNews::WarEndsIn1),
    ] {
        let now = at(&format!("{minute}:00"));
        assert_eq!(notices(now - Span::seconds(1), now, &settings, &default(), Some(war)), [text]);
        assert!(notices(now, now, &settings, &default(), Some(war)).is_empty());
    }
    assert!(told("19:00:00", "21:55:00", Some(war)).is_empty(), "the clock jumped");
    assert!(told("21:30:01", "21:29:59", Some(war)).is_empty(), "back");
}

#[test]
fn only_basic_attacks_of_the_enemy_take_health() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let (own, _a) = person(&mut app, 1, Some(7), 17230);
    let (attacker, blows) = person(&mut app, 2, Some(9), 17230);
    app.init_resource::<Time>()
        .init_resource::<crate::sync::SynchronizationCollector>()
        .init_resource::<crate::ext::ActionIdCounter>()
        .init_resource::<crate::game::party::Parties>()
        .init_resource::<crate::game::pulses::Pulses>()
        .add_message::<DamageReceiveEvent>()
        .add_message::<EntityDeath>();
    app.update();
    let (tower, unique_id, _) = building(&mut app, 138);
    let target = EntityReference(tower, GameEntity { unique_id, ref_id: 19536 });
    let mut basic = dummy_skill(SkillType::Action, vec![]);
    (basic.id, basic.mastery) = ("SKILL_CH_SWORD_BASE_01".into(), std::num::NonZeroU16::new(257));
    let basic: &'static RefSkillData = Box::leak(Box::new(basic));
    let mut learned = dummy_skill(SkillType::Action, vec![]);
    learned.mastery = std::num::NonZeroU16::new(257);
    let learned: &'static RefSkillData = Box::leak(Box::new(learned));
    let mut strike = |player: Entity, id, skill, amount| {
        let source = EntityReference(player, GameEntity { unique_id: id, ref_id: 1907 });
        app.world_mut().write_message(DamageReceiveEvent {
            primary: target,
            source,
            target,
            attack: SkillDefinition { origin: DamageOrigin::Direct, skill, instance: 1, prepared: false },
            hits: vec![DamageHitInstance {
                amount,
                is_crit: false,
                is_blocked: false,
                is_knockdown: false,
                is_knockback: false,
            }],
            threat_pct: 100,
        });
        app.world_mut().run_system_once(crate::game::damage::handle_damage).unwrap();
        app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().clear();
        app.world().get::<Health>(tower).unwrap().current_health
    };
    assert_eq!(strike(own, 1, basic, 100), 1_000, "a defender");
    assert_eq!(strike(attacker, 2, learned, 100), 1_000, "a skill");
    assert_eq!(strike(attacker, 2, basic, 100), 900);
    assert_eq!(strike(attacker, 2, basic, 5_000), 0);
    // The client learns the damage from B070, as with a monster. Neither has
    // `Mana`, which the separate message for a health bar needs.
    assert!(app.world().get::<crate::comp::Mana>(tower).is_none());
    app.world_mut().run_system_once(crate::sync::synchronize_updates).unwrap();
    assert_eq!(received::<silkroad_protocol::combat::PerformActionUpdate>(&blows).len(), 2);
    assert!(app.world().resource::<Messages<EntityDeath>>().is_empty(), "no reward");
    app.update();
    assert_eq!(building(&mut app, 138).2.state, STRUCTURE_DESTROYED);
    app.world_mut()
        .run_system_once(move |fighters: Fighters| assert!(!fighters.allowed(attacker, tower)))
        .unwrap();
}

#[test]
fn a_closed_gate_stops_everybody_until_it_is_open() {
    use silkroad_navmesh::stride::Stride;
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    app.update();
    let through = |app: &App| {
        // The gate at 535.80, 96.05 crosses the way along x.
        let spot = |x: f32| {
            let place = silkroad_game_base::LocalPosition(17486.into(), cgmath::Vector3::new(x, 1378.6, 96.));
            place.to_global()
        };
        let mesh = app.world().resource::<Navmesh>();
        let blocked = |from, to| matches!(mesh.player_stride(spot(from), spot(to).to_location()), Stride::Blocked);
        [blocked(500., 570.), blocked(570., 500.), blocked(500., 510.), blocked(536., 570.)]
    };
    assert_eq!(through(&app)[..2], [true, true]);
    let (gate, ..) = building(&mut app, 140);
    app.world_mut().get_mut::<Structure>(gate).unwrap().state = STRUCTURE_OPEN;
    app.update();
    let open = through(&app);
    app.world_mut().get_mut::<Structure>(gate).unwrap().state = 0;
    app.update();
    // Only the gate decides about these. The test has no ground.
    assert_ne!(through(&app), open);
    destroy(&mut app, 140);
    app.update();
    app.update();
    assert_eq!(through(&app), open);
}

fn wait(app: &mut App, seconds: u64) {
    let mut time = app.world_mut().resource_mut::<Time>();
    time.advance_by(Duration::from_secs(seconds));
    app.update();
    // The request of the server itself is read a tick later.
    app.update();
}

fn revival() -> (App, Arc<Runtime>) {
    let (mut app, runtime) = battle();
    app.init_resource::<crate::game::revival::Offers>()
        .add_message::<crate::game::prompts::Reply>()
        .add_message::<PlayerInputEvent<RebirthRequest>>()
        .add_systems(Update, crate::game::recovery::begin_recovery.before(super::super::refresh));
    begin(&mut app, known(None));
    (app, runtime)
}

fn fall(app: &mut App, player: Entity) {
    app.world_mut().get_mut::<Health>(player).unwrap().current_health = 0;
    app.world_mut().entity_mut(player).insert((crate::agent::state::Dead, crate::comp::exp::Leveled::new(60, 60)));
    app.update();
    app.update();
}

fn press(app: &mut App, player: Entity) {
    let request = RebirthRequest { mode: RebirthRequest::RETURN_POINT };
    app.world_mut().write_message(PlayerInputEvent::new(player, request));
    app.update();
    app.update();
}

fn gets_up(app: &App, player: Entity) -> Option<u16> {
    Some(app.world().get::<Recovery>(player)?.destination()?.location().region().id())
}

#[test]
fn the_dead_of_a_war_wait_and_get_up_at_the_place_of_their_side() {
    let (mut app, _runtime) = revival();
    let (owner, _a) = person(&mut app, 1, Some(7), 17487);
    let (ally, _b) = person(&mut app, 2, Some(8), 17487);
    let (attacker, _c) = person(&mut app, 3, Some(9), 17487);
    let (silent, _d) = person(&mut app, 4, Some(9), 17487);
    app.update();
    let all = [owner, ally, attacker, silent];
    for player in all {
        fall(&mut app, player);
    }
    for player in [owner, ally, attacker] {
        press(&mut app, player);
    }
    wait(&mut app, 14);
    assert_eq!(all.map(|player| gets_up(&app, player)), [None; 4]);
    // One press is enough. Without the mesh the owner stands at the gate too.
    wait(&mut app, 1);
    assert_eq!(all.map(|player| gets_up(&app, player)), [Some(GATE), Some(GATE), Some(FIELD), None]);
    assert!(app.world().get::<Recovery>(attacker).unwrap().revives_for_test());
    wait(&mut app, 164);
    assert_eq!(gets_up(&app, silent), None);
    wait(&mut app, 1);
    assert_eq!(gets_up(&app, silent), Some(FIELD));
}

/// The owner stays inside at the end, and the window of the client is closed already.
#[test]
fn a_press_before_the_end_of_the_war_is_not_lost() {
    let (mut app, _runtime) = revival();
    let (pressed, _a) = person(&mut app, 1, Some(7), 17487);
    let (waits, _b) = person(&mut app, 2, Some(7), 17487);
    app.update();
    for player in [pressed, waits] {
        fall(&mut app, player);
    }
    press(&mut app, pressed);
    let asked = |app: &App| {
        let requests = app.world().resource::<Messages<PlayerInputEvent<RebirthRequest>>>();
        requests.iter_current_update_messages().map(|request| request.player).collect::<Vec<_>>()
    };
    pass(&mut app, "22:00:00");
    assert_eq!(asked(&app), [pressed]);
}

#[test]
fn the_owner_gets_up_at_the_gate_of_resurrection() {
    let (mut app, _runtime) = revival();
    app.insert_resource(Navmesh::flat_for_test(silkroad_definitions::Region::new(17231)));
    let (owner, _a) = person(&mut app, 1, Some(7), 17487);
    app.update();
    fall(&mut app, owner);
    press(&mut app, owner);
    wait(&mut app, 15);
    // The mesh of the test is at height 0, too far below the gate.
    assert_eq!(gets_up(&app, owner), Some(GATE));
}

const CAMP: u32 = 172;

const MANUAL: TypeId = TypeId(3, 3, 3, 8);
/// The slot of the manuals.
const SLOT: u8 = 17;

/// Five of an item that builds or repairs this, for these roles.
fn tools(type_id: TypeId, what: &str, roles: isize) -> PlayerInventory {
    let reference = Box::leak(Box::new(RefItemData {
        common: RefCommon {
            service: true,
            ref_id: 9267,
            id: "ITEM_ETC_GUILD_RECALL".into(),
            type_id,
            country: RefOrigin::General,
            despawn_time: Duration::ZERO,
        },
        price: 0,
        npc_sell_price: None,
        repair_cost: 0,
        broken_repair_cost: 0,
        rarity: RefItemRarity::General,
        can_drop: true,
        public_drop: false,
        can_trade: true,
        can_store: true,
        storage_unit_price: 0,
        standard_exchange_flags: false,
        max_stack_size: 50,
        durability_range: [0; 2],
        range: None,
        required_level: None,
        equip_requirements: Default::default(),
        biological_type: RefBiologicalType::Both,
        params: [0, 1, 1, 1_800_000],
        linked_skill: Some(what.into()),
        extra_params: [roles, 0, 0, 0],
        stone_option: None,
        socket_skills: None,
        processing: None,
        combat: Default::default(),
    }));
    let mut bag = PlayerInventory::for_test(49);
    let slot = bag.slot_from_raw(SLOT).unwrap();
    let type_data = ItemTypeData::Consumable { amount: 5 };
    let item = Item { magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None, type_data };
    bag.set_item(slot, item).unwrap();
    bag
}

/// Uses a manual and returns the error, if any.
fn put_up(app: &mut App, who: (Entity, &DetachedPeer), site: u32) -> Option<u16> {
    employ(app, who, MANUAL, [BANDIT, site].map(u32::to_le_bytes).concat())
}

fn employ(app: &mut App, (player, peer): (Entity, &DetachedPeer), type_id: TypeId, extra: Vec<u8>) -> Option<u16> {
    received::<ItemUseResponse>(peer);
    let request = ItemUseRequest { slot: SLOT, type_id: type_id.to_packed_le_bytes(), extra };
    app.world_mut().write_message(PlayerInputEvent::new(player, request));
    app.update();
    match received::<ItemUseResponse>(peer)[..] {
        [ItemUseResponse::Success { slot: SLOT, .. }] => None,
        [ItemUseResponse::Failure { error_code }] => Some(error_code),
        ref other => panic!("{other:?}"),
    }
}

fn left(app: &App, player: Entity) -> u16 {
    let bag = app.world().get::<PlayerInventory>(player).unwrap();
    bag.get_item_at(bag.slot_from_raw(SLOT).unwrap()).map_or(0, |item| item.stack_size())
}

fn stand_at(app: &mut App, player: Entity, site: u32) {
    let place = places(BANDIT).find(|place| place.id == site).unwrap().stand();
    *app.world_mut().get_mut::<Position>(player).unwrap() = place;
}

/// With manuals, and the master of the guild if it says so.
fn builder(app: &mut App, id: u32, guild: u32, master: bool, site: u32) -> (Entity, DetachedPeer) {
    let (player, peer) = person(app, id, Some(guild), 17487);
    app.world_mut().entity_mut(player).insert(tools(MANUAL, "STRUCTURE_HEADQUARTERS_01", 3));
    stand_at(app, player, site);
    if master {
        let state = GuildState { grade: 3, ..default() };
        app.world_mut().resource_mut::<Queue>().remember(player, state);
    }
    (player, peer)
}

#[test]
fn attackers_put_up_a_camp_and_get_up_there() {
    let (mut app, _runtime) = revival();
    let (nine, seen) = builder(&mut app, 3, 9, true, CAMP);
    let (own, defends) = builder(&mut app, 1, 7, true, CAMP);
    let (member, refused) = builder(&mut app, 4, 9, false, CAMP);
    let (ten, tells) = builder(&mut app, 5, 10, true, CAMP);
    let (eleven, _e) = person(&mut app, 6, Some(11), 17487);
    app.update();
    assert_eq!(put_up(&mut app, (own, &defends), CAMP), Some(codes::ITEM_NOT_FOR_DEFENDERS));
    assert_eq!(put_up(&mut app, (member, &refused), CAMP), Some(codes::ITEM_NO_PERMISSION));
    // A barricade place, a tower, a place far away and none.
    for site in [156, 138, 179, 0] {
        assert_eq!(put_up(&mut app, (nine, &seen), site), Some(codes::ITEM_WRONG_PLACE), "{site}");
    }
    assert_eq!((buildings(&mut app), left(&app, nine)), (5, 5));

    news(&defends);
    assert_eq!((put_up(&mut app, (nine, &seen), CAMP), left(&app, nine)), (None, 4));
    let (camp, unique_id, structure) = building(&mut app, CAMP);
    let told = FortressNews::Structure {
        fortress: BANDIT, unique_id, structure: CAMP, state: 0, guild: Some("Dawn".into()),
    };
    assert_eq!(news(&defends), [told]);
    assert_eq!(structure.camp_guild().unwrap().guild, 9);
    // The place is taken, and the manual is not ready again.
    assert_eq!(put_up(&mut app, (ten, &tells), CAMP), Some(codes::ITEM_ALREADY_BUILT));
    assert_eq!(put_up(&mut app, (nine, &seen), CAMP), Some(0x181e));
    app.world_mut().resource_mut::<Wars>().reuse.clear();
    stand_at(&mut app, nine, 173);
    assert_eq!(put_up(&mut app, (nine, &seen), 173), Some(codes::ITEM_NO_MORE_STRUCTURES));
    assert_eq!((left(&app, nine), left(&app, ten)), (4, 5));

    // Its own side cannot attack it. Everybody else can.
    assert!(click(&mut app, nine, CAMP, None).is_err());
    assert_eq!(click(&mut app, own, CAMP, None), Ok(()));
    assert_eq!(click(&mut app, ten, CAMP, None), Ok(()));

    // Who belongs to the camp gets up at it, others at the gate in the field.
    let region = app.world().get::<Position>(camp).unwrap().location().region();
    app.insert_resource(Navmesh::flat_for_test(region));
    let mut place = app.world_mut().get_mut::<Position>(camp).unwrap();
    *place = Position::new(place.location().with_y(0.), place.rotation());
    for player in [member, eleven] {
        fall(&mut app, player);
        press(&mut app, player);
    }
    wait(&mut app, 15);
    let place = app.world().get::<Recovery>(member).unwrap().destination().unwrap();
    let far = place.distance_to(app.world().get::<Position>(camp).unwrap()).sqrt();
    assert!((85. ..155.).contains(&far), "{far}");
    assert_eq!(gets_up(&app, eleven), Some(FIELD));

    // It falls, stays a moment and frees its place.
    destroy(&mut app, CAMP);
    news(&seen);
    app.update();
    app.update();
    let fell = |news: &FortressNews| matches!(news, FortressNews::Structure { structure: CAMP, state: 1, guild: Some(_), .. });
    assert_eq!(news(&seen).iter().filter(|news| fell(news)).count(), 1);
    assert_eq!(buildings(&mut app), 6);
    wait(&mut app, 6);
    assert_eq!(buildings(&mut app), 5);

    // Nothing outlives the war.
    assert_eq!(put_up(&mut app, (ten, &tells), CAMP), None);
    pass(&mut app, "22:00:00");
    app.update();
    assert_eq!(buildings(&mut app), 0);
    assert_eq!(put_up(&mut app, (nine, &seen), CAMP), Some(codes::ITEM_ONLY_IN_WAR));
}

#[test]
fn two_guilds_ask_for_the_same_place_in_one_tick() {
    let (mut app, _runtime) = revival();
    let (nine, _a) = builder(&mut app, 3, 9, true, CAMP);
    let (ten, _b) = builder(&mut app, 5, 10, true, CAMP);
    app.update();
    let extra = [BANDIT, CAMP].map(u32::to_le_bytes).concat();
    for player in [nine, nine, ten] {
        let request = ItemUseRequest { slot: SLOT, type_id: MANUAL.to_packed_le_bytes(), extra: extra.clone() };
        app.world_mut().write_message(PlayerInputEvent::new(player, request));
    }
    app.update();
    assert_eq!((buildings(&mut app), left(&app, nine), left(&app, ten)), (6, 4, 5));
}

fn phase(app: &App) -> &'static str {
    match app.world().resource::<Wars>().phase {
        Phase::Peace => "peace",
        Phase::Opening(..) => "opening",
        Phase::Running(_) => "running",
        Phase::Closing(..) => "closing",
        Phase::Abandoning(..) => "abandoning",
    }
}

fn answer_abandon(app: &mut App, late: bool) {
    let mut wars = app.world_mut().resource_mut::<Wars>();
    let Phase::Abandoning(opening, ended, errand) = &mut wars.phase else { panic!("not given up") };
    assert_eq!((opening.start, *ended), (at("20:00:00"), late));
    *errand = answered(Some(known(None)));
    app.update();
}

#[test]
fn a_small_step_of_the_clock_does_not_end_the_war() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    // Also the hour that repeats at the end of summer time.
    for time in ["19:59:59", "20:00:01", "19:00:00", "20:30:00"] {
        pass(&mut app, time);
        assert_eq!((phase(&app), buildings(&mut app)), ("running", 5), "{time}");
    }
    // The clients go on counting, and so does the server.
    destroy(&mut app, 138);
    destroy(&mut app, 139);
    app.update();
    pass(&mut app, "20:31:00");
    assert_eq!(app.world().resource::<Wars>().countdowns(BANDIT), (None, Some(120)));
    pass(&mut app, "19:31:00");
    assert_eq!(app.world().resource::<Wars>().countdowns(BANDIT), (None, Some(120)));
}

#[test]
fn a_war_before_its_time_is_taken_back() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let (_far, told) = person(&mut app, 4, None, 25000);
    app.update();
    news(&told);
    pass(&mut app, "18:59:59");
    assert_eq!((phase(&app), buildings(&mut app)), ("abandoning", 0));
    assert_eq!(news(&told), [FortressNews::WarEnds]);
    answer_abandon(&mut app, false);
    assert_eq!(phase(&app), "peace");
    assert_eq!(app.world().resource::<Fortresses>().applicants.len(), 4, "nobody lost the application");
    begin(&mut app, known(None));
}

#[test]
fn a_war_that_was_never_stored_gives_the_applications_back() {
    let (mut app, _runtime) = battle();
    pass(&mut app, "20:00:00");
    let mut wars = app.world_mut().resource_mut::<Wars>();
    let Phase::Opening(_, errand) = &mut wars.phase else { panic!("no war") };
    let (sender, receiver) = tokio::sync::oneshot::channel();
    *errand = Errand { answer: Some(receiver), again: None };
    pass(&mut app, "22:00:00");
    assert_eq!(phase(&app), "opening", "it can still be stored");
    drop(sender);
    app.update();
    answer_abandon(&mut app, true);
    assert_eq!(phase(&app), "peace");
}

/// The clock ran ahead, and that war is over.
#[test]
fn nobody_applies_for_a_war_that_is_over_already() {
    let (mut app, _runtime) = battle();
    let (_far, told) = person(&mut app, 4, None, 25000);
    app.world_mut().resource_mut::<Fortresses>().adopt(Snapshot { over: over("20:00:00"), ..known(None) });
    pass(&mut app, "19:29:59");
    news(&told);
    assert!(accepts(&app));
    let settings = FortressConfig::default();
    let week = Span::weeks(1);
    let fortresses = app.world().resource::<Fortresses>();
    let time = app.world().resource::<Wars>().applications(&settings, fortresses, BANDIT).unwrap();
    assert_eq!((time.start, time.end), (at("22:00:00") - week, at("19:30:00") + week));
    for time in ["19:30:00", "20:00:00", "22:00:00"] {
        pass(&mut app, time);
        assert_eq!((phase(&app), news(&told)), ("peace", vec![]), "{time}");
        assert!(accepts(&app), "{time}");
    }
    // Without another war the fee goes back.
    let once = r#"schedule = [{ first-date = "2026-12-27", last-date = "2026-12-27", from = "20:00", to = "22:00" }]"#;
    let once = config::Config::builder().add_source(config::File::from_str(once, config::FileFormat::Toml));
    let once = once.build().unwrap().get::<schedule::Schedule>("schedule").unwrap();
    let (once, now) = (FortressConfig { schedule: once, ..default() }, at("19:00:00"));
    let mut fortresses = app.world_mut().resource_mut::<Fortresses>();
    assert!(!fortresses.awaits_war(&once, BANDIT, now) && !fortresses.awaits_war(&once, BANDIT, at("21:00:00")));
    fortresses.over.clear();
    assert!(fortresses.awaits_war(&once, BANDIT, now) && fortresses.awaits_war(&once, BANDIT, at("21:00:00")));
}

#[test]
fn a_war_can_be_over_for_one_fortress_only() {
    let (mut app, _runtime) = battle();
    app.world_mut().resource_mut::<GameConfig>().fortress.fortresses = vec![FortressName::Jangan, FortressName::Bandit];
    let jangan = [(1, at("20:00:00"))].into();
    app.world_mut().resource_mut::<Fortresses>().adopt(Snapshot { over: jangan, ..known(None) });
    begin(&mut app, known(None));
    let wars = app.world().resource::<Wars>();
    assert!(wars.rages(BANDIT) && !wars.rages(1));
}

#[test]
fn an_hour_that_comes_twice_has_one_war() {
    let (mut app, _runtime) = game(true);
    app.init_resource::<EntityLookup>();
    app.insert_resource(Fortresses { next: Duration::MAX, ..default() });
    // After a restart only the database knows it.
    app.world_mut().resource_mut::<Fortresses>().adopt(Snapshot { over: over("20:00:00"), ..known(None) });
    pass(&mut app, "21:30:00");
    assert_eq!(phase(&app), "peace");
    assert!(accepts(&app), "for the next one");
}

#[test]
fn whoever_came_past_the_gate_goes_to_the_field() {
    let (mut app, _runtime) = battle();
    let (own, _a) = person(&mut app, 1, Some(7), 17487);
    let (loading, _b) = person(&mut app, 2, Some(9), 17487);
    let (owner, _c) = person(&mut app, 3, Some(7), 17487);
    for one in [loading, owner] {
        app.world_mut().get_mut::<Player>(one).unwrap().character.state = SpawningState::Loading;
    }
    begin(&mut app, known(None));
    let (late, _d) = login(&mut app, 4, Some(9), 17487);
    let (defender, _e) = login(&mut app, 5, Some(8), 17487);
    let (guest, _f) = person(&mut app, 6, Some(9), 17487);
    for one in [loading, owner] {
        app.world_mut().get_mut::<Player>(one).unwrap().character.state = SpawningState::Finished;
    }
    app.update();
    let field = Some(Evicted::Field);
    assert_eq!([own, loading, owner, late, defender, guest].map(|one| way(&app, one)), [None, field, None, field, field, None]);
    // Out and back without the gate does not count either.
    app.world_mut().entity_mut(guest).insert(inside(25000));
    app.update();
    app.world_mut().entity_mut(guest).insert(inside(17487));
    app.update();
    assert_eq!(way(&app, guest), field);
}

#[test]
fn restored_structures_are_told_again() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let (attacker, seen) = person(&mut app, 2, Some(9), 17487);
    open_the_heart(&mut app, "20:05:00");
    let (_, old, _) = building(&mut app, HEART);
    destroy(&mut app, HEART);
    app.update();
    news(&seen);
    conquer(&mut app, None, known(None));
    let all = news(&seen);
    let [FortressNews::Defenders { guilds, .. }, FortressNews::Structures { structures, .. }] = &all[..] else {
        panic!("{all:?}")
    };
    assert_eq!((&guilds[..], structures.len()), (&[7, 8][..], 5));
    let (_, new, _) = building(&mut app, HEART);
    assert_ne!(old, new);
    assert_eq!(way(&app, attacker), None);
}

#[test]
fn no_transport_comes_in() {
    let (mut app, _runtime) = battle();
    let (own, _a) = person(&mut app, 1, Some(7), 25000);
    let refused = |app: &mut App, keeper: PetKeeper| {
        app.world_mut()
            .run_system_once(move |entrance: Entrance| {
                entrance.refusal(own, &PlayerInventory::for_test(49), Some(&keeper), 144)
            })
            .unwrap()
    };
    for war in [false, true] {
        assert_eq!(refused(&mut app, PetKeeper::leading_for_test()), Some(crate::game::caves::WITH_TRANSPORT));
        assert_eq!(refused(&mut app, PetKeeper::loaded_for_test()), Some(crate::game::caves::WITH_TRANSPORT));
        assert_eq!(refusal(&mut app, own), None);
        if !war {
            begin(&mut app, known(None));
        }
    }
}

#[test]
fn one_side_never_fights_itself() {
    use crate::game::free_pvp::FreePvp;
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let people = [(1, 10), (2, 11), (3, 9)].map(|(id, guild)| person(&mut app, id, Some(guild), 17487).0);
    let fight = |app: &mut App, a: usize, b: usize| {
        let (a, b) = (people[a], people[b]);
        app.world_mut()
            .run_system_once(move |mut set: ParamSet<(Fighters, (Kinds, Query<&mut Position>))>| {
                let rule = set.p0().duel_allowed(a, b);
                let (kinds, positions) = set.p1();
                assert_eq!(rule, crate::game::free_pvp::may_attack(a, b, &kinds, &positions));
                rule
            })
            .unwrap()
    };
    for (one, team) in people.iter().zip([1, 2, 1]) {
        app.world_mut().entity_mut(*one).insert(FreePvp::in_team(team));
    }
    assert!(fight(&mut app, 0, 1), "before they are on a side");
    app.update();
    assert!(!fight(&mut app, 0, 1), "allies with different capes");
    assert!(fight(&mut app, 0, 2), "enemies with the same cape");
}

#[test]
fn the_wing_of_a_gate_is_within_reach() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    app.update();
    let (_, _, gate) = building(&mut app, 141);
    let place = structures::places(BANDIT).find(|place| place.id == 141).unwrap();
    let centre = place.stand();
    let near = |x: f32, z: f32| {
        let spot = Position::new(silkroad_game_base::GlobalPosition(centre.position().0 + cgmath::Vector3::new(x, 0., z)), silkroad_game_base::Heading(0.));
        (gate.aim(&spot, &centre), spot.distance_on_map(&centre, gate.aim(&spot, &centre)).sqrt(), spot.distance_to(&centre).sqrt())
    };
    // The gate is turned by a quarter, so its wings lie along z.
    let (aim, gap, far) = near(30., 60.);
    assert!(far > 65. && gap < 31., "{gap} of {far}");
    assert!((aim.0.y - centre.location().0.y - 60.).abs() < 0.5, "straight ahead");
    let (_, gap, _) = near(0., 0.);
    assert_eq!(gap, 0.);
    // The square of a tower ends 67 units from its centre.
    let (_, _, tower) = building(&mut app, 138);
    let centre = structures::places(BANDIT).find(|place| place.id == 138).unwrap().stand();
    let east = Position::new(silkroad_game_base::GlobalPosition(centre.position().0 + cgmath::Vector3::new(70., 0., 0.)), centre.rotation());
    let gap = east.distance_on_map(&centre, tower.aim(&east, &centre)).sqrt();
    assert!((2.5..3.5).contains(&gap), "{gap}");
}

/// What a client is told about its surroundings: structures with their health
/// and state, everybody else, and who is gone.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Sight {
    Structure { unique_id: u32, id: u32, health: u32, state: u16, heading: u16 },
    Other(u32),
    Gone(u32),
}

/// One entry for each message.
fn sights(peer: &DetachedPeer) -> Vec<Vec<Sight>> {
    use silkroad_protocol::spawn::{EntityTypeSpawnData as Data, GroupEntitySpawnData, GroupSpawnDataContent as Content};
    let groups = received::<GroupEntitySpawnData>(peer).into_iter();
    groups
        .map(|group| {
            let seen = group.content.into_iter().map(|entry| match entry {
                Content::Spawn {
                    data: Data::Structure { unique_id, structure, health, state, position, spawn_event, .. },
                } => {
                    assert_eq!(spawn_event, None, "only a single spawn has it");
                    Sight::Structure { unique_id, id: structure, health, state, heading: position.heading }
                },
                Content::Spawn { data: Data::Monster { unique_id, .. } } => Sight::Other(unique_id),
                Content::Despawn { id } => Sight::Gone(id),
                other => panic!("{other:?}"),
            });
            let mut seen: Vec<_> = seen.collect();
            seen.sort();
            seen
        })
        .collect()
}

#[test]
fn a_structure_reaches_the_clients_like_everybody_else() {
    use crate::agent::component::Agent;
    use crate::game::{player_activity::*, visibility::*};
    use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
    let mut app = App::new();
    app.init_resource::<PlayerActivity>()
        .init_resource::<crate::chat::guild_extras::Plates>()
        .init_resource::<Directory>()
        .init_resource::<crate::game::party::Parties>()
        .add_systems(Update, (update_player_activity, visibility_update).chain())
        .add_systems(PostUpdate, player_visibility_update)
        .add_systems(Last, clear_visibility);
    let gate = structures::raise_for_test(app.world_mut(), BANDIT, 140, 50);
    let here = *app.world().get::<Position>(gate).unwrap();
    let monster = crate::comp::monster::Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
    app.world_mut().spawn((GameEntity { unique_id: 60, ref_id: 1933 }, here, monster, Agent::default()));
    let arrive = |app: &mut App, id| {
        let (entity, peer) = join(app, id, "P");
        app.world_mut().entity_mut(entity).insert((
            GameEntity { unique_id: id, ref_id: 1907 },
            here,
            Visibility::with_radius(500.),
        ));
        app.update();
        (entity, peer)
    };
    let shown = |health, state| Sight::Structure { unique_id: 50, id: 140, health, state, heading: 32702 };
    let (_, first) = arrive(&mut app, 1);
    // The monster is in the same message.
    assert_eq!(sights(&first), [[shown(1_000, 0), Sight::Other(60)]]);
    app.update();
    assert!(sights(&first).is_empty(), "once");

    // Whoever comes later sees what is left of it.
    app.world_mut().get_mut::<Health>(gate).unwrap().reduce(400);
    app.world_mut().get_mut::<Structure>(gate).unwrap().state = STRUCTURE_OPEN;
    let (_, second) = arrive(&mut app, 2);
    assert_eq!(sights(&second), [[shown(600, STRUCTURE_OPEN), Sight::Other(60)]]);

    app.world_mut().get_mut::<Health>(gate).unwrap().reduce(600);
    app.world_mut().get_mut::<Structure>(gate).unwrap().state = STRUCTURE_DESTROYED;
    app.update();
    assert!(sights(&first).is_empty(), "the news of the war tell it, not a new spawn");
    let (_, third) = arrive(&mut app, 3);
    assert_eq!(sights(&third), [[shown(0, STRUCTURE_DESTROYED), Sight::Other(60)]]);

    app.world_mut().entity_mut(gate).despawn();
    app.update();
    for peer in [&first, &second, &third] {
        assert_eq!(sights(peer), [[Sight::Gone(50)]]);
    }
}

fn slay(app: &mut App, killer: (Entity, u32), died: (Entity, u32)) {
    let reference = |(entity, id)| EntityReference(entity, GameEntity { unique_id: id, ref_id: 1907 });
    app.world_mut().write_message(EntityDeath { died: reference(died), killer: Some(reference(killer)) });
    app.update();
}

#[test]
fn kills_count_and_bring_a_rank() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let (own, seen) = person(&mut app, 1, Some(7), 17487);
    let (enemy, fallen) = person(&mut app, 2, Some(9), 17487);
    let (ally, watched) = person(&mut app, 3, Some(8), 17487);
    let (far, told) = person(&mut app, 4, Some(9), 25000);
    app.update();
    app.update();
    let score = |kills, deaths| FortressNews::Kills { unknown: 0, kills, deaths };
    let clear = || [&seen, &fallen, &watched, &told].map(news);
    clear();
    slay(&mut app, (own, 1), (enemy, 2));
    assert_eq!(clear(), [vec![score(1, 0)], vec![score(0, 1)], vec![], vec![]]);
    // An ally and somebody outside are no enemies here.
    slay(&mut app, (own, 1), (ally, 3));
    slay(&mut app, (own, 1), (far, 4));
    assert_eq!(clear(), [const { Vec::new() }; 4]);
    let buffs = |app: &App| app.world().get::<ActiveStatusEffects>(own).unwrap().buffs.iter().map(|buff| buff.skill_id).collect::<Vec<_>>();

    // Reached with the last blow, but dead: the buff waits.
    app.world_mut().resource_mut::<Wars>().scores.insert(1, Score::for_test(44));
    app.world_mut().get_mut::<Health>(own).unwrap().current_health = 0;
    slay(&mut app, (own, 1), (enemy, 2));
    use silkroad_protocol::fortress::RankHolder::{Other, Own};
    let other = FortressNews::Rank { who: Other { name: "P1".into() }, rank: 1 };
    let mine = FortressNews::Rank { who: Own, rank: 1 };
    assert_eq!(clear(), [vec![score(45, 0), mine], vec![score(0, 2), other.clone()], vec![other], vec![]]);
    assert_eq!(buffs(&app), [0; 0]);
    app.world_mut().get_mut::<Health>(own).unwrap().current_health = 50;
    app.update();
    app.update();
    assert_eq!(buffs(&app), [20510]);
    slay(&mut app, (own, 1), (enemy, 2));
    assert_eq!((clear()[0].clone(), buffs(&app)), (vec![score(46, 0)], vec![20510]));

    // The same character after a new login.
    app.world_mut().entity_mut(own).despawn();
    let (_again, seen) = person(&mut app, 1, Some(7), 17487);
    app.update();
    app.update();
    assert_eq!(news(&seen).last(), Some(&score(46, 0)));

    // The next war begins with nothing, and the end counts nobody.
    pass(&mut app, "22:00:00");
    clear();
    slay(&mut app, (enemy, 2), (ally, 3));
    assert!(!clear()[1].iter().any(|news| matches!(news, FortressNews::Kills { .. })));
}

const BARRICADE: u32 = 162;

#[test]
fn defenders_put_up_a_barricade() {
    let (mut app, _runtime) = revival();
    let (own, seen) = builder(&mut app, 1, 7, true, BARRICADE);
    let (nine, other) = builder(&mut app, 3, 9, true, BARRICADE);
    for player in [own, nine] {
        app.world_mut().entity_mut(player).insert(tools(MANUAL, "STRUCTURE_BARRICADE_01", 7));
    }
    app.update();
    assert_eq!(put_up(&mut app, (nine, &other), BARRICADE), Some(codes::ITEM_NOT_FOR_ATTACKERS));
    assert_eq!(put_up(&mut app, (own, &seen), CAMP), Some(codes::ITEM_WRONG_PLACE));
    assert_eq!((put_up(&mut app, (own, &seen), BARRICADE), left(&app, own)), (None, 4));
    app.update();
    assert_eq!(app.world().resource::<Navmesh>().doors_for_test(), 3);
    let (.., barricade) = building(&mut app, BARRICADE);
    assert_eq!((barricade.camp_guild(), barricade.state), (None, 0));
    assert!(click(&mut app, own, BARRICADE, None).is_err());
    assert_eq!(click(&mut app, nine, BARRICADE, None), Ok(()));
    destroy(&mut app, BARRICADE);
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Navmesh>().doors_for_test(), 2);
    app.world_mut().resource_mut::<Wars>().reuse.clear();
    assert_eq!(put_up(&mut app, (own, &seen), BARRICADE), Some(codes::ITEM_ALREADY_BUILT));
    wait(&mut app, 6);
    assert_eq!(put_up(&mut app, (own, &seen), BARRICADE), None);
}

#[test]
fn a_kit_repairs_a_structure_in_four_pulses() {
    const KIT: TypeId = TypeId(3, 3, 1, 10);
    const TOWER: u32 = 138;
    let (mut app, _runtime) = revival();
    let (own, seen) = builder(&mut app, 1, 7, true, TOWER);
    let (ally, told) = builder(&mut app, 2, 8, true, TOWER);
    let (nine, other) = builder(&mut app, 3, 9, true, TOWER);
    for player in [own, ally, nine] {
        app.world_mut().entity_mut(player).insert(tools(KIT, "SKILL_FORT_REPAIR_KIT_02", 3));
    }
    app.update();
    let (tower, id, _) = building(&mut app, TOWER);
    let (_, far, _) = building(&mut app, HEART);
    let on = |id: u32| id.to_le_bytes().to_vec();
    assert_eq!(employ(&mut app, (own, &seen), KIT, on(id)), Some(codes::ITEM_WRONG_TARGET), "whole");
    app.world_mut().get_mut::<Health>(tower).unwrap().reduce(500);
    for extra in [on(far), on(1), vec![]] {
        assert_eq!(employ(&mut app, (own, &seen), KIT, extra), Some(codes::ITEM_WRONG_TARGET));
    }
    assert_eq!(employ(&mut app, (nine, &other), KIT, on(id)), Some(codes::ITEM_NOT_FOR_ATTACKERS));
    assert_eq!((employ(&mut app, (own, &seen), KIT, on(id)), left(&app, own)), (None, 4));
    assert_eq!((employ(&mut app, (ally, &told), KIT, on(id)), left(&app, ally)), (Some(0x181e), 5));
    let points = |app: &App| app.world().get::<Health>(tower).unwrap().current_health;
    let mut seen_points = vec![];
    for _ in 0..6 {
        wait(&mut app, 3);
        seen_points.push(points(&app));
    }
    assert_eq!(seen_points, [520, 540, 560, 580, 580, 580]);
    // One reuse time for all kits. Somebody else may go on, and what falls stays down.
    assert_eq!(employ(&mut app, (own, &seen), KIT, on(id)), Some(0x181e));
    assert_eq!(employ(&mut app, (ally, &told), KIT, on(id)), None);
    destroy(&mut app, TOWER);
    wait(&mut app, 3);
    assert_eq!(points(&app), 0);
}

/// 175 units, counted from the edge of the tower, which is 67 units from its centre.
#[test]
fn a_kit_reaches_a_tower_from_beyond_its_edge() {
    const KIT: TypeId = TypeId(3, 3, 1, 10);
    const TOWER: u32 = 138;
    let (mut app, _runtime) = revival();
    let (own, seen) = builder(&mut app, 1, 7, true, TOWER);
    app.world_mut().entity_mut(own).insert(tools(KIT, "SKILL_FORT_REPAIR_KIT_02", 3));
    app.update();
    let (tower, id, _) = building(&mut app, TOWER);
    app.world_mut().get_mut::<Health>(tower).unwrap().reduce(500);
    let mut mend = |east: f32| {
        stand_at(&mut app, own, TOWER);
        let mut place = app.world_mut().get_mut::<Position>(own).unwrap();
        let mut spot = place.position();
        spot.0.x += east;
        *place = Position::new(spot, silkroad_game_base::Heading(0.));
        employ(&mut app, (own, &seen), KIT, id.to_le_bytes().to_vec())
    };
    assert_eq!(mend(67. + 185.), Some(codes::ITEM_WRONG_TARGET));
    assert_eq!(mend(67. + 165.), None);
}

/// The other three are off by default. This is the way through a war for each of them.
#[test]
fn every_fortress_can_be_defended_and_lost() {
    use crate::game::fortress::structures::Kind;
    for (id, name) in [(1, FortressName::Jangan), (3, FortressName::Hotan), (4, FortressName::Constantinople)] {
        assert!(!FortressConfig::default().takes_part(id));
        let (mut app, _runtime) = battle();
        app.world_mut().resource_mut::<GameConfig>().fortress.fortresses = vec![name];
        let applicant = |guild| Applicant { guild, fortress: id, side: WarSide::Siege, alliance: 0 };
        let state = |taken: Option<u32>| Snapshot {
            owned: [(id, holding(7, 0))].into(),
            taken: taken.map(|guild| (id, Some(held_by(guild)))).into_iter().collect(),
            applicants: vec![applicant(9), applicant(10)],
            ..default()
        };
        app.world_mut().resource_mut::<Fortresses>().adopt(state(None));
        pass(&mut app, "20:00:00");
        let mut wars = app.world_mut().resource_mut::<Wars>();
        let Phase::Opening(_, errand) = &mut wars.phase else { panic!("no war for {id}") };
        *errand = answered(Some(state(None)));
        app.update();
        assert!(app.world().resource::<Wars>().rages(id) && !app.world().resource::<Wars>().rages(BANDIT));
        let all: Vec<_> = places(id).filter(|place| !place.kind.is_put_up()).map(|place| (place.id, place.kind)).collect();
        assert_eq!(buildings(&mut app), all.len());
        let of = |kind| all.iter().filter(move |one| one.1 == kind).map(|one| one.0).collect::<Vec<_>>();
        let (heart, towers, gates) = (of(Kind::Heart)[0], of(Kind::Tower), of(Kind::Gate));
        let region = places(id).find(|place| place.id == heart).unwrap().stand().location().region().id();
        let people = [(1, 7), (2, 9), (3, 10)].map(|(person, guild)| {
            let entity = login(&mut app, person, Some(guild), region).0;
            app.world_mut().resource_mut::<Wars>().admit_for_test(id, entity);
            entity
        });
        app.update();
        let sides = |app: &App| people.map(|one| app.world().get::<Contests>(one).unwrap().side(ContestKind::Fortress, id.into()));
        assert_eq!(sides(&app), [Some(DEFENDERS), Some(9), Some(10)], "{id}");
        for part in towers.iter().chain(&gates) {
            assert_eq!(click(&mut app, people[1], *part, None), Ok(()), "{id} {part}");
            assert_eq!(click(&mut app, people[0], *part, None), Err(PerformActionError::OwnStructure));
        }
        assert_eq!(app.world().resource::<Navmesh>().doors_for_test(), gates.len());
        destroy(&mut app, gates[0]);
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Navmesh>().doors_for_test(), gates.len() - 1, "{id}: the way is free");
        for tower in &towers {
            assert_eq!(click(&mut app, people[1], heart, None), Err(PerformActionError::TowersStand));
            destroy(&mut app, *tower);
            app.update();
        }
        pass(&mut app, "20:02:59");
        assert_eq!(click(&mut app, people[1], heart, None), Err(PerformActionError::SealHolds));
        pass(&mut app, "20:03:00");
        assert_eq!(click(&mut app, people[1], heart, None), Ok(()));
        let (entity, ..) = building(&mut app, heart);
        app.world_mut().get_mut::<DamageReceiver>(entity).unwrap().record_damage(2, 300);
        app.update();
        destroy(&mut app, heart);
        app.update();
        let mut wars = app.world_mut().resource_mut::<Wars>();
        let (ranking, errand) = wars.fronts.get_mut(&id).unwrap().conquest.as_mut().expect("the heart fell");
        assert_eq!(*ranking, [9]);
        *errand = answered(Some((Some(9), state(Some(9)))));
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Fortresses>().side(id, 9), Some(DEFENDERS));
        assert_eq!(buildings(&mut app), all.len(), "whole again");
        pass(&mut app, "22:00:00");
        app.update();
        assert_eq!(buildings(&mut app), 0);
    }
}

#[path = "guard_tests.rs"]
mod guards;

#[path = "tower_tests.rs"]
mod towers;

#[path = "field_tests.rs"]
mod field;

#[cfg(feature = "riding-horses")]
#[path = "siege_tests.rs"]
mod siege;
