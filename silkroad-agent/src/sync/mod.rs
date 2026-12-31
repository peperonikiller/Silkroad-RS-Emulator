use crate::comp::exp::{Experienced, Leveled};
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::player::StatPoints;
use crate::comp::pos::Position;
use crate::comp::{Health, Mana};
pub(crate) use crate::sync::equipment::collect_equipment_changes;
use crate::sync::reset::AppResetExt;
use crate::sync::system::{
    collect_body_states, collect_deaths, collect_gold_changes, collect_mastery_changes,
    collect_movement_speed_change, collect_movement_update, collect_pickup_animation, collect_stat_changes,
    system_collect_level_up,
    system_collect_sp_update,
};
use bevy::prelude::*;
use derive_more::From;
pub(crate) use reset::Reset;
use silkroad_protocol::character::CharacterStatsMessage;
use silkroad_protocol::combat::{PerformActionResponse, LooseDamage, PerformActionUpdate, SkillRelease, ReceiveExperience};
use silkroad_protocol::free_pvp::{CountdownCancel, CountdownStart, FreePvpReply};
use silkroad_protocol::movement::{EntityMovementInterrupt, PlayerMovementResponse};
use silkroad_protocol::skill::LevelUpMasteryResponse;
use silkroad_protocol::world::{
    BerserkLevelUpdate,
    CharacterEquipmentRemove, CharacterEquipmentUpdate, CharacterPointsUpdate, EntityBarsUpdate, EntityUpdateState,
    LevelUpEffect, PlayerPickupAnimation, SingleBuffRemoved, TimedItemBuffAdded, BuffAdded,
};
use skrillax_stream::stream::DynamicPacket;
use std::sync::{mpsc, Mutex};
use system::{collect_movement_starts, collect_movement_transitions};

mod equipment;
#[cfg(test)]
mod registry_tests;
mod reset;
mod system;

pub(crate) use equipment::LastSynchronizedEquipment;
pub(crate) use system::{synchronize_updates, system_collect_bars_update, system_collect_exp_update};

#[cfg(test)]
pub(crate) fn install_movement_sync(app: &mut App) {
    app.add_systems(PostUpdate, (
        collect_movement_transitions, collect_movement_starts, collect_movement_update, synchronize_updates,
    ).chain()).reset::<Position>();
}

/// How a client shows somebody: on the straight way of the last B021, or where they first stood.
#[cfg(test)]
pub(crate) struct Shown {
    way: [cgmath::Vector2<f32>; 2],
    pub(crate) messages: usize,
    /// The furthest that the body on the server was away from this way.
    pub(crate) gap: f32,
}

#[cfg(test)]
impl Shown {
    pub(crate) fn new(at: &Position) -> Self {
        Self { way: [Self::on_map(at); 2], messages: 0, gap: 0. }
    }

    fn on_map(at: &Position) -> cgmath::Vector2<f32> {
        let place = at.position().to_local().1;
        cgmath::Vector2::new(place.x, place.z)
    }

    /// Reads all that the client has been sent. `at` is where the body stands now.
    pub(crate) fn hear(&mut self, client: &skrillax_server::DetachedPeer, uid: u32, at: &Position) {
        use cgmath::{InnerSpace, MetricSpace};
        use silkroad_protocol::movement::{MovementDestination, PlayerMovementResponse};
        let at = Self::on_map(at);
        for step in std::iter::from_fn(|| client.sent()).filter_map(|packet| packet.into_packet::<PlayerMovementResponse>().ok()) {
            if step.player_id != uid {
                continue;
            }
            self.messages += 1;
            if let MovementDestination::Location { x, z, .. } = step.destination {
                self.way = [at, cgmath::Vector2::new(x as f32, z as f32)];
            }
        }
        let [from, to] = self.way;
        let way = to - from;
        let along = if way.magnitude2() < 0.01 { 0. } else { ((at - from).dot(way) / way.magnitude2()).clamp(0., 1.) };
        self.gap = self.gap.max(at.distance(from + way * along));
    }
}

