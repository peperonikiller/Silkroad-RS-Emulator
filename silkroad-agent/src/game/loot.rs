use crate::comp::exp::Leveled;
use crate::comp::monster::{Monster, SpawnedBy};
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use crate::config::{GameConfig, LootConfig};
use crate::event::EntityDeath;
use crate::game::drop::SpawnDrop;
use crate::game::party::Parties;
use bevy::prelude::*;
use silkroad_definitions::rarity::EntityRarity;
use silkroad_game_base::{Item, ItemTypeData};
use silkroad_loot::{Kill, LootTables, SystemRandom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[path = "loot_bound.rs"]
mod bound;
pub(super) use bound::deliver;

#[derive(Message)]
pub(super) struct BoundGrant {
    owner: Entity,
    items: Vec<&'static str>,
}

// Server-only provenance for seven consumables with no variance on the wire.
// Persisted with the stack, including splits. Never mark ordinary mall copies.
pub(crate) const BOUND_REWARD: u64 = 0x424f_554e_4400_0000;

pub(crate) fn is_bound_reward(item: &Item) -> bool {
    item.variance == Some(BOUND_REWARD)
        && matches!(item.type_data, ItemTypeData::Consumable { .. })
        && silkroad_loot::CHARACTER_ITEMS.contains(&item.reference.common.id.as_str())
}

pub(crate) fn mark_bound(item: &mut Item) -> bool {
    use silkroad_data::itemdata::RefItemData;
    use std::sync::OnceLock;
    static BOUND: [OnceLock<RefItemData>; silkroad_loot::CHARACTER_ITEMS.len()] =
        [const { OnceLock::new() }; silkroad_loot::CHARACTER_ITEMS.len()];
    let reference = item.reference;
    let Some(index) = silkroad_loot::CHARACTER_ITEMS.iter().position(|&name| name == reference.common.id) else {
        return false;
    };
    if reference.can_trade || reference.public_drop || !matches!(item.type_data, ItemTypeData::Consumable { .. }) {
        return false;
    }
    item.reference = BOUND[index].get_or_init(|| {
        let mut restricted = reference.clone();
        restricted.can_store = false;
        restricted.npc_sell_price = None;
        restricted
    });
    item.variance = Some(BOUND_REWARD);
    true
}

/// Agent-owned ECS resource adapting the framework-independent loot tables to
/// Bevy systems.
#[derive(Resource)]
pub(crate) struct LootResource(LootTables, bool);

impl LootResource {
    pub(crate) fn new(tables: LootTables) -> Self {
        Self(tables, false)
    }

    pub(crate) fn with_local_stats(self, enabled: bool) -> Self {
        Self(self.0, enabled)
    }

    pub(crate) fn generate(&self, monster_ref_id: u32, rarity: EntityRarity, kill: Kill) -> Vec<Item> {
        self.generate_scheduled(monster_ref_id, rarity, kill, 0)
    }

    fn generate_scheduled(&self, id: u32, rarity: EntityRarity, kill: Kill, seconds: u64) -> Vec<Item> {
        let mut items = self.0.generate_with_respawn(id, rarity, kill, seconds, &mut SystemRandom);
        if !self.1 {
            return items;
        }
        let mut rng = rand::rng();
        for item in &mut items {
            if matches!(item.type_data, ItemTypeData::Equipment { .. }) {
                super::alchemy::stones::roll_drop_stats(item, &mut rng);
            }
        }
        items
    }

    #[cfg(test)]
    pub(crate) fn has_plan(&self, monster_ref_id: u32) -> bool {
        self.0.has_plan(monster_ref_id)
    }

    /// Shared gold drop factory for death drops and player-initiated drops.
    pub(crate) fn gold_item(&self, amount: u32) -> Item {
        self.0.gold_item(amount)
    }
}

impl LootConfig {
    pub(crate) fn allows_monster_loot(&self, level: u8, monster: u8, rarity: EntityRarity) -> bool {
        use silkroad_definitions::rarity::EntityRarityType::{Unique, Unique2};
        level.saturating_sub(monster) <= self.monster_drop_level_gap
            || (self.bypass_gap_uniques_drops && matches!(rarity.kind(), Unique | Unique2))
    }
}

/// Check the credited killer before sharing loot. Quest and event systems
/// read the death independently and keep their own eligibility checks.
pub(crate) fn generate_loot(
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<(&GameEntity, &Monster, &Position, Option<&SpawnedBy>), Without<super::companions::ambush::Raider>>,
    levels: Query<&Leveled>,
    settings: Res<GameConfig>,
    tables: Res<LootResource>,
    parties: Res<Parties>,
    mut drops: MessageWriter<SpawnDrop>,
    mut grants: MessageWriter<BoundGrant>,
    timers: Option<Res<super::unique::UniqueTimers>>,
    instances: Option<Res<super::instance::Instances>>,
) {
    for event in deaths.read() {
        let Ok((game_entity, monster, position, origin)) = monsters.get(event.died.0) else {
            continue;
        };
        let withheld = instances.as_ref().is_some_and(|all| all.withholds(position.copy_number()));
        if withheld || !SpawnedBy::pays(origin) {
            continue;
        }

        let Some(mob_level) = tables.0.monster_level(game_entity.ref_id) else {
            warn_unknown_monster(game_entity.ref_id);
            continue;
        };
        let eligible = event.killer.and_then(|killer| levels.get(killer.0).ok()).is_none_or(|level| {
            settings.loot.allows_monster_loot(level.level_before_rewards(), mob_level, monster.rarity)
        });
        if let Some(owner) = event.killer.filter(|_| matches!(origin, Some(SpawnedBy::None | SpawnedBy::Spawner(_)))) {
            let mut rewards = tables.0.character_rewards(game_entity.ref_id, &mut SystemRandom);
            if !eligible {
                // Keep the original event odds. A blocked rune never becomes another draw.
                rewards.retain(|code| code.starts_with("ITEM_EVENT_"));
            }
            if !rewards.is_empty() {
                grants.write(BoundGrant { owner: owner.0, items: rewards });
            }
        }
        if !eligible {
            continue;
        }

        let kill = Kill {
            summoned: matches!(origin, Some(SpawnedBy::Monster(_))),
            region: Some(position.location().region().id()),
        };
        let seconds = if matches!(origin, Some(SpawnedBy::None)) && position.copy_number() == 0 {
            timers.as_ref().and_then(|t| t.mean_seconds(game_entity.ref_id)).unwrap_or(0)
        } else {
            0
        };
        let items = tables.generate_scheduled(game_entity.ref_id, monster.rarity, kill, seconds);

        let shared_party = event.killer.and_then(|killer| parties.loot_party(killer.0));
        for item in items {
            let shared_party = shared_party.filter(|_| !matches!(item.type_data, ItemTypeData::Gold { .. }));
            drops.write(SpawnDrop {
                item,
                origin: *position,
                fallback_y: position.position().y,
                owner: event.killer.filter(|_| shared_party.is_none()),
                shared_party,
                quest_id: None,
                trader: None,
            });
        }
    }
}

/// Warns about monsters without a loot plan at most once every 30 seconds.
fn warn_unknown_monster(ref_id: u32) {
    static LAST_WARNED_MILLIS: AtomicU64 = AtomicU64::new(0);
    const WARN_INTERVAL_MILLIS: u64 = 30_000;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let last = LAST_WARNED_MILLIS.load(Ordering::Relaxed);
    if now.saturating_sub(last) > WARN_INTERVAL_MILLIS
        && LAST_WARNED_MILLIS.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed) == Ok(last)
    {
        tracing::warn!(ref_id, "Dead monster has no loot plan; no loot was generated");
    }
}

