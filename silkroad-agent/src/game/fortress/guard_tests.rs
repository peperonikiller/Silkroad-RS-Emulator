use super::*;
use crate::agent::state::Dead;
use crate::game::fortress::guards::{Guard, Hired, Hiring, Post};
use crate::game::fortress::upgrades::Stored;
use silkroad_protocol::guild_war::role::BATTLE;

const SCROLL: TypeId = TypeId(3, 3, 3, 7);
const SPEAR: &str = "COS_GUARD_CH_SPEAR_01_001";
const YARD: u16 = 17487;
/// A spear guard of level 100 that stays, and one that patrols.
const FIXED: u32 = 19334;
const PATROL: u32 = 19742;

fn post(id: i64, guild: u32, ref_id: u32) -> Post {
    Post { id, fortress: BANDIT, guild, ref_id, region: YARD, place: [500., 0., 500.] }
}

/// Two guards of the owner, and one of a guild that lost the fortress.
fn garrison(taken: Option<Option<Holding>>) -> Snapshot {
    Snapshot { guards: vec![post(1, 7, FIXED), post(2, 7, PATROL), post(3, 9, FIXED)], ..known(taken) }
}

fn watch(app: &mut App) -> Vec<(Entity, u32)> {
    let mut query = app.world_mut().query_filtered::<(Entity, &GameEntity), With<Guard>>();
    let mut found: Vec<_> = query.iter(app.world()).map(|(entity, model)| (entity, model.ref_id)).collect();
    found.sort_by_key(|(_, ref_id)| *ref_id);
    found
}

#[test]
fn guards_stand_while_the_war_runs_and_their_guild_holds_the_fortress() {
    let (mut app, _runtime) = battle();
    app.world_mut().resource_mut::<Fortresses>().adopt(garrison(None));
    app.update();
    assert!(watch(&mut app).is_empty(), "peace");
    begin(&mut app, garrison(None));
    app.update();
    assert_eq!(watch(&mut app).iter().map(|one| one.1).collect::<Vec<_>>(), [FIXED, PATROL]);
    pass(&mut app, "22:00:00");
    app.update();
    assert!(watch(&mut app).is_empty(), "the end");

    // The fortress falls, and the guards of the loser go at once.
    let (mut app, _runtime) = battle();
    begin(&mut app, garrison(None));
    open_the_heart(&mut app, "20:05:00");
    destroy(&mut app, HEART);
    app.update();
    assert_eq!(watch(&mut app).len(), 2);
    conquer(&mut app, Some(9), known(Some(Some(held_by(9)))));
    assert!(watch(&mut app).is_empty());

    // The owner disbands in the war.
    let (mut app, _runtime) = battle();
    begin(&mut app, garrison(None));
    app.world_mut().resource_mut::<Fortresses>().adopt(Snapshot { owned: default(), ..known(None) });
    app.update();
    app.update();
    assert!(watch(&mut app).is_empty());
}

#[test]
fn a_restart_brings_back_the_guards_that_are_left() {
    let (mut app, _runtime) = battle();
    begin(&mut app, garrison(None));
    let (fallen, _) = watch(&mut app)[0];
    app.world_mut().get_mut::<Health>(fallen).unwrap().current_health = 0;
    app.world_mut().entity_mut(fallen).insert(Dead);
    app.update();
    let left = app.world().resource::<Fortresses>().guards.clone();
    assert_eq!(left, [post(2, 7, PATROL), post(3, 9, FIXED)]);

    let (mut app, _runtime) = battle();
    begin(&mut app, Snapshot { guards: left, ..known(None) });
    assert_eq!(watch(&mut app).iter().map(|one| one.1).collect::<Vec<_>>(), [PATROL]);
    // And none after somebody else took the fortress before the restart.
    let (mut app, _runtime) = battle();
    begin(&mut app, garrison(Some(Some(held_by(10)))));
    assert!(watch(&mut app).is_empty());
}

