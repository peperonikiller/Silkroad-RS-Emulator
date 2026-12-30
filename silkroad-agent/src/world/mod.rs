use crate::config::GameConfig;
use crate::ext::{EntityIdPool, Navmesh, NpcPositionList};
use crate::game::loot::LootResource;
use crate::game::quest::StarterQuests;
use crate::game::starter_gear::StarterGearResource;
use crate::world::lookup::{collect_entities, maintain_entities};
use bevy::prelude::*;
pub use data::*;
pub use lookup::*;
use pk2_sync::sync::readonly::Pk2;
use silkroad_data::npc_pos::NpcPosition;
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_loot::LootTables;
use silkroad_navmesh::builder::NavmeshBuilder;
use silkroad_protocol::runtime::initialize_equipment_ids;
use silkroad_protocol::spawn::{register_ref_id, register_teleport_gate_refs};
use silkroad_starter_gear::StarterGear;
use std::collections::{HashMap, HashSet};
use std::path::Path;

mod data;

#[cfg(test)]
pub(crate) fn packed_test_skills() -> &'static silkroad_data::DataMap<silkroad_data::skilldata::RefSkillData> {
    static SKILLS: std::sync::OnceLock<silkroad_data::DataMap<silkroad_data::skilldata::RefSkillData>> =
        std::sync::OnceLock::new();
    SKILLS.get_or_init(|| {
        let archive = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), BLOWFISH_KEY,
        ).unwrap();
        silkroad_data::skilldata::load_skill_map(&archive).unwrap()
    })
}
#[cfg(test)]
pub(crate) fn packed_test_items() -> &'static silkroad_data::DataMap<silkroad_data::itemdata::RefItemData> {
    static ITEMS: std::sync::OnceLock<silkroad_data::DataMap<silkroad_data::itemdata::RefItemData>> =
        std::sync::OnceLock::new();
    ITEMS.get_or_init(|| {
        let archive = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), BLOWFISH_KEY,
        ).unwrap();
        silkroad_data::itemdata::load_item_map(&archive).unwrap()
    })
}
mod lookup;
pub(crate) mod monster_data;
pub(crate) mod spawning;
#[cfg(test)]
pub(crate) use spawning::spawn_monsters;

