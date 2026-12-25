use super::*;
use silkroad_definitions::rarity::EntityRarity;
use std::sync::Arc;

/// How many credits one kill of the first target of a quest is worth.
fn credited(quest: u32, rarity: EntityRarity, killer_model: u32) -> usize {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let _guard = runtime.enter();
    // Nothing listens there. Only the queue of the player is looked at.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let definition = HUNTS.iter().chain(EGYPT).find(|q| q.id == quest).unwrap();
    let data: &'static QuestDefinition = Box::leak(Box::new(QuestDefinition {
        id: quest,
        code: definition.code.into(),
        level: 1,
        category: QuestCategory::Normal,
        name_key: String::new(),
        reward_key: String::new(),
        objective_keys: vec![],
        npc_codes: [None, None],
        reward: None,
    }));
    let objectives = definition
        .monsters
        .iter()
        .map(|&(monster, needed)| HuntObjective { monster, needed, text_key: "", marker: None })
        .collect();
    let mut app = App::new();
    app.insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<CharacterPersistenceResource>(
            silkroad_agent_persistence::CharacterPersistence::new(pool.clone()).into(),
        )
        .insert_resource::<DbPool>(pool.clone().into())
        .insert_resource(ServerId(1))
        .init_resource::<ProgressionWrites>()
        .init_resource::<VitalWrites>()
        .insert_resource(StarterQuests(vec![StarterQuest {
            definition,
            more: None,
            data,
            objectives,
            offer_marker: None,
            turn_in_marker: None,
        }]))
        .add_message::<EntityDeath>()
        .add_message::<SpawnDrop>()
        .add_systems(Update, credit_kills);
    let actor = GameEntity { unique_id: 1, ref_id: 1907 };
    let mut journal = QuestJournal::default();
    journal.quests.insert(
        quest,
        StoredQuest { objective_counts: vec![0; definition.monsters.len()], ..StoredQuest::new(quest, QuestState::Hunting) },
    );
    let player = app.world_mut().spawn((Player::for_test("hunter"), actor, journal, QuestSession::default())).id();
    let mob = GameEntity { unique_id: 2, ref_id: definition.monsters[0].0 };
    let at = Position::new(
        silkroad_game_base::GlobalPosition(Vector3::new(10_000., 0., 10_000.)),
        silkroad_game_base::Heading(0.),
    );
    let target = app.world_mut().spawn((Monster { target: None, rarity }, mob, at)).id();
    let killer = EntityReference(player, GameEntity { unique_id: 1, ref_id: killer_model });
    app.world_mut().write_message(EntityDeath { died: EntityReference(target, mob), killer: Some(killer) });
    app.update();
    app.world().get::<QuestSession>(player).unwrap().pending.len()
}

#[test]
fn only_ordinary_monsters_and_named_bosses_count() {
    use EntityRarityType::*;
    let kill = |quest, rarity| credited(quest, rarity, 1907);
    assert_eq!(kill(1129, Normal.into()), 1);
    for rarity in [Champion.into(), Giant.into(), EntityRarity::new(true, Normal), EntityRarity::new(true, Unique2)] {
        assert_eq!(kill(1129, rarity), 0, "{rarity:?}");
    }
    // Quest 539 asks for Apis. The character data makes it a boss.
    assert_eq!(kill(539, Unique2.into()), 1);
    assert_eq!(kill(539, Unique.into()), 1);
}

/// The killer has to be the player itself. See the damage over time test in
/// free_pvp_tests.rs, which checks that such a kill names its player in full.
#[test]
fn a_kill_needs_the_whole_identity_of_the_player() {
    let normal = EntityRarityType::Normal.into();
    assert_eq!(credited(1129, normal, 1907), 1);
    assert_eq!(credited(1129, normal, 0), 0);
}

/// As a gained item the client prints "-1 pieces gained" for them.
#[test]
fn handed_over_items_are_never_announced_as_gained() {
    use super::more_quest_tests::stand_in;
    use silkroad_protocol::companions::BagItemUpdate;
    let mut bag = PlayerInventory::for_test(40);
    let mut next = bag.preview();
    for (raw, id, before, after) in [(18, 7, 5, 4), (19, 7, 2, 0), (20, 8, 1, 3)] {
        let slot = bag.slot_from_raw(raw).unwrap();
        bag.set_item(slot, stand_in(id, before)).unwrap();
        if after > 0 {
            next.set_item(slot, stand_in(id, after)).unwrap();
        }
    }
    let (client, peer) = skrillax_server::Connection::detached();
    InventoryPlan::new(&bag, next, None).apply(&mut bag, &Client(client));
    let packets: Vec<_> = std::iter::from_fn(|| peer.sent()).collect();
    assert_eq!(packets.iter().map(|packet| packet.opcode()).collect::<Vec<_>>(), [0x3040, 0xb034, 0xb034]);
    assert_eq!(packets[0].as_packet::<BagItemUpdate>(), Some(&BagItemUpdate::amount(18, 4)));
}
