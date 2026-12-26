//! Count down before submitting the outfit move. Re-enter town only after the write succeeds.
use super::{side_of, Career, GameConfig, Player, PlayerInventory, Visibility};
use crate::agent::{
    goal::GoalTracker,
    state::{AgentStateQueue, Moving},
};
use crate::comp::{net::Client, pos::Position, GameEntity, Health};
use crate::ext::Navmesh;
use crate::game::recovery::{self, Recovery};
use crate::input::PlayerInputEvent;
use crate::sync::{SynchronizationCollector, Update as Sync};
use crate::world::{monster_data::town_name, WorldData};
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::free_pvp::CountdownStart;
use silkroad_protocol::inventory::{
    InventoryOperation, InventoryOperationError, InventoryOperationRequest, InventoryOperationResult,
};
use std::time::Duration;

const SECONDS: u8 = 10;

#[derive(Component)]
pub(crate) struct ChangingOutfit {
    wearing: bool,
    due: Option<Duration>,
    // None marks the successful checkout, which alone can refresh the alias.
    request: Option<InventoryOperationRequest>,
    ready: bool,
}

impl ChangingOutfit {
    pub(crate) fn waiting(mut self, request: InventoryOperationRequest) -> Self {
        self.request = Some(request);
        self
    }

    pub(super) fn completed(&self, entity: Entity) -> Option<PlayerInputEvent<InventoryOperation>> {
        if !self.ready {
            return None;
        }
        Some(PlayerInputEvent::new(
            entity,
            InventoryOperation { data: self.request? },
        ))
    }

    pub(crate) fn between(old: &PlayerInventory, new: &PlayerInventory) -> Option<Self> {
        let next = side_of(new);
        (side_of(old) != next).then_some(Self {
            wearing: next.is_some(),
            due: None,
            request: None,
            ready: false,
        })
    }
}

fn portal(place: &Position, mesh: &Navmesh) -> Option<Position> {
    let town = town_name(place.location().region())?;
    WorldData::teleports()
        .values()
        .filter(|gate| {
            gate.active && (gate.respawn_point || gate.code == "GATE_TD") && town_name(gate.spawn_region) == Some(town)
        })
        .filter_map(|gate| Some((gate.ref_id, recovery::gate_position(gate.ref_id, mesh)?)))
        .min_by(|(a, left), (b, right)| {
            place
                .distance_to(left)
                .total_cmp(&place.distance_to(right))
                .then(a.cmp(b))
        })
        .map(|(_, pos)| pos)
}