pub(crate) const BLOWFISH_KEY: &str = "169841";

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        let data_location = &app
            .world()
            .get_resource::<GameConfig>()
            .expect("Game settings should exist")
            .data_location;
        let location = Path::new(data_location);
        let data_file = location.join("Data.pk2");
        let data_pk2 = Pk2::open_readonly(data_file, BLOWFISH_KEY).unwrap();
        let media_file = location.join("Media.pk2");
        let media_pk2 = Pk2::open_readonly(media_file, BLOWFISH_KEY).unwrap();
        WorldData::load_data_from(&media_pk2).expect("Should be able to load silkroad data");
        crate::login::names::load(&media_pk2);
        let quests = WorldData::quests();
        tracing::info!(
            active_quests = quests.iter().count(),
            published_rewards = quests.iter().filter(|quest| quest.reward.is_some()).count(),
            "Quest catalogue loaded"
        );

        let loot_config = app
            .world()
            .get_resource::<GameConfig>()
            .expect("Game settings should exist")
            .loot
            .clone();
        let mut loot_tables = LootTables::load_and_compile(
            Path::new(&loot_config.directory),
            loot_config.rate,
            WorldData::items(),
            WorldData::characters(),
            WorldData::gold(),
        )
        .unwrap_or_else(|error| panic!("Invalid loot configuration: {error}"));
        let region_table = monster_data::region_table(&media_pk2).expect("Should be able to load the areas for the loot");
        for area in loot_tables.bind_areas(monster_data::region_areas(&region_table)) {
            tracing::warn!(area, "The loot configuration names an area that the client does not have");
        }

        let starter_gear_config = app
            .world()
            .get_resource::<GameConfig>()
            .expect("Game settings should exist")
            .starter_gear
            .clone();
        let starter_gear = StarterGear::load_and_compile(Path::new(&starter_gear_config.directory), WorldData::items())
            .unwrap_or_else(|error| panic!("Invalid starter gear configuration: {error}"));

        let settings = app.world().resource::<GameConfig>();
        settings.events.check(WorldData::items()).unwrap_or_else(|error| panic!("Invalid events configuration: {error}"));
        settings.arena.check(WorldData::items()).unwrap_or_else(|error| panic!("Invalid arena configuration: {error}"));
        settings
            .capture_the_flag
            .check(WorldData::items())
            .unwrap_or_else(|error| panic!("Invalid capture the flag configuration: {error}"));
        let mut effective_disabled_regions = settings.disabled_regions.clone();
        if let Ok(bind_cfg_raw) = config::Config::builder()
            .add_source(config::File::with_name("configs/cluster/region_bind_assoc").required(false))
            .build()
        {
            if let Ok(bind_cfg) = bind_cfg_raw.try_deserialize::<silkroad_cluster_proto::region_bind::RegionBindConfigFile>() {
                if !bind_cfg.areas.is_empty() {
                    if let Ok(mut file) = media_pk2.open_file("/server_dep/silkroad/textdata/refregion.txt") {
                        use std::io::Read;
                        let mut raw = Vec::new();
                        if file.read_to_end(&mut raw).is_ok() {
                            let text = if raw.starts_with(&[0xFF, 0xFE]) {
                                let u16s: Vec<u16> = raw[2..]
                                    .chunks_exact(2)
                                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                                    .collect();
                                String::from_utf16_lossy(&u16s)
                            } else {
                                String::from_utf8_lossy(&raw).into_owned()
                            };
                            let mut bind_table =
                                silkroad_cluster_proto::region_bind::RegionBindAssocTable::from_config(&bind_cfg);
                            let total_parsed = bind_table.load_refregion_tsv(&text);
                            for area in crate::game::late_areas::areas_above(settings.max_level) {
                                bind_table.set_area_binding(area.to_string(), 0);
                            }
                            for area in bind_table.unknown_areas() {
                                tracing::warn!(area, "region_bind_assoc.toml names an area that the client does not have");
                            }
                            let mut disabled_by_bind = 0usize;
                            for line in text.lines() {
                                let trimmed = line.trim();
                                if trimmed.is_empty() || trimmed.starts_with("//") {
                                    continue;
                                }
                                if let Some(first_col) = trimmed.split('\t').next() {
                                    let rid = first_col
                                        .trim()
                                        .parse::<i16>()
                                        .map(|v| v as u16)
                                        .or_else(|_| first_col.trim().parse::<u16>());
                                    if let Ok(rid) = rid {
                                        if !bind_table.is_region_enabled(rid) {
                                            if effective_disabled_regions.insert(rid) {
                                                disabled_by_bind += 1;
                                            }
                                        }
                                    }
                                }
                            }
                            tracing::info!(
                                total_parsed,
                                disabled_by_bind,
                                "Applied Joymax _RefRegionBindAssocServer (0 = unloaded)"
                            );
                        }
                    }
                }
            }
        }
        let mut npcs: NpcPositionList = NpcPosition::from(&media_pk2).unwrap().into();
        if app.world().resource::<GameConfig>().systems.weather {
            crate::game::weather::load(&media_pk2).expect("Should be able to load the areas for the weather");
        }
        let caves = app.world().resource::<GameConfig>().systems.caves;
        if caves {
            crate::game::caves::load(&media_pk2).expect("Should be able to load event zones");
        }
        let navmesh = NavmeshBuilder::build_filtered(&data_pk2, |region| {
            !effective_disabled_regions.contains(&region.id()) && (caves || !region.is_dungeon())
        })
        .expect("Should be able to load navmesh from data");
        tracing::info!(
            loaded_regions = navmesh.region_count(),
            loaded_dungeons = navmesh.dungeon_count(),
            disabled_regions = effective_disabled_regions.len(),
            "World navigation loaded"
        );

        // Technically, this is not necessary to be set, because we'd never read items from the client.
        // But to be safe, we'll set it anyway.
        let equipment_items = WorldData::items()
            .iter()
            .filter(|item| {
                matches!(
                    ObjectType::from_type_id(&item.common.type_id),
                    Some(ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Pet(_) | ObjectItem::Trade(_)))
                )
            })
            .map(|item| item.common.ref_id)
            .collect::<HashSet<_>>();
        silkroad_protocol::runtime::initialize_stone_ids(
            WorldData::items().iter().map(|item| (item.common.ref_id, item.common.type_id)),
        );
        initialize_equipment_ids(equipment_items);

        let mut object_map = HashMap::<u32, ObjectType>::new();
        let item_refs = WorldData::items().iter().map(|item| &item.common);
        let character_refs = WorldData::characters().iter().map(|character| &character.common);
        for object in item_refs.chain(character_refs) {
            if let Some(object_type) = ObjectType::from_type_id(&object.type_id) {
                object_map.insert(object.ref_id, object_type);
            }
        }

        register_ref_id(object_map);
        if app.world().resource::<GameConfig>().systems.fortress_war {
            crate::game::fortress::catalog::load(&media_pk2).expect("Should be able to load fortress regions");
        }
        let gates = WorldData::return_gates().map(|(_, building, tax)| (building.common.ref_id, tax));
        let own = crate::game::instance::buildings().chain(crate::game::egypt_temple::buildings());
        register_teleport_gate_refs(gates.chain(own.map(|id| (id, false))).collect());

        let systems = &app.world().resource::<GameConfig>().systems;
        if !systems.pharaoh_tomb {
            // Without its monsters the quests of the tomb are not offered.
            npcs.retain(|spawn| !crate::game::instance::in_tomb(spawn.region.into()));
        }
        if !systems.jupiter_temple {
            npcs.retain(|spawn| !crate::game::instance::in_temple(spawn.region.into()));
        }
        if !systems.arabia_dungeon {
            npcs.retain(|spawn| !crate::game::instance::in_arabia_dungeon(spawn.region.into()));
        }
        crate::game::egypt_temple::place_haroeris(app.world().resource::<GameConfig>(), &mut npcs, &navmesh);
        crate::game::quest_places::add(systems, &mut npcs);
        if !systems.forgotten_world {
            npcs.retain(|spawn| !crate::game::instance::in_forgotten(spawn.region.into()));
        }
        let job_quests = systems.jobs && systems.companions && systems.job_progress;
        let mut starter_quests = StarterQuests::from_world(&npcs, &navmesh, job_quests);
        if !systems.test_arena {
            starter_quests.close_test_arena();
        }
        if !systems.quest_fights {
            starter_quests.close_quest_fights();
        }
        if !systems.collection_book || !systems.forgotten_world {
            starter_quests.close_collections();
        }
        if !systems.weekend_gifts {
            starter_quests.close_weekend_gifts();
        }
        if !crate::game::egypt_temple::enabled(app.world().resource::<GameConfig>()) {
            starter_quests.close_temple();
        }
        let navmesh = Navmesh::from(navmesh);
        npcs.retain(|spawn| !effective_disabled_regions.contains(&spawn.region));
        app.insert_resource(LootResource::new(loot_tables).with_local_stats(loot_config.local_drop_stats))
            .insert_resource(starter_quests)
            .insert_resource(StarterGearResource(starter_gear))
            .insert_resource(EntityIdPool::default())
            .insert_resource(EntityLookup::default())
            .insert_resource(npcs)
            .add_systems(Startup, spawning::spawn_npcs)
            .add_systems(Startup, spawning::spawn_return_gates)
            .add_systems(First, maintain_entities)
            .add_systems(Last, collect_entities)
            .add_systems(Update, spawning::spawn_monsters)
            .add_systems(Last, spawning::collect_monster_deaths)
            .insert_resource(navmesh);
    }
}
