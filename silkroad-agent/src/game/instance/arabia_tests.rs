//! Parties in the Baghdad dungeon and in the hideout of Kalia.
use super::tomb_tests::unreached;
use super::*;
use crate::comp::EntityReference;
use crate::event::EntityDeath;
use crate::game::instance::arabia::{self, in_arabia_dungeon, HIDEOUT_GATE, KERIM, KERIM_GATE, PARTS};
use crate::game::instance::tomb::Tomb;
use crate::game::instance::{front_gate, guides_inside, leads_inside};
use crate::game::recovery::ReturnGate;
use silkroad_definitions::Region;
use silkroad_game_base::GlobalPosition;

const DUNGEON: usize = 0;
const HIDEOUT: usize = 1;
const KERIM_UID: u32 = 950;
const GATE_UID: u32 = 951;
const GATE_BUILDING: u32 = 40796;
const KALIA: u32 = 40415;

fn at(region: u16, x: f32, y: f32, z: f32) -> GlobalPosition {
    LocalPosition(Region::from(region), cgmath::Vector3::new(x, y, z)).to_global()
}

fn arabia_game() -> Game {
    let mut game = Game::new();
    game.app.world_mut().resource_mut::<GameConfig>().systems.arabia_dungeon = true;
    let ground = |arena: &'static Arena, gods, later| {
        let place = arena.entrance().position();
        let exits = arena.tomb.as_ref().unwrap().exits.iter().map(|&(gate, building)| (gate, building, place)).collect();
        let lifetime = Duration::from_secs(120 * 60);
        (arena.gate, Arc::new(Tomb { lifetime, exits, nests: vec![], gods, later, people: vec![], passages: vec![] }))
    };
    let thief = |x| (40392, at(0x8019, x, 7., 0.));
    game.app.world_mut().resource_mut::<Instances>().tombs = Some([
        ground(&PARTS[DUNGEON], vec![], vec![]),
        ground(&PARTS[HIDEOUT], vec![thief(0.), thief(100.)], vec![(KALIA, at(0x8019, 0., 7., 15.)), (40410, at(0x8019, 33., 7., -300.))]),
    ].into());
    game.npc(KERIM_UID, KERIM, town());
    let gate = ReturnGate { teleport_id: HIDEOUT_GATE, has_tax: false };
    let entity = game.app.world_mut().spawn((GameEntity { unique_id: GATE_UID, ref_id: GATE_BUILDING }, town(), gate)).id();
    game.app.world_mut().resource_mut::<EntityLookup>().add_entity(GATE_UID, entity);
    game
}

fn party(game: &mut Game, level: u8) -> [(Entity, DetachedPeer); 2] {
    let both = [game.join(1, level), game.join(2, level)];
    game.party(&[both[0].0, both[1].0]);
    both
}

fn ask(game: &mut Game, player: Entity, uid: u32, part: usize) -> bool {
    game.send(player, GateTravel { unique_id: uid, target: GateTravelTarget::City(PARTS[part].gate.into()) });
    game.waiting() == 1
}

fn enter(game: &mut Game, player: Entity, uid: u32, part: usize) -> u32 {
    assert!(ask(game, player, uid, part));
    game.counted(player, true);
    game.copy(player)
}

fn fall(game: &mut Game, dead: Entity) {
    game.change(dead, |monster| monster.get_mut::<Health>().unwrap().current_health = 0);
    let died = EntityReference(dead, GameEntity { unique_id: 5000, ref_id: 40392 });
    game.app.world_mut().write_message(EntityDeath { died, killer: None });
    game.app.update();
}

fn ordered(game: &mut Game) -> Vec<(u32, u32)> {
    let orders = game.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().collect::<Vec<_>>();
    orders.iter().map(|order| (order.ref_id, order.beside.unwrap().copy_number())).collect()
}

