use super::super::fixture::received;
use super::*;
use crate::comp::GameEntity;
use crate::input::PlayerInputEvent;
use silkroad_agent_persistence::GamePermissions;
use silkroad_navmesh::dungeon::DungeonMesh;
use silkroad_navmesh::GlobalNavmesh;
use silkroad_protocol::gm::{GmResponseResult, GmSuccessResult};
use silkroad_protocol::world::WorldReset;
use skrillax_server::DetachedPeer;

const FIELD: u16 = 25000;
const CLOSED: u16 = 25001;

struct Game {
    app: App,
    ids: u32,
}

impl Game {
    fn new() -> Self {
        let mut app = App::new();
        let mut settings = GameConfig::default();
        settings.disabled_regions = [CLOSED].into_iter().collect();
        let mut mesh = GlobalNavmesh::default();
        for region in [FIELD, CLOSED] {
            // One flat floor stands for the ground of a field.
            mesh.insert_dungeon(region.into(), DungeonMesh::flat(&[([0., 0.], [1920., 1920.], 10.)], &[]));
        }
        app.init_resource::<Time>()
            .init_resource::<Time<Real>>()
            .init_resource::<EntityLookup>()
            .init_resource::<Directory>()
            .init_resource::<Exchanges>()
            .insert_resource(settings)
            .insert_resource(Navmesh::from(mesh))
            .add_message::<PlayerInputEvent<GmCommand>>()
            .add_message::<Order>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<crate::game::drop::SpawnDrop>()
            .add_message::<crate::event::SpawnMonster>()
            .add_plugins(crate::cmd::history::test_journal)
            .add_systems(Update, (super::super::system::handle_gm_commands, carry_out).chain());
        Self { app, ids: 0 }
    }

    fn join(&mut self, name: &str, at: Position) -> (Entity, DetachedPeer) {
        self.ids += 1;
        let (entity, peer) = super::super::fixture::join(&mut self.app, self.ids, name);
        self.app.world_mut().entity_mut(entity).insert((
            GameEntity { unique_id: self.ids, ref_id: 1907 },
            (at, Health::new(100), Leveled::new(20, 20), PlayerInventory::for_test(20)),
            (Visibility::with_radius(500.), GoalTracker::default(), AgentStateQueue::default()),
        ));
        self.app.world_mut().resource_mut::<EntityLookup>().add_player(name.into(), entity, self.ids);
        (entity, peer)
    }

    fn staff(&mut self, grants: &[i16]) -> (Entity, DetachedPeer) {
        let (entity, peer) = self.join("Staff", field(100., 100.));
        let permissions = GamePermissions::game_master_for_tests(grants);
        self.app.world_mut().get_mut::<Player>(entity).unwrap().user.permissions = permissions;
        (entity, peer)
    }

    fn give(&mut self, staff: Entity, command: GmCommand) {
        self.app.world_mut().write_message(PlayerInputEvent::new(staff, command));
        self.app.update();
    }

    fn travels(&self, player: Entity) -> bool {
        self.app.world().get::<Recovery>(player).is_some()
    }

    fn disconnected(&mut self) -> Vec<Entity> {
        self.app.world_mut().resource_mut::<Messages<ClientDisconnectedEvent>>().drain().map(|event| event.0).collect()
    }
}

fn field(x: f32, z: f32) -> Position {
    Position::new(LocalPosition(FIELD.into(), Vector3::new(x, 10., z)).to_global(), Heading::from(0u16))
}

fn at(region: u16) -> GmPlace {
    GmPlace { region, x: 300., y: 10., z: 300., world: 1 }
}

fn answers(peer: &DetachedPeer) -> Vec<String> {
    let text = |answer: GmResponse| match answer.result {
        GmResponseResult::Success(GmSuccessResult::Message(text)) => text,
        other => panic!("{other:?}"),
    };
    received::<GmResponse>(peer).into_iter().map(text).collect()
}

const ALL: [i16; 7] = [3, 5, 13, 16, 17, 18, 31];