/// The player walks for two seconds and stands for one. How the own client then shows somebody who
/// follows, through the same systems as on the running server.
#[cfg(test)]
pub(crate) fn follower_steps(
    app: &mut App, leader: Entity, client: &skrillax_server::DetachedPeer, follower: u32,
) -> Shown {
    use crate::agent::component::AgentGoalReachedEvent;
    use crate::agent::{goal::apply_goal, state::{run_transitions, StateTransitionEvent}, system::movement};
    use crate::game::{player_activity::{update_player_activity, PlayerActivity}, visibility::visibility_update};
    use silkroad_navmesh::{dungeon::DungeonMesh, GlobalNavmesh};
    let mut mesh = GlobalNavmesh::default();
    mesh.insert_dungeon(silkroad_definitions::Region::new(32771), DungeonMesh::flat(&[([-3000., -3000.], [3000., 3000.], 0.)], &[]));
    app.insert_resource(crate::ext::Navmesh::from(mesh))
        .init_resource::<Time>()
        .init_resource::<PlayerActivity>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<crate::ext::ActionIdCounter>()
        .add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_message::<crate::input::PlayerInputEvent<silkroad_protocol::combat::PerformAction>>()
        .add_systems(bevy::prelude::Update, (
            update_player_activity, visibility_update, apply_goal, run_transitions, movement,
        ).chain());
    #[cfg(feature = "riding-horses")]
    app.init_resource::<crate::game::mounts::Rides>();
    app.world_mut().resource_mut::<crate::config::GameConfig>().max_follow_distance = 300.;
    install_movement_sync(app);
    app.world_mut().entity_mut(leader).insert(crate::comp::visibility::Visibility::with_radius(500.));
    let world = app.world_mut();
    let body = world.query::<(Entity, &crate::comp::GameEntity)>().iter(world).find(|(_, body)| body.unique_id == follower).unwrap().0;
    let mut shown = Shown::new(world.get(body).unwrap());
    for tick in 0..60 {
        if tick < 40 {
            let mut leader = app.world_mut().entity_mut(leader);
            let here = *leader.get::<Position>().unwrap();
            let there = silkroad_game_base::GlobalPosition(here.position().0 + cgmath::Vector3::new(2.5, 0., 0.));
            leader.insert(here.beside(there, here.rotation()));
        }
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(50));
        app.update();
        shown.hear(client, follower, app.world().get(body).unwrap());
    }
    shown
}

#[cfg(test)]
pub(crate) fn install_bar_sync(app: &mut App) {
    app.add_systems(PostUpdate, (system_collect_bars_update, synchronize_updates).chain())
        .reset::<Health>()
        .reset::<Mana>();
}

#[cfg_attr(test, derive(Debug))]
pub(crate) struct Update {
    source: Entity,
    change_self: Option<SelfUpdate>,
    change_others: Option<OtherUpdate>,
}

impl Update {
    pub(crate) fn self_update<T: Into<SelfUpdate>>(entity: Entity, update: T) -> Self {
        Update {
            source: entity,
            change_self: Some(update.into()),
            change_others: None,
        }
    }

    pub(crate) fn others_update<T: Into<OtherUpdate>>(entity: Entity, update: T) -> Self {
        Update {
            source: entity,
            change_self: None,
            change_others: Some(update.into()),
        }
    }

    pub(crate) fn update_all<T: Into<SelfUpdate> + Into<OtherUpdate> + Clone>(entity: Entity, update: T) -> Self {
        Update {
            source: entity,
            change_self: Some(update.clone().into()),
            change_others: Some(update.into()),
        }
    }
}

