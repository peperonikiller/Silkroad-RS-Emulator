use super::*;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use std::sync::Arc;

const FIELD: (f32, f32) = (10_000., 10_000.);

fn at((x, z): (f32, f32)) -> Position {
    Position::new(silkroad_game_base::GlobalPosition(Vector3::new(x, 0., z)), silkroad_game_base::Heading(0.))
}

struct Hunt {
    app: App,
    definition: &'static HuntDefinition,
    _runtime: Arc<tokio::runtime::Runtime>,
}

impl Hunt {
    fn rule(quest: u32) -> StarterQuest {
        let definition = HUNTS.iter().chain(EGYPT).find(|q| q.id == quest).unwrap();
        let data: &'static QuestDefinition = Box::leak(Box::new(QuestDefinition {
            id: quest,
            code: definition.code.into(),
            level: 1,
            category: QuestCategory::Normal,
            name_key: String::new(),
            reward_key: String::new(),
            revised_sky_reward: false,
            objective_keys: vec![],
            npc_codes: [None, None],
            reward: None,
        }));
        let objectives = match &definition.collection {
            Some(collection) => collection
                .items
                .iter()
                .map(|&item| HuntObjective { monster: item, needed: 5, text_key: "", marker: None })
                .collect(),
            None => definition
                .monsters
                .iter()
                .map(|&(monster, needed)| HuntObjective { monster, needed, text_key: "", marker: None })
                .collect(),
        };
        StarterQuest {
            definition,
            more: None,
            data,
            objectives,
            offer_marker: None,
            turn_in_markers: vec![],
            closed: false, gift_hour: None,
        }
    }

    fn new(quest: u32) -> Self {
        let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let _guard = runtime.enter();
        // Nothing listens there. Only the queue of the player is looked at.
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let rule = Self::rule(quest);
        let definition = rule.definition;
        let mut app = App::new();
        app.insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<CharacterPersistenceResource>(
                silkroad_agent_persistence::CharacterPersistence::new(pool.clone()).into(),
            )
            .insert_resource::<DbPool>(pool.clone().into())
            .insert_resource(ServerId(1))
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .init_resource::<Parties>()
            .insert_resource(StarterQuests(vec![rule]))
            .add_message::<EntityDeath>()
            .add_message::<SpawnDrop>()
            .add_systems(Update, credit_kills);
        drop(_guard);
        Self { app, definition, _runtime: runtime }
    }

    /// A living player next to the monster, who may have the quest.
    fn player(&mut self, id: u32, hunting: bool) -> Entity {
        let mut journal = QuestJournal::default();
        if hunting {
            let row = StoredQuest::new(self.definition.id, QuestState::Hunting);
            let targets = self.app.world().resource::<StarterQuests>().0[0].objectives.len();
            journal.quests.insert(self.definition.id, StoredQuest { objective_counts: vec![0; targets], ..row });
        }
        let mut player = Player::for_test("hunter");
        player.character.id = id;
        player.user.id = id as i32;
        player.character.state = SpawningState::Finished;
        let actor = GameEntity { unique_id: id, ref_id: 1907 };
        self.app
            .world_mut()
            .spawn((player, actor, journal, QuestSession::default(), at(FIELD), Health::new(100)))
            .id()
    }

    fn kill(&mut self, killer: EntityReference, rarity: EntityRarity) {
        let monster = match &self.definition.collection {
            Some(collection) => collection.sources[0].0,
            None => self.definition.monsters[0].0,
        };
        let mob = GameEntity { unique_id: 900, ref_id: monster };
        let target = self.app.world_mut().spawn((Monster { target: None, rarity }, mob, at(FIELD))).id();
        self.app.world_mut().write_message(EntityDeath { died: EntityReference(target, mob), killer: Some(killer) });
        self.app.update();
    }

    fn killed_by(&mut self, killer: Entity) {
        let actor = *self.app.world().get::<GameEntity>(killer).unwrap();
        self.kill(EntityReference(killer, actor), EntityRarityType::Normal.into());
    }

    fn credits(&self, player: Entity) -> usize {
        self.app.world().get::<QuestSession>(player).unwrap().pending.len()
    }

    /// The owners of the quest items that fell since the last call.
    fn owners(&mut self) -> Vec<Entity> {
        let mut drops = self.app.world_mut().resource_mut::<Messages<SpawnDrop>>();
        drops.drain().map(|drop| drop.owner.unwrap().0).collect()
    }
}

/// How many credits one kill of the first target of a quest is worth.
fn credited(quest: u32, rarity: EntityRarity, killer_model: u32) -> usize {
    let mut hunt = Hunt::new(quest);
    let player = hunt.player(1, true);
    hunt.kill(EntityReference(player, GameEntity { unique_id: 1, ref_id: killer_model }), rarity);
    hunt.credits(player)
}