#[test]
fn guards_fight_attackers_and_nobody_else() {
    let (mut app, _runtime) = battle();
    begin(&mut app, garrison(None));
    let guilds = [Some(7), Some(8), Some(9), Some(10), Some(12), None];
    let people: Vec<_> = guilds.into_iter().zip(1..).map(|(guild, id)| person(&mut app, id, guild, YARD).0).collect();
    app.update();
    let (guard, _) = watch(&mut app)[0];
    let (other, _) = watch(&mut app)[1];
    let mut fight = |a: Entity, b: Entity| {
        app.world_mut()
            .run_system_once(move |mut set: ParamSet<(Fighters, (Kinds, Query<&mut Position>))>| {
                let fighters = set.p0();
                let rule = fighters.rule_allows(a, b);
                if fighters.is_player(a) {
                    // An area effect leaves the guards of the own side alone.
                    assert_eq!(fighters.spares(a, b), !rule);
                }
                let (kinds, positions) = set.p1();
                assert_eq!(rule, crate::game::free_pvp::may_attack(a, b, &kinds, &positions));
                rule
            })
            .unwrap()
    };
    let enemies = [false, false, true, true, false, false];
    for (person, enemy) in people.iter().zip(enemies) {
        assert_eq!([fight(*person, guard), fight(guard, *person)], [enemy; 2]);
    }
    assert!(!fight(guard, other));

    app.insert_resource(Navmesh::flat_for_test(YARD.into()));
    // Only an enemy in sight is attacked. The nearest person is a defender.
    let seen = |app: &mut App| {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(1));
        app.world_mut().run_system_once(crate::game::movement::movement_monster).unwrap();
        [guard, other].map(|one| app.world().get::<GoalTracker>(one).unwrap().attack_target())
    };
    let place = |app: &mut App, person: Entity, x: f32| {
        let place = silkroad_game_base::LocalPosition(YARD.into(), cgmath::Vector3::new(500. + x, 0., 500.));
        *app.world_mut().get_mut::<Position>(person).unwrap() =
            Position::new(place.to_global(), silkroad_game_base::Heading(0.));
    };
    place(&mut app, people[2], 150.);
    place(&mut app, people[3], 400.);
    assert_eq!(seen(&mut app), [None, Some(people[2])], "too far for the one that stays");
    place(&mut app, people[2], 40.);
    assert_eq!(seen(&mut app), [Some(people[2]); 2]);
    // The attacker changes sides, and the guards let go.
    app.world_mut().resource_mut::<Directory>().0.get_mut(&people[2]).unwrap().0 = 8;
    app.update();
    assert_eq!(seen(&mut app), [None; 2]);
}

#[test]
fn whoever_comes_later_sees_the_guard_with_its_guild() {
    use crate::agent::component::Agent;
    use crate::game::{player_activity::*, visibility::*};
    use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
    use silkroad_protocol::spawn::{EntityTypeSpawnData as Data, GroupEntitySpawnData, GroupSpawnDataContent as Content};
    let mut app = App::new();
    app.init_resource::<PlayerActivity>()
        .init_resource::<crate::chat::guild_extras::Plates>()
        .init_resource::<Directory>()
        .init_resource::<crate::game::party::Parties>()
        .add_systems(Update, (update_player_activity, visibility_update).chain())
        .add_systems(PostUpdate, player_visibility_update)
        .add_systems(Last, clear_visibility);
    let monster = crate::comp::monster::Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
    let model = GameEntity { unique_id: 60, ref_id: FIXED };
    let guard = app.world_mut().spawn((model, inside(YARD), monster, Agent::default(), Guard::for_test(BANDIT, 7))).id();
    for id in [1, 2] {
        let (entity, peer) = join(&mut app, id, "P");
        let model = GameEntity { unique_id: id, ref_id: 1907 };
        app.world_mut().entity_mut(entity).insert((model, inside(YARD), Visibility::with_radius(500.)));
        app.update();
        let groups = received::<GroupEntitySpawnData>(&peer);
        let shown: Vec<_> = groups.into_iter().flat_map(|group| group.content).collect();
        let is_guard = |entry: &Content| {
            matches!(entry, Content::Spawn { data: Data::Guard { ref_id: FIXED, unique_id: 60, guild: 7, guild_name, spawn_event: None, .. } } if guild_name == "Dawn")
        };
        assert_eq!(shown.iter().filter(|entry| is_guard(entry)).count(), 1, "{shown:?}");
        if id == 2 {
            app.world_mut().entity_mut(guard).despawn();
            app.update();
            let gone = received::<GroupEntitySpawnData>(&peer);
            assert!(gone.iter().flat_map(|group| &group.content).any(|entry| matches!(entry, Content::Despawn { id: 60 })));
        }
    }
}