#[derive(From, Debug)]
pub(crate) enum SelfUpdate {
    PersonalStatus(silkroad_protocol::world::PersonalStatus),
    EntityBarsUpdate(EntityBarsUpdate),
    CharacterPointsUpdate(CharacterPointsUpdate),
    CharacterEquipmentUpdate(CharacterEquipmentUpdate),
    CharacterEquipmentRemove(CharacterEquipmentRemove),
    ReceiveExperience(ReceiveExperience),
    LevelUpEffect(LevelUpEffect),
    CharacterStatsMessage(CharacterStatsMessage),
    EntityMovementInterrupt(EntityMovementInterrupt),
    PlayerMovementResponse(PlayerMovementResponse),
    EntityUpdateState(EntityUpdateState),
    BerserkLevelUpdate(BerserkLevelUpdate),
    PlayerPickupAnimation(PlayerPickupAnimation),
    LevelUpMasteryResponse(LevelUpMasteryResponse),
    PerformActionUpdate(PerformActionUpdate),
    SkillRelease(SkillRelease),
    LooseDamage(LooseDamage),
    PerformActionResponse(PerformActionResponse),
    ChangeSpeed(silkroad_protocol::movement::ChangeSpeed),
    BuffAdded(BuffAdded),
    SingleBuffRemoved(SingleBuffRemoved),
    LookChanged(silkroad_protocol::world::LookChanged),
    FormTaken(silkroad_protocol::dungeon::FormTaken),
    FreePvpReply(FreePvpReply),
    CountdownStart(CountdownStart),
    CountdownCancel(CountdownCancel),
}

impl Into<DynamicPacket> for SelfUpdate {
    fn into(self) -> DynamicPacket {
        match self {
            SelfUpdate::PersonalStatus(p) => p.into(),
            SelfUpdate::EntityBarsUpdate(p) => p.into(),
            SelfUpdate::CharacterPointsUpdate(p) => p.into(),
            SelfUpdate::CharacterEquipmentUpdate(p) => p.into(),
            SelfUpdate::CharacterEquipmentRemove(p) => p.into(),
            SelfUpdate::ReceiveExperience(p) => p.into(),
            SelfUpdate::LevelUpEffect(p) => p.into(),
            SelfUpdate::CharacterStatsMessage(p) => p.into(),
            SelfUpdate::EntityMovementInterrupt(p) => p.into(),
            SelfUpdate::PlayerMovementResponse(p) => p.into(),
            SelfUpdate::EntityUpdateState(p) => p.into(),
            SelfUpdate::BerserkLevelUpdate(p) => p.into(),
            SelfUpdate::PlayerPickupAnimation(p) => p.into(),
            SelfUpdate::LevelUpMasteryResponse(p) => p.into(),
            SelfUpdate::PerformActionUpdate(p) => p.into(),
            SelfUpdate::SkillRelease(p) => p.into(),
            SelfUpdate::LooseDamage(p) => p.into(),
            SelfUpdate::PerformActionResponse(p) => p.into(),
            SelfUpdate::ChangeSpeed(p) => p.into(),
            SelfUpdate::BuffAdded(p) => p.into(),
            SelfUpdate::SingleBuffRemoved(p) => p.into(),
            SelfUpdate::LookChanged(p) => p.into(),
            SelfUpdate::FormTaken(p) => p.into(),
            SelfUpdate::FreePvpReply(p) => p.into(),
            SelfUpdate::CountdownStart(p) => p.into(),
            SelfUpdate::CountdownCancel(p) => p.into(),
        }
    }
}

#[derive(From, Clone, Debug)]
pub(crate) enum OtherUpdate {
    MedicineSeen(silkroad_protocol::announcements::MedicineSeen),
    MonsterCaptured(silkroad_protocol::announcements::MonsterCaptured),
    EntityBarsUpdate(EntityBarsUpdate),
    CharacterEquipmentUpdate(CharacterEquipmentUpdate),
    CharacterEquipmentRemove(CharacterEquipmentRemove),
    LevelUpEffect(LevelUpEffect),
    EntityMovementInterrupt(EntityMovementInterrupt),
    PlayerMovementResponse(PlayerMovementResponse),
    EntityUpdateState(EntityUpdateState),
    BerserkLevelUpdate(BerserkLevelUpdate),
    PlayerPickupAnimation(PlayerPickupAnimation),
    PerformActionUpdate(PerformActionUpdate),
    SkillRelease(SkillRelease),
    LooseDamage(LooseDamage),
    ChangeSpeed(silkroad_protocol::movement::ChangeSpeed),
    BuffAdded(BuffAdded),
    SingleBuffRemoved(SingleBuffRemoved),
    LookChanged(silkroad_protocol::world::LookChanged),
    FreePvpReply(FreePvpReply),
    CountdownStart(CountdownStart),
    CountdownCancel(CountdownCancel),
}

