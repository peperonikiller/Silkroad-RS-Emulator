use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::damage::DamageReceiver;
use crate::comp::monster::{Monster, MonsterAiBundle, MonsterBundle, RandomStroll, SpawnedBy};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use crate::event::SpawnMonster;
use crate::ext::{EntityIdPool, Navmesh};
use crate::game::unique::UniqueSummonState;
use crate::world::WorldData;
use bevy::prelude::*;
use rand::{rng, RngExt};
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_game_base::Heading;
use tracing::debug;

pub(crate) fn do_spawn_mobs(
    mut reader: MessageReader<SpawnMonster>,
    mut cmd: Commands,
    mesh: Res<Navmesh>,
    settings: Res<crate::config::GameConfig>,
    mut id_pool: ResMut<EntityIdPool>,
) {
    let mut rng = rng();
    let characters = WorldData::characters();
    for event in reader.read() {
        if settings.disabled_regions.contains(&event.location.to_local().0.id()) {
            continue;
        }
        let character_def = characters
            .find_id(event.ref_id)
            .expect("Should have character definition for monster spawn.");
        let rat = is_rusty_rat(event.ref_id, &character_def.common.id);
        if rat && !matches!(event.spawner, Some(SpawnedBy::Test(_))) {
            continue;
        }
        let unique_id = id_pool.request_id().unwrap();
        let near = event.beside.map(|near| near.position());
        let height = match near {
            Some(near) if matches!(event.spawner, Some(SpawnedBy::Ambush { .. })) => {
                mesh.raider_walk(near, event.location, |_| true)
            },
            Some(near) if near.region().is_dungeon() => mesh.footing(near, event.location),
            _ => mesh.height_for(event.location),
        };
        let height = height.unwrap_or_else(|| near.map_or(0.0, |near| near.0.y));
        let position = event.location.with_y(height);

        if character_def.rarity == EntityRarityType::Unique {
            debug!("Spawning {} at {}", character_def.common.id, position);
        }

        let effective_rarity = event.rarity.unwrap_or(character_def.rarity);
        let mut spawning = cmd.spawn(MonsterBundle {
            monster: Monster {
                target: None,
                rarity: effective_rarity,
            },
            health: if event.ref_id == super::events::seasonal::SNOW {
                Health::new(super::events::seasonal::SNOW_HP)
            } else if effective_rarity.is_party() || matches!(event.spawner, Some(SpawnedBy::Scroll)) {
                crate::world::spawning::monster_health(character_def.hp, effective_rarity)
            } else {
                Health::new(super::quest_places::health(event.ref_id, character_def.hp))
            },
            position: {
                let heading = Heading(rng.random_range(0.0..360.0));
                event.beside.map_or(Position::new(position, heading), |near| near.beside(position, heading))
            },
            entity: GameEntity {
                unique_id,
                ref_id: event.ref_id,
            },
            visibility: Visibility::with_radius(500.),
            spawner: event.spawner.unwrap_or(SpawnedBy::None),
            navigation: Agent::from_character_data(character_def),
            state_queue: AgentStateQueue::default(),
            movement_state: MovementState::default_monster(),
            damage_receiver: DamageReceiver::default(),
            status: ActiveStatusEffects::default(),
        });

        let mut stroll = RandomStroll::new(position.to_location(), 300., 10..60);
        // Without its floor a monster in a dungeon would not find the way home.
        stroll.home_floor = Some(position.0.y).filter(|_| position.region().is_dungeon());
        let mut goal = GoalTracker::default();
        if let Some(SpawnedBy::Ambush { owner, cart, target }) = event.spawner {
            goal.switch_goal(crate::agent::goal::AgentGoal::attacking(target));
            // The shipment's visibility and lifetime govern pursuit, not a fixed clock.
            spawning.insert(super::companions::ambush::Raider { owner, cart });
        }
        if let Some(SpawnedBy::Scroll) = event.spawner {
            spawning.insert(crate::comp::Despawn::from(super::summon_scroll::STAYS));
        }
        if rat {
            spawning.insert(RatCombo::default());
        }
        spawning.insert(MonsterAiBundle { stroll, goal });
        if effective_rarity.kind() == EntityRarityType::Unique {
            spawning.insert(UniqueSummonState::default());
        }
    }
}

pub(crate) fn is_rusty_rat(id: u32, code: &str) -> bool {
    id == 60001 && code == "MOB_RUSTY_RAT"
}

/// Each GM test rat cycles hook, overhead and lunge independently.
/// Pursuit and cancelled windups must not advance the combo.
#[derive(Component, Default)]
pub(crate) struct RatCombo(usize);

impl RatCombo {
    const IDS: [u32; 3] = [60101, 60102, 60103];

    pub(crate) fn next(&self) -> u32 {
        Self::IDS[self.0]
    }

    pub(crate) fn executed(&mut self, id: u32) {
        if id == self.next() {
            self.0 = (self.0 + 1) % Self::IDS.len();
        }
    }
}

#[test]
fn rusty_rat_is_a_separate_unrewarded_gm_test_with_a_per_actor_combo() {
    assert!(is_rusty_rat(60001, "MOB_RUSTY_RAT"));
    assert!(!is_rusty_rat(1933, "MOB_RUSTY_RAT"));
    assert!(!is_rusty_rat(60001, "MOB_CH_MANGNYANG"));
    assert!(!SpawnedBy::pays(Some(&SpawnedBy::Test(Entity::PLACEHOLDER))));
    assert!(SpawnedBy::pays(Some(&SpawnedBy::Player(Entity::PLACEHOLDER))));
    let mut rat = RatCombo::default();
    let other = RatCombo::default();
    for id in [60101, 60102, 60103, 60101] {
        assert_eq!(rat.next(), id);
        rat.executed(160);
        assert_eq!(rat.next(), id);
        rat.executed(id);
        assert_eq!(other.next(), 60101);
    }
}