#[test]
fn gm_controls_queue_only_one_active_hunt_change() {
    use crate::chat::staff::Order;
    use silkroad_protocol::gm::GmCommand;
    let mut hunt = Hunt::new(1129);
    let code = hunt.definition.code.to_owned();
    let actor = hunt.player(1, true);
    let (client, _peer) = skrillax_server::Connection::detached();
    hunt.app.world_mut().entity_mut(actor).insert((
        Client(client), Leveled::new(20, 20), PlayerInventory::for_test(49), GoldPouch::new(0),
    ));
    hunt.app.world_mut().get_mut::<Player>(actor).unwrap().character.race = Race::Chinese;
    hunt.app.add_message::<Order>().add_plugins(crate::cmd::history::test_journal)
        .add_systems(Update, staff_quests);
    let world = hunt.app.world_mut();
    for command in [
        GmCommand::CompleteQuest { code: code.clone() },
        GmCommand::RemoveQuest { code: "UNKNOWN".into() },
        GmCommand::ResetQuest { code: code.clone() },
        GmCommand::RemoveQuest { code },
    ] {
        world.write_message(Order { staff: actor, command });
    }
    hunt.app.update();
    let session = hunt.app.world().get::<QuestSession>(actor).unwrap();
    assert_eq!(session.pending.len(), 1);
    assert_eq!(session.pending[0].action, QuestTransition::ResetHunt);
}

#[test]
fn resetq_queues_each_eligible_hunt_once_only_for_the_sender() {
    use crate::chat::staff::Order;
    use silkroad_protocol::gm::GmCommand;
    let mut hunt = Hunt::new(1129);
    let actor = hunt.player(1, true);
    let other = hunt.player(2, true);
    let (client, _peer) = skrillax_server::Connection::detached();
    hunt.app.add_message::<Order>().add_plugins(crate::cmd::history::test_journal)
        .add_systems(Update, staff_quests);
    let world = hunt.app.world_mut();
    world.entity_mut(actor).insert((
        Client(client), Leveled::new(40, 40), PlayerInventory::for_test(49), GoldPouch::new(0),
    ));
    world.get_mut::<Player>(actor).unwrap().character.race = Race::Chinese;
    world.resource_mut::<StarterQuests>().0.extend([1128, 1130, 1131, 1132, 1134].map(Hunt::rule));
    {
        let mut journal = world.get_mut::<QuestJournal>(actor).unwrap();
        journal.quests.insert(1128, StoredQuest::new(1128, QuestState::Completed));
        journal.quests.get_mut(&1129).unwrap().objective_counts = vec![1, 2];
        journal.quests.insert(1130, StoredQuest::new(1130, QuestState::Ready));
        journal.quests.insert(1131, StoredQuest { due_at: Some(i64::MAX), ..StoredQuest::new(1131, QuestState::Hunting) });
        journal.quests.insert(1132, StoredQuest { reward_pending: true, ..StoredQuest::new(1132, QuestState::Ready) });
        journal.quests.insert(1134, StoredQuest::new(1134, QuestState::Ready)); // Delivery, not a hunt.
    }
    for _ in 0..2 {
        world.write_message(Order { staff: actor, command: GmCommand::ResetActiveHunts });
    }
    hunt.app.update();
    let pending = &hunt.app.world().get::<QuestSession>(actor).unwrap().pending;
    assert_eq!(pending.iter().map(|write| write.quest).collect::<Vec<_>>(), [1129, 1130]);
    assert!(pending.iter().all(|write| write.action == QuestTransition::ResetHunt && matches!(write.input, QuestInput::Staff)));
    assert_eq!(hunt.credits(other), 0);
    // With only protected entries left the command must not schedule any writes.
    let world = hunt.app.world_mut();
    world.get_mut::<QuestSession>(actor).unwrap().pending.clear();
    world.get_mut::<QuestJournal>(actor).unwrap().quests.retain(|id, _| !matches!(*id, 1129 | 1130));
    world.write_message(Order { staff: actor, command: GmCommand::ResetActiveHunts });
    hunt.app.update();
    assert_eq!(hunt.credits(actor), 0);
}

#[test]
fn party_hunts_ignore_both_share_switches_and_stop_at_the_objective() {
    for settings in [0, 1, 2, 3] {
        let mut hunt = Hunt::new(1129);
        let [helper, one, two, expired] = [1, 2, 3, 4].map(|id| hunt.player(id, id != 1));
        hunt.app.world_mut().get_mut::<QuestJournal>(expired).unwrap().quests.get_mut(&1129).unwrap().due_at = Some(1);
        hunt.app.insert_resource(Parties::for_test(&[helper, one, two, expired], settings));
        hunt.killed_by(helper);
        assert_eq!([helper, one, two, expired].map(|p| hunt.credits(p)), [0, 1, 1, 0], "{settings}");
        hunt.killed_by(one);
        assert_eq!([one, two].map(|p| hunt.credits(p)), [2, 2], "{settings}");
        hunt.killed_by(two);
        hunt.killed_by(helper);
        assert_eq!([helper, one, two, expired].map(|p| hunt.credits(p)), [0, 3, 3, 0], "{settings}");
    }
}

