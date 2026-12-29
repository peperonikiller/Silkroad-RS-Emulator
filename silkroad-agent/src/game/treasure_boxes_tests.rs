use super::*;
use crate::comp::EntityReference;
use crate::ext::DbPool;
use crate::persistence::{ProgressionWrites, VitalWrites};
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_definitions::TypeId;
use silkroad_game_base::{ChangeTracked, GlobalPosition, Heading, Inventory, LocalPosition, SpawningState};
use skrillax_server::{Connection, DetachedPeer};

const BOX_ID: u32 = 7;

fn items() -> &'static DataMap<RefItemData> {
    static ITEMS: std::sync::OnceLock<DataMap<RefItemData>> = std::sync::OnceLock::new();
    ITEMS.get_or_init(|| {
        let potions = TreasureConfig::default().contents.into_iter().map(|content| (content.item, TypeId(3, 3, 1, 1)));
        let keys = KEYS.map(|key| (key.to_owned(), TypeId(3, 3, 9, 0)));
        let other = ("ITEM_OTHER".to_owned(), TypeId(3, 3, 11, 12));
        let list = potions.chain(keys).chain([other]).zip(1u32..).map(|((code, TypeId(a, b, c, d)), id)| {
            let mut row = vec!["0".to_owned(); 160];
            for (column, value) in [(0, 1), (1, id), (9, a.into()), (10, b.into()), (11, c.into()), (12, d.into()), (57, 50), (58, 2)] {
                row[column] = value.to_string();
            }
            row[2] = code;
            row.join("\t").parse().unwrap()
        });
        DataMap::new(list.collect())
    })
}

fn bag(size: usize, held: &[(u8, &str, u16)]) -> PlayerInventory {
    let mut bag = PlayerInventory::for_test(size);
    for &(raw, code, amount) in held {
        let mut item = output(items(), code).unwrap();
        item.type_data = ItemTypeData::Consumable { amount };
        let slot = bag.slot_from_raw(raw).unwrap();
        bag.set_item(slot, item).unwrap();
    }
    ChangeTracked::changes(&mut *bag);
    bag
}

fn count(bag: &Inventory, part: &str) -> u16 {
    bag.items().filter(|(_, item)| item.reference.code().contains(part)).map(|(_, item)| item.stack_size()).sum()
}

/// Always this outcome.
fn only(found: Found) -> TreasureConfig {
    let (treasure_percent, damage_percent) = match found {
        Found::Treasure => (100., 0.),
        Found::Damage => (0., 100.),
        Found::Monsters => (0., 0.),
    };
    TreasureConfig { treasure_percent, damage_percent, ..default() }
}

fn tried(bag: &PlayerInventory, number: usize, rules: &TreasureConfig) -> Result<(Draft, Found), Option<&'static str>> {
    let mut draft = Draft::new(bag, GoldPouch::new(0));
    unlock(&mut draft, items(), number, rules, &mut rand::rng()).map(|found| (draft, found))
}

#[test]
fn each_box_takes_one_of_its_own_keys() {
    for number in 0..4 {
        let held = [(17, KEYS[number], 3), (18, KEYS[(number + 1) % 4], 1)];
        for outcome in [Found::Treasure, Found::Damage, Found::Monsters] {
            let live = bag(40, &held);
            let (draft, found) = tried(&live, number, &only(outcome)).ok().unwrap();
            assert_eq!(found, outcome);
            assert_eq!((count(&draft.inventory, KEYS[number]), count(&draft.inventory, "KEY")), (2, 3));
            let won = if outcome == Found::Treasure { 20 } else { 0 };
            assert_eq!(count(&draft.inventory, "_05"), won);
            assert_eq!(count(&live, "KEY"), 4, "the live bag waits for the commit");
        }
        let wrong = bag(40, &held[1..]);
        assert_eq!(tried(&wrong, number, &only(Found::Treasure)).err(), Some(Some(NO_KEY)));
    }
}

