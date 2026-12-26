use super::*;
use crate::chat::fixture::player;
use crate::comp::{EntityReference, GameEntity};
use crate::event::{DamageOrigin, DamageReceiveEvent, SkillDefinition};
use crate::game::status::tests::dummy_skill;
use crate::sync::SynchronizationCollector;
use silkroad_data::skilldata::SkillType;

struct Game {
    app: App,
    who: Entity,
}

impl Game {
    /// 100 of 568 HP and 50 of 400 MP.
    fn new() -> Self {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SynchronizationCollector>()
            .add_message::<DamageReceiveEvent>()
            .add_systems(Update, tick);
        let who = app
            .world_mut()
            .spawn((
                player(1, "One"),
                GameEntity { unique_id: 1, ref_id: 1907 },
                NaturalRecovery::default(),
                Health { current_health: 100, max_health: 568, change: None },
                Mana { current_mana: 50, max_mana: 400, change: None },
                ActiveStatusEffects::default(),
            ))
            .id();
        app.update();
        Self { app, who }
    }

    fn with(bundle: impl Bundle) -> Self {
        let mut game = Self::new();
        game.app.world_mut().entity_mut(game.who).insert(bundle);
        game
    }

    fn pass(&mut self, seconds: u64) -> (u32, u32) {
        for _ in 0..seconds {
            self.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(1));
            self.app.update();
        }
        let who = self.app.world().entity(self.who);
        (who.get::<Health>().unwrap().current_health, who.get::<Mana>().unwrap().current_mana)
    }

    fn afflict(&mut self, kind: BadStatusType) {
        let mut status = self.app.world_mut().get_mut::<ActiveStatusEffects>(self.who).unwrap();
        status.bad_status.apply(kind, 60_000, 0, 1, 2);
    }
}

#[test]
fn standing_health_matches_the_recorded_steps() {
    for (max, amount) in [(200, 1), (214, 1), (356, 2), (1543, 8)] {
        assert_eq!(step(max, STANDING_BASIS_POINTS, 0), amount);
    }
    assert_eq!(step(u32::MAX, SITTING_BASIS_POINTS, u32::MAX), u32::MAX);
}

#[test]
fn skipped_ticks_do_not_accumulate_and_sitting_changes_the_next_step() {
    use crate::agent::state::MovementTarget;
    let mut game = Game::with(Moving::new(MovementTarget::Direction(silkroad_game_base::Heading(0.))));
    assert_eq!(game.pass(9), (100, 50));
    game.app.world_mut().entity_mut(game.who).remove::<Moving>().insert(Sitting);
    assert_eq!(game.pass(2), (100, 50));
    assert_eq!(game.pass(1), (111, 58));
    game.app.world_mut().entity_mut(game.who).remove::<Sitting>();
    assert_eq!(game.pass(4), (114, 60));
    game.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(30));
    game.app.update();
    assert_eq!(game.pass(0), (117, 62));
}

#[test]
fn hp_and_mp_come_back_and_faster_while_sitting() {
    assert_eq!(Game::new().pass(3), (100, 50));
    assert_eq!(Game::new().pass(4), (103, 52));
    assert_eq!(Game::new().pass(8), (106, 54));
    assert_eq!(Game::with(Sitting).pass(4), (111, 58));
}

#[test]
fn recovery_stops_at_the_maximum_without_messages() {
    let mut game = Game::with((
        Health { current_health: 565, max_health: 568, change: None },
        Mana { current_mana: 400, max_mana: 400, change: None },
    ));
    assert_eq!(game.pass(4), (568, 400));
    assert_eq!(game.app.world().get::<Mana>(game.who).unwrap().collect_change(), None);
    game.app.world_mut().entity_mut(game.who).insert(Health { current_health: 568, max_health: 568, change: None });
    assert_eq!(game.pass(10), (568, 400));
    assert_eq!(game.app.world().get::<Health>(game.who).unwrap().collect_change(), None);
}

#[test]
fn stationary_combat_does_not_reset_the_clock() {
    for hits in [true, false] {
        let mut game = Game::new();
        let other = GameEntity { unique_id: 2, ref_id: 1933 };
        let other = EntityReference(game.app.world_mut().spawn(other).id(), other);
        let own = EntityReference(game.who, GameEntity { unique_id: 1, ref_id: 1907 });
        let (source, target) = if hits { (own, other) } else { (other, own) };
        game.pass(3);
        game.app.world_mut().write_message(DamageReceiveEvent {
            primary: target,
            source,
            target,
            attack: SkillDefinition {
                origin: DamageOrigin::Direct,
                skill: Box::leak(Box::new(dummy_skill(SkillType::Action, vec![]))),
                instance: 1,
                prepared: false,
            },
            hits: vec![],
            threat_pct: 100,
        });
        assert_eq!(game.pass(1), (103, 52));
    }
}

#[test]
fn the_dead_and_players_between_two_places_do_not_recover() {
    assert_eq!(Game::with(Dead).pass(20), (100, 50));
    assert_eq!(Game::with(Health { current_health: 0, max_health: 568, change: None }).pass(20), (0, 50));
    let mut game = Game::new();
    game.app.world_mut().get_mut::<Player>(game.who).unwrap().character.state = SpawningState::Loading;
    assert_eq!(game.pass(20), (100, 50));
}

#[test]
fn some_bad_states_stop_one_of_the_two() {
    for (kind, expected) in [
        (BadStatusType::Zombie, (100, 52)),
        (BadStatusType::Combustion, (103, 50)),
        (BadStatusType::Panic, (103, 50)),
        (BadStatusType::Poison, (103, 52)),
    ] {
        let mut game = Game::new();
        game.afflict(kind);
        assert_eq!(game.pass(4), expected, "{kind:?}");
    }
}

#[test]
fn harmony_speeds_it_up() {
    let harmony = || SkillParam::Extension { tag: "irgc".into(), values: vec![390, 20] };
    assert_eq!(faster([harmony(), SkillParam::Duration(1), harmony()].iter()), (780, 40));
    assert_eq!((step(568, 50, 0), step(568, 50, 390), step(1, 50, 0)), (3, 14, 1));
}

#[test]
fn others_see_it_through_the_ordinary_bar_update() {
    use crate::comp::{net::Client, visibility::Visibility};
    use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate};
    let mut game = Game::new();
    crate::sync::install_bar_sync(&mut game.app);
    let (own, own_peer) = skrillax_server::Connection::detached();
    let (other, other_peer) = skrillax_server::Connection::detached();
    let object = GameEntity { unique_id: 2, ref_id: 1907 };
    let observer = game.app.world_mut().spawn((player(2, "Two"), Client(other), object)).id();
    let mut near = Visibility::with_radius(100.0);
    near.entities_in_radius.insert(EntityReference(observer, object));
    game.app.world_mut().entity_mut(game.who).insert((Client(own), near));
    let mut back = Visibility::with_radius(100.0);
    back.entities_in_radius.insert(EntityReference(game.who, *game.app.world().get::<GameEntity>(game.who).unwrap()));
    game.app.world_mut().entity_mut(observer).insert(back);
    game.pass(4);
    for peer in [own_peer, other_peer] {
        let told = crate::chat::fixture::received::<EntityBarsUpdate>(&peer);
        assert!(matches!(
            told[..],
            [EntityBarsUpdate {
                unique_id: 1,
                source: EntityBarUpdateSource::Regen,
                updates: EntityBarUpdates::Both { hp: 103, mp: 52 },
            }]
        ));
    }
}
