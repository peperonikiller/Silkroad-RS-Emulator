use super::*;
use crate::comp::monster::RandomStroll;
use crate::comp::Mana;
use crate::game::fortress::guards::Guard;
use silkroad_protocol::combat::PerformActionUpdate;

const FLAG: TypeId = TypeId(3, 3, 3, 9);
const TABLET: TypeId = TypeId(3, 3, 3, 6);
const BOMB: TypeId = TypeId(3, 3, 6, 2);
const YARD: u16 = 17487;
const HEALING: u32 = 20518;

fn field() -> (App, Arc<Runtime>) {
    let (mut app, runtime) = battle();
    app.init_resource::<crate::game::party::Parties>()
        .init_resource::<crate::game::pulses::Pulses>()
        .add_systems(PreUpdate, crate::game::damage::handle_damage)
        .add_systems(Update, crate::game::drop::tick_drop)
        .add_systems(Last, crate::sync::synchronize_updates);
    crate::game::flowers::install(&mut app);
    begin(&mut app, known(None));
    (app, runtime)
}

fn at_x(x: f32) -> Position {
    let place = silkroad_game_base::LocalPosition(YARD.into(), cgmath::Vector3::new(x, 0., 500.));
    Position::new(place.to_global(), silkroad_game_base::Heading(0.))
}

/// Somebody in the yard with five of this item. The master of the guild if it says so.
fn user(app: &mut App, id: u32, guild: Option<u32>, master: bool, x: f32, (kind, what, roles): (TypeId, &str, isize)) -> (Entity, DetachedPeer) {
    let (player, peer) = person(app, id, guild, YARD);
    let level = crate::comp::exp::Leveled::new(100, 100);
    app.world_mut().entity_mut(player).insert((at_x(x), tools(kind, what, roles), level, Health::new(1_000), Mana::with_max(1_000)));
    if master {
        app.world_mut().resource_mut::<Queue>().remember(player, GuildState { grade: 3, ..default() });
    }
    (player, peer)
}

fn site(fortress: u32, x: f32) -> Vec<u8> {
    let place = [x, 0., 500.].map(f32::to_le_bytes).concat();
    [&fortress.to_le_bytes()[..], &YARD.to_le_bytes(), &place].concat()
}

fn placed(app: &mut App) -> Vec<(Entity, u32)> {
    let mut query = app.world_mut().query_filtered::<(Entity, &GameEntity), With<Guard>>();
    query.iter(app.world()).map(|(entity, model)| (entity, model.ref_id)).collect()
}

fn helped(app: &App, player: Entity) -> bool {
    app.world().get::<ActiveStatusEffects>(player).unwrap().buffs.iter().any(|buff| buff.skill_id == HEALING)
}

fn after(app: &mut App, seconds: u64) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(seconds));
    app.update();
    app.update();
}

const HEAL: (TypeId, &str, isize) = (FLAG, "STRUCTURE_HEALING_FLAG", 3);
const HANGA: (TypeId, &str, isize) = (TABLET, "MOB_FW_HANGA_001", 1);