#[test]
fn kerim_and_the_rift_lead_a_party_inside() {
    for (uid, other, part, region) in [(KERIM_UID, GATE_UID, DUNGEON, 23636), (GATE_UID, KERIM_UID, HIDEOUT, 0x8019)] {
        let mut game = arabia_game();
        let [(leader, pl), (member, pm)] = party(&mut game, 121);
        assert!(!ask(&mut game, leader, other, part), "each way belongs to one place");
        assert_eq!(refused(&pl), Some(codes::enter::TOO_FAR));
        assert!(!ask(&mut game, member, uid, part));
        assert_eq!(refused(&pm), Some(codes::enter::LEADER_CHOOSES));
        let copy = enter(&mut game, leader, uid, part);
        assert_eq!(enter(&mut game, member, uid, part), copy);
        assert_eq!((game.region(leader), game.region(member)), (region, region));
        // The client aborts for worlds that its list of difficulties does not have.
        assert!(!sent::<GameNotification>(&pm).iter().any(|notice| matches!(notice, GameNotification::TombDepthChosen { .. })));
    }
}

#[test]
fn both_need_level_121_a_party_and_the_switch() {
    for (uid, part) in [(KERIM_UID, DUNGEON), (GATE_UID, HIDEOUT)] {
        let mut game = arabia_game();
        let [(leader, peer), _member] = party(&mut game, 120);
        assert!(!ask(&mut game, leader, uid, part));
        assert_eq!(refused(&peer), Some(codes::enter::LEVEL));
        let mut game = arabia_game();
        let (player, peer) = game.join(1, 121);
        assert!(!ask(&mut game, player, uid, part));
        assert_eq!(refused(&peer), Some(codes::enter::PARTY_OF_TWO));
        let mut game = arabia_game();
        game.app.world_mut().resource_mut::<GameConfig>().systems.arabia_dungeon = false;
        let [(leader, _peer), _member] = party(&mut game, 121);
        assert!(!ask(&mut game, leader, uid, part));
    }
    let mut game = arabia_game();
    let settings = &mut *game.app.world_mut().resource_mut::<GameConfig>();
    assert!(guides_inside(KERIM, settings) && leads_inside(HIDEOUT_GATE, settings));
    settings.systems.arabia_dungeon = false;
    assert!(!guides_inside(KERIM, settings) && !leads_inside(HIDEOUT_GATE, settings) && super::super::closed(HIDEOUT_GATE, settings));
    assert!([246, 248].into_iter().all(separate_copy) && ![HIDEOUT_GATE, KERIM_GATE, 247].into_iter().any(separate_copy));
}

#[test]
fn kalia_comes_once_when_the_last_thief_of_her_copy_falls() {
    let mut game = arabia_game();
    let [(leader, _pl), _member] = party(&mut game, 125);
    let copy = enter(&mut game, leader, GATE_UID, HIDEOUT);
    let thieves = game.monsters();
    assert_eq!(thieves.len(), 2, "Kalia is not there yet");
    // Another copy and the open world have nothing to do with this one.
    let elsewhere = game.app.world_mut().spawn((
        Monster { target: None, rarity: silkroad_definitions::rarity::EntityRarity::new(false, silkroad_definitions::rarity::EntityRarityType::Normal) },
        town(), Health::new(10),
    )).id();
    fall(&mut game, elsewhere);
    fall(&mut game, thieves[0]);
    assert!(ordered(&mut game).is_empty());
    fall(&mut game, thieves[1]);
    let came = game.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().collect::<Vec<_>>();
    assert_eq!(came.iter().map(|order| (order.ref_id, order.beside.unwrap().copy_number())).collect::<Vec<_>>(), [(KALIA, copy), (40410, copy)]);
    // Her own fall brings nobody.
    let rarity = silkroad_definitions::rarity::EntityRarity::new(false, silkroad_definitions::rarity::EntityRarityType::Unique);
    let kalia = game.app.world_mut().spawn((Monster { target: None, rarity }, came[0].beside.unwrap(), Health::new(10))).id();
    fall(&mut game, kalia);
    assert!(ordered(&mut game).is_empty());
}

