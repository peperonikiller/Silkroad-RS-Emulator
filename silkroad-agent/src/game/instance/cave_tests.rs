//! The Cave of Discipline from the inside. `fortress::cave_tests` has who may ask and what it costs.
use super::*;
use crate::chat::guild::Directory;
use crate::comp::spawner::Spawner;
use crate::game::instance::cave;
use crate::game::instance::cave::{in_cave, Ground, EXIT, MAX_COPIES, PLAYERS};
use silkroad_cluster_proto::region_bind::{RegionBindAssocTable, RegionBindConfigFile};
use silkroad_protocol::fortress::{codes, FortressNews, Manage, ManageReply, ManageRequest, NPC_MENU_BIT_LEAVE_CAVE};

const HOUR: u64 = 60 * 60;

fn cave_game() -> Game {
    let mut game = Game::new();
    game.app.world_mut().resource_mut::<GameConfig>().systems.fortress_war = true;
    game.app.world_mut().resource_mut::<Caves>().prepare_for_test(Ground::for_test(Duration::from_secs(2 * HOUR)));
    game.app.update();
    game
}

fn member(game: &mut Game, id: u32, guild: u32) -> (Entity, DetachedPeer) {
    let (player, peer) = game.join(id, 60);
    game.app.world_mut().resource_mut::<Directory>().0.insert(player, (guild, "Dawn".into()));
    (player, peer)
}

fn call(game: &mut Game, call: CaveCall) {
    game.app.world_mut().write_message(call);
    game.app.update();
}

fn open(game: &mut Game, player: Entity, fortress: u32, guild: u32) {
    call(game, CaveCall::Open { player, fortress, guild });
}

fn enter(game: &mut Game, player: Entity, id: u32, paid: bool) -> bool {
    call(game, CaveCall::Enter { player, character: id, fortress: 1, guild: 7, paid });
    game.arrive(player)
}

fn fees(game: &mut Game) -> Vec<Entity> {
    game.app.world_mut().resource_mut::<Messages<CaveFee>>().drain().map(|fee| fee.player).collect()
}

fn answers(peer: &DetachedPeer) -> (Vec<ManageReply>, Vec<FortressNews>) {
    let mut found = (vec![], vec![]);
    while let Some(packet) = peer.sent() {
        match packet.into_packet::<ManageReply>() {
            Ok(reply) => found.0.push(reply),
            Err(packet) => found.1.extend(packet.into_packet::<FortressNews>().ok()),
        }
    }
    found
}

fn refusal(kind: u8, error: u16) -> Vec<ManageReply> {
    vec![ManageReply::Refused { kind, error }]
}

fn window(game: &Game, id: u32) -> (Option<u8>, bool) {
    game.app.world().resource::<Caves>().window(1, Some(7), id)
}

#[test]
fn a_guild_opens_its_cave_and_each_member_pays_once() {
    let mut game = cave_game();
    let (master, pm) = member(&mut game, 1, 7);
    let (second, ps) = member(&mut game, 2, 7);
    let (_other, po) = member(&mut game, 3, 8);
    open(&mut game, master, 1, 7);
    assert_eq!(answers(&pm), (vec![ManageReply::CaveOpened], vec![FortressNews::CaveCreated]));
    assert_eq!(answers(&ps), (vec![], vec![FortressNews::CaveCreated]));
    assert_eq!(answers(&po), (vec![], vec![]), "another guild hears nothing");
    // A second request that was on its way.
    open(&mut game, master, 1, 7);
    assert_eq!((answers(&pm).0, game.open_copies()), (refusal(0x1e, codes::CAVE_FAILED), 1));

    assert!(!enter(&mut game, master, 1, false));
    assert_eq!((fees(&mut game), window(&game, 1)), (vec![master], (Some(0), false)));
    assert!(enter(&mut game, master, 1, true));
    let copy = game.copy(master);
    assert_eq!((copy != 0, game.region(master)), (true, 0x8011));
    // The second member finds the same cave and pays too.
    assert!(!enter(&mut game, second, 2, false));
    assert_eq!(fees(&mut game), [second]);
    assert!(enter(&mut game, second, 2, true));
    assert_eq!(game.copy(second), copy);
    game.app.update();
    assert_eq!(window(&game, 2), (Some(2), true));

    // Out through the NPC and in again for nothing.
    let (npc, mask) = game.manager(copy);
    assert_ne!(mask & (1 << NPC_MENU_BIT_LEAVE_CAVE), 0);
    let place = *game.app.world_mut().query::<(&GameEntity, &Position)>().iter(game.app.world())
        .find(|(object, _)| object.unique_id == npc).unwrap().1;
    let place = game.app.world().get::<Position>(master).unwrap().beside(place.position(), Heading(0.));
    answers(&pm);
    let leave = || ManageRequest { npc, action: Manage::LeaveCave { stale: 0 } };
    let away = place.beside(place.position() + cgmath::Vector3::new(600., 0., 0.), Heading(0.));
    game.change(master, |player| { player.insert(away); });
    game.send(master, leave());
    assert!(!game.arrive(master));
    assert_eq!(answers(&pm).0, refusal(0x20, codes::CAVE_NOT_ALLOWED), "too far away");
    game.change(master, |player| { player.insert(place); });
    game.app.world_mut().write_message(PlayerInputEvent::new(master, leave()));
    game.send(master, leave());
    assert!(game.arrive(master));
    assert_eq!((game.copy(master), game.region(master)), (0, 25000));
    game.send(master, leave());
    assert!(!game.arrive(master), "outside it does nothing");
    assert!(enter(&mut game, master, 1, false));
    assert_eq!((fees(&mut game), game.copy(master)), (vec![], copy));
}