fn site(fortress: u32, region: u16, x: f32) -> Vec<u8> {
    let place = [x, 0., 500.].map(f32::to_le_bytes).concat();
    [&fortress.to_le_bytes()[..], &region.to_le_bytes(), &place].concat()
}

/// Somebody with guard scrolls. 3 is the master.
fn leader(app: &mut App, id: u32, guild: u32, grade: u8) -> (Entity, DetachedPeer) {
    let (player, peer) = person(app, id, Some(guild), YARD);
    app.world_mut().entity_mut(player).insert((tools(SCROLL, SPEAR, BATTLE.into()), crate::comp::exp::Leveled::new(100, 100)));
    app.world_mut().resource_mut::<Queue>().remember(player, GuildState { guild, grade, ..default() });
    (player, peer)
}

#[test]
fn a_scroll_is_refused_for_the_right_reason() {
    let (mut app, _runtime) = battle();
    let (own, seen) = leader(&mut app, 1, 7, 3);
    let (ally, friend) = leader(&mut app, 2, 8, 3);
    let (member, helper) = leader(&mut app, 3, 7, 0);
    let here = || site(BANDIT, YARD, 520.);
    assert_eq!(employ(&mut app, (ally, &friend), SCROLL, here()), Some(codes::ITEM_NO_FORTRESS));
    assert_eq!(employ(&mut app, (member, &helper), SCROLL, here()), Some(codes::ITEM_NO_PERMISSION));
    for extra in [vec![], site(1, YARD, 520.), site(BANDIT, 25000, 520.), site(BANDIT, YARD, 1_000.)] {
        assert_eq!(employ(&mut app, (own, &seen), SCROLL, extra), Some(codes::ITEM_WRONG_PLACE));
    }
    app.world_mut().entity_mut(own).insert(tools(SCROLL, "COS_GUARD_EU_BOW_02_001", 5));
    assert_eq!(employ(&mut app, (own, &seen), SCROLL, here()), Some(codes::ITEM_NOT_ALLOWED), "of another fortress");
    app.world_mut().entity_mut(own).insert((tools(SCROLL, SPEAR, 5), inside(TOWN)));
    assert_eq!(employ(&mut app, (own, &seen), SCROLL, here()), Some(codes::ITEM_OUTSIDE));
    app.world_mut().entity_mut(own).insert(inside(YARD));
    app.world_mut().resource_mut::<Fortresses>().guards = (0..15).map(|id| post(id, 7, FIXED)).collect();
    assert_eq!(employ(&mut app, (own, &seen), SCROLL, here()), Some(codes::ITEM_QUOTA));
    app.world_mut().resource_mut::<Fortresses>().guards.clear();
    begin(&mut app, known(None));
    assert_eq!(employ(&mut app, (own, &seen), SCROLL, here()), Some(codes::ITEM_NOT_IN_WAR));
    assert!(app.world().resource::<Hiring>().idle_for_test(), "nothing reached the database");
    assert_eq!(left(&app, own), 5);
}