/// The gates, regions, monsters and floors of the real game data.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn packed_dungeons_of_arabia_agree_with_the_client_data() {
    use crate::ext::NpcPositionList;
    use crate::world::WorldData;
    use silkroad_data::DataEntry;
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), in_arabia_dungeon);
    let navmesh = Navmesh::from(navmesh.unwrap());
    let npcs: NpcPositionList = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap().into();
    let gate = WorldData::return_gates().find(|(gate, ..)| gate.ref_id == HIDEOUT_GATE).expect("the gate has a building");
    assert_eq!((gate.1.common.ref_id, gate.1.region.id()), (GATE_BUILDING, 18769));
    assert!(!WorldData::return_gates().any(|(gate, ..)| (246..=249).contains(&gate.ref_id)), "these stand only in copies");
    assert_eq!(WorldData::teleports()[&KERIM_GATE].npc_id.map(|id| u32::from(id.get())), Some(KERIM));

    let mut placed = std::collections::BTreeSet::new();
    // Exits, nests, bosses and those who come later.
    for (arena, expected) in PARTS.iter().zip([(2, 235, 2, 0), (1, 0, 21, 6)]) {
        let depth = arena.tomb.as_ref().unwrap();
        let there = &WorldData::teleports()[&arena.gate];
        let place = arena.entrance().position().to_local();
        assert_eq!(there.spawn_region.id(), place.0.id());
        assert_eq!((there.spawn_x as f32, there.spawn_y as f32, there.spawn_z as f32), (place.1.x, place.1.y, place.1.z));
        assert_eq!(front_gate(place.0), Some(depth.front));
        let link = |from, to| WorldData::gate_links().iter().any(|link| (link.source_id, link.target_id) == (from, to));
        assert!(link(depth.front, arena.gate) && depth.exits.iter().all(|&(exit, _)| link(exit, depth.front)));
        for &(exit, building) in depth.exits {
            assert_eq!(WorldData::teleports()[&exit].npc_id.map(|id| u32::from(id.get())), Some(building));
        }
        let tomb = Tomb::read(depth, Duration::from_secs(60), &npcs, &navmesh).unwrap();
        assert_eq!((tomb.exits.len(), tomb.nests.len(), tomb.gods.len(), tomb.later.len()), expected, "{}", arena.name);
        placed.extend(tomb.nests.iter().map(|nest| nest.monster.common.ref_id).chain(tomb.gods.iter().chain(&tomb.later).map(|one| one.0)));
        let wanted = tomb.nests.iter().map(|nest| (nest.monster.common.ref_id, nest.place)).chain(tomb.gods.iter().copied())
            .chain(tomb.later.iter().copied()).chain(tomb.exits.iter().map(|&(_, building, place)| (building, place))).collect();
        let far: Vec<_> = unreached(&navmesh, arena.entrance().position(), wanted).iter()
            .map(|(id, place)| (*id, place.region().id(), place.to_local().1)).collect();
        assert!(far.is_empty(), "nobody can walk to these in {}: {far:?}", arena.name);
    }
    let hideout = Tomb::read(PARTS[HIDEOUT].tomb.as_ref().unwrap(), Duration::from_secs(60), &npcs, &navmesh).unwrap();
    let mut late: Vec<_> = hideout.later.iter().map(|one| one.0).collect();
    late.sort_unstable();
    assert_eq!(late, [40392, 40394, 40397, 40410, 40410, KALIA]);
    let known: std::collections::BTreeSet<_> =
        npcs.iter().filter(|spawn| arabia::in_arabia_dungeon(spawn.region.into())).map(|spawn| spawn.npc_id).collect();
    assert_eq!(placed, known, "every monster of both places stands in a copy");
}