#[cfg(test)]
pub(crate) fn fake_gold_item(ref_id: u32) -> silkroad_data::itemdata::RefItemData {
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
    use silkroad_definitions::TypeId;
    use std::time::Duration;

    RefItemData {
        common: RefCommon {
            service: true,
            ref_id,
            id: format!("ITEM_ETC_GOLD_{ref_id:03}"),
            type_id: TypeId(3, 3, 1, 1),
            country: RefOrigin::Chinese,
            despawn_time: Duration::from_secs(30),
        },
        price: 0,
        npc_sell_price: None,
        repair_cost: 0,
        broken_repair_cost: 0,
        rarity: RefItemRarity::General,
        can_drop: true,
        public_drop: false,
        can_trade: true,
        can_store: false,
        storage_unit_price: 0,
        standard_exchange_flags: false,
        max_stack_size: 1,
        durability_range: [0; 2],
        range: None,
        required_level: None,
        equip_requirements: Default::default(),
        biological_type: RefBiologicalType::Both,
        params: [0; 4],
        linked_skill: None,
        extra_params: [0; 4],
        stone_option: None,
        socket_skills: None,
        processing: None,
        combat: Default::default(),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::comp::EntityReference;
    use silkroad_data::characterdata::RefCharacterData;
    use silkroad_data::common::{RefCommon, RefOrigin};
    use silkroad_data::datamap::{DataEntry, DataMap};
    use silkroad_data::gold::{GoldMap, RefGold};
    use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
    use silkroad_definitions::TypeId;
    use silkroad_game_base::{GlobalPosition, Heading};
    use std::collections::HashMap;
    use std::time::Duration;

    /// Minimal fixture tables compiled through the crate's public interface.
    fn fixture_tables() -> LootTables {
        let reward = |id, code: &str| {
            let mut item = fake_gold_item(id);
            item.common.id = code.to_owned();
            item.can_trade = false;
            item
        };
        let items = Box::leak(Box::new(DataMap::new(vec![
            fake_gold_item(1),
            fake_gold_item(2),
            fake_gold_item(3),
            reward(4, "ITEM_EVENT_GACHA_CARD"),
            reward(5, "ITEM_MALL_TRADE_MAGICRUNE_SEAL"),
        ])));
        let monsters = Box::leak(Box::new(DataMap::new(vec![RefCharacterData {
            common: RefCommon {
                service: true,
                ref_id: 100,
                id: String::from("MOB_TEST"),
                type_id: TypeId(1, 2, 1, 1),
                country: RefOrigin::General,
                despawn_time: Duration::from_secs(10),
            },
            rarity: EntityRarity::new(false, EntityRarityType::Unique),
            level: 10,
            exp: 0,
            hp: 100,
            phy_def: 10.0,
            mag_def: 10.0,
            hit_rate: 15.0,
            parry_rate: 15.0,
            walk_speed: 0,
            run_speed: 0,
            berserk_speed: 0,
            base_range: 0,
            pickup_range: None,
            aggressive: false,
            skills: Vec::new(),
        }])));
        let gold = Box::leak(Box::new(GoldMap::new(HashMap::from([(
            10,
            RefGold {
                level: 10,
                min: 50,
                max: 50,
            },
        )]))));
        let definitions = tempfile::tempdir().unwrap();
        std::fs::write(
            definitions.path().join("test.ron"),
            r#"(
                version: 1,
                default_profile: Some("default"),
                pools: [(name: "gold", entries: [(weight: 1, generator: Gold)])],
                profiles: [(
                    name: "default",
                    rolls: [(pool: "gold", attempts: 1, chance: 1.0)],
                ), (
                    name: "unique",
                    rolls: [(pool: "gold", attempts: 4, chance: 1.0)],
                )],
                unique_loot: Some((profile: "unique", replaces: ["gold"])),
                character_rewards: [
                    (name: "event", items: [("ITEM_EVENT_GACHA_CARD", 10000)], targets: [("MOB_TEST", 1, 1)]),
                    (name: "rune", items: [("ITEM_MALL_TRADE_MAGICRUNE_SEAL", 10000)], targets: [("MOB_TEST", 1, 1)]),
                ],
            )"#,
        )
        .unwrap();

        LootTables::load_and_compile(definitions.path(), 1.0, items, monsters, gold).unwrap()
    }

    #[derive(Default)]
    struct RecordedDrop {
        ref_id: u32,
        amount: Option<u32>,
        location: (f32, f32),
        has_owner: bool,
    }

    #[derive(Resource, Default)]
    struct RecordedDrops(Vec<RecordedDrop>);

    fn record_drops(mut reader: MessageReader<SpawnDrop>, mut recorded: ResMut<RecordedDrops>) {
        for drop in reader.read() {
            recorded.0.push(RecordedDrop {
                ref_id: drop.item.reference.ref_id(),
                amount: match drop.item.type_data {
                    ItemTypeData::Gold { amount } => Some(amount),
                    _ => None,
                },
                location: (drop.origin.location().0.x, drop.origin.location().0.y),
                has_owner: drop.owner.is_some(),
            });
        }
    }

    #[test]
    fn guaranteed_gold_pool_creates_exactly_one_death_drop() {
        let mut app = App::new();
        app.add_message::<EntityDeath>()
            .add_message::<BoundGrant>()
            .add_message::<SpawnDrop>()
            .insert_resource(LootResource::new(fixture_tables()))
            .init_resource::<GameConfig>()
            .init_resource::<Parties>()
            .insert_resource(RecordedDrops::default())
            .add_systems(Update, (generate_loot, record_drops).chain());

        let monster = app
            .world_mut()
            .spawn((
                GameEntity {
                    unique_id: 7,
                    ref_id: 100,
                },
                Monster {
                    target: None,
                    rarity: EntityRarity::new(false, EntityRarityType::Normal),
                },
                Position::new(GlobalPosition(cgmath::Vector3::new(1.0, 2.0, 3.0)), Heading(0.0)),
            ))
            .id();

        app.world_mut().write_message(EntityDeath {
            died: EntityReference(
                monster,
                GameEntity {
                    unique_id: 7,
                    ref_id: 100,
                },
            ),
            killer: None,
        });

        app.update();

        let drops = &app.world().resource::<RecordedDrops>().0;
        assert_eq!(drops.len(), 1, "exactly one drop should be created per death");
        assert_eq!(drops[0].ref_id, 1);
        assert_eq!(drops[0].amount, Some(50));
        assert_eq!((drops[0].location.0, drops[0].location.1), (1.0, 3.0));
        assert!(!drops[0].has_owner);

        // What the bell of a quest woke leaves nothing.
        app.world_mut().entity_mut(monster).insert(crate::comp::monster::SpawnedBy::Quest(1));
        let died = EntityReference(monster, GameEntity { unique_id: 7, ref_id: 100 });
        app.world_mut().write_message(EntityDeath { died, killer: None });
        app.update();
        assert_eq!(app.world().resource::<RecordedDrops>().0.len(), 1);

        // A second update must not duplicate the drop.
        app.update();
        let drops = &app.world().resource::<RecordedDrops>().0;
        assert_eq!(drops.len(), 1);

        // A Unique gets its own loot, unless another monster summoned it.
        app.world_mut().get_mut::<Monster>(monster).unwrap().rarity = EntityRarityType::Unique.into();
        let mut before = 1;
        for (origin, count) in [
            (crate::comp::monster::SpawnedBy::None, 4),
            (crate::comp::monster::SpawnedBy::Monster(monster), 1),
        ] {
            app.world_mut().entity_mut(monster).insert(origin);
            app.world_mut().write_message(EntityDeath { died, killer: None });
            app.update();
            let after = app.world().resource::<RecordedDrops>().0.len();
            assert_eq!(after - before, count);
            before = after;
        }
    }

    #[test]
    fn credited_level_controls_ordinary_and_unique_drops_before_sharing() {
        use EntityRarityType::{Champion, Elite, Giant, Normal, Unique, Unique2};
        let mut app = App::new();
        app.add_message::<EntityDeath>()
            .add_message::<BoundGrant>()
            .add_message::<SpawnDrop>()
            .insert_resource(LootResource::new(fixture_tables()))
            .init_resource::<GameConfig>()
            .init_resource::<Parties>()
            .add_systems(Update, generate_loot);
        let body = GameEntity { unique_id: 7, ref_id: 100 };
        let monster = app.world_mut().spawn((
            body,
            SpawnedBy::None,
            Monster { target: None, rarity: Normal.into() },
            Position::new(GlobalPosition(cgmath::Vector3::new(1.0, 2.0, 3.0)), Heading(0.0)),
        )).id();
        let actor = GameEntity { unique_id: 8, ref_id: 1907 };
        let player = app.world_mut().spawn(actor).id();
        let killer = EntityReference(player, actor);
        let died = EntityReference(monster, body);
        let mut kill = |level, kind, party, bypass, count| {
            app.world_mut().resource_mut::<GameConfig>().loot.bypass_gap_uniques_drops = bypass;
            app.world_mut().entity_mut(player).insert(level);
            app.world_mut().get_mut::<Monster>(monster).unwrap().rarity = EntityRarity::new(party, kind);
            app.world_mut().write_message(EntityDeath { died, killer: Some(killer) });
            app.update();
            let drops: Vec<_> = app.world_mut().resource_mut::<Messages<SpawnDrop>>().drain().collect();
            assert_eq!(drops.len(), count, "{kind:?}, party={party}, bypass={bypass}");
            assert!(drops.iter().all(|drop| drop.owner == Some(killer)));
            let grants: Vec<_> = app.world_mut().resource_mut::<Messages<BoundGrant>>().drain().collect();
            assert_eq!(grants.len(), 1);
            assert_eq!(grants[0].owner, player);
            let mut expected = vec!["ITEM_EVENT_GACHA_CARD"];
            if count > 0 {
                expected.push("ITEM_MALL_TRADE_MAGICRUNE_SEAL");
            }
            assert_eq!(grants[0].items, expected);
        };
        // The fixture monster is level 10. Its normal and Unique gold rolls are guaranteed.
        for party in [false, true] {
            for kind in [Normal, Champion, Giant, Elite] {
                kill(Leveled::new(1, 1), kind, party, false, 1);
                kill(Leveled::new(16, 100), kind, party, false, 1);
                kill(Leveled::new(17, 17), kind, party, false, 0);
                kill(Leveled::new(140, 140), kind, party, true, 0);
            }
            for kind in [Unique, Unique2] {
                kill(Leveled::new(16, 16), kind, party, false, 4);
                kill(Leveled::new(17, 17), kind, party, false, 0);
                kill(Leveled::new(17, 17), kind, party, true, 4);
            }
        }
        let mut gained = Leveled::new(16, 16);
        gained.level_up();
        kill(gained, Normal, false, false, 1);
    }

    #[test]
    fn resource_gold_factory_uses_compiled_tiers() {
        let loot = LootResource::new(fixture_tables());
        assert_eq!(loot.gold_item(500).reference.ref_id(), 1);
        assert_eq!(loot.gold_item(9000).reference.ref_id(), 3);
    }

    struct Slot(u64);
    impl silkroad_loot::LootRandom for Slot {
        fn below(&mut self, bound: u64) -> u64 { self.0 % bound }
        fn probability(&mut self, _: f64) -> bool { true }
        fn range(&mut self, min: u32, _: u32) -> u32 { min }
    }

    #[tokio::test]
    #[ignore = "requires SILKROAD_MEDIA_PK2 and SILKROAD_TEST_DATABASE_URL, temporary table only"]
    async fn packed_monster_tablets_are_usable_and_survive_pickup() {
        use crate::comp::inventory::apply_inventory_tx;
        use silkroad_game_base::{ChangeTracked, Inventory};

        let media =
            pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
                .unwrap();
        let monsters = Box::leak(Box::new(silkroad_data::characterdata::load_character_map(&media).unwrap()));
        let gold = Box::leak(Box::new(silkroad_data::gold::load_gold_map(&media).unwrap()));
        let items = crate::world::packed_test_items();
        // Assign each pool to a synthetic level band only in this test.
        // No production odds or Unique modifiers are inferred from item data.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("tablets.ron"), include_str!("../../../configs/loot/tablets.ron")).unwrap();
        let mut profiles = String::new();
        let mut assignments = String::new();
        let mut start = 1u16;
        for (index, end) in [10, 20, 23, 30, 43, 55, 70, 80, 90, 100, 110, 255].into_iter().enumerate() {
            let degree = index + 1;
            profiles.push_str(&format!(
                "(name: \"d{degree}\", rolls: [(pool: \"tablets-d{degree:02}\", attempts: 1, chance: 1.0)]),"
            ));
            assignments.push_str(&format!(
                "(levels: (min: {start}, max: {end}), profile: \"d{degree}\"),"
            ));
            start = end + 1;
        }
        std::fs::write(dir.path().join("test.ron"), format!(
            "(version: 1, default_profile: Some(\"d1\"), profiles: [{profiles}], level_assignments: [{assignments}])"
        )).unwrap();
        let tables = LootTables::load_and_compile(dir.path(), 1.0, items, monsters, gold).unwrap();
        let mut bag = Inventory::new(45);
        let mut expected = Vec::new();
        let mut degrees = std::collections::BTreeSet::new();
        for mob in monsters.iter().filter(|m| m.common.service && tables.has_plan(m.common.ref_id)) {
            let degree = match mob.level {
                0 => continue,
                1..=10 => 1,
                11..=20 => 2,
                21..=23 => 3,
                24..=30 => 4,
                31..=43 => 5,
                44..=55 => 6,
                56..=70 => 7,
                71..=80 => 8,
                81..=90 => 9,
                91..=100 => 10,
                101..=110 => 11,
                _ => 12,
            };
            if !degrees.insert(degree) {
                continue;
            }
            let mut seen = std::collections::HashSet::new();
            for index in 0..28 {
                let drops = tables.generate(mob.common.ref_id, EntityRarity::new(false, EntityRarityType::Normal), &mut Slot(index));
                let mut tablets = drops.into_iter().filter(|i| i.reference.code().contains("TABLET_"));
                let item = tablets.next().unwrap();
                assert!(tablets.next().is_none());
                let tablet = item.reference;
                assert!(seen.insert(tablet.code()));
                assert!(tablet.code().ends_with(&format!("_{degree:02}")));
                assert!(tablet.can_trade && tablet.can_store && tablet.public_drop && tablet.npc_sell_price.is_some());
                let recipe = tablet.processing.as_ref().unwrap();
                assert_eq!(recipe[4], tablet.code().replace("TABLET", "STONE"));
                assert!(recipe.iter().all(|code| items.find_code(code).is_some_and(|r| r.common.service)));
                assert!(tablet.params.iter().all(|&n| n > 0));
                assert_eq!(item.stack_size(), 1);
                if index == 0 || index == 14 {
                    expected.push((tablet.common.ref_id as i32, 1_i16));
                    bag.add_pickup(item).unwrap().next().unwrap();
                }
            }
        }
        assert_eq!(degrees.len(), 12);
        let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(
            "CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING INDEXES) ON COMMIT DROP;
             ALTER TABLE pg_temp.character_items ALTER COLUMN id ADD GENERATED ALWAYS AS IDENTITY",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        apply_inventory_tx(&mut tx, 1, &bag.changes(), None).await.unwrap();
        let saved: Vec<(i32, i16)> = sqlx::query_as("SELECT item_obj_id, amount FROM pg_temp.character_items ORDER BY slot")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
        assert_eq!(saved, expected);
        tx.rollback().await.unwrap();
    }


    /// Every scroll and raw material of the Craft window has a source.
    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn monsters_above_level_100_drop_crafting_materials_and_scrolls() {
        let media =
            pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
                .unwrap();
        let monsters = Box::leak(Box::new(silkroad_data::characterdata::load_character_map(&media).unwrap()));
        let gold = Box::leak(Box::new(silkroad_data::gold::load_gold_map(&media).unwrap()));
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs/loot");
        let tables = LootTables::load_and_compile(&dir, 1.0, crate::world::packed_test_items(), monsters, gold).unwrap();
        for (level, expected) in [(85, 0), (105, 28), (115, 28)] {
            let monster = monsters
                .iter()
                .find(|m| m.level == level && m.common.service && tables.has_plan(m.common.ref_id))
                .unwrap();
            let rarity = EntityRarity::new(false, EntityRarityType::Normal);
            let mut seen = std::collections::HashSet::new();
            for _ in 0..600_000 {
                let drops = tables.generate(monster.common.ref_id, rarity, &mut SystemRandom);
                seen.extend(drops.iter().map(|item| item.reference.code()).filter(|code| code.starts_with("ITEM_MK_")));
            }
            assert_eq!(seen.len(), expected, "level {level}: {seen:?}");
        }
    }

    #[test]
    fn drop_stats_are_on_unless_a_server_turns_them_off() {
        let read = |text: &str| -> crate::config::LootConfig {
            config::Config::builder()
                .add_source(config::File::from_str(text, config::FileFormat::Toml))
                .build()
                .unwrap()
                .try_deserialize()
                .unwrap()
        };
        assert!(read("").local_drop_stats);
        assert_eq!(read("").monster_drop_level_gap, 6);
        let custom = read("monster-drop-level-gap = 9\nbypass-gap-uniques-drops = true");
        assert!(custom.allows_monster_loot(19, 10, EntityRarityType::Giant.into()));
        assert!(!custom.allows_monster_loot(20, 10, EntityRarityType::Giant.into()));
        assert!(custom.allows_monster_loot(140, 10, EntityRarityType::Unique.into()));
        let partial = read("rate = 2.0");
        assert!(partial.local_drop_stats && partial.rate == 2.0 && partial.directory == "configs/loot");
        assert!(!read("local-drop-stats = false").local_drop_stats);
    }

    #[tokio::test]
    #[ignore = "requires SILKROAD_MEDIA_PK2 and SILKROAD_TEST_DATABASE_URL, temporary table only"]
    async fn packed_monster_equipment_pickup_preserves_rolls() {
        use crate::comp::inventory::apply_inventory_tx;
        use silkroad_game_base::{ChangeTracked, Inventory};

        let media =
            pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
                .unwrap();
        crate::game::alchemy::stones::load(&media).unwrap();
        let monsters = Box::leak(Box::new(
            silkroad_data::characterdata::load_character_map(&media).unwrap(),
        ));
        let gold = Box::leak(Box::new(silkroad_data::gold::load_gold_map(&media).unwrap()));
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../configs/loot");
        let tables = LootResource::new(
            LootTables::load_and_compile(&dir, 1.0, crate::world::packed_test_items(), monsters, gold).unwrap(),
        );
        let monster = monsters
            .iter()
            .find(|m| m.level == 85 && m.common.service && tables.has_plan(m.common.ref_id))
            .unwrap();
        // Sweep every possible pool selection. Force each drop attempt to succeed
        // so the test is independent of the number of kills and the random seed.
        let mut sealed = 0;
        assert!(crate::config::LootConfig::default().local_drop_stats);
        for index in 0..1000 {
            let drops = tables.0.generate(monster.common.ref_id,
                EntityRarity::new(false, EntityRarityType::Normal), &mut Slot(index));
            let mut equipment = drops.iter().filter(|item| matches!(item.type_data, ItemTypeData::Equipment { .. }));
            let gear = equipment.next().unwrap();
            assert!(equipment.next().is_none());
            sealed += usize::from(matches!(gear.reference.rarity, silkroad_data::itemdata::RefItemRarity::Seal));
        }
        assert_eq!(sealed, 1);
        let tables = tables.with_local_stats(true);
        let mut sample = None;
        let mut counts = [0usize; 7];
        for _ in 0..200_000 {
            for item in tables.generate(
                monster.common.ref_id,
                EntityRarity::new(false, EntityRarityType::Normal),
                Kill::default(),
            ) {
                if item
                    .reference
                    .common
                    .id
                    .starts_with("ITEM_ETC_ARCHEMY_REINFORCE_RECIPE_")
                {
                    counts[0] += 1;
                }
                if !matches!(item.type_data, ItemTypeData::Equipment { .. }) {
                    assert!(item.variance.is_none() && item.magic_options().is_empty());
                    continue;
                }
                assert!(item.reference.public_drop && item.reference.standard_exchange_flags);
                assert!(!crate::game::alchemy::stones::bonuses(item.magic_options()).repair_invalid);
                assert!(item.repairable() || matches!(item.reference.common.type_id, TypeId(3, 1, 5 | 12, _)));
                if item.max_durability() == 0 {
                    assert!(matches!(item.reference.common.type_id, TypeId(3, 1, 5 | 12, _)));
                    let content = crate::game::chest::build_item_content_data(&item);
                    assert_eq!(content.equipment_data.unwrap().durability, 1);
                }
                counts[1] += 1;
                counts[2] += usize::from(matches!(
                    item.reference.rarity,
                    silkroad_data::itemdata::RefItemRarity::Seal
                ));
                counts[3] += usize::from(item.variance.unwrap() > 0);
                counts[4] += usize::from(item.upgrade_level() > 0);
                let magic = item.magic_options();
                assert!(magic.len() <= 2);
                if magic.len() == 2 {
                    assert_ne!(magic[0] as u32, magic[1] as u32);
                    counts[6] += 1;
                }
                if !magic.is_empty() {
                    counts[5] += 1;
                    if item.upgrade_level() > 0 && item.variance.unwrap() > 0 {
                        sample = Some(item);
                    }
                }
            }
        }
        eprintln!("elixirs, gear, seals, variance, plus, blues, double blues = {counts:?}");
        // The deterministic sweep above covers rare results, including runs with no seals.
        assert!(counts.iter().enumerate().all(|(i, &n)| i == 2 || n > 0));
        let item = sample.unwrap();
        let mut bag = Inventory::new(45);
        let (_, picked) = bag.add_pickup(item).unwrap().next().unwrap();
        assert_eq!(picked.variance, item.variance);
        assert_eq!(picked.magic, item.magic);
        let wire = crate::game::chest::build_item_content_data(&picked)
            .equipment_data
            .unwrap();
        assert_eq!(wire.variance, item.variance.unwrap());
        assert_eq!(wire.plus_level, item.upgrade_level());
        // Jewelry has no repairable durability. The existing 1.696 wire sentinel is one.
        assert_eq!(wire.durability, item.max_durability().max(1));
        assert_eq!(
            wire.magic.iter().map(|m| m.packed).collect::<Vec<_>>(),
            item.magic_options()
        );
        let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING INDEXES) ON COMMIT DROP")
            .execute(&mut *tx)
            .await
            .unwrap();
        // LIKE omits the production sequence. Use an isolated identity for this transaction.
        sqlx::query("ALTER TABLE pg_temp.character_items ALTER COLUMN id ADD GENERATED ALWAYS AS IDENTITY")
            .execute(&mut *tx)
            .await
            .unwrap();
        apply_inventory_tx(&mut tx, 1, &bag.changes(), None).await.unwrap();
        let saved: (i64, Vec<i64>, i16, Option<i32>) =
            sqlx::query_as("SELECT variance, magic, upgrade_level, durability FROM pg_temp.character_items")
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        assert_eq!(
            saved,
            (
                item.variance.unwrap() as i64,
                item.saved_magic(),
                item.upgrade_level() as i16,
                None
            )
        );
        tx.rollback().await.unwrap();
    }
}

#[cfg(test)]
#[path = "loot_audit.rs"]
mod audit;
