//! The "Target support" key: select the monster or player that the selected player has
//! selected. The switch is `target-support`. See docs/systems/target-support.md.
use super::target::{player_update_target, Target, MAX_TARGET_DISTANCE};
use crate::comp::monster::Monster;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Invisible;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use bevy::prelude::*;
use silkroad_protocol::target_support::TargetSupport;
use silkroad_protocol::world::TargetEntity;

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<TargetSupport>>().add_systems(
        Update,
        follow_selection
            .before(player_update_target)
            .run_if(|config: Res<GameConfig>| config.systems.target_support),
    );
}

/// Turns the request into an ordinary selection, which checks the target again,
/// also whether the asker can see it, and answers with `B045`.
fn follow_selection(
    mut requests: MessageReader<PlayerInputEvent<TargetSupport>>,
    mut selections: MessageWriter<PlayerInputEvent<TargetEntity>>,
    askers: Query<(&Position, &Health), With<Player>>,
    helped: Query<(&Position, &Target), (With<Player>, Without<Invisible>)>,
    targets: Query<(&GameEntity, &Health), Or<(With<Monster>, With<Player>)>>,
    lookup: Res<EntityLookup>,
    sight: super::stealth::Sight,
) {
    for request in requests.read() {
        let Some(other) = lookup.get_entity_for_id(request.input.player).filter(|&other| other != request.player && sight.can_see(request.player, other)) else {
            continue;
        };
        let (Ok((here, health)), Ok((there, target))) = (askers.get(request.player), helped.get(other)) else {
            continue;
        };
        let Ok((chosen, life)) = targets.get(target.entity()) else {
            continue;
        };
        if target.entity() == request.player || !sight.can_see(request.player, target.entity()) {
            continue;
        }
        if health.is_dead() || life.is_dead() || there.gap_to(here) >= MAX_TARGET_DISTANCE {
            continue;
        }
        selections.write(PlayerInputEvent::new(request.player, TargetEntity { unique_id: chosen.unique_id }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_definitions::Region;
    use silkroad_game_base::{Heading, LocalPosition};

    fn at(x: f32) -> Position {
        Position::new(
            LocalPosition(Region::from(25000), cgmath::Vector3::new(x, 0., 100.)).to_global(),
            Heading::from(0u16),
        )
    }

    fn app(on: bool) -> App {
        let mut config = GameConfig::default();
        config.systems.target_support = on;
        let mut app = App::new();
        app.insert_resource(config)
            .init_resource::<EntityLookup>()
            .add_message::<PlayerInputEvent<TargetEntity>>()
            .add_message::<PlayerInputEvent<TargetSupport>>()
            .add_systems(Update, follow_selection.run_if(|config: Res<GameConfig>| config.systems.target_support));
        app
    }

    fn player(app: &mut App, id: u32, x: f32) -> Entity {
        let player = crate::chat::fixture::player(id, &format!("P{id}"));
        let name = player.character.name.clone();
        let entity = app.world_mut().spawn((player, at(x), Health::new(100))).id();
        app.world_mut().resource_mut::<EntityLookup>().add_player(name, entity, id);
        entity
    }

    fn monster(app: &mut App, id: u32) -> Entity {
        app.world_mut()
            .spawn((GameEntity { unique_id: id, ref_id: 1933 }, Monster { target: None, rarity: Default::default() }, Health::new(50)))
            .id()
    }

    fn ask(app: &mut App, from: Entity, about: u32) -> Vec<u32> {
        app.world_mut().write_message(PlayerInputEvent::new(from, TargetSupport { player: about }));
        app.update();
        let mut written = app.world_mut().resource_mut::<Messages<PlayerInputEvent<TargetEntity>>>();
        written.drain().map(|event| event.input.unique_id).collect()
    }

    #[test]
    fn the_monster_of_the_other_player_is_selected() {
        let mut app = app(true);
        let asker = player(&mut app, 1, 100.);
        let friend = player(&mut app, 2, 200.);
        assert!(ask(&mut app, asker, 2).is_empty(), "nothing is selected yet");
        let wolf = monster(&mut app, 9);
        app.world_mut().entity_mut(friend).insert(Target::for_test(wolf));
        assert_eq!(ask(&mut app, asker, 2), [9]);
        assert!(ask(&mut app, asker, 77).is_empty(), "unknown player");
        app.world_mut().entity_mut(asker).insert(Target::for_test(wolf));
        assert!(ask(&mut app, asker, 1).is_empty(), "oneself");
    }

    #[test]
    fn a_player_is_handed_over_unless_hidden_dead_or_the_asker() {
        let mut app = app(true);
        let asker = player(&mut app, 1, 100.);
        let friend = player(&mut app, 2, 200.);
        let victim = player(&mut app, 3, 300.);
        app.world_mut().entity_mut(victim).insert(GameEntity { unique_id: 3, ref_id: 1907 });
        app.world_mut().entity_mut(asker).insert(GameEntity { unique_id: 1, ref_id: 1907 });
        app.world_mut().entity_mut(friend).insert(Target::for_test(victim));
        assert_eq!(ask(&mut app, asker, 2), [3]);
        app.world_mut().entity_mut(victim).insert(Invisible::from_command());
        assert!(ask(&mut app, asker, 2).is_empty(), "hidden");
        app.world_mut().entity_mut(victim).remove::<Invisible>();
        app.world_mut().get_mut::<Health>(victim).unwrap().current_health = 0;
        assert!(ask(&mut app, asker, 2).is_empty(), "dead");
        app.world_mut().entity_mut(friend).insert(Target::for_test(asker));
        assert!(ask(&mut app, asker, 2).is_empty(), "the asker");
    }

    #[test]
    fn distance_death_invisibility_and_the_switch_are_checked() {
        let mut app = app(true);
        let asker = player(&mut app, 1, 100.);
        let friend = player(&mut app, 2, 200.);
        let wolf = monster(&mut app, 9);
        app.world_mut().entity_mut(friend).insert(Target::for_test(wolf));
        app.world_mut().entity_mut(friend).insert(at(700.));
        assert!(ask(&mut app, asker, 2).is_empty(), "too far");
        app.world_mut().entity_mut(friend).insert((at(200.), Invisible::from_command()));
        assert!(ask(&mut app, asker, 2).is_empty(), "invisible");
        app.world_mut().entity_mut(friend).remove::<Invisible>();
        app.world_mut().get_mut::<Health>(wolf).unwrap().current_health = 0;
        assert!(ask(&mut app, asker, 2).is_empty(), "dead monster");
        app.world_mut().get_mut::<Health>(wolf).unwrap().current_health = 1;
        assert_eq!(ask(&mut app, asker, 2), [9]);
        app.world_mut().resource_mut::<GameConfig>().systems.target_support = false;
        assert!(ask(&mut app, asker, 2).is_empty(), "switched off");
    }
}