impl Into<DynamicPacket> for OtherUpdate {
    fn into(self) -> DynamicPacket {
        match self {
            OtherUpdate::MedicineSeen(p) => p.into(),
            OtherUpdate::MonsterCaptured(p) => p.into(),
            OtherUpdate::EntityBarsUpdate(p) => p.into(),
            OtherUpdate::CharacterEquipmentUpdate(p) => p.into(),
            OtherUpdate::CharacterEquipmentRemove(p) => p.into(),
            OtherUpdate::LevelUpEffect(p) => p.into(),
            OtherUpdate::EntityMovementInterrupt(p) => p.into(),
            OtherUpdate::PlayerMovementResponse(p) => p.into(),
            OtherUpdate::EntityUpdateState(p) => p.into(),
            OtherUpdate::BerserkLevelUpdate(p) => p.into(),
            OtherUpdate::PlayerPickupAnimation(p) => p.into(),
            OtherUpdate::PerformActionUpdate(p) => p.into(),
            OtherUpdate::SkillRelease(p) => p.into(),
            OtherUpdate::LooseDamage(p) => p.into(),
            OtherUpdate::ChangeSpeed(p) => p.into(),
            OtherUpdate::BuffAdded(p) => p.into(),
            OtherUpdate::SingleBuffRemoved(p) => p.into(),
            OtherUpdate::LookChanged(p) => p.into(),
            OtherUpdate::FreePvpReply(p) => p.into(),
            OtherUpdate::CountdownStart(p) => p.into(),
            OtherUpdate::CountdownCancel(p) => p.into(),
        }
    }
}

// B0BD has one encoder, and that is the one of `BuffAdded`.
impl From<TimedItemBuffAdded> for SelfUpdate {
    fn from(buff: TimedItemBuffAdded) -> Self {
        BuffAdded::from(buff).into()
    }
}

impl From<TimedItemBuffAdded> for OtherUpdate {
    fn from(buff: TimedItemBuffAdded) -> Self {
        BuffAdded::from(buff).into()
    }
}

#[derive(SystemSet, Hash, Eq, PartialEq, Debug, Copy, Clone)]
pub(crate) enum SynchronizationStage {
    Collection,
    Distribution,
}

#[derive(Resource)]
pub(crate) struct SynchronizationCollector {
    receiver: Mutex<mpsc::Receiver<Update>>,
    sender: mpsc::Sender<Update>,
}

impl SynchronizationCollector {
    pub(crate) fn send_update(&self, update: Update) {
        self.sender.send(update).expect("The receiver should still be alive.");
    }

    pub(crate) fn collect_updates(&mut self) -> Vec<Update> {
        self.receiver
            .lock()
            .expect("Should not be poisoned")
            .try_iter()
            .collect::<Vec<_>>()
    }
}

impl Default for SynchronizationCollector {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        SynchronizationCollector {
            receiver: Mutex::new(receiver),
            sender,
        }
    }
}

pub(crate) struct SynchronizationPlugin;