#[test]
fn a_full_bag_or_a_mistake_in_the_settings_costs_no_key() {
    let full = bag(19, &[(17, KEYS[0], 1), (18, "ITEM_OTHER", 1)]);
    for outcome in [Found::Treasure, Found::Damage, Found::Monsters] {
        assert_eq!(tried(&full, 0, &only(outcome)).err(), Some(Some(FULL)), "before the roll");
    }
    let bag = bag(40, &[(17, KEYS[0], 1)]);
    let unknown = Content { item: "ITEM_UNKNOWN".into(), amount: 1 };
    for contents in [vec![], vec![unknown]] {
        assert_eq!(tried(&bag, 0, &TreasureConfig { contents, ..only(Found::Treasure) }).err(), Some(None));
    }
}

struct Game {
    app: App,
    chest: Entity,
}

fn place(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(x, 0.0, 1000.0)), Heading::from(0u16))
}

impl Game {
    fn new(rules: TreasureConfig) -> Self {
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let pool = {
            let _inside = runtime.enter();
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1))
        };
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Time<Real>>()
            .init_resource::<checkout::Pending>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .init_resource::<EntityLookup>()
            .insert_resource(crate::tasks::TaskCreator::from(runtime))
            .insert_resource(DbPool::from(pool))
            .insert_resource(GameConfig { treasure_boxes: rules, ..default() })
            .insert_resource(Tables(items(), None))
            .add_message::<PlayerInputEvent<NpcTalkRequest>>()
            .add_message::<PlayerInputEvent<QuestDialogueSelection>>()
            .add_message::<EntityDeath>()
            .add_message::<SpawnDrop>()
            .add_message::<SpawnMonster>()
            .add_message::<crate::event::ClientDisconnectedEvent>()
            .add_systems(Update, (checkout::finish, crate::game::last_page::dismiss, label, open, choose, spring, leave_keys).chain());
        let npc = NPC {
            raw_heading: 0,
            menu: crate::comp::npc::NpcMenu::Shop,
            option_mask: 0,
            travel: None,
        };
        let chest = app.world_mut().spawn((npc, place(1010.0), GameEntity { unique_id: BOX_ID, ref_id: FIRST_BOX + 3 })).id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(BOX_ID, chest);
        app.update();
        Self { app, chest }
    }

    fn join(&mut self, id: u32, keys: u16) -> (Entity, DetachedPeer) {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test(&format!("Player{id}"));
        player.character.id = id;
        player.character.state = SpawningState::Finished;
        let held = [(17, KEYS[3], keys)];
        let parts = (
            Client(connection), player, place(1000.0), Health::new(100), bag(40, &held), GoldPouch::new(0),
            Target::for_test(self.chest), GameEntity { ref_id: 1907, unique_id: id },
        );
        (self.app.world_mut().spawn(parts).id(), peer)
    }

    fn send<T: Send + Sync + 'static>(&mut self, player: Entity, input: T) {
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        self.app.update();
    }

    fn talk(&mut self, player: Entity) {
        self.send(player, NpcTalkRequest { unique_id: BOX_ID, option: NPC_OPTION_TALK_START });
    }

    fn unlock(&mut self, player: Entity) {
        self.send(player, QuestDialogueSelection { selection: FIRST_CHOICE });
    }

    fn stored(&mut self, saved: bool) {
        self.app.world_mut().resource_mut::<checkout::Pending>().answer_for_test(saved);
        self.app.update();
        self.app.update();
    }

    fn waits(&self, player: Entity) -> bool {
        self.app.world().get::<PlayerInventory>(player).unwrap().quest_pending
    }

    fn keys(&self, player: Entity) -> u16 {
        count(self.app.world().get::<PlayerInventory>(player).unwrap(), "KEY")
    }

    fn health(&self, player: Entity) -> u32 {
        self.app.world().get::<Health>(player).unwrap().current_health
    }
}