#[test]
fn a_sharing_party_shares_kills_with_everybody_near() {
    let mut hunt = Hunt::new(1129);
    let [helper, near, dead, far, loading, stranger, other] = [1, 2, 3, 4, 5, 6, 7].map(|id| hunt.player(id, id != 1));
    let world = hunt.app.world_mut();
    world.get_mut::<Health>(dead).unwrap().reduce(1000);
    // The range of the party is 75 metres from the killer.
    *world.get_mut::<Position>(near).unwrap() = at((FIELD.0 + 750., FIELD.1));
    *world.get_mut::<Position>(far).unwrap() = at((FIELD.0 - 751., FIELD.1));
    world.get_mut::<Player>(loading).unwrap().character.state = SpawningState::Loading;
    let copy = crate::comp::pos::Copied::new(std::num::NonZeroU32::MIN, at(FIELD).saved());
    *world.get_mut::<Position>(other).unwrap() = at(FIELD).inside(copy);
    let members = [helper, near, dead, far, loading, other];
    hunt.app.insert_resource(Parties::for_test(&members, 3));
    hunt.killed_by(helper);
    let credits = |hunt: &Hunt| [helper, near, dead, far, loading, stranger, other].map(|player| hunt.credits(player));
    assert_eq!(credits(&hunt), [0, 1, 0, 0, 0, 0, 0]);
    // The own kill counts once.
    hunt.killed_by(near);
    hunt.killed_by(stranger);
    assert_eq!(credits(&hunt), [0, 2, 0, 0, 0, 1, 0]);
}

/// Needs the client data for the item. One item falls for a kill, never more.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn members_take_turns_with_quest_items() {
    let media = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
    WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(media, "169841").unwrap()).unwrap();
    let quest = HUNTS.iter().chain(EGYPT).find(|quest| quest.collection.is_some()).unwrap().id;
    let mut hunt = Hunt::new(quest);
    let [helper, one, two, done] = [1, 2, 3, 4].map(|id| hunt.player(id, id != 1));
    hunt.app.world_mut().get_mut::<QuestJournal>(done).unwrap().quests.get_mut(&quest).unwrap().objective_counts.fill(5);
    hunt.app.insert_resource(Parties::for_test(&[helper, one, two, done], 3));
    let mut fell = Vec::new();
    for round in 0..400 {
        // Whoever kills has no advantage.
        hunt.killed_by([helper, one][round % 2]);
        let owners = hunt.owners();
        assert!(owners.len() <= 1);
        fell.extend(owners);
    }
    assert!(fell.len() > 3, "{}", fell.len());
    for (turn, owner) in fell.iter().enumerate() {
        assert_eq!(*owner, [one, two][turn % 2]);
    }
    for settings in [0, 1, 2] {
        hunt.app.insert_resource(Parties::for_test(&[helper, one, two, done], settings));
        for _ in 0..50 {
            hunt.killed_by(helper);
        }
        assert!(hunt.owners().is_empty(), "items are not shared with settings {settings}");
    }
}

#[test]
fn a_turn_skips_those_who_need_nothing() {
    let [a, b, c] = [1, 2, 3].map(|n| Entity::from_raw_u32(n).unwrap());
    let all = [a, b, c];
    assert_eq!(next_in_turn(&all, &all, None), Some(a));
    assert_eq!(next_in_turn(&all, &all, Some(c)), Some(a));
    assert_eq!(next_in_turn(&all, &[a, c], Some(a)), Some(c));
    assert_eq!(next_in_turn(&all, &[b], Some(b)), Some(b), "alone again");
    assert_eq!(next_in_turn(&[a, b], &[b], Some(c)), Some(b), "the last one left the party");
    assert_eq!(next_in_turn(&all, &[], None), None);
}

#[test]
fn every_variant_of_a_monster_counts() {
    use EntityRarityType::*;
    let kill = |quest, rarity| credited(quest, rarity, 1907);
    assert_eq!(kill(1129, Normal.into()), 1);
    for rarity in [Champion.into(), Giant.into(), EntityRarity::new(true, Normal), EntityRarity::new(true, Unique2)] {
        assert_eq!(kill(1129, rarity), 1, "{rarity:?}");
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
    InventoryPlan::new(&bag, next, None).apply(&mut bag, &Client(client), None);
    let packets: Vec<_> = std::iter::from_fn(|| peer.sent()).collect();
    assert_eq!(packets.iter().map(|packet| packet.opcode()).collect::<Vec<_>>(), [0x3040, 0xb034, 0xb034]);
    assert_eq!(packets[0].as_packet::<BagItemUpdate>(), Some(&BagItemUpdate::amount(18, 4)));
}