pub(super) fn advance(
    mut players: Query<(
        Entity,
        &mut ChangingOutfit,
        &mut PlayerInventory,
        &GameEntity,
        &Client,
        &mut Player,
        &Health,
        &Position,
        &mut Visibility,
        &mut GoalTracker,
        &mut AgentStateQueue,
        Option<&mut Career>,
        Has<Recovery>,
    )>,
    settings: Res<GameConfig>,
    mesh: Option<Res<Navmesh>>,
    time: Res<Time<Real>>,
    collector: Res<SynchronizationCollector>,
    mut commands: Commands,
) {
    for (
        entity,
        mut change,
        mut bag,
        id,
        client,
        mut player,
        hp,
        place,
        mut view,
        mut goals,
        mut queue,
        career,
        loading,
    ) in &mut players
    {
        let now = time.elapsed();
        let timer = |seconds| CountdownStart::job_outfit(id.unique_id, change.wearing, seconds);
        if !settings.systems.jobs
            || loading
            || player.character.state != SpawningState::Finished
            || hp.is_dead()
            || career.is_none()
        {
            if change.request.is_some() {
                bag.quest_pending = false;
                client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy));
            }
            if change.due.is_some() && !loading {
                collector.send_update(Sync::update_all(entity, timer(0)));
            }
            commands.entity(entity).try_remove::<ChangingOutfit>();
            continue;
        }
        if change.request.is_some() {
            if let Some(due) = change.due {
                change.ready = now >= due;
            } else {
                goals.reset();
                queue.clear();
                commands.entity(entity).try_remove::<Moving>();
                collector.send_update(Sync::update_all(entity, timer(SECONDS)));
                change.due = Some(now + Duration::from_secs(SECONDS.into()));
            }
            continue;
        }
        if !change.wearing {
            career.unwrap().undressed = Some(now);
        }
        commands.entity(entity).try_remove::<ChangingOutfit>();
        // The new spawn includes the job block and the actual inventory. Keep
        // HP, saved return point and wallet intact, even on a custom map.
        let destination = mesh.as_deref().and_then(|nav| portal(place, nav)).unwrap_or(*place);
        recovery::start_scroll_teleport(
            entity,
            client,
            &mut player,
            &mut view,
            &mut goals,
            &mut queue,
            destination,
            settings.client_timeout.into(),
            now,
            &mut commands,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::companions::tests::{main_bag, place};
    use crate::game::jobs::tests::{career, outfit};
    use silkroad_protocol::world::WorldReset;
    use skrillax_server::Connection;

    #[test]
    fn only_a_changed_job_slot_counts_down_then_resets_once() {
        for kind in [2, 3, 7] {
            for wearing in [true, false] {
                let dressed = main_bag(&[(8, outfit(kind))]);
                let ordinary = main_bag(&[(17, outfit(kind))]);
                assert!(ChangingOutfit::between(&dressed, &dressed).is_none());
                assert!(ChangingOutfit::between(&ordinary, &ordinary).is_none());
                let change = if wearing {
                    ChangingOutfit::between(&ordinary, &dressed)
                } else {
                    ChangingOutfit::between(&dressed, &ordinary)
                }
                .unwrap();
                let mut app = App::new();
                app.init_resource::<Time<Real>>()
                    .init_resource::<SynchronizationCollector>()
                    .add_systems(Update, advance)
                    .add_systems(PostUpdate, crate::sync::synchronize_updates);
                let mut config = GameConfig::default();
                config.systems.jobs = true;
                app.insert_resource(config);
                let (sender, peer) = Connection::detached();
                let mut player = Player::for_test("Real");
                player.character.state = SpawningState::Finished;
                let actor = app
                    .world_mut()
                    .spawn((
                        Client(sender),
                        player,
                        GameEntity {
                            unique_id: 101,
                            ref_id: 1907,
                        },
                        Health::new(123),
                        place(900.0),
                        Visibility::with_radius(500.),
                        GoalTracker::default(),
                        AgentStateQueue::default(),
                        career(Some("Alias")),
                        if wearing { ordinary } else { dressed },
                        change.waiting(InventoryOperationRequest::Move {
                            source: if wearing { 17 } else { 8 },
                            target: if wearing { 8 } else { 17 },
                            amount: 1,
                        }),
                    ))
                    .id();
                app.update();
                assert_eq!(
                    peer.sent().unwrap().as_packet::<CountdownStart>(),
                    Some(&CountdownStart::job_outfit(101, wearing, 10))
                );
                assert!(app.world().get::<Career>(actor).unwrap().undressed.is_none());
                app.world_mut()
                    .resource_mut::<Time<Real>>()
                    .advance_by(Duration::from_millis(9999));
                app.update();
                assert!(peer.sent().is_none());
                assert!(app.world().get::<Recovery>(actor).is_none());
                assert!(app
                    .world()
                    .get::<ChangingOutfit>(actor)
                    .unwrap()
                    .completed(actor)
                    .is_none());
                assert_eq!(
                    side_of(app.world().get::<PlayerInventory>(actor).unwrap()).is_some(),
                    !wearing
                );
                app.world_mut()
                    .resource_mut::<Time<Real>>()
                    .advance_by(Duration::from_millis(1));
                app.update();
                assert!(app
                    .world()
                    .get::<ChangingOutfit>(actor)
                    .unwrap()
                    .completed(actor)
                    .is_some());
                assert!(peer.sent().is_none());
                assert_eq!(
                    side_of(app.world().get::<PlayerInventory>(actor).unwrap()).is_some(),
                    !wearing
                );
                // Simulate the saved checkout, which can finish after the timer.
                let next = main_bag(&[(if wearing { 8 } else { 17 }, outfit(kind))]);
                let committed =
                    ChangingOutfit::between(app.world().get::<PlayerInventory>(actor).unwrap(), &next).unwrap();
                app.world_mut().entity_mut(actor).insert((next, committed));
                app.update();
                assert_eq!(app.world().get::<Career>(actor).unwrap().undressed.is_some(), !wearing);
                assert!(peer.sent().unwrap().as_packet::<WorldReset>().is_some());
                assert!(app.world().get::<Recovery>(actor).is_some());
                assert!(app.world().get::<ChangingOutfit>(actor).is_none());
                assert_eq!(app.world().get::<Health>(actor).unwrap().current_health, 123);
                app.update();
                assert!(peer.sent().is_none());
            }
        }
    }

    #[test]
    #[ignore = "requires official media and map data"]
    fn outfit_uses_current_town_portal_not_saved_return_point() {
        use silkroad_game_base::{Heading, LocalPosition};
        let open =
            |key| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(key).unwrap(), "169841").unwrap();
        WorldData::load_data_from(&open("SILKROAD_MEDIA_PK2")).unwrap();
        let data = open("SILKROAD_DATA_PK2");
        let mesh = Navmesh::from(
            silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |r| town_name(r).is_some()).unwrap(),
        );
        for (region, id) in [
            (24999u16, 1u16),
            (26265, 2),
            (23431, 5),
            (24758, 8),
            (26958, 20),
            (27243, 25),
            (23088, 175),
            (23603, 176),
            (22618, 238),
        ] {
            let here = Position::new(
                LocalPosition(region.into(), cgmath::Vector3::new(700., 0., 800.)).to_global(),
                Heading(0.),
            );
            let exit = portal(&here, &mesh).expect("missing town portal");
            let wanted = recovery::gate_position(id, &mesh).unwrap();
            assert_eq!(exit.distance_to(&wanted), 0., "region {region}");
        }
    }
}