#[test]
fn nobody_does_anything_without_the_grant() {
    let mut game = Game::new();
    let (staff, screen) = game.staff(&[1, 8]);
    let (player, player_screen) = game.join("Player", field(500., 500.));
    let name = || "Player".to_string();
    for command in [
        GmCommand::ToTown { name: name() },
        GmCommand::Stat { name: name() },
        GmCommand::Kick { name: name() },
        GmCommand::MoveTo { place: at(FIELD) },
        GmCommand::Summon { name: name(), place: None },
    ] {
        game.give(staff, command.clone());
        // Nor does a player with a changed client.
        game.give(player, command);
        assert!(!game.travels(player) && !game.travels(staff) && game.disconnected().is_empty());
    }
    let refused = |screen| answers(screen).iter().filter(|text| text.contains("not authorized")).count();
    assert_eq!((refused(&screen), refused(&player_screen)), (5, 5));
}

#[test]
fn a_player_comes_to_the_staff_member_once() {
    let mut game = Game::new();
    let (staff, screen) = game.staff(&ALL);
    let (player, player_screen) = game.join("Player", field(500., 500.));
    game.give(staff, GmCommand::Summon { name: "Player".into(), place: None });
    assert!(game.travels(player) && !game.travels(staff));
    assert_eq!(received::<WorldReset>(&player_screen).len(), 1);
    game.give(staff, GmCommand::Summon { name: "Player".into(), place: None });
    assert!(received::<WorldReset>(&player_screen).is_empty());
    game.give(staff, GmCommand::Summon { name: "Nobody".into(), place: None });
    assert_eq!(answers(&screen), ["Moving 1 of 1.", "Player is on a loading screen.", "Nobody is not online."]);
}

#[test]
fn who_is_dead_or_in_an_arena_stays() {
    let mut game = Game::new();
    let (staff, screen) = game.staff(&ALL);
    let (dead, _a) = game.join("Dead", field(500., 500.));
    let (fighter, _b) = game.join("Fighter", field(500., 500.));
    game.app.world_mut().get_mut::<Health>(dead).unwrap().current_health = 0;
    game.app.world_mut().entity_mut(fighter).insert(Contestant::for_test(field(0., 0.)));
    for name in ["Dead", "Fighter"] {
        game.give(staff, GmCommand::Summon { name: name.into(), place: None });
    }
    assert!(!game.travels(dead) && !game.travels(fighter));
    assert_eq!(answers(&screen), ["Dead is dead.", "Fighter is in an arena."]);
}

#[test]
fn a_guild_comes_together_and_the_others_stay() {
    let mut game = Game::new();
    let (staff, screen) = game.staff(&ALL);
    let (one, _a) = game.join("One", field(500., 500.));
    let (two, _b) = game.join("Two", field(600., 500.));
    let (other, _c) = game.join("Other", field(600., 500.));
    let mut guilds = game.app.world_mut().resource_mut::<Directory>();
    guilds.0.insert(one, (1, "Riders".into()));
    guilds.0.insert(two, (1, "Riders".into()));
    guilds.0.insert(other, (2, "Walkers".into()));
    game.give(staff, GmCommand::SummonGuild { name: "riders".into() });
    assert!(game.travels(one) && game.travels(two) && !game.travels(other));
    assert_eq!(answers(&screen), ["Moving 2 of 2."]);
}

#[test]
fn a_place_must_exist_and_be_open() {
    let mut game = Game::new();
    let (staff, screen) = game.staff(&ALL);
    for place in [at(CLOSED), at(12345), at(0x8001), GmPlace { x: f32::NAN, ..at(FIELD) }, GmPlace { z: -5., ..at(FIELD) }] {
        game.give(staff, GmCommand::MoveTo { place });
        assert!(!game.travels(staff), "{place:?}");
    }
    assert_eq!(answers(&screen), ["Nobody can stand there."; 5]);
    // The pace allows six commands in a row.
    game.give(staff, GmCommand::MoveTo { place: at(FIELD) });
    assert!(game.travels(staff));
}

#[test]
fn a_kick_ends_one_connection_and_never_the_own_one() {
    let mut game = Game::new();
    let (staff, _screen) = game.staff(&ALL);
    let (player, _a) = game.join("Player", field(500., 500.));
    game.give(staff, GmCommand::Kick { name: "Staff".into() });
    assert!(game.disconnected().is_empty());
    game.give(staff, GmCommand::Kick { name: "Player".into() });
    assert_eq!(game.disconnected(), [player]);
}

#[test]
fn the_state_of_a_player_names_level_and_place() {
    let mut game = Game::new();
    let (staff, screen) = game.staff(&ALL);
    game.join("Player", field(500., 500.));
    game.give(staff, GmCommand::Stat { name: "Player".into() });
    assert_eq!(answers(&screen), ["Player: level 20, HP 100, region 25000 X 500.0 Y 500.0"]);
}