/// The texts of the pages, and "" for a closed conversation.
fn pages(peer: &DetachedPeer) -> Vec<String> {
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| match packet.as_packet::<QuestDialogue>() {
            Some(page) => Some(page.text_key.clone()),
            None => packet.as_packet::<UnTargetEntityResponse>().map(|_| String::new()),
        })
        .collect()
}

#[test]
fn a_trap_hurts_once_the_key_is_stored_as_used() {
    let mut game = Game::new(only(Found::Damage));
    let (a, peer) = game.join(1, 2);
    let (b, other) = game.join(2, 1);
    game.talk(a);
    assert_eq!(pages(&peer), ["SN_NPC_TQ_TREASUREBOX4_BS"]);
    game.unlock(a);
    assert!(game.waits(a) && pages(&peer).is_empty());
    assert_eq!((game.keys(a), game.health(a)), (2, 100), "nothing happens before the commit");
    // A second answer finds no open page.
    game.unlock(a);
    game.stored(true);
    assert_eq!((game.keys(a), game.health(a)), (1, 80));
    assert_eq!(pages(&peer), [HURT]);
    assert!(!game.waits(a) && game.app.world().get::<Found>(a).is_none());
    assert_eq!((game.keys(b), game.health(b)), (1, 100));
    assert!(other.sent().is_none(), "the box belongs to whoever opens it");
    // It never kills.
    game.app.world_mut().get_mut::<Health>(a).unwrap().current_health = 5;
    game.talk(a);
    game.unlock(a);
    game.stored(true);
    assert_eq!((game.keys(a), game.health(a)), (0, 1));
    pages(&peer);
    game.talk(a);
    game.unlock(a);
    assert_eq!(pages(&peer), ["SN_NPC_TQ_TREASUREBOX4_BS", NO_KEY]);
}

#[test]
fn confirm_closes_every_page_that_ends_the_conversation() {
    use crate::game::last_page::CONFIRM;
    let mut seen = vec![];
    for (outcome, keys, room) in [(Found::Damage, 1, true), (Found::Monsters, 1, true), (Found::Damage, 0, true), (Found::Damage, 1, false)] {
        // The monsters of the default settings need the client data.
        let mut game = Game::new(TreasureConfig { monsters: vec![], ..only(outcome) });
        let (a, peer) = game.join(1, keys);
        if !room {
            game.app.world_mut().entity_mut(a).insert(bag(18, &[(17, KEYS[3], 1)]));
        }
        if keys == 0 {
            game.app.world_mut().entity_mut(a).insert(bag(40, &[]));
        }
        game.talk(a);
        game.unlock(a);
        if game.waits(a) {
            game.stored(true);
        }
        let page = pages(&peer).pop().unwrap();
        game.send(a, QuestDialogueSelection { selection: CONFIRM });
        assert_eq!(pages(&peer), [""], "{page}");
        seen.push(page);
    }
    assert_eq!(seen, [HURT, SUMMONED, NO_KEY, FULL]);
}

#[test]
fn a_failed_write_or_a_lost_connection_springs_nothing() {
    let mut game = Game::new(only(Found::Damage));
    let (a, peer) = game.join(1, 1);
    game.talk(a);
    game.unlock(a);
    pages(&peer);
    game.stored(false);
    assert_eq!((game.keys(a), game.health(a)), (1, 100));
    assert_eq!(pages(&peer), [""]);
    game.talk(a);
    game.unlock(a);
    game.app.world_mut().despawn(a);
    game.stored(true);
}

#[test]
fn only_the_first_answer_at_the_box_counts() {
    for case in 0..7 {
        let mut game = Game::new(only(Found::Damage));
        let (a, peer) = game.join(1, 1);
        if case != 1 {
            game.talk(a);
            assert_eq!(pages(&peer).len(), 1);
        }
        let mut world = game.app.world_mut().entity_mut(a);
        let mut selection = FIRST_CHOICE;
        match case {
            2 => *world.get_mut::<Position>().unwrap() = place(1900.0),
            3 => *world.get_mut::<Health>().unwrap() = Health::new(0),
            4 => world.get_mut::<PlayerInventory>().unwrap().exchange_held = true,
            5 => selection += 1,
            6 => { world.remove::<Target>(); },
            _ => {},
        }
        game.send(a, QuestDialogueSelection { selection });
        assert_eq!(game.waits(a), case == 0, "case {case}");
        // Without a page there is no answer either: it may belong to another conversation.
        assert_eq!(pages(&peer).len(), usize::from(case > 1), "case {case}");
    }
}

