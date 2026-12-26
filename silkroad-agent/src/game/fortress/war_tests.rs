use super::super::tests::{game, holding, inside};
use super::super::{Applicant, Entrance};
use super::*;
use crate::chat::fixture::{join, received};
use crate::comp::gold::GoldPouch;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::EntityReference;
use crate::event::{DamageOrigin, DamageHitInstance, DamageReceiveEvent, EntityDeath, SkillDefinition};
use crate::game::free_pvp::{may_besiege, Fighters, Kinds};
use crate::game::status::tests::dummy_skill;
use bevy::ecs::system::RunSystemOnce;
use silkroad_data::skilldata::{RefSkillData, SkillType};
use silkroad_protocol::combat::PerformActionError;
use silkroad_protocol::fortress::WarSide;
use silkroad_protocol::spawn::STRUCTURE_OPEN;
use skrillax_server::DetachedPeer;
use std::sync::Arc;
use tokio::runtime::Runtime;

const BANDIT: u32 = 6;
const HEART: u32 = 137;

const TOWN: u16 = 25000;
const FIELD: u16 = 25001;

pub(super) fn field(fortress: &Fortress, _: &Navmesh) -> Option<Position> {
    assert_eq!((fortress.id, fortress.field_gate()), (BANDIT, 142));
    Some(inside(FIELD))
}

pub(super) fn home(_: &Player, _: &Navmesh) -> Option<Position> {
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
    }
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

fn person(app: &mut App, id: u32, guild: Option<u32>, region: u16) -> (Entity, DetachedPeer) {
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
        .run_system_once(move |entrance: Entrance| entrance.refusal(player, &PlayerInventory::for_test(49), 144))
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
    let fell = |unique_id, structure| FortressNews::Structure { fortress: BANDIT, unique_id, structure, state: 1 };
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
    let (mut app, _runtime) = battle();
    begin(&mut app, known(Some(Some(held_by(9)))));
    let (own, _a) = person(&mut app, 1, Some(7), 17487);
    let (holder, seen) = person(&mut app, 2, Some(9), 17487);
    pass(&mut app, "21:59:30");
    news(&seen);
    pass(&mut app, "22:00:00");
    assert_eq!((news(&seen), buildings(&mut app)), (vec![FortressNews::WarEnds], 0));
    assert_eq!([own, holder].map(|one| side(&app, one)), [None; 2]);
    let wars = app.world().resource::<Wars>();
    assert!(wars.settling(BANDIT) && !wars.takes_applications(&default()));
    for reply in [None, Some(Snapshot { owned: [(BANDIT, held_by(9))].into(), ..default() })] {
        let mut wars = app.world_mut().resource_mut::<Wars>();
        let Phase::Closing(_, errand) = &mut wars.phase else { panic!("too early") };
        *errand = answered(reply);
        app.update();
        let time = at("22:00:10");
        app.world_mut().resource_mut::<Wars>().clock = Some(time);
    }
    assert_eq!(news(&seen), [FortressNews::ApplicationBegins]);
    assert_eq!([own, holder].map(|one| way(&app, one)), [Some(Evicted::Town), None]);
    assert!(app.world().resource::<Wars>().takes_applications(&default()));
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
    let told = |last, now, war| notices(at(last), at(now), &settings, war);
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
        assert_eq!(notices(now - Span::seconds(1), now, &settings, Some(war)), [text]);
        assert!(notices(now, now, &settings, Some(war)).is_empty());
    }
    assert!(told("19:00:00", "21:55:00", Some(war)).is_empty(), "the clock jumped");
    assert!(told("21:30:01", "21:29:59", Some(war)).is_empty(), "back");
}

#[test]
fn only_basic_attacks_of_the_enemy_take_health() {
    let (mut app, _runtime) = battle();
    begin(&mut app, known(None));
    let (own, _a) = person(&mut app, 1, Some(7), 17230);
    let (attacker, _b) = person(&mut app, 2, Some(9), 17230);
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
    let basic: &'static RefSkillData = Box::leak(Box::new(dummy_skill(SkillType::Action, vec![])));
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

#[test]
fn the_dead_of_a_war_leave_the_fortress() {
    let (mut app, _runtime) = battle();
    let mesh = Navmesh::from(silkroad_navmesh::GlobalNavmesh::default());
    assert!(app.world().resource::<Wars>().way_out(&inside(17487), &mesh).is_none(), "peace");
    begin(&mut app, known(None));
    let gate = app.world().resource::<Wars>().way_out(&inside(17487), &mesh).unwrap();
    assert_eq!(gate.location().region().id(), FIELD);
    assert!(app.world().resource::<Wars>().way_out(&inside(25000), &mesh).is_none());
}