#[test]
fn a_flag_helps_its_side_until_it_goes() {
    let (mut app, _runtime) = field();
    let (ten, seen) = user(&mut app, 1, Some(10), true, 500., HEAL);
    let (ally, _a) = user(&mut app, 2, Some(11), false, 690., HEAL);
    let (far, _f) = user(&mut app, 3, Some(10), false, 710., HEAL);
    let (own, _o) = user(&mut app, 4, Some(7), false, 510., HEAL);
    let (nine, _n) = user(&mut app, 5, Some(9), false, 510., HEAL);
    for player in [ten, ally, own] {
        app.world_mut().get_mut::<Health>(player).unwrap().current_health = 500;
    }
    app.update();
    assert_eq!(employ(&mut app, (ten, &seen), FLAG, site(BANDIT, 500.)), None);
    assert_eq!((left(&app, ten), placed(&mut app).len()), (4, 1));
    app.update();
    after(&mut app, 1);
    assert_eq!([ten, ally, far, own, nine].map(|player| helped(&app, player)), [true, true, false, false, false]);
    assert_eq!([ten, ally, own].map(|player| app.world().get::<Health>(player).unwrap().current_health), [550, 550, 500]);
    assert_eq!(employ(&mut app, (ten, &seen), FLAG, site(BANDIT, 500.)), Some(0x181e), "not ready");

    // Whoever leaves loses it, and whoever comes gets it.
    *app.world_mut().get_mut::<Position>(ally).unwrap() = at_x(900.);
    *app.world_mut().get_mut::<Position>(far).unwrap() = at_x(600.);
    after(&mut app, 1);
    assert_eq!([ally, far].map(|player| helped(&app, player)), [false, true]);
    after(&mut app, 300);
    assert!(placed(&mut app).is_empty() && !helped(&app, ten), "its time is over");

    // The foes destroy the next one.
    app.world_mut().resource_mut::<Wars>().reuse.clear();
    assert_eq!(employ(&mut app, (ten, &seen), FLAG, site(BANDIT, 500.)), None);
    after(&mut app, 1);
    assert!(helped(&app, ten));
    let (flag, _) = placed(&mut app)[0];
    app.world_mut().get_mut::<Health>(flag).unwrap().current_health = 0;
    app.world_mut().entity_mut(flag).insert(crate::agent::state::Dead);
    after(&mut app, 1);
    assert!(!helped(&app, ten));
}

#[test]
fn only_the_other_sides_can_hurt_what_a_guild_placed() {
    let (mut app, _runtime) = field();
    let (ten, seen) = user(&mut app, 1, Some(10), true, 500., HANGA);
    let others = [(2, Some(11)), (3, Some(9)), (4, Some(7)), (5, Some(8)), (6, None)];
    let people: Vec<_> = others.map(|(id, guild)| user(&mut app, id, guild, false, 520., HANGA).0).into();
    app.update();
    assert_eq!(employ(&mut app, (ten, &seen), TABLET, site(BANDIT, 500.)), None);
    let (monster, model) = placed(&mut app)[0];
    assert_eq!(model, 19375 + 99, "the level of the user");
    assert!(app.world().get::<RandomStroll>(monster).is_some());
    let allowed: Vec<_> = std::iter::once(ten)
        .chain(people)
        .map(|person| app.world_mut().run_system_once(move |fighters: Fighters| {
            assert_eq!(fighters.rule_allows(person, monster), fighters.rule_allows(monster, person));
            fighters.rule_allows(person, monster)
        }).unwrap())
        .collect();
    assert_eq!(allowed, [false, false, true, true, true, false]);
    after(&mut app, 600);
    assert!(placed(&mut app).is_empty(), "temporarily");
}

#[test]
fn the_end_of_the_war_takes_it_all() {
    let (mut app, _runtime) = field();
    let (ten, seen) = user(&mut app, 1, Some(10), true, 500., HANGA);
    let (nine, told) = user(&mut app, 2, Some(9), true, 500., (TABLET, "MOB_FW_TAESE_001", 1));
    app.update();
    assert_eq!(employ(&mut app, (ten, &seen), TABLET, site(BANDIT, 500.)), None);
    assert_eq!(employ(&mut app, (nine, &told), TABLET, site(BANDIT, 500.)), None);
    let soldiers = |app: &mut App| {
        let mut query = app.world_mut().query::<&Guard>();
        query.iter(app.world()).map(Guard::is_soldier).collect::<Vec<_>>()
    };
    let mut kinds = soldiers(&mut app);
    kinds.sort();
    assert_eq!(kinds, [false, true], "the client has an ordinary monster for one of them");
    // One of the guilds is not in the war any more.
    app.world_mut().resource_mut::<Fortresses>().adopt(Snapshot {
        applicants: known(None).applicants.into_iter().filter(|one| one.guild != 9).collect(),
        ..known(None)
    });
    app.update();
    app.update();
    assert_eq!(soldiers(&mut app), [true]);
    pass(&mut app, "22:00:00");
    app.update();
    assert!(placed(&mut app).is_empty());
}