#[test]
fn only_wild_monsters_of_level_two_leave_a_key() {
    let mut game = Game::new(TreasureConfig { key_percent: 100., ..default() });
    let (player, _peer) = game.join(1, 0);
    let killer = EntityReference(player, GameEntity { ref_id: 1907, unique_id: 1 });
    let at = |region: u16| {
        Position::new(LocalPosition(region.into(), cgmath::Vector3::new(10., 0., 10.)).to_global(), Heading::from(0u16))
    };
    let den = Entity::PLACEHOLDER;
    let cases = [
        (LEVEL_TWO, SpawnedBy::Spawner(den), true, 1),
        (LEVEL_TWO, SpawnedBy::None, true, 0),
        (LEVEL_TWO, SpawnedBy::Test(den), true, 0),
        (LEVEL_TWO - 1, SpawnedBy::Spawner(den), true, 0),
        (LEVEL_TWO, SpawnedBy::Spawner(den), false, 0),
    ];
    for (case, (region, origin, killed, expected)) in cases.into_iter().enumerate() {
        let body = GameEntity { ref_id: 14801, unique_id: 50 };
        let foe = Monster { target: None, rarity: EntityRarityType::Normal.into() };
        let foe = game.app.world_mut().spawn((foe, body, at(region), origin)).id();
        game.app.world_mut().write_message(EntityDeath {
            died: EntityReference(foe, body),
            killer: killed.then_some(killer),
        });
        game.app.update();
        let drops: Vec<_> = game.app.world_mut().resource_mut::<Messages<SpawnDrop>>().drain().collect();
        assert_eq!(drops.len(), expected, "case {case}");
        for drop in drops {
            assert!(is_key(&drop.item) && drop.item.stack_size() == 1);
            assert!(crate::game::quest::is_quest_item(&drop.item), "so the pickup needs its exception");
            assert_eq!(drop.owner.map(|owner| owner.0), Some(player));
        }
    }
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn the_client_data_has_every_name() {
    let items = crate::world::packed_test_items();
    let rules = TreasureConfig::default();
    for key in KEYS {
        let key = items.find_code(key).unwrap();
        assert!(key.allows_ground_loot(), "otherwise it never appears on the ground");
        assert!(key.common.type_id == TypeId(3, 3, 9, 0));
    }
    for content in &rules.contents {
        assert!(items.find_code(&content.item).unwrap().max_stack_size >= content.amount);
    }
    let path = std::env::var("SILKROAD_MEDIA_PK2").unwrap();
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(path, crate::world::BLOWFISH_KEY).unwrap();
    let characters = silkroad_data::characterdata::load_character_map(&media).unwrap();
    for (number, box_id) in (FIRST_BOX..).take(4).enumerate() {
        assert_eq!(characters.find_id(box_id).unwrap().code(), format!("NPC_TQ_TREASUREBOX{}", number + 1));
    }
    // Two monsters appear beside the player.
    let mut game = Game::new(only(Found::Monsters));
    game.app.insert_resource(Tables(self::items(), Some(Box::leak(Box::new(characters)))));
    let (a, peer) = game.join(1, 1);
    game.talk(a);
    game.unlock(a);
    pages(&peer);
    assert_eq!(game.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().count(), 0);
    game.stored(true);
    assert_eq!(pages(&peer), [SUMMONED]);
    let orders: Vec<_> = game.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().collect();
    assert_eq!(orders.iter().map(|order| order.ref_id).collect::<Vec<_>>(), [14801, 14804]);
    assert!(orders.iter().all(|order| order.beside.is_some()) && game.health(a) == 100);
}