#[test]
fn whoever_may_not_enter_does_not_pay() {
    let mut game = cave_game();
    let (master, peer) = member(&mut game, 1, 7);
    assert!(!enter(&mut game, master, 1, false));
    assert_eq!(answers(&peer).0, refusal(0x1f, codes::NO_CAVE));
    open(&mut game, master, 1, 7);
    answers(&peer);
    let cases: [fn(&mut EntityWorldMut); 3] = [
        |player| player.get_mut::<Health>().unwrap().current_health = 0,
        |player| { player.insert(crate::game::free_pvp::FreePvp::in_team(1)); },
        |player| player.get_mut::<PlayerInventory>().unwrap().quest_pending = true,
    ];
    for (index, change) in cases.into_iter().enumerate() {
        let id = index as u32 + 10;
        let (player, peer) = member(&mut game, id, 7);
        game.change(player, change);
        assert!(!enter(&mut game, player, id, false), "case {index}");
        assert_eq!((answers(&peer).0, fees(&mut game)), (refusal(0x1f, codes::CAVE_NOT_ALLOWED), vec![]), "case {index}");
    }
    // The cave of another guild.
    call(&mut game, CaveCall::Enter { player: master, character: 1, fortress: 1, guild: 8, paid: false });
    assert_eq!(answers(&peer).0, refusal(0x1f, codes::NO_CAVE));
}

#[test]
fn thirty_players_fit_in() {
    let mut game = cave_game();
    let (master, _peer) = member(&mut game, 1, 7);
    open(&mut game, master, 1, 7);
    let people: Vec<_> = (0..PLAYERS as u32).map(|index| member(&mut game, 100 + index, 7)).collect();
    for (index, (player, _)) in people.iter().enumerate() {
        assert!(enter(&mut game, *player, 100 + index as u32, true), "{index}");
    }
    let (late, peer) = member(&mut game, 200, 7);
    assert!(!enter(&mut game, late, 200, false));
    assert_eq!((answers(&peer).0, fees(&mut game)), (refusal(0x1f, codes::CAVE_FULL), vec![]));
}

#[test]
fn a_cave_lasts_without_visitors_until_its_time_is_over() {
    let mut game = cave_game();
    let (master, peer) = member(&mut game, 1, 7);
    open(&mut game, master, 1, 7);
    game.step(HOUR);
    game.step(1);
    assert_eq!(game.open_copies(), 1, "nobody was inside for an hour");
    assert!(enter(&mut game, master, 1, true));
    let copy = game.copy(master);
    answers(&peer);
    game.step(HOUR - 5 * 60);
    assert_eq!(game.copy(master), copy);
    game.step(5 * 60);
    game.step(1);
    assert!(game.arrive(master));
    assert_eq!((game.copy(master), game.region(master), game.open_copies()), (0, 25000, 0));
    assert_eq!(answers(&peer).1, [FortressNews::CaveClosed]);
    let nests = game.app.world_mut().query::<&Spawner>().iter(game.app.world()).count();
    assert_eq!((nests, window(&game, 1)), (0, (None, false)));
}

#[test]
fn a_lost_fortress_or_guild_ends_the_visit() {
    let mut game = cave_game();
    let (master, _pm) = member(&mut game, 1, 7);
    let (second, _ps) = member(&mut game, 2, 7);
    open(&mut game, master, 1, 7);
    for (player, id) in [(master, 1), (second, 2)] {
        assert!(enter(&mut game, player, id, true));
    }
    game.app.world_mut().resource_mut::<Directory>().0.remove(&second);
    game.step(1);
    assert!(!game.arrive(second), "not at once");
    game.step(6);
    assert!(game.arrive(second));
    assert_eq!((game.copy(second), game.copy(master) != 0), (0, true));
    call(&mut game, CaveCall::Close { fortress: 1 });
    game.step(1);
    assert!(game.arrive(master));
    assert_eq!((game.copy(master), game.open_copies()), (0, 0));
}