impl Plugin for SynchronizationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SynchronizationCollector>()
            .configure_sets(
                PostUpdate,
                SynchronizationStage::Distribution.after(SynchronizationStage::Collection),
            )
            .add_systems(
                PostUpdate,
                (
                    system_collect_bars_update,
                    system_collect_sp_update,
                    system_collect_exp_update,
                    system_collect_level_up,
                    (
                        collect_movement_transitions,
                        collect_movement_speed_change,
                        collect_movement_starts,
                        collect_movement_update,
                    )
                        .chain(),
                    collect_pickup_animation,
                    collect_deaths,
                    collect_body_states,
                    collect_stat_changes,
                    collect_gold_changes,
                    collect_mastery_changes,
                    collect_equipment_changes,
                )
                    .in_set(SynchronizationStage::Collection),
            )
            .add_systems(
                PostUpdate,
                synchronize_updates.in_set(SynchronizationStage::Distribution),
            )
            .reset::<Position>()
            .reset::<Health>()
            .reset::<Mana>()
            .reset::<Experienced>()
            .reset::<StatPoints>()
            .reset::<Leveled>()
            .reset::<MasteryKnowledge>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::state::Idle;
    use crate::comp::{pos::Position, GameEntity};

    #[cfg(feature = "riding-horses")]
    #[test]
    fn mounted_turn_addresses_the_vehicle_for_rider_and_observers() {
        use crate::game::mounts::Rides;
        use silkroad_protocol::movement::MovementDestination;
        let mut app = App::new();
        app.init_resource::<SynchronizationCollector>().init_resource::<Rides>()
            .add_systems(bevy::prelude::Update, collect_movement_update);
        let place = silkroad_game_base::GlobalLocation::from_ingame_location(6450., 959.).with_y(0.);
        let mut pos = Position::new(place, silkroad_game_base::Heading(0.));
        pos.rotate(silkroad_game_base::Heading::from(0x4000u16));
        let owner = app.world_mut().spawn((GameEntity { ref_id: 1907, unique_id: 1 }, pos, Idle)).id();
        app.world_mut().resource_mut::<Rides>().mount_for_test(owner, 50.);
        app.update();
        let updates = app.world_mut().resource_mut::<SynchronizationCollector>().collect_updates();
        assert_eq!(updates.len(), 1);
        let check = |p: &PlayerMovementResponse| p.player_id == 900
            && matches!(p.destination, MovementDestination::Direction { moving: false, heading: 0x4000 });
        assert!(matches!(&updates[0].change_self, Some(SelfUpdate::PlayerMovementResponse(p)) if check(p)));
        assert!(matches!(&updates[0].change_others, Some(OtherUpdate::PlayerMovementResponse(p)) if check(p)));
    }

    #[cfg(feature = "riding-horses")]
    #[test]
    fn transport_correction_stops_the_vehicle_for_rider_and_observers() {
        use crate::game::mounts::Rides;
        let mut app = App::new();
        app.init_resource::<SynchronizationCollector>().init_resource::<Rides>()
            .add_systems(bevy::prelude::Update, collect_movement_update);
        let place = silkroad_game_base::GlobalLocation::from_ingame_location(6450., 959.).with_y(0.);
        let mut pos = Position::new(place, silkroad_game_base::Heading(0.));
        pos.move_to(place);
        let owner = app.world_mut().spawn((GameEntity { ref_id: 1907, unique_id: 1 }, pos, Idle)).id();
        app.world_mut().resource_mut::<Rides>().mount_transport_for_test(owner);
        app.update();
        let updates = app.world_mut().resource_mut::<SynchronizationCollector>().collect_updates();
        assert_eq!(updates.len(), 1);
        assert!(matches!(&updates[0].change_self, Some(SelfUpdate::EntityMovementInterrupt(p)) if p.entity_id == 900));
        assert!(matches!(&updates[0].change_others, Some(OtherUpdate::EntityMovementInterrupt(p)) if p.entity_id == 900));
    }

    /// B023 puts the own character down even inside a wall. See `docs/systems/walls-outdoors.md`.
    #[test]
    fn at_a_wall_only_the_others_get_the_place() {
        for wall in [true, false] {
            let mut app = App::new();
            app.init_resource::<SynchronizationCollector>().add_systems(bevy::prelude::Update, collect_movement_update);
            let place = silkroad_game_base::GlobalLocation::from_ingame_location(6535., 983.).with_y(0.);
            let mut pos = Position::new(place, silkroad_game_base::Heading(0.));
            if wall { pos.stop_at_wall() } else { pos.move_to(place) }
            app.world_mut().spawn((GameEntity { ref_id: 1907, unique_id: 1 }, pos, Idle));
            app.update();
            let updates = app.world_mut().resource_mut::<SynchronizationCollector>().collect_updates();
            assert_eq!(updates.len(), 1);
            assert!(updates[0].change_others.is_some());
            assert_eq!(updates[0].change_self.is_none(), wall);
        }
    }
}