#[test]
fn a_scroll_is_used_with_the_commit() {
    let (mut app, _runtime) = battle();
    let (own, seen) = leader(&mut app, 1, 7, 3);
    let use_it = |app: &mut App| {
        let request = ItemUseRequest { slot: SLOT, type_id: SCROLL.to_packed_le_bytes(), extra: site(BANDIT, YARD, 520.) };
        app.world_mut().write_message(PlayerInputEvent::new(own, request));
        app.update();
    };
    use_it(&mut app);
    assert!(app.world().get::<PlayerInventory>(own).unwrap().busy() && left(&app, own) == 5);
    use_it(&mut app);
    assert_eq!(received::<ItemUseResponse>(&seen), [ItemUseResponse::Failure { error_code: 0x181e }], "one at a time");
    app.world_mut().resource_mut::<Hiring>().answer_for_test(Some(Hired::Done(post(4, 7, FIXED))));
    app.update();
    assert!(matches!(received::<ItemUseResponse>(&seen)[..], [ItemUseResponse::Success { slot: SLOT, remaining_amount: 4, .. }]));
    assert_eq!((left(&app, own), app.world().resource::<Fortresses>().guards.len()), (4, 1));
    assert!(watch(&mut app).is_empty(), "it waits for the war");

    // Somebody else hired the last one that is allowed.
    use_it(&mut app);
    app.world_mut().resource_mut::<Hiring>().answer_for_test(Some(Hired::Refused(codes::ITEM_QUOTA)));
    app.update();
    assert_eq!(received::<ItemUseResponse>(&seen), [ItemUseResponse::Failure { error_code: codes::ITEM_QUOTA }]);
    assert!(left(&app, own) == 4 && !app.world().get::<PlayerInventory>(own).unwrap().busy());

    // Nobody knows whether it was stored, so the bag stays locked.
    use_it(&mut app);
    app.world_mut().resource_mut::<Hiring>().answer_for_test(None);
    app.update();
    assert!(app.world().get::<PlayerInventory>(own).unwrap().busy());
    assert_eq!(app.world().resource::<Messages<crate::event::ClientDisconnectedEvent>>().len(), 1);
}

#[test]
fn a_war_begins_with_the_forms_and_the_damage_that_are_stored() {
    let (mut app, _runtime) = battle();
    let tower = Stored { ref_id: 19541, missing: 400, ready_at: None };
    let gate = Stored { ref_id: 22507, missing: 1_000, ready_at: None };
    let works = [((BANDIT, 138), tower), ((BANDIT, 140), gate)];
    let snapshot = Snapshot { works: works.into(), ..known(None) };
    begin(&mut app, snapshot.clone());
    let look = |app: &mut App, id| {
        let (entity, _, structure) = building(app, id);
        let model = app.world().get::<GameEntity>(entity).unwrap().ref_id;
        (model, app.world().get::<Health>(entity).unwrap().current_health, structure.state)
    };
    assert_eq!(look(&mut app, 138), (19541, 600, 0));
    assert_eq!(look(&mut app, 140), (22507, 0, STRUCTURE_DESTROYED));

    // Nobody takes it, so the next fight has the same forms, but whole ones.
    open_the_heart(&mut app, "20:05:00");
    destroy(&mut app, HEART);
    app.update();
    conquer(&mut app, None, snapshot);
    assert_eq!((look(&mut app, 138), look(&mut app, 140)), ((19541, 1_000, 0), (22507, 1_000, 0)));

    // The end keeps what is broken now.
    let (entity, ..) = building(&mut app, 139);
    app.world_mut().get_mut::<Health>(entity).unwrap().reduce(250);
    pass(&mut app, "22:00:00");
    let wars = app.world().resource::<Wars>();
    let remains = &wars.fronts[&BANDIT].remains;
    let missing = |id| remains.iter().find(|one| one.structure == id).map(|one| (one.ref_id, one.missing));
    assert_eq!((remains.len(), missing(138), missing(139)), (5, Some((19541, 0)), Some((19536, 250))));
}