#[test]
fn a_member_who_signs_in_again_is_still_inside() {
    let mut game = cave_game();
    let (master, _peer) = member(&mut game, 1, 7);
    open(&mut game, master, 1, 7);
    assert!(enter(&mut game, master, 1, true));
    let place = *game.app.world().get::<Position>(master).unwrap();
    assert_eq!(place.saved().region().id(), 25000, "a restart of the server leads outside");
    game.app.world_mut().despawn(master);
    game.step(60);
    let (back, peer) = member(&mut game, 1, 7);
    game.change(back, |player| { player.insert(place); });
    game.step(10);
    assert!(!game.arrive(back));
    assert_eq!((game.copy(back), window(&game, 1), answers(&peer).0), (place.copy_number(), (Some(1), true), vec![]));
}

#[test]
fn only_eight_caves_are_open_at_once() {
    let mut game = cave_game();
    let (master, peer) = member(&mut game, 1, 7);
    for fortress in 0..=MAX_COPIES as u32 {
        open(&mut game, master, fortress, 7);
    }
    assert_eq!(game.open_copies(), MAX_COPIES);
    assert_eq!(answers(&peer).0.last(), refusal(0x1e, codes::CAVE_FAILED).last());
    assert!(!game.app.world().resource::<Caves>().ready());
}

/// The ground within 60 of each place that can be reached on foot, in the order of `places`.
fn reached(navmesh: &Navmesh, start: Position, places: &[silkroad_game_base::GlobalPosition]) -> Vec<bool> {
    use cgmath::{InnerSpace, Vector2};
    const STEP: f32 = 20.;
    let origin = start.location().0;
    let tile = |at: Vector2<f32>, y: f32| {
        let step = |value: f32| (value / STEP).round() as i32;
        (step(at.x - origin.x), step(at.y - origin.y), (y / 40.).round() as i32)
    };
    let mut found = vec![false; places.len()];
    let mut seen = std::collections::HashSet::from([tile(origin, start.position().0.y)]);
    let mut open = std::collections::VecDeque::from([start]);
    while let Some(here) = open.pop_front() {
        for (place, found) in places.iter().zip(&mut found) {
            *found |= (place.0 - here.position().0).magnitude() < 60.;
        }
        for (dx, dz) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            let next = silkroad_game_base::GlobalLocation(here.location().0 + Vector2::new(dx, dz) * STEP);
            let Some(y) = navmesh.walk(&here, next, |_| true) else { continue };
            if seen.insert(tile(next.0, y)) {
                open.push_back(Position::new(next.with_y(y), Heading(0.)));
            }
        }
    }
    found
}

/// The shipped areas, read as at the start of the server.
fn shipped_areas(media: &pk2_sync::sync::readonly::Pk2<impl std::io::Read + std::io::Seek>) -> RegionBindAssocTable {
    use std::io::Read;
    let shipped = include_str!("../../../../configs/cluster/region_bind_assoc.toml");
    let shipped = config::File::from_str(shipped, config::FileFormat::Toml);
    let shipped: RegionBindConfigFile = config::Config::builder().add_source(shipped).build().unwrap().try_deserialize().unwrap();
    let mut raw = Vec::new();
    media.open_file("/server_dep/silkroad/textdata/refregion.txt").unwrap().read_to_end(&mut raw).unwrap();
    let wide: Vec<u16> = raw[2..].chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    let mut areas = RegionBindAssocTable::from_config(&shipped);
    areas.load_refregion_tsv(&String::from_utf16_lossy(&wide));
    areas
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_real_cave_has_monsters_an_exit_and_ground() {
    use crate::ext::NpcPositionList;
    use crate::world::WorldData;
    let pack = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = pack("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&pack("SILKROAD_DATA_PK2"), in_cave).unwrap();
    let navmesh = Navmesh::from(mesh);
    let npcs: NpcPositionList = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap().into();
    let model = WorldData::characters().find_id(EXIT).unwrap();
    assert_eq!(model.common.id, "NPC_SIEGE_DUNGEON_TELEPORT");
    let areas = shipped_areas(&media);
    assert!(areas.is_region_enabled(0x8011), "the shipped file does not load the cave");
    let unknown: Vec<_> = areas.unknown_areas().collect();
    assert!(unknown.is_empty(), "{unknown:?} are no areas of the client");
    for (level, count) in [(80, 24), (110, 86)] {
        let settings = GameConfig { max_level: level, ..default() };
        let ground = Ground::read(&settings, &npcs, &navmesh).unwrap();
        assert_eq!(ground.lifetime, Duration::from_secs(2 * HOUR));
        assert!(ground.levels().all(|monster| monster <= level));
        let places = ground.places();
        assert_eq!(places.len(), count, "the exit and the monsters up to {level}");
        let height = navmesh.dungeon_floor(cave::entrance().position()).unwrap();
        let start = cave::entrance();
        let start = Position::new(start.location().with_y(height), start.rotation());
        let found = reached(&navmesh, start, &places);
        let lost: Vec<_> = places.iter().zip(&found).filter(|(_, found)| !**found).map(|(place, _)| place.0).collect();
        assert!(lost.is_empty(), "{} cannot be reached: {lost:?}", lost.len());
    }
}
