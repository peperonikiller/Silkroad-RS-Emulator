use super::*;
use crate::comp::damage::Invincible;
use crate::game::fortress::upgrades::Stored;
use crate::sync::install_bar_sync;
use silkroad_game_base::BadStatusType;
use silkroad_protocol::world::EntityBarsUpdate;

const TOWER: u32 = 138;
/// Where that tower stands.
const YARD: u16 = 17487;
const LIGHTNING: u32 = 19537;

/// A war with one lightning tower and one tower that nobody upgraded.
fn stormy() -> (App, Arc<Runtime>) {
    let (mut app, runtime) = battle();
    app.init_resource::<crate::game::party::Parties>()
        .init_resource::<crate::game::pulses::Pulses>()
        .add_message::<DamageReceiveEvent>()
        .add_systems(PreUpdate, crate::game::damage::handle_damage);
    install_bar_sync(&mut app);
    let tower = Stored { ref_id: LIGHTNING, missing: 0, ready_at: None };
    begin(&mut app, Snapshot { works: [((BANDIT, TOWER), tower)].into(), ..known(None) });
    (app, runtime)
}

/// Somebody close to the tower.
fn beside(app: &mut App, id: u32, guild: Option<u32>) -> (Entity, DetachedPeer) {
    let (player, peer) = person(app, id, guild, YARD);
    let tower = building(app, TOWER).0;
    let place = *app.world().get::<Position>(tower).unwrap();
    app.world_mut().entity_mut(player).insert((place, Health::new(1_000), crate::comp::Mana::with_max(100)));
    (player, peer)
}

fn after(app: &mut App, seconds: u64) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(seconds));
    app.update();
    // The hit counts in the next tick.
    app.update();
}

fn points(app: &App, player: Entity) -> u32 {
    app.world().get::<Health>(player).unwrap().current_health
}

fn shocked(app: &App, player: Entity) -> bool {
    app.world().get::<ActiveStatusEffects>(player).unwrap().bad_status.has(BadStatusType::ElectricShock)
}

#[test]
fn a_tower_hurts_whoever_attacks_and_nobody_else() {
    let (mut app, _runtime) = stormy();
    let people: Vec<_> = [Some(7), Some(8), Some(9), Some(10), Some(12), None]
        .into_iter()
        .zip(1..)
        .map(|(guild, id)| beside(&mut app, id, guild).0)
        .collect();
    app.update();
    after(&mut app, 4);
    assert_eq!(people.iter().map(|one| points(&app, *one)).collect::<Vec<_>>(), [1_000; 6], "not yet");
    after(&mut app, 1);
    let now: Vec<_> = people.iter().map(|one| (points(&app, *one), shocked(&app, *one))).collect();
    let (safe, hit) = ((1_000, false), (950, true));
    assert_eq!(now, [safe, safe, hit, hit, safe, safe]);
    after(&mut app, 4);
    assert_eq!(points(&app, people[2]), 950);
    after(&mut app, 1);
    assert_eq!(points(&app, people[2]), 900);
    // Nobody can die twice, and a death there is one of the war.
    app.world_mut().get_mut::<Health>(people[2]).unwrap().current_health = 10;
    after(&mut app, 5);
    assert_eq!(points(&app, people[2]), 0);
    app.world_mut().resource_mut::<Messages<EntityDeath>>().clear();
    after(&mut app, 5);
    assert!(app.world().resource::<Messages<EntityDeath>>().is_empty());
}

#[test]
fn a_tower_reaches_the_nearest_within_its_range() {
    let (mut app, _runtime) = stormy();
    let people: Vec<_> = (1..=5).map(|id| beside(&mut app, id, Some(9)).0).collect();
    for (person, gap) in people.iter().zip([251., 40., 249., 30., 20.]) {
        let mut place = app.world_mut().get_mut::<Position>(*person).unwrap();
        let far = east(&place, gap);
        *place = far;
    }
    app.update();
    after(&mut app, 5);
    // The skill of this test takes three.
    assert_eq!(people.iter().map(|one| points(&app, *one)).collect::<Vec<_>>(), [1_000, 950, 1_000, 950, 950]);
    app.world_mut().entity_mut(people[4]).insert(Invincible::from_command());
    after(&mut app, 5);
    assert_eq!([1, 2, 4].map(|one| points(&app, people[one])), [900, 950, 950], "the third takes the free place");
}

fn east(place: &Position, gap: f32) -> Position {
    let at = place.position().0 + cgmath::Vector3::new(gap, 0., 0.);
    Position::new(silkroad_game_base::GlobalPosition(at), place.rotation())
}

#[test]
fn a_tower_that_fell_or_was_never_upgraded_is_quiet() {
    let (mut app, _runtime) = stormy();
    let (player, _p) = beside(&mut app, 1, Some(9));
    app.update();
    after(&mut app, 5);
    assert_eq!(points(&app, player), 950);
    destroy(&mut app, TOWER);
    after(&mut app, 5);
    after(&mut app, 5);
    assert_eq!(points(&app, player), 950);

    let (mut app, _runtime) = stormy();
    let (player, _p) = beside(&mut app, 1, Some(9));
    let other = building(&mut app, 139).0;
    let place = *app.world().get::<Position>(other).unwrap();
    app.world_mut().entity_mut(player).insert(place);
    app.update();
    after(&mut app, 5);
    assert_eq!(points(&app, player), 1_000);
    // The end of the war ends it too.
    let (player, _p) = beside(&mut app, 2, Some(9));
    pass(&mut app, "22:00:00");
    after(&mut app, 5);
    assert_eq!(points(&app, player), 1_000);
}

#[test]
fn everybody_around_sees_what_a_tower_does() {
    let (mut app, _runtime) = stormy();
    let (_, victim) = beside(&mut app, 1, Some(9));
    let (watcher, seen) = beside(&mut app, 2, Some(7));
    let entity = app.world().resource::<EntityLookup>().get_entity_for_id(1).unwrap();
    let who = EntityReference(entity, GameEntity { unique_id: 1, ref_id: 1907 });
    app.world_mut().get_mut::<Visibility>(watcher).unwrap().entities_in_radius.insert(who);
    let other = EntityReference(watcher, GameEntity { unique_id: 2, ref_id: 1907 });
    app.world_mut().get_mut::<Visibility>(entity).unwrap().entities_in_radius.insert(other);
    app.update();
    after(&mut app, 5);
    for peer in [&victim, &seen] {
        assert_eq!(received::<EntityBarsUpdate>(peer).iter().filter(|bar| bar.unique_id == 1).count(), 1);
    }
}