#[test]
fn a_flag_or_a_tablet_is_refused_for_the_right_reason() {
    let (mut app, _runtime) = battle();
    let (own, peace) = user(&mut app, 1, Some(7), true, 500., HANGA);
    assert_eq!(employ(&mut app, (own, &peace), TABLET, site(BANDIT, 500.)), Some(codes::ITEM_ONLY_IN_WAR));
    let (mut app, _runtime) = field();
    let (ten, seen) = user(&mut app, 1, Some(10), true, 500., HANGA);
    let (member, told) = user(&mut app, 2, Some(10), false, 500., HANGA);
    let (nobody, hears) = user(&mut app, 3, Some(12), true, 500., HANGA);
    assert_eq!(employ(&mut app, (member, &told), TABLET, site(BANDIT, 500.)), Some(codes::ITEM_NO_PERMISSION));
    assert_eq!(employ(&mut app, (nobody, &hears), TABLET, site(BANDIT, 500.)), Some(codes::ITEM_NOT_IN_WAR));
    for extra in [vec![], site(1, 500.), site(BANDIT, 900.)] {
        assert_eq!(employ(&mut app, (ten, &seen), TABLET, extra), Some(codes::ITEM_WRONG_PLACE));
    }
    app.world_mut().entity_mut(ten).insert(inside(TOWN));
    assert_eq!(employ(&mut app, (ten, &seen), TABLET, site(BANDIT, 500.)), Some(codes::ITEM_OUTSIDE));
    app.world_mut().entity_mut(ten).insert(at_x(500.));
    // Two requests in one tick use one tablet.
    for _ in 0..2 {
        let request = ItemUseRequest { slot: SLOT, type_id: TABLET.to_packed_le_bytes(), extra: site(BANDIT, 500.) };
        app.world_mut().write_message(PlayerInputEvent::new(ten, request));
    }
    app.update();
    assert_eq!((left(&app, ten), left(&app, member), left(&app, nobody)), (4, 5, 5));
    assert_eq!(placed(&mut app).len(), 1);
}

#[test]
fn a_bomb_hits_eight_foes_around_its_target() {
    let (mut app, _runtime) = field();
    let bomb = (BOMB, "SKILL_FORT_SHOCK_BOMB", 0);
    let (own, seen) = user(&mut app, 1, Some(7), false, 500., bomb);
    let foes: Vec<_> = (2..=11).map(|id| user(&mut app, id, Some(9), false, 600. + id as f32, bomb).0).collect();
    let (away, _a) = user(&mut app, 12, Some(9), false, 640., bomb);
    let (ally, _b) = user(&mut app, 13, Some(8), false, 602., bomb);
    let (distant, _d) = user(&mut app, 14, Some(9), false, 700., bomb);
    app.update();
    for target in [0, 13, 14, 1] {
        assert_eq!(employ(&mut app, (own, &seen), BOMB, u32::to_le_bytes(target).into()), Some(codes::ITEM_WRONG_TARGET));
    }
    assert_eq!(employ(&mut app, (own, &seen), BOMB, 2u32.to_le_bytes().into()), None);
    assert_eq!(left(&app, own), 4);
    let mut cursor = app.world().resource::<Messages<DamageReceiveEvent>>().get_cursor();
    let hits: Vec<_> = cursor.read(app.world().resource::<Messages<DamageReceiveEvent>>()).map(|hit| (hit.target.0, hit.hits[0].amount)).collect();
    assert_eq!(hits.len(), 8);
    assert_eq!(hits.last(), Some(&(foes[0], 0)));
    assert!([own, away, ally, distant].iter().all(|one| hits.iter().all(|hit| hit.0 != *one)));
    app.update();
    let shown: Vec<_> = received::<PerformActionUpdate>(&seen);
    assert_eq!(shown.len(), 1, "one packet for all of them");
    assert!(foes.iter().all(|foe| app.world().get::<Health>(*foe).unwrap().current_health == 1_000));
    assert_eq!(employ(&mut app, (own, &seen), BOMB, 2u32.to_le_bytes().into()), Some(0x181e), "not ready");
}
