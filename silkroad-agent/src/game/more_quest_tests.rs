//! Plays the quests with the real systems. The test plays the database: it
//! decides about every write with the function that the real transaction uses,
//! and it refuses items that are not in the stored bag.
use super::*;
use crate::comp::npc::NpcMenu;
use crate::comp::EntityReference;
use crate::game::companions::tests::{item, place};
use crate::game::companions::PetKeeper;
use crate::game::jobs::{dress_for_test, Career};
use silkroad_agent_persistence::{advance_quest, QuestNext};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_definitions::type_id::TypeId;
use silkroad_protocol::community::{AddFriend, FriendCommand, MentorPageRequest};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, OnceLock};

#[path = "berserk_quest_tests.rs"]
mod berserk;

#[path = "captive_quest_tests.rs"]
mod captives;

#[path = "weekend_gift_tests.rs"]
mod weekend_gifts;

#[path = "race_quest_tests.rs"]
mod race;

#[path = "white_viper_tests.rs"]
mod white_viper;

const LEVEL: u8 = 110;

/// The highest level of a server that offers this quest. Those of Jupiter, Arabia and the Sky Temple
/// and two deliveries need more than 110.
fn cap(id: u32) -> u8 {
    if (915..=1041).contains(&id) || (1448..=1764).contains(&id) && !(1517..=1751).contains(&id)
        || (1780..=1805).contains(&id) || matches!(id, 854 | 904) { 140 } else { LEVEL }
}
const GOLD: u64 = 1_000_000;

/// Any item, as long as no client data is loaded. Quest items stack to 250.
pub(super) fn stand_in(id: u32, amount: u16) -> Item {
    static MADE: OnceLock<Mutex<BTreeMap<u32, Item>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Mutex::default).lock().unwrap();
    let known = made.entry(id).or_insert_with(|| {
        let mut new = item(id, TypeId(3, 3, 9, 0), 1);
        let mut reference = item(id, TypeId(3, 3, 9, 0), 1).reference.clone();
        reference.max_stack_size = 250;
        new.reference = Box::leak(Box::new(reference));
        new
    });
    Item { type_data: ItemTypeData::Consumable { amount }, ..*known }
}

fn every_rule() -> impl Iterator<Item = &'static HuntDefinition> {
    // Goods Supplier gifts are a choice of real equipment. See the test with client data.
    HUNTS.iter().chain(EGYPT).chain(more::rules())
}

fn stand_in_quest(definition: &'static HuntDefinition) -> StarterQuest {
    let more = more::find(definition.id);
    let marker = |kind| QuestMapMarker {
        id: definition.id, context: definition.id, flags: 0, kind, region: 25000, x: 0, y: 0, z: 0, npc_uid: None,
    };
    let data = QuestDefinition {
        id: definition.id,
        code: definition.code.into(),
        level: 1,
        category: QuestCategory::Normal,
        name_key: format!("SN_{}", definition.code),
        reward_key: String::new(),
        revised_sky_reward: false,
        objective_keys: vec![],
        npc_codes: [None, None],
        reward: None,
    };
    StarterQuest {
        definition,
        more,
        data: Box::leak(Box::new(data)),
        objectives: definition
            .monsters
            .iter()
            .map(|&(monster, needed)| HuntObjective { monster, needed, text_key: "", marker: Some(marker(2)) })
            .collect(),
        offer_marker: Some(marker(1)),
        turn_in_markers: vec![marker(3)],
        closed: false,
        gift_hour: None,
    }
}

fn model(race: Race, woman: bool) -> u32 {
    match (race, woman) {
        (Race::Chinese, false) => 1907,
        (Race::Chinese, true) => 1920,
        (_, false) => 14717,
        (_, true) => 14730,
    }
}

/// What is stored of the player.
#[derive(Default)]
struct Stored {
    rows: BTreeMap<u32, StoredQuest>,
    bag: BTreeMap<u8, (u32, u16)>,
    gold: u64,
    level: u8,
}

struct Game {
    app: App,
    player: Entity,
    stored: Stored,
    /// Account and quest, with the day of the last turn-in that counts for the account.
    claims: BTreeMap<(i32, u32), i32>,
    /// The account of the next character. Without it everybody has their own.
    account: Option<i32>,
    today: i32,
    next_id: u32,
    npcs: BTreeMap<u32, Entity>,
    level: u8,
    woman: bool,
    /// What the next monsters are, in turn.
    rarities: Vec<EntityRarity>,
    _runtime: Arc<tokio::runtime::Runtime>,
}

impl Game {
    fn new(mut quests: Vec<StarterQuest>) -> Self {
        // The weekend gifts are open unless a test says otherwise.
        for quest in quests.iter_mut().filter(|quest| more::weekend::is_gift(quest.id())) {
            quest.gift_hour = Some(more::weekend::GiftHour { day: quest_day(), ends: quest_now() + 3600 });
        }
        let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
        let _guard = runtime.enter();
        // Nothing listens there. The answers come from this test.
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut config = GameConfig { max_level: LEVEL, ..GameConfig::default() };
        // The scenes have tests of their own.
        config.systems.scenes = false;
        let mut app = App::new();
        app.insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<CharacterPersistenceResource>(
                silkroad_agent_persistence::CharacterPersistence::new(pool.clone()).into(),
            )
            .insert_resource::<DbPool>(pool.clone().into())
            .insert_resource(ServerId(1))
            .insert_resource(config)
            .insert_resource(StarterQuests(quests))
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .init_resource::<EntityLookup>()
            .init_resource::<Time<Real>>()
            .init_resource::<crate::game::academy::Academies>()
            .init_resource::<crate::game::party::Parties>()
            .add_message::<PlayerInputEvent<NpcTalkRequest>>()
            .add_message::<PlayerInputEvent<QuestDialogueSelection>>()
            .add_message::<PlayerInputEvent<AcceptQuest>>()
            .add_message::<PlayerInputEvent<SelectQuestReward>>()
            .add_message::<PlayerInputEvent<AbandonQuest>>()
            .add_message::<PlayerInputEvent<silkroad_protocol::quest::EndScene>>()
            .add_message::<PlayerInputEvent<MentorPageRequest>>()
            .add_message::<PlayerInputEvent<FriendCommand>>()
            .add_message::<EntityDeath>()
            .add_message::<crate::game::egypt_temple::TempleKill>()
            .add_message::<SpawnDrop>()
            .add_message::<QuestPickup>()
            .add_message::<LevelUpEvent>()
            .add_message::<ClientDisconnectedEvent>()
            .add_systems(
                Update,
                (apply_writes, watch_scenes, open_dialogue, select_dialogue, abandon, pickup, credit_kills, credit_deeds, credit_temple_kills).chain(),
            );
        berserk::register(&mut app);
        captives::register(&mut app);
        let player = app.world_mut().spawn_empty().id();
        drop(_guard);
        let mut game = Self {
            app, player, stored: Stored::default(), claims: BTreeMap::new(), account: None, today: quest_day(), next_id: 10, npcs: BTreeMap::new(),
            level: LEVEL, woman: false, rarities: vec![EntityRarityType::Normal.into()], _runtime: runtime,
        };
        game.join(1, Race::Chinese);
        game
    }

    /// A new character with an empty bag.
    fn join(&mut self, id: u32, race: Race) {
        self.app.world_mut().resource_mut::<GameConfig>().max_level = cap(id);
        self.app.world_mut().despawn(self.player);
        self.stored = Stored { gold: GOLD, ..Stored::default() };
        self.enter(id, race);
    }

    /// Everything the server knows comes from what is stored.
    fn enter(&mut self, id: u32, race: Race) {
        let mut player = Player::for_test("quester");
        player.character.id = id;
        player.user.id = self.account.unwrap_or(id as i32);
        player.character.race = race;
        player.character.state = SpawningState::Finished;
        let mut bag = PlayerInventory::for_test(109);
        for (&slot, &(item, amount)) in &self.stored.bag {
            let slot = bag.slot_from_raw(slot).unwrap();
            bag.put_item_at(slot, quest_item(item, amount).unwrap()).unwrap();
        }
        bag.take_final_slots();
        let account_days = self.claims.iter().filter(|((account, _), _)| *account == player.user.id)
            .map(|(&(_, quest), &day)| (quest, day)).collect();
        let journal = QuestJournal { quests: self.stored.rows.clone(), account_days, ..QuestJournal::default() };
        self.next_id += 1;
        let actor = GameEntity { unique_id: self.next_id, ref_id: model(race, self.woman) };
        let (client, _peer) = skrillax_server::Connection::detached();
        // Without a peer nobody reads the packets, and nothing needs to.
        self.player = self.app.world_mut().spawn((
            (player, actor, Client(client), place(1000.0), Health::new(100)),
            (Leveled::new(self.level, self.level), Experienced::new(0, 0), SP::new(0), GoldPouch::new(self.stored.gold)),
            (bag, journal, QuestSession::default(), crate::game::hwan::BerserkLevel(self.stored.level)),
        )).id();
    }

    fn relog(&mut self) {
        let (id, race) = self.player::<Player, _>(|player| (player.character.id, player.character.race));
        self.app.world_mut().despawn(self.player);
        self.enter(id, race);
    }

    fn player<C: Component, T>(&self, read: impl Fn(&C) -> T) -> T {
        read(self.app.world().get::<C>(self.player).unwrap())
    }

    fn rule(&self, id: u32) -> &StarterQuest {
        self.app.world().resource::<StarterQuests>().by_id(id).unwrap()
    }

    fn send<T: Send + Sync + 'static>(&mut self, input: T) {
        let player = self.player;
        self.app.world_mut().write_message(PlayerInputEvent { player, input });
        self.app.update();
    }

    fn talk(&mut self, npc: u32) {
        let entity = match self.npcs.get(&npc) {
            Some(&entity) => entity,
            None => {
                self.next_id += 1;
                let body = NPC { raw_heading: 0, menu: NpcMenu::Standard, option_mask: 1 << NPC_MENU_BIT_TALK_START, travel: None };
                let object = GameEntity { unique_id: self.next_id, ref_id: npc };
                let entity = self.app.world_mut().spawn((body, object, place(1001.0))).id();
                self.app.world_mut().resource_mut::<EntityLookup>().add_entity(self.next_id, entity);
                self.npcs.insert(npc, entity);
                entity
            },
        };
        let unique_id = self.app.world().get::<GameEntity>(entity).unwrap().unique_id;
        self.app.world_mut().entity_mut(self.player).insert(Target::for_test(entity));
        self.send(NpcTalkRequest { unique_id, option: NPC_OPTION_TALK_START });
    }

    /// Opens this quest, from the list if the NPC has several.
    fn talk_about(&mut self, npc: u32, id: u32) {
        self.talk(npc);
        for _ in 0..30 {
            let choice = self.player::<QuestSession, _>(|session| match &session.dialogue.as_ref()?.page {
                DialoguePage::SelectQuest { ids, offset } => {
                    let entries = quest_choices(ids, *offset);
                    let next = PageChoice::Page(offset + PAGE_SIZE);
                    let found = entries.iter().position(|entry| *entry == PageChoice::Quest(id));
                    found.or_else(|| entries.iter().position(|entry| *entry == next))
                },
                _ => None,
            });
            let Some(choice) = choice else { return };
            self.choose(FIRST_CHOICE + choice as u8);
        }
        panic!("{id} is not on the list of {npc}");
    }

    fn choose(&mut self, selection: u8) {
        self.send(QuestDialogueSelection { selection });
    }

    fn page(&self) -> Option<String> {
        self.player::<QuestSession, _>(|session| session.dialogue.as_ref().map(|dialogue| format!("{:?}", dialogue.page)))
    }

    /// The transition that the open page would confirm.
    fn offered(&self) -> Option<QuestTransition> {
        self.player::<QuestSession, _>(|session| match session.dialogue.as_ref()?.page {
            DialoguePage::Confirm { action, .. } | DialoguePage::Steps { action, .. } => Some(action),
            DialoguePage::Mode { .. } => Some(QuestTransition::Accept),
            DialoguePage::Select { .. } => Some(QuestTransition::Complete),
            _ => None,
        })
    }

    fn open_writes(&self) -> usize {
        self.player::<QuestSession, _>(|session| session.pending.len())
    }

    /// Decides about the oldest open write as the database would.
    fn answer(&mut self, safe_mode: bool) -> QuestWriteResult {
        let (id, action, gain, gold, slots, due_at) = self.player::<QuestSession, _>(|session| {
            let write = session.pending.front().expect("a write");
            let slots = write.inventory.as_ref().map_or(vec![], |plan| plan.slots.clone());
            (write.quest, write.action, write.gain, write.payment.as_ref().map(|(gold, _)| *gold), slots, write.due_at)
        });
        let row = self.stored.rows.get(&id);
        let terms = QuestTerms { due_at, ..self.rule(id).terms(row, safe_mode, gain) };
        let same = slots.iter().all(|slot| self.stored.bag.get(&slot.slot).copied() == slot.before);
        let claim = (self.player::<Player, _>(|player| player.user.id), id);
        let day = terms.day.unwrap_or(self.today);
        let had = terms.per_account && self.claims.get(&claim).is_some_and(|&last| last >= day);
        let result = match advance_quest(id, row, action, &terms, self.today, &slots) {
            _ if !same => QuestWriteResult::Rejected,
            QuestNext::Rejected => QuestWriteResult::Rejected,
            QuestNext::Stored(next) if had && next.state == QuestState::Completed && action == QuestTransition::Complete => QuestWriteResult::Rejected,
            QuestNext::Unchanged => QuestWriteResult::Saved(row.unwrap().clone()),
            QuestNext::Removed => QuestWriteResult::Abandoned(None),
            QuestNext::Stored(next) if matches!(action, QuestTransition::Abandon | QuestTransition::Expire) => QuestWriteResult::Abandoned(Some(next)),
            QuestNext::Stored(next) => QuestWriteResult::Saved(next),
        };
        match &result {
            QuestWriteResult::Saved(next) | QuestWriteResult::Abandoned(Some(next)) => {
                self.stored.rows.insert(id, next.clone());
            },
            QuestWriteResult::Abandoned(None) => {
                self.stored.rows.remove(&id);
            },
            _ => {},
        }
        if !matches!(result, QuestWriteResult::Rejected) {
            for slot in slots {
                match slot.after {
                    Some(item) => self.stored.bag.insert(slot.slot, item),
                    None => self.stored.bag.remove(&slot.slot),
                };
            }
            if matches!(&result, QuestWriteResult::Saved(row) if row.state == QuestState::Completed) {
                self.stored.level = self.stored.level.max(terms.berserk_level);
                if terms.per_account {
                    self.claims.insert(claim, day);
                }
            }
            match gold {
                Some(QuestGold::Fee(price)) => self.stored.gold -= price,
                Some(QuestGold::Award(gold)) => self.stored.gold += gold,
                None => {},
            }
        }
        let (answer, receiver) = tokio::sync::oneshot::channel();
        self.app.world_mut().get_mut::<QuestSession>(self.player).unwrap().pending[0].result = receiver;
        assert!(answer.send(Ok(result.clone())).is_ok());
        self.app.update();
        self.agrees();
        result
    }

    /// The live player has exactly what is stored.
    fn agrees(&self) {
        let bag: BTreeMap<u8, (u32, u16)> = self.player::<PlayerInventory, _>(|bag| {
            bag.items().filter(|(slot, _)| matches!(slot, MainInventorySlot::Bag(_)))
                .map(|(slot, item)| (u8::from(slot), (item.reference.common.ref_id, item.stack_size()))).collect()
        });
        assert_eq!(bag, self.stored.bag);
        assert_eq!(self.player::<GoldPouch, _>(GoldPouch::amount), self.stored.gold);
        assert_eq!(self.player::<QuestJournal, _>(|journal| journal.quests.clone()), self.stored.rows);
    }

    /// The regular progress save.
    fn save(&mut self) {
        for (id, time) in self.player::<QuestJournal, _>(QuestJournal::settled_rewards) {
            if let Some(row) = self.stored.rows.get_mut(&id).filter(|row| row.completions == time) {
                row.reward_pending = false;
            }
        }
        let rows = self.stored.rows.clone();
        self.app.world_mut().get_mut::<QuestJournal>(self.player).unwrap().quests = rows;
    }

    fn state(&self, id: u32) -> Option<QuestState> {
        self.stored.rows.get(&id).map(|row| row.state)
    }

    /// What the job quests ask for.
    fn equip(&mut self, id: u32) {
        if pages::pays_by_count(id) {
            let ticket = crate::game::boosters::plus_for_test(24305, i64::MAX);
            self.app.world_mut().entity_mut(self.player).insert(ticket);
        }
        let Some(job) = self.rule(id).more.and_then(|more| more.job.as_ref()) else { return };
        let side = job.side;
        self.app.world_mut().get_mut::<Player>(self.player).unwrap().user.job = side as i16;
        // Outfit kinds 3 and 2 belong to hunters and thieves.
        let kind = if side == silkroad_protocol::world::JobType::Hunter { 3 } else { 2 };
        dress_for_test(self.app.world_mut(), self.player, kind);
        self.app.world_mut().get_mut::<Career>(self.player).unwrap().wear_for_test(Some(side));
        self.app.world_mut().entity_mut(self.player).insert(PetKeeper::leading_for_test());
    }

    /// Kills one monster, picks up what it leaves and stores the result.
    fn kill(&mut self, monster: u32) {
        self.next_id += 1;
        let object = GameEntity { unique_id: self.next_id, ref_id: monster };
        let rarity = self.rarities[self.next_id as usize % self.rarities.len()];
        let target = self.app.world_mut().spawn((Monster { target: None, rarity }, object, place(1000.0))).id();
        let killer = EntityReference(self.player, *self.app.world().get::<GameEntity>(self.player).unwrap());
        self.app.world_mut().resource_mut::<Messages<SpawnDrop>>().clear();
        self.app.world_mut().write_message(EntityDeath { died: EntityReference(target, object), killer: Some(killer) });
        self.app.update();
        self.app.world_mut().despawn(target);
        while self.open_writes() > 0 {
            self.answer(false);
        }
        let fallen: Vec<_> = self.app.world_mut().resource_mut::<Messages<SpawnDrop>>().drain().collect();
        for fall in fallen {
            let drop = self.app.world_mut().spawn(Drop {
                owner: fall.owner, owner_character: None, shared_party: None, item: fall.item,
                quest_id: fall.quest_id, trader: None, claimed: false,
            }).id();
            let player = self.player;
            self.app.world_mut().write_message(QuestPickup { player, drop, pet: None });
            self.app.update();
            while self.open_writes() > 0 {
                self.answer(false);
            }
        }
    }

    /// As if all but the last credit of an objective had been earned.
    fn skip_to_the_last(&mut self, id: u32, index: usize) {
        let needed = self.rule(id).objectives[index].needed;
        let missing = needed - 1 - self.stored.rows[&id].objective_counts[index];
        self.stored.rows.get_mut(&id).unwrap().objective_counts[index] += missing;
        let collected = self.rule(id).definition.collection.as_ref().map(|collection| collection.items[index]);
        if let Some(item) = collected {
            self.stored.bag.retain(|_, held| held.0 != item);
            let mut left = needed - 1;
            for slot in 17.. {
                if left == 0 {
                    break;
                }
                if !self.stored.bag.contains_key(&slot) && slot != 8 {
                    self.stored.bag.insert(slot, (item, left.min(250)));
                    left -= left.min(250);
                }
            }
        }
        self.relog();
        self.equip(id);
    }

    fn held(&self, item: u32) -> u16 {
        self.stored.bag.values().filter(|held| held.0 == item).map(|held| held.1).sum()
    }

    fn accept(&mut self, id: u32, safe_mode: bool) {
        self.equip(id);
        if self.rule(id).more.is_some_and(|more| more.party_line().is_some()) {
            // Only for this talk. The kills are those of a single player.
            let parties = Parties::for_test(&[self.player, Entity::from_bits(9_999)], 3);
            self.app.insert_resource(parties);
        }
        let rule = self.rule(id);
        let giver = rule.more.map_or(rule.definition.giver, |more| more.givers[0]);
        self.talk_about(giver, id);
        while self.page().is_some_and(|page| page.starts_with("Steps")) {
            self.choose(FIRST_CHOICE);
        }
        if self.page().is_some_and(|page| page.starts_with("Question")) {
            // The first answer leads to the work. 137 takes the quest at once.
            self.choose(FIRST_CHOICE);
        }
        if self.open_writes() == 1 {
            assert!(matches!(self.answer(safe_mode), QuestWriteResult::Saved(_)), "{id}");
            self.app.insert_resource(Parties::default());
            return;
        }
        let job = self.rule(id).more.and_then(|more| more.job.as_ref()).is_some_and(|job| job.modes);
        assert_eq!(self.offered(), Some(QuestTransition::Accept), "{id}: {:?}", self.page());
        self.choose(if job && !safe_mode { SECOND_CHOICE } else { FIRST_CHOICE });
        assert_eq!(self.open_writes(), 1, "{id}");
        assert!(matches!(self.answer(safe_mode), QuestWriteResult::Saved(_)), "{id}");
        self.app.insert_resource(Parties::default());
    }

    fn fulfil(&mut self, id: u32) {
        let rule = self.rule(id);
        let (definition, more) = (rule.definition, rule.more);
        if let Some(deed) = more.and_then(|more| more.deed) {
            match deed {
                more::Deed::AcademyMatching => self.send(MentorPageRequest { page: 0 }),
                more::Deed::FriendRequest => self.send(FriendCommand::Add(AddFriend { name: "Pal".into() })),
                more::Deed::Dismantling => {
                    self.app.world_mut().entity_mut(self.player).insert(Dismantled);
                    self.app.update();
                },
                more::Deed::AcademyFounding => {
                    let id = self.player::<Player, _>(|player| player.character.id);
                    self.app.world_mut().resource_mut::<crate::game::academy::Academies>().found_for_test(id);
                    self.app.update();
                },
                more::Deed::Collection(theme) => {
                    self.app.update();
                    assert_eq!(self.open_writes(), 0, "{id}");
                    let book = (theme, 0xff, chrono::Utc::now());
                    let mut journal = self.app.world_mut().get_mut::<QuestJournal>(self.player).unwrap();
                    journal.book = crate::game::collection::Book::restore(&[book]);
                    self.app.update();
                },
                more::Deed::TemplePlayers => {
                    let player = self.player;
                    for _ in 0..19 {
                        self.app.world_mut().write_message(crate::game::egypt_temple::TempleKill(player));
                        self.app.update();
                        self.answer(false);
                    }
                    assert_eq!(self.state(id), Some(QuestState::Hunting), "{id}");
                    self.app.world_mut().write_message(crate::game::egypt_temple::TempleKill(player));
                    self.app.update();
                },
                more::Deed::Holding(item) => {
                    let missing = definition.monsters[0].1 - self.held(item).min(definition.monsters[0].1);
                    if missing > 0 {
                        let slot = (17..).find(|slot| !self.stored.bag.contains_key(slot)).unwrap();
                        self.stored.bag.insert(slot, (item, missing));
                    }
                    self.relog();
                    self.app.update();
                },
            }
            assert!(self.open_writes() > 0, "{id}");
            while self.open_writes() > 0 {
                self.answer(false);
            }
        }
        for visit in more.map_or(&[][..], |more| more.visits) {
            for &npc in visit.npcs {
                self.talk_about(npc, id);
                assert!(matches!(self.offered(), Some(QuestTransition::Visit { .. })), "{id}: {npc}");
            }
            while self.page().is_some_and(|page| page.starts_with("Steps")) && self.open_writes() == 0 {
                self.choose(FIRST_CHOICE);
            }
            if self.open_writes() == 0 {
                self.choose(FIRST_CHOICE);
            }
            assert!(matches!(self.answer(false), QuestWriteResult::Saved(_)), "{id}");
            // Once is enough.
            self.talk_about(visit.npcs[0], id);
            assert_ne!(self.offered(), Some(QuestTransition::Visit { done: visit.done, total: visit.done.into() }), "{id}");
        }
        self.rarities = vec![if id == 128 { EntityRarityType::Champion } else { EntityRarityType::Normal }.into()];
        let special = feats::of(id).is_some();
        if special {
            self.feat(id);
        }
        if !special {
            let sources = |index: usize| -> Vec<u32> {
                let named = match &definition.collection {
                    Some(collection) if collection.items.len() == 1 => collection.sources.iter().map(|s| s.0).collect(),
                    Some(collection) => vec![collection.sources[index].0],
                    None => vec![definition.monsters[index].0],
                };
                let also = more.map_or(&[][..], |more| more.also).iter().filter(|a| usize::from(a.1) == index).map(|a| a.0);
                named.into_iter().chain(also).collect()
            };
            // An objective without a monster was fulfilled by a visit.
            for index in (0..definition.monsters.len()).filter(|&index| definition.monsters[index].0 != 0) {
                let needed = definition.monsters[index].1;
                let monsters = sources(index);
                let count = |game: &Self| game.stored.rows[&id].objective_counts.get(index).copied().unwrap_or(0);
                let mut tries = 0;
                if needed > 1 {
                    // Some of the older rules drop their item by chance.
                    while count(self) == 0 {
                        self.kill(monsters[tries % monsters.len()]);
                        tries += 1;
                        assert!(tries < 2000, "{id}: {monsters:?} never counts");
                    }
                    if count(self) < needed - 1 {
                        self.skip_to_the_last(id, index);
                    }
                }
                while count(self) < needed {
                    self.kill(monsters[tries % monsters.len()]);
                    tries += 1;
                    assert!(tries < 4000, "{id}: {monsters:?} never counts");
                }
            }
        }
        assert_eq!(self.state(id), Some(QuestState::Ready), "{id}");
    }

    fn turn_in(&mut self, id: u32, npc: u32) {
        self.talk_about(npc, id);
        assert_eq!(self.offered(), Some(QuestTransition::Complete), "{id}: {:?}", self.page());
        self.choose(FIRST_CHOICE);
        self.step_through();
        assert_eq!(self.open_writes(), 1, "{id}");
        assert!(matches!(self.answer(false), QuestWriteResult::Saved(_)), "{id}");
        assert_eq!(self.state(id), Some(QuestState::Completed), "{id}");
        let level = self.player::<crate::game::hwan::BerserkLevel, _>(|level| level.0);
        assert_eq!(level, self.stored.level, "{id}");
    }
}

/// From the offer to the reward, with a new login in between.
fn play(game: &mut Game, id: u32, safe_mode: bool) {
    let rule = game.rule(id);
    let (definition, more) = (rule.definition, rule.more);
    let race = definition.race.unwrap_or(Race::Chinese);
    game.join(id, race);
    for &previous in definition.previous {
        game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
    }
    game.relog();
    game.accept(id, safe_mode);
    assert!(matches!(game.state(id), Some(QuestState::Hunting | QuestState::Ready)), "{id}");
    assert_eq!(game.stored.rows[&id].safe_mode, safe_mode, "{id}");
    game.relog();
    game.equip(id);
    if !game.rule(id).delivery() {
        game.fulfil(id);
    }
    // Whoever signs out loses a captured monster, see captive_quest_tests.rs.
    if captive::of(id).is_none() {
        game.relog();
    }
    game.equip(id);
    let paid = game.stored.gold;
    let receivers = more.map_or(vec![definition.turn_in], |more| more.receivers.to_vec());
    for &receiver in &receivers {
        game.talk_about(receiver, id);
        assert_eq!(game.offered(), Some(QuestTransition::Complete), "{id}: {receiver}");
    }
    let sp = game.player::<SP, _>(SP::current);
    game.turn_in(id, receivers[0]);
    // What is left in the bag is the reward, nothing else.
    let reward: BTreeMap<u32, u16> = game.stored.bag.values().copied().collect();
    let select = more.map_or(&[][..], |more| more.select);
    if select.is_empty() {
        let gifts = more.map_or(&[][..], |more| more.gifts());
        assert_eq!(reward, definition.item_reward.iter().chain(gifts).copied().chain(pages::handout(id)).collect(), "{id}");
    } else {
        assert_eq!(reward, BTreeMap::from([(select[0].0, 1)]), "{id}");
    }
    let gold = game.rule(id).gold_reward();
    assert_eq!(game.stored.gold, if id == 222 { paid - 10_000 } else { paid + gold }, "{id}");
    let sp_exp = more.map_or(0, |more| more.sp_exp);
    assert_eq!(game.player::<SP, _>(SP::current) - sp, definition.sp + sp_exp / 400 + pages::earned(&game.stored.rows[&id]), "{id}");
    let row = &game.stored.rows[&id];
    let points = definition.exp > 0 || definition.sp > 0 || sp_exp > 0 || pages::pays_by_count(id);
    if points {
        assert!(row.reward_pending, "{id}");
        assert_eq!(game.player::<QuestJournal, _>(QuestJournal::settled_rewards), [(id, 1)], "{id}");
    }
    assert_eq!(row.completions, 1, "{id}");
}

#[test]
fn genie_winter_credit_keeps_one_spare() {
    let bag = PlayerInventory::for_test(49);
    let mut next = bag.preview();
    next.add_item(quest_item(41440, 1).unwrap()).unwrap();
    let first = winter_spare(&bag, InventoryPlan::new(&bag, next, None));
    let again = winter_spare(&bag, first);
    let mut items = again.next.items().map(|(_, i)| (i.reference.ref_id(), i.stack_size())).collect::<Vec<_>>();
    items.sort_unstable();
    assert_eq!(items, [(41436, 1), (41440, 1)]);
}

#[test]
fn lamp_daily_all_towns_and_brackets() {
    // Exercise the same quest journal, inventory transaction and reconnect
    // machinery as the other daily missions. Force a successful roll here.
    for entry in more::LAMPS {
        let id=entry.rule.id;
        let mut game=Game::new(vec![stand_in_quest(&entry.rule)]);
        let range=more::lamp_range(id).unwrap();
        game.level=*range.start();
        assert!(!game.rule(id).can_offer(game.level-1));
        assert!(!game.rule(id).can_offer(range.end()+1));
        play(&mut game,id,false);
        assert_eq!(game.stored.bag.values().copied().collect::<Vec<_>>(),vec![(41440,1)]);
        game.relog();
        game.talk_about(entry.rule.giver,id);
        assert_ne!(game.offered(),Some(QuestTransition::Accept));
    }
}

fn play_every(share: usize) {
    let rules: Vec<_> = every_rule().skip(share).step_by(4).collect();
    let mut game = Game::new(rules.iter().map(|rule| stand_in_quest(rule)).collect());
    for rule in rules {
        game.level = cap(rule.id);
        let modes = more::find(rule.id).and_then(|more| more.job.as_ref()).is_some_and(|job| job.modes);
        play(&mut game, rule.id, false);
        if modes {
            play(&mut game, rule.id, true);
        }
    }
}

// Four parts, so that they run side by side.
#[test]
fn every_offered_quest_leads_to_its_reward_1() {
    play_every(0);
}

#[test]
fn every_offered_quest_leads_to_its_reward_2() {
    play_every(1);
}

#[test]
fn every_offered_quest_leads_to_its_reward_3() {
    play_every(2);
}

#[test]
fn every_offered_quest_leads_to_its_reward_4() {
    play_every(3);
}

fn game(ids: &[u32]) -> Game {
    Game::new(every_rule().filter(|rule| ids.contains(&rule.id)).map(stand_in_quest).collect())
}

#[test]
fn the_further_rules_are_consistent() {
    let mut ids: BTreeSet<_> = HUNTS.iter().chain(EGYPT).chain(supplier::rules()).map(|rule| rule.id).collect();
    for more in more::rules().map(|rule| more::find(rule.id).unwrap()) {
        let rule = &more.rule;
        for previous in rule.previous {
            assert!(ids.contains(previous), "{} must follow {previous}", rule.code);
        }
        assert!(ids.insert(rule.id), "{} twice", rule.code);
        assert_eq!((more.givers[0], more.receivers[0]), (rule.giver, rule.turn_in));
        assert!((1..=8).contains(&rule.monsters.len()));
        let done: Vec<_> = more.visits.iter().map(|visit| visit.done).collect();
        assert_eq!(done.iter().fold(0, |all, bit| all ^ bit), done.iter().fold(0, |all, bit| all | bit));
        // Something to gain: points, items or job experience.
        let job = more.job.as_ref().map_or(0, |job| job.exp);
        assert!(rule.exp > 0 || rule.sp > 0 || rule.item_reward.is_some() || job > 0
            // The way to the berserk level pays only at its end.
            || (346..=373).contains(&rule.id)
            // The first steps lead to the next quest, and the premium quests pay by the number.
            || matches!(rule.id, 1116 | 1122) || pages::pays_by_count(rule.id) || !more.select.is_empty()
            // So does the way to the key of Mount Roc.
            || more.in_round(), "{}", rule.code);
        for other in more.same_day {
            let other = more::find(*other).unwrap();
            assert_eq!(more.same_day, other.same_day);
            assert_eq!((rule.sp, rule.monsters), (other.rule.sp, other.rule.monsters));
        }
        if more.limit == QuestLimit::Daily && !rule.code.starts_with("QNO_FW_") && !more::weekend::is_gift(rule.id) {
            assert!(more.same_day.contains(&rule.id));
        } else {
            assert!(more.same_day.is_empty());
        }
    }
}

#[test]
fn a_repeatable_quest_ends_at_its_limit() {
    // Three times, by the client's text.
    let mut game = game(&[254]);
    game.join(1, Race::Chinese);
    for time in 1..=3 {
        game.accept(254, false);
        game.fulfil(254);
        game.turn_in(254, 2004);
        assert_eq!(game.stored.rows[&254].completions, time);
        game.save();
        game.relog();
    }
    game.talk(2004);
    assert_eq!(game.offered(), None);
    // Without a limit, and with the last reward still to be saved.
    let mut game = self::game(&[560]);
    game.stored.rows.insert(559, StoredQuest::new(559, QuestState::Completed));
    game.relog();
    let before = game.stored.gold;
    for _ in 0..5 {
        game.accept(560, false);
        game.fulfil(560);
        game.save();
        game.turn_in(560, 26747);
    }
    assert_eq!(game.stored.gold, before + 5 * 14_043);
}

#[test]
fn the_globe_uses_receiver_references_on_progress_and_login() {
    for (id, expected) in [(1251, vec![7508]), (1128, vec![38972]), (29, vec![2005, 2053, 2074, 7497, 7532])] {
        let rule = stand_in_quest(every_rule().find(|q| q.id == id).unwrap());
        let hunting = rule.progress(&StoredQuest::new(id, QuestState::Hunting)).unwrap().detail;
        assert_eq!((hunting.flags, hunting.extra_values), (0x18, None));
        let ready = StoredQuest::new(id, QuestState::Ready);
        let update = rule.progress(&ready).unwrap();
        assert_eq!((update.detail.flags, update.detail.extra), (0x58, Some(8)));
        assert_eq!(update.detail.extra_values, Some(QuestValues(expected)));
        let mut journal = QuestJournal::default();
        journal.quests.insert(id, ready);
        let rules = StarterQuests(vec![rule]);
        assert_eq!(rules.active(&journal), vec![update]);
        journal.quests.insert(id, StoredQuest::new(id, QuestState::Completed));
        assert!(rules.active(&journal).is_empty());
    }
}

#[test]
fn the_last_bolt_switches_the_globe_from_the_hunt_to_the_soldier() {
    let rule = stand_in_quest(every_rule().find(|q| q.id == 1248).unwrap());
    let mut row = StoredQuest::new(1248, QuestState::Hunting);
    row.objective_counts = vec![7];
    let hunting = rule.progress(&row).unwrap().detail;
    let objective = &hunting.objectives.unwrap().0[0];
    assert_eq!(objective.display_progress, 1);
    assert_eq!(objective.values, [7]);
    assert_eq!(hunting.extra_values, None);

    row.state = QuestState::Ready;
    row.objective_counts[0] = 8;
    let update = rule.progress(&row).unwrap();
    let objective = &update.detail.objectives.as_ref().unwrap().0[0];
    assert_eq!(objective.display_progress, 0);
    assert_eq!(objective.values, [8]);
    assert_eq!(update.detail.extra_values, Some(QuestValues(vec![38906])));

    let mut journal = QuestJournal::default();
    journal.quests.insert(row.id, row);
    assert_eq!(StarterQuests(vec![rule]).active(&journal), vec![update]);
}

#[test]
fn a_multi_town_collection_points_to_a_nearby_receiver_only_when_ready() {
    let mut quest = stand_in_quest(more::rules().find(|q| q.id == 29).unwrap());
    let first = with_link(quest.turn_in_markers[0], Some(50));
    let second = QuestMapMarker { region: 25010, npc_uid: Some(60), ..first };
    quest.turn_in_markers = vec![first, second];
    let rules = StarterQuests(vec![quest]);
    let mut journal = QuestJournal::default();
    let markers = |journal: &QuestJournal, region| rules.markers(Race::Chinese, 80, journal, region);
    assert!(markers(&journal, 25010).is_empty());
    journal.quests.insert(29, StoredQuest::new(29, QuestState::Hunting));
    assert!(markers(&journal, 25010).is_empty());
    journal.quests.insert(29, StoredQuest::new(29, QuestState::Ready));
    assert_eq!(markers(&journal, 25009), vec![second]);
    assert_eq!(markers(&journal, 25005), vec![first]);
    assert_eq!(markers(&journal, 25000), vec![first]);
    assert!(markers(&journal, 0x8003).is_empty());
    journal.quests.insert(29, StoredQuest::new(29, QuestState::Completed));
    assert!(markers(&journal, 25010).is_empty());
}

#[test]
fn a_daily_quest_counts_in_every_town_until_midnight() {
    let mut game = game(&[1528, 1661, 1662, 1663, 1664]);
    game.accept(1661, false);
    // The others are closed while one is open and for the rest of the day.
    game.talk(40772);
    assert_eq!(game.offered(), None);
    game.fulfil(1661);
    // Any manager pays.
    game.turn_in(1661, 40774);
    for npc in [40771, 40772, 40773, 40774, 40775] {
        game.talk(npc);
        assert_eq!(game.offered(), None, "{npc}");
    }
    game.save();
    game.stored.rows.get_mut(&1661).unwrap().completed_day = Some(quest_day() - 1);
    game.relog();
    for npc in [40771, 40772, 40773, 40774, 40775] {
        game.talk(npc);
        assert_eq!(game.offered(), Some(QuestTransition::Accept), "{npc}");
    }
    game.accept(1662, false);
}

#[test]
fn giving_up_takes_every_item_back() {
    let rules = [133, 273, 285, 264, 833, 815, 1528, 274, 719, 134, 552];
    let mut game = game(&rules);
    for id in rules {
        // Right after the start, and in the middle of an errand.
        for half in [false, true] {
            let rule = game.rule(id);
            let (definition, more) = (rule.definition, rule.more.unwrap());
            game.join(id, definition.race.unwrap_or(Race::Chinese));
            for &previous in definition.previous {
                game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
            }
            // A finished quest stays finished.
            game.stored.bag.insert(40, (1, 5));
            game.relog();
            game.accept(id, false);
            if half {
                if let Some(visit) = more.visits.first() {
                    game.talk(visit.npcs[0]);
                    game.choose(FIRST_CHOICE);
                    game.answer(false);
                } else if !game.rule(id).delivery() {
                    game.kill(definition.collection.as_ref().unwrap().sources[0].0);
                    assert!(game.stored.bag.len() > 1, "{id}");
                }
            }
            let rows = game.stored.rows.len();
            game.send(AbandonQuest { id });
            assert_eq!(game.answer(false), QuestWriteResult::Abandoned(None), "{id}");
            assert_eq!(game.stored.bag, BTreeMap::from([(40, (1, 5))]), "{id}");
            assert_eq!(game.stored.rows.len(), rows - 1);
            // It can be taken again.
            game.accept(id, false);
        }
    }
}

#[test]
fn a_full_bag_changes_nothing() {
    // Items at the start, on the way, and as the reward.
    for (id, at_start) in [(273, true), (264, false), (133, false), (269, false), (833, true)] {
        let mut game = game(&[id]);
        let rule = game.rule(id);
        let (definition, more) = (rule.definition, rule.more.unwrap());
        for &previous in definition.previous {
            game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
        }
        game.relog();
        let fill = |game: &mut Game| {
            for slot in 17..109 {
                game.stored.bag.entry(slot).or_insert((1, 250));
            }
            game.relog();
            game.equip(id);
        };
        if at_start {
            fill(&mut game);
            game.talk(more.givers[0]);
            game.choose(FIRST_CHOICE);
            assert_eq!((game.open_writes(), game.state(id)), (0, None), "{id}");
            continue;
        }
        game.accept(id, false);
        if let Some(visit) = more.visits.first() {
            fill(&mut game);
            game.talk(visit.npcs[0]);
            game.choose(FIRST_CHOICE);
            // 133 needs two places and gets one back.
            assert_eq!((game.open_writes(), game.state(id)), (0, Some(QuestState::Hunting)), "{id}");
        } else {
            game.fulfil(id);
            // 120 powders lie in one stack, and that place is free for the reward.
            fill(&mut game);
            game.turn_in(id, more.receivers[0]);
            assert!(game.stored.bag.values().any(|held| held.0 == 10531));
        }
    }
    // The reward of quest 413 has no place of its own.
    let mut game = game(&[413]);
    game.accept(413, false);
    game.fulfil(413);
    for slot in 17..109 {
        game.stored.bag.insert(slot, (1, 250));
    }
    game.relog();
    game.talk(2005);
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.state(413)), (0, Some(QuestState::Ready)));
}

#[test]
fn a_request_that_comes_twice_counts_once() {
    let mut game = game(&[815, 254, 264]);
    game.equip(815);
    game.talk(35148);
    game.choose(FIRST_CHOICE);
    game.choose(FIRST_CHOICE);
    assert_eq!(game.open_writes(), 1);
    game.answer(true);
    // The old page is gone.
    game.choose(FIRST_CHOICE);
    game.send(AcceptQuest { quest: 815 });
    assert_eq!(game.open_writes(), 0);
    game.fulfil(815);
    game.talk(35148);
    game.choose(FIRST_CHOICE);
    game.choose(FIRST_CHOICE);
    game.send(SelectQuestReward { quest: 815, choices: vec![] });
    assert_eq!(game.open_writes(), 1);
    game.answer(false);
    assert_eq!(game.stored.rows[&815].completions, 1);
    // A reward window cannot name a quest that is not on the page.
    game.accept(264, false);
    game.send(SelectQuestReward { quest: 264, choices: vec![] });
    assert_eq!(game.open_writes(), 0);
    // A second pickup of the same drop, before the first one is stored.
    game.accept(254, false);
    game.kill(14791);
    assert_eq!(game.stored.rows[&254].objective_counts, [1]);
}

#[test]
fn job_quests_need_the_job_the_outfit_and_the_transport() {
    let mut game = game(&[815, 833, 865, 605]);
    // Nobody without a job sees them.
    for npc in [35148, 35153, 26744] {
        game.talk(npc);
        assert_eq!(game.offered(), None);
        assert!(!game.page().unwrap_or_default().contains("SelectQuest"), "{npc}");
    }
    game.equip(815);
    // Two quests are listed for a hunter. The thieves have nothing for one.
    game.talk(35148);
    assert!(game.page().unwrap().contains("[815, 833]"));
    game.talk(35153);
    assert_eq!(game.offered(), None);
    game.choose(FIRST_CHOICE);
    assert_eq!(game.open_writes(), 0);
    // The transport is only needed for the delivery.
    game.app.world_mut().entity_mut(game.player).remove::<PetKeeper>();
    game.talk(35148);
    game.choose(SECOND_CHOICE);
    assert_eq!(game.page().unwrap(), "Message");
    game.talk(35148);
    game.choose(FIRST_CHOICE);
    assert_eq!(game.offered(), Some(QuestTransition::Accept));
    // Without the outfit even the open page is worth nothing.
    game.app.world_mut().get_mut::<Career>(game.player).unwrap().wear_for_test(None);
    game.choose(FIRST_CHOICE);
    assert_eq!(game.open_writes(), 0);
    // The union presidents only ask for the job.
    game.talk(26744);
    assert_eq!(game.offered(), Some(QuestTransition::Accept));
}

#[test]
fn the_gods_of_the_tomb_are_only_for_a_sharing_party() {
    let mut game = game(&[540, 574]);
    for (id, npc, previous) in [(540, 26756, 539), (574, 26747, 560)] {
        game.join(id, Race::European);
        game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
        game.relog();
        let speech = game.rule(id).line(7);
        for settings in [None, Some(0), Some(1), Some(2)] {
            let member = Entity::from_bits(9_999);
            let party = settings.map(|settings| Parties::for_test(&[game.player, member], settings));
            game.app.insert_resource(party.unwrap_or_default());
            game.talk(npc);
            assert_eq!((game.offered(), game.page().as_deref()), (None, Some("Message")), "{id}: {speech}");
        }
        game.accept(id, false);
        // Later nobody asks for the party again.
        game.fulfil(id);
        game.turn_in(id, npc);
    }
}

#[test]
fn a_part_of_the_goods_is_paid_by_the_piece() {
    let mut game = game(&[815]);
    game.accept(815, false);
    game.talk(35148);
    assert_eq!(game.offered(), None, "nothing to turn in yet");
    let monster = game.rule(815).definition.monsters[0].0;
    for _ in 0..3 {
        game.kill(monster);
    }
    let job = game.rule(815).more.unwrap().job.as_ref().unwrap();
    let row = &game.stored.rows[&815];
    assert_eq!((job.pay(row, true), job.pay(row, false)), (3 * 160, 3520));
    let safe = StoredQuest { safe_mode: true, ..row.clone() };
    assert_eq!((job.pay(&safe, true), job.pay(&safe, false)), (3 * 80, 1760));
    game.talk(35151);
    assert_eq!(game.offered(), Some(QuestTransition::CompletePart));
    game.choose(FIRST_CHOICE);
    game.answer(false);
    assert!(game.stored.bag.is_empty());
    assert_eq!((game.state(815), game.stored.rows[&815].completions), (Some(QuestState::Completed), 1));
    // Job experience is stored with the turn-in, so nothing is owed.
    assert!(!game.stored.rows[&815].reward_pending);
    game.accept(815, true);
    assert!(game.player::<QuestJournal, _>(QuestJournal::safe_mode));
    game.send(AbandonQuest { id: 815 });
    assert!(matches!(game.answer(false), QuestWriteResult::Abandoned(Some(row)) if row.completions == 1));
    assert!(!game.player::<QuestJournal, _>(QuestJournal::safe_mode));
}

#[test]
fn a_write_that_fails_leaves_the_items_and_the_quest() {
    let mut game = game(&[560]);
    game.stored.rows.insert(559, StoredQuest::new(559, QuestState::Completed));
    game.relog();
    game.accept(560, false);
    game.fulfil(560);
    game.talk(26747);
    game.choose(FIRST_CHOICE);
    // Somebody else changed the row in the meantime.
    game.stored.rows.get_mut(&560).unwrap().reward_pending = true;
    let row = game.stored.rows[&560].clone();
    let (answer, receiver) = tokio::sync::oneshot::channel();
    game.app.world_mut().get_mut::<QuestSession>(game.player).unwrap().pending[0].result = receiver;
    assert!(answer.send(Ok(QuestWriteResult::Rejected)).is_ok());
    game.app.update();
    assert_eq!(game.stored.rows[&560], row);
    assert_eq!(game.player::<GoldPouch, _>(GoldPouch::amount), GOLD);
    assert_eq!(game.player::<QuestJournal, _>(|journal| journal.state(560)), Some(QuestState::Ready));
    assert!(!game.player::<PlayerInventory, _>(PlayerInventory::busy));
}

/// With the names, items, places and rewards of the real client data.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn every_quest_of_the_client_data_leads_to_its_reward() {
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    crate::game::caves::load(&media).unwrap();
    let mut npcs: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |_| true).unwrap();
    crate::game::egypt_temple::place_haroeris(&GameConfig::default(), &mut npcs, &mesh);
    crate::game::quest_places::add(&GameConfig::default().systems, &mut npcs);
    let rules = StarterQuests::from_world(&npcs, &mesh, true);
    let ids: Vec<_> = rules.0.iter().filter(|quest| quest.can_offer(cap(quest.id()))).map(StarterQuest::id).collect();
    for rule in more::rules() {
        assert!(ids.contains(&rule.id), "{} {} cannot be offered", rule.id, rule.code);
        let quest = rules.by_id(rule.id).unwrap();
        assert!((1..=cap(rule.id)).contains(&quest.data.level), "{}", rule.code);
    }
    // The people have a talk entry in their menu, and the monsters appear on their own.
    let ground = crate::ext::Navmesh::from(mesh);
    let appears = |id: u32| {
        let monster = WorldData::characters().find_id(id).unwrap();
        let stands = |spawn: &&NpcPosition| {
            crate::world::spawning::is_nest(spawn, monster) || crate::game::instance::is_god(spawn, monster)
                || crate::game::egypt_temple::in_shrine(spawn.region.into())
                || crate::game::instance::is_ruler(spawn, monster)
                || crate::game::quest_places::is_boss(id)
        };
        npcs.positions_of(id).filter(stands).any(|spawn| {
            let nest = LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
            ground.dungeon_floor(nest).or_else(|| ground.walkable_height(nest.to_location())).is_some()
        })
    };
    for rule in more::rules() {
        let more = more::find(rule.id).unwrap();
        for &npc in more.givers.iter().chain(more.receivers).chain(more.visits.iter().flat_map(|visit| visit.npcs)) {
            let mask = WorldData::npc_option_mask(npc, WorldData::character_code(npc).unwrap());
            assert!(mask & 1 << NPC_MENU_BIT_TALK_START != 0, "{}: {npc} does not talk", rule.code);
        }
        let sources = rule.collection.iter().flat_map(|collection| collection.sources).map(|source| source.0);
        let hunted = rule.monsters.iter().map(|monster| monster.0).filter(|&id| id != 0);
        // The Test Arena, the rituals and the bell bring these.
        let called = |id: &u32| (23473..=23483).contains(id) && npcs.positions_of(*id).next().is_none();
        for monster in sources.chain(hunted).chain(more.also.iter().map(|also| also.0)).filter(|id| !called(id)) {
            assert!(appears(monster), "{}: {monster} does not appear", rule.code);
        }
    }
    let mut game = Game::new(rules.0);
    for id in ids {
        game.level = cap(id);
        let Some(offer) = supplier::offer(id) else {
            play(&mut game, id, false);
            continue;
        };
        game.join(id, offer.rule.race.unwrap());
        game.talk(offer.vendors[0]);
        // Several gifts of this seller are listed. This quest is one of them.
        let listed = game.player::<QuestSession, _>(|session| match &session.dialogue.as_ref().unwrap().page {
            DialoguePage::SelectQuest { ids, .. } => ids.contains(&id),
            DialoguePage::Gift { quest, .. } => *quest == id,
            _ => false,
        });
        assert!(listed, "{id}");
        if matches!(id, 1084 | 1108) {
            // Ye-Ryeong's weapon choice and four-piece accessory bundle.
            game.talk_about(offer.vendors[0], id);
            game.choose(FIRST_CHOICE);
            game.choose(FIRST_CHOICE);
            assert_eq!(game.open_writes(), 1);
            assert!(matches!(game.answer(false), QuestWriteResult::Saved(_)));
            let items = game.stored.bag.clone();
            assert_eq!(items.len(), if id == 1084 { 1 } else { 4 });
            assert!(game.player::<QuestSession, _>(|s| matches!(
                s.dialogue.as_ref().map(|d| &d.page), Some(DialoguePage::Message))));
            game.choose(FIRST_CHOICE);
            assert!(game.page().is_none());
            game.choose(FIRST_CHOICE);
            assert_eq!(game.open_writes(), 0);
            assert_eq!(game.stored.bag, items);
        }
    }
}

/// "Select 1 6th grade Seal of Moon weapon": the player gets the one that they chose, once.
#[test]
fn the_player_chooses_the_weapon_at_the_end() {
    let ready = |game: &mut Game| {
        game.stored.rows.insert(725, StoredQuest::new(725, QuestState::Completed));
        game.relog();
        game.accept(726, false);
        game.fulfil(726);
        game.talk_about(2085, 726);
        assert_eq!(game.offered(), Some(QuestTransition::Complete));
    };
    let mut game = game(&[725, 726]);
    ready(&mut game);
    // A Chinese character sees the five Chinese weapons and the way out.
    game.choose(FIRST_CHOICE + 5);
    assert_eq!((game.open_writes(), game.stored.bag.len()), (0, 0));
    for request in [vec![], vec![11187], vec![4066, 4174]] {
        game.talk_about(2085, 726);
        game.send(SelectQuestReward { quest: 726, choices: request });
        assert_eq!(game.open_writes(), 0);
    }
    game.talk_about(2085, 726);
    game.send(SelectQuestReward { quest: 726, choices: vec![4174] });
    assert_eq!(game.open_writes(), 1);
    assert!(matches!(game.answer(false), QuestWriteResult::Saved(_)));
    assert_eq!(game.stored.bag.values().copied().collect::<Vec<_>>(), [(4174, 1)]);
    game.choose(FIRST_CHOICE);
    game.talk_about(2085, 726);
    assert_eq!((game.offered(), game.open_writes()), (None, 0));

    game.join(2, Race::European);
    ready(&mut game);
    game.choose(FIRST_CHOICE);
    assert!(matches!(game.answer(false), QuestWriteResult::Saved(_)));
    assert_eq!(game.stored.bag.values().copied().collect::<Vec<_>>(), [(11187, 1)]);
}

/// The stable keeper of 46 is not the one of 47, 38 and 44 have no speech 01, and the second page
/// of 45 names the task.
#[test]
fn the_offers_with_a_speech_of_their_own() {
    for (id, offer, again) in [(46, 1, 1), (38, 2, 2), (44, 2, 2), (45, 2, 2)] {
        let lines = &more::find(id).unwrap().lines;
        assert_eq!((lines.offer, lines.again), (offer, again), "{id}");
    }
}

const KEY: u32 = 24164;
const CHIEF: u32 = 5903;
const MARKS: [u32; 3] = [24167, 24292, 24293];

/// One round to the key, with every monster and visit.
fn earn_a_key(game: &mut Game) {
    for id in [91, 92, 96] {
        game.accept(id, false);
        game.relog();
        game.fulfil(id);
        game.relog();
        game.turn_in(id, CHIEF);
    }
}

#[test]
fn every_key_of_mount_roc_takes_a_whole_round() {
    let mut game = game(&[91, 92, 96]);
    let next = |game: &mut Game| {
        [91, 92, 96].into_iter().filter(|&id| {
            game.talk_about(CHIEF, id);
            let asked = game.player::<QuestSession, _>(|session| session.dialogue.as_ref().map(|dialogue| match &dialogue.page {
                DialoguePage::Confirm { quest, .. } => *quest == id,
                // 96 is only for a party. The others hear why.
                DialoguePage::Message => id == 96 && game_offers_96(game),
                _ => false,
            }));
            asked == Some(true)
        }).collect::<Vec<_>>()
    };
    for keys in 1..=3 {
        for id in [91, 92, 96] {
            assert_eq!(next(&mut game), [id], "before key {keys}");
            game.accept(id, false);
            // Giving up costs the progress of this quest only.
            game.send(AbandonQuest { id });
            assert!(matches!(game.answer(false), QuestWriteResult::Abandoned(_)));
            assert_eq!(next(&mut game), [id], "given up before key {keys}");
            game.accept(id, false);
            game.relog();
            game.fulfil(id);
            game.relog();
            game.turn_in(id, CHIEF);
            // Nothing is paid twice.
            game.choose(FIRST_CHOICE);
            game.send(SelectQuestReward { quest: id, choices: vec![] });
            assert_eq!(game.open_writes(), 0);
        }
        assert_eq!(game.held(KEY), keys);
        assert!(MARKS.iter().all(|&mark| game.held(mark) == keys));
        assert_eq!(game.stored.bag.len(), 4, "only the key and the marks are left");
    }
}

fn game_offers_96(game: &Game) -> bool {
    game.player::<QuestJournal, _>(|journal| game.rule(96).open(journal, game.today) && game.rule(96).definition.unlocked(journal))
}

#[test]
fn the_test_of_the_chief_gives_and_takes_its_items() {
    let (voucher, sign, tablet, slave) = (24156, 24157, 24158, 5904);
    let mut game = game(&[91]);
    // The items of the start of the quest do not exist without it.
    game.kill(24179);
    assert!(game.stored.bag.is_empty());
    game.accept(91, false);
    // One of each is enough, in any order.
    for _ in 0..2 {
        game.kill(24180);
    }
    assert_eq!(game.stored.bag.values().copied().collect::<Vec<_>>(), [(sign, 1)]);
    // No room for the tablet.
    let bag = game.stored.bag.clone();
    for slot in 17..109 {
        game.stored.bag.entry(slot).or_insert((1, 250));
    }
    game.relog();
    game.talk(slave);
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.held(tablet)), (0, 0));
    game.stored.bag = bag;
    game.relog();
    game.talk(slave);
    game.choose(FIRST_CHOICE);
    game.answer(false);
    game.talk(slave);
    assert_eq!((game.offered(), game.held(tablet)), (None, 1));
    game.talk(CHIEF);
    assert_eq!((game.offered(), game.state(91)), (None, Some(QuestState::Hunting)));
    // Giving up takes everything back.
    game.send(AbandonQuest { id: 91 });
    game.answer(false);
    assert!(game.stored.bag.is_empty());
    game.accept(91, false);
    game.fulfil(91);
    assert_eq!([voucher, sign, tablet].map(|item| game.held(item)), [1; 3]);
    game.turn_in(91, CHIEF);
    assert!(game.stored.bag.is_empty());
}

#[test]
fn both_kinds_of_wing_tribe_leave_the_stone_of_their_color() {
    let (red, blue) = (24159, 24160);
    let mut game = game(&[92]);
    game.stored.rows.insert(91, StoredQuest::new(91, QuestState::Completed));
    game.relog();
    game.accept(92, false);
    for monster in [3868, 3869, 3868, 3869, 3868, 3869] {
        game.kill(monster);
    }
    assert_eq!([red, blue].map(|item| game.held(item)), [5, 0]);
    for monster in [3872, 3873, 3872, 3873, 3872, 3873, 3872, 3873] {
        game.kill(monster);
    }
    assert_eq!([red, blue].map(|item| game.held(item)), [5, 7]);
    assert_eq!(game.state(92), Some(QuestState::Ready));
}

#[test]
fn the_seven_guardrokies_are_for_a_party_and_count_once_each() {
    let mut game = game(&[96]);
    game.stored.rows.insert(92, StoredQuest::new(92, QuestState::Completed));
    game.relog();
    assert_eq!(game.rule(96).line(2), "SN_TALK_QNO_RM_MEETROC_6_02");
    for settings in [None, Some(0), Some(1), Some(2)] {
        let member = Entity::from_bits(9_999);
        let party = settings.map(|settings| Parties::for_test(&[game.player, member], settings));
        game.app.insert_resource(party.unwrap_or_default());
        game.talk(CHIEF);
        assert_eq!((game.offered(), game.page().as_deref()), (None, Some("Message")));
    }
    game.accept(96, false);
    for monster in [5872, 5872, 5873, 5874, 5875, 5876, 5877] {
        game.kill(monster);
    }
    game.relog();
    assert_eq!(game.stored.rows[&96].objective_counts, [1; 6]);
    assert_eq!(game.state(96), Some(QuestState::Hunting));
    game.kill(5878);
    assert_eq!(game.state(96), Some(QuestState::Ready));
    // Three free places are not enough for a key and three marks.
    for slot in 20..109 {
        game.stored.bag.insert(slot, (1, 250));
    }
    game.relog();
    game.talk(CHIEF);
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.state(96)), (0, Some(QuestState::Ready)));
    assert_eq!(game.held(KEY), 0);
    game.stored.bag.remove(&20);
    game.relog();
    game.turn_in(96, CHIEF);
    assert_eq!([KEY, MARKS[0], MARKS[1], MARKS[2]].map(|item| game.held(item)), [1; 4]);
}

#[test]
fn marks_of_alliance_are_paid_from_the_bag() {
    for (id, npc, mark, price, prize) in
        [(374, 5907, MARKS[0], 7, (24168, 5)), (375, 5908, MARKS[1], 10, (24169, 3)), (376, CHIEF, MARKS[2], 15, (24170, 1))]
    {
        let mut game = game(&[id]);
        game.stored.bag.insert(30, (mark, price - 1));
        game.relog();
        game.accept(id, false);
        let settle = |game: &mut Game| {
            game.app.update();
            while game.open_writes() > 0 {
                game.answer(false);
            }
        };
        settle(&mut game);
        // The marks that the player brought count at once.
        assert_eq!((game.stored.rows[&id].objective_counts.clone(), game.state(id)), (vec![price - 1], Some(QuestState::Hunting)));
        game.stored.bag.insert(31, (mark, 3));
        game.relog();
        settle(&mut game);
        assert_eq!(game.state(id), Some(QuestState::Ready));
        // They belong to the player. Whoever puts them away cannot pay.
        let away = game.stored.bag.remove(&31).unwrap();
        game.relog();
        game.talk(npc);
        game.choose(FIRST_CHOICE);
        assert_eq!((game.open_writes(), game.state(id)), (0, Some(QuestState::Ready)));
        game.stored.bag.insert(31, away);
        game.relog();
        game.turn_in(id, npc);
        assert_eq!((game.held(mark), game.held(prize.0)), (2, prize.1), "{id}");
        // Giving up costs none.
        game.accept(id, false);
        settle(&mut game);
        game.send(AbandonQuest { id });
        game.answer(false);
        assert_eq!(game.held(mark), 2);
    }
}

/// From quest 91 to the open gate, with the real client data.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn the_key_of_mount_roc_can_be_earned() {
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    crate::game::caves::load(&media).unwrap();
    let npcs: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |_| true).unwrap();
    let rules = StarterQuests::from_world(&npcs, &mesh, true);
    let names = |id: u32| rules.by_id(id).unwrap().objectives.iter().map(|objective| objective.text_key).collect::<Vec<_>>();
    assert_eq!(names(91), [1, 2, 3].map(|n| format!("SN_CON_QNO_RM_MEETROC_1_{n:02}")));
    assert_eq!(names(96), [1, 2, 3, 4, 5, 6, 7].map(|n| format!("SN_CON_QNO_RM_MEETROC_6_{n:02}")));
    for id in [91, 92, 96, 374, 375, 376] {
        let quest = rules.by_id(id).unwrap();
        assert!(quest.can_offer(90) && !quest.can_offer(89), "{id}");
    }

    // The quest monsters have a place, a time to come back, and ground to stand on.
    let ground = crate::ext::Navmesh::from(mesh);
    let nests = crate::world::monster_data::nest_rules();
    for monster in [24179, 24180].into_iter().chain(5872..=5878) {
        let data = WorldData::characters().find_id(monster).unwrap();
        let places: Vec<_> = npcs.positions_of(monster).collect();
        assert_eq!(places.len(), if monster < 6000 { 1 } else { 3 }, "{monster}");
        for spawn in places {
            assert!(crate::world::spawning::is_nest(spawn, data), "{monster}");
            let nest = nests[&crate::world::monster_data::nest_key(monster, spawn.region, spawn.x, spawn.y, spawn.z)];
            assert_eq!(nest.respawn_seconds, if monster < 6000 { (50, 70) } else { (8, 12) });
            let place = LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global();
            let height = ground.walkable_height(place.to_location()).unwrap();
            assert!((height - spawn.y).abs() < 60., "{monster}: {height} instead of {}", spawn.y);
        }
        assert_eq!(crowd(monster, 10), if monster < 6000 { 1 } else { 10 });
    }

    let link = WorldData::gate_links().iter().find(|link| (link.source_id, link.target_id) == (160, 162)).unwrap();
    assert_eq!(link.key(), Some(KEY));
    let mut game = Game::new(rules.0);
    let opens = |game: &Game| game.player::<PlayerInventory, _>(|bag| crate::game::recovery::has_key(link, bag));
    assert!(!opens(&game));
    earn_a_key(&mut game);
    assert!(opens(&game));
    // The key is kept, and another round gives another one.
    earn_a_key(&mut game);
    assert_eq!(game.held(KEY), 2);
}

/// Revolutionist Wing sells the key in front of the gate, by the shop tables of the client.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn wing_sells_the_key_in_front_of_the_gate() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let npcs: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let wing = npcs.positions_of(41292).next().unwrap();
    let gate = &WorldData::teleports()[&160];
    let place = |region: silkroad_definitions::Region, x: f32, y: f32, z: f32| LocalPosition(region, Vector3::new(x, y, z)).to_global().0;
    let wing = place(wing.region.into(), wing.x, wing.y, wing.z);
    let gate = place(gate.spawn_region, gate.spawn_x.into(), gate.spawn_y.into(), gate.spawn_z.into());
    assert!(wing.distance(gate) < 600., "{}", wing.distance(gate));
    let mask = WorldData::npc_option_mask(41292, WorldData::character_code(41292).unwrap());
    assert!(mask & 1 << silkroad_protocol::world::NPC_MENU_BIT_SHOP != 0);
    let offer = WorldData::get_npc_shop_item(41292, 0, 0).unwrap();
    assert_eq!((offer.item_id, offer.gold, offer.units), (KEY, 5_000_000, 1));
}

/// Every place that can be reached over open ground in steps of this size, until one of them is enough.
fn wander(
    ground: &crate::ext::Navmesh, start: silkroad_game_base::GlobalLocation, step: f32, enough: impl Fn(silkroad_game_base::GlobalLocation) -> bool,
) -> (BTreeSet<(i32, i32)>, bool) {
    let place = |cell| stride(start, step, cell);
    let mut seen = BTreeSet::from([(0, 0)]);
    let mut next = VecDeque::from([(0, 0)]);
    while let Some((x, z)) = next.pop_front() {
        if enough(place((x, z))) {
            return (seen, true);
        }
        for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let cell: (i32, i32) = (x + dx, z + dz);
            if cell.0.abs().max(cell.1.abs()) < 400 && !seen.contains(&cell)
                && ground.clear_segment(place((x, z)), place(cell), |_| true)
            {
                seen.insert(cell);
                next.push_back(cell);
            }
        }
    }
    (seen, false)
}

fn stride(start: silkroad_game_base::GlobalLocation, step: f32, (x, z): (i32, i32)) -> silkroad_game_base::GlobalLocation {
    silkroad_game_base::GlobalLocation(start.0 + cgmath::Vector2::new(x as f32, z as f32) * step)
}

/// By the navmesh of the client, over open ground from the chief.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn everybody_on_the_way_to_the_key_can_be_reached_on_foot() {
    const STEP: f32 = 60.;
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let npcs: NpcPositionList = NpcPosition::from(&open("SILKROAD_MEDIA_PK2")).unwrap().into();
    let ground = crate::ext::Navmesh::from(
        silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |_| true).unwrap());
    let spots = |id: u32| npcs.positions_of(id).map(|spawn| {
        LocalPosition(spawn.region.into(), Vector3::new(spawn.x, spawn.y, spawn.z)).to_global().to_location()
    }).collect::<Vec<_>>();
    let start = spots(CHIEF)[0];
    let (seen, _) = wander(&ground, start, STEP, |_| false);
    // The wide steps miss narrow places, so everybody looks for the next one that they reached.
    let joined = |spot: silkroad_game_base::GlobalLocation| {
        let middle = ((spot.0 - start.0) / STEP).map(|way| way.round() as i32);
        (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))).map(|(x, z)| (middle.x + x, middle.y + z))
            .any(|cell| seen.contains(&cell) && ground.clear_segment(spot, stride(start, STEP, cell), |_| true))
    };
    for id in [5904, 5907, 5908, 41292, 24179, 24180, 3868, 3869, 3872, 3873].into_iter().chain(5872..=5878) {
        assert!(spots(id).into_iter().any(|spot| wander(&ground, spot, 20., joined).1), "{id}");
    }
}

/// Haroeris, Seth and the message for the queen, one after another. A second player at the same NPC
/// has a journal of their own.
#[test]
fn the_war_against_the_gods_goes_on_to_its_end() {
    const CHAIN: [u32; 3] = [556, 557, 558];
    let mut game = game(&[555, 556, 557, 558]);
    let offers = |game: &mut Game, id: u32| {
        game.talk(if id == 558 { 26759 } else { 26756 });
        game.player::<QuestSession, _>(|session| match session.dialogue.as_ref().map(|dialogue| &dialogue.page) {
            Some(DialoguePage::SelectQuest { ids, .. }) => ids.contains(&id),
            Some(DialoguePage::Confirm { quest, action: QuestTransition::Accept }) => *quest == id,
            _ => false,
        })
    };
    game.join(1, Race::Chinese);
    assert!(CHAIN.iter().all(|&id| !offers(&mut game, id)), "the story comes first");
    game.stored.rows.insert(555, StoredQuest::new(555, QuestState::Completed));
    game.relog();
    for (id, crystal, god, heart, gold) in [(556, 25617, 26681, 25618, 15356), (557, 25619, 26683, 25620, 15356)] {
        assert!(offers(&mut game, id) && !offers(&mut game, 558), "{id}");
        game.accept(id, false);
        assert_eq!((game.held(crystal), game.held(heart)), (1, 0));
        // Another god leaves nothing, and nobody turns it in without the heart.
        game.kill(32767);
        game.talk_about(26756, id);
        assert_ne!(game.offered(), Some(QuestTransition::Complete), "{id}");
        assert_eq!(game.state(id), Some(QuestState::Hunting));
        game.relog();
        game.kill(god);
        game.kill(god);
        assert_eq!((game.held(heart), game.state(id)), (1, Some(QuestState::Ready)));
        game.relog();
        let before = game.stored.gold;
        game.turn_in(id, 26756);
        assert_eq!((game.stored.gold - before, game.held(crystal), game.held(heart)), (gold, 0, 0));
        game.save();
        game.relog();
        assert!(!offers(&mut game, id), "{id} is offered once");
    }
    game.accept(558, false);
    assert_eq!((game.held(24983), game.state(558)), (1, Some(QuestState::Ready)));
    let first = std::mem::take(&mut game.stored);

    // The second player has not done 555 and gets nothing from the first one's journal.
    game.join(2, Race::European);
    assert!(CHAIN.iter().all(|&id| !offers(&mut game, id)));
    game.stored.rows.insert(555, StoredQuest::new(555, QuestState::Completed));
    game.relog();
    game.accept(556, false);
    assert_eq!(game.state(557), None);

    // The first one comes back and ends the story.
    game.app.world_mut().despawn(game.player);
    game.stored = first;
    game.enter(1, Race::Chinese);
    let before = game.stored.gold;
    game.turn_in(558, 26760);
    assert_eq!((game.stored.gold - before, game.held(24983)), (2515, 0));
    game.save();
    game.relog();
    assert!(CHAIN.iter().all(|&id| !offers(&mut game, id)));
}

#[test]
fn points_for_a_union_are_part_of_the_turn_in() {
    use silkroad_agent_persistence::TemplePoints;
    let game = game(&[552, 613, 623, 639]);
    let points = |id| game.rule(id).terms(None, false, None).temple;
    assert_eq!(points(552), None);
    assert_eq!(points(613), Some(TemplePoints { shrine_group: 0, union: 1, amount: 100 }));
    assert_eq!(points(623), Some(TemplePoints { shrine_group: 0, union: 2, amount: 500 }));
    assert_eq!(points(639), Some(TemplePoints { shrine_group: 1, union: 2, amount: 1000 }));
}

#[test]
fn the_quests_of_the_shrines_close_with_the_temple() {
    let mut game = game(&[552, 613, 641, 605]);
    game.app.world_mut().resource_mut::<StarterQuests>().close_temple();
    let offered = game.app.world().resource::<StarterQuests>().offered(LEVEL);
    assert_eq!(offered, BTreeSet::from([605]));
}


#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2"]
fn genie_manager_packed_quest_and_regions() {
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    crate::game::caves::load(&media).unwrap();
    let npcs: NpcPositionList = NpcPosition::from(&media).unwrap().into();
    let mesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |_| true).unwrap();
    let rules = StarterQuests::from_world(&npcs,&mesh,true);
    assert!(npcs.positions_of(41370).count() >= 5);
    for lamp in more::LAMPS {
        let id=lamp.rule.id;
        let quest=rules.by_id(id).unwrap_or_else(||panic!("no lamp rule {id}"));
        let band=more::lamp_range(id).unwrap();
        assert_eq!(quest.data.level,*band.start());
        assert!(quest.can_offer(*band.start()) && quest.can_offer(*band.end()),"not reachable {id}");
        assert_eq!(quest.credited_by(lamp.rule.monsters[0].0),[(0,1)]);
        assert!(quest.credited_by(1954).is_empty());
        assert!(npcs.positions_of(lamp.rule.giver).count()>0);
    }
}

/// The three trade markets: a delivery and a hunt in any order, for hunters.
#[test]
fn the_trade_markets_are_for_hunters_and_say_what_is_missing() {
    for (id, trader, receiver) in [(211, 7565, 2043), (212, 7566, 2057), (213, 7569, 2077)] {
        let mut game = game(&[id]);
        game.talk(trader);
        assert_eq!(game.offered(), None, "{id}: nobody without a job");
        game.accept(id, false);
        let missing = |game: &Game| pages::progress(&game.stored.rows[&id]);
        assert_eq!(missing(&game), Some(6));
        let quarry = game.rule(id).definition.monsters[1].0;
        for _ in 0..20 {
            game.kill(quarry);
        }
        assert_eq!((missing(&game), game.state(id)), (Some(5), Some(QuestState::Hunting)), "{id}");
        game.kill(quarry);
        assert_eq!(game.stored.rows[&id].objective_counts[1], 20);
        game.talk(receiver);
        game.choose(FIRST_CHOICE);
        game.answer(false);
        assert_eq!(game.state(id), Some(QuestState::Ready), "{id}");
        // The place of the confirmation is room enough for the pets.
        for slot in 17..109 {
            game.stored.bag.entry(slot).or_insert((1, 250));
        }
        game.relog();
        game.equip(id);
        game.turn_in(id, trader);
        // The delivery first, and then the hunt.
        game.join(2, Race::Chinese);
        game.accept(id, false);
        game.talk(receiver);
        game.choose(FIRST_CHOICE);
        game.answer(false);
        assert_eq!(missing(&game), Some(4), "{id}");
        // Without the job the trader has nothing to say.
        game.app.world_mut().get_mut::<Player>(game.player).unwrap().user.job = 0;
        game.talk(trader);
        assert_eq!(game.offered(), None);
    }
}

/// A premium quest needs the ticket for the offer and for every seed. The seeds that a player has
/// are paid later too, by their number.
#[test]
fn seeds_and_fruits_need_a_ticket_and_pay_by_their_number() {
    use crate::game::boosters::{plus_for_test, Boosters};
    const MERCHANT: u32 = 2053;
    for (id, item, ordinary, pay) in [(224, 10136, true, [300, 700, 2500]), (398, 24308, false, [1200, 2800, 10_000])] {
        let mut game = game(&[id]);
        let monster = game.rule(id).definition.monsters[0].0;
        let ticket = |game: &mut Game, ticket: Option<(u32, i64)>| {
            let ticket = ticket.map_or_else(Boosters::default, |(item, until)| plus_for_test(item, until));
            game.app.world_mut().entity_mut(game.player).insert(ticket);
        };
        for (held, offered) in [(None, false), (Some((24305, 1)), false), (Some((24196, i64::MAX)), ordinary), (Some((24305, i64::MAX)), true)] {
            ticket(&mut game, held);
            game.talk(MERCHANT);
            assert_eq!(game.offered().is_some(), offered, "{id}: {held:?}");
        }
        game.choose(FIRST_CHOICE);
        game.answer(false);
        ticket(&mut game, None);
        for _ in 0..200 {
            game.kill(monster);
        }
        assert_eq!(game.held(item), 0, "{id}: only with the ticket");
        let mut paid = 0;
        for (time, (count, pay)) in [(100, pay[0]), (299, pay[1]), (500, pay[2])].into_iter().enumerate() {
            if time > 0 {
                game.equip(id);
                // The last reward has to be settled, because it depends on the row.
                game.talk(MERCHANT);
                game.choose(FIRST_CHOICE);
                assert_eq!(game.answer(false), QuestWriteResult::Rejected, "{id}");
                game.save();
                game.accept(id, false);
            }
            game.equip(id);
            while game.held(item) == 0 {
                game.kill(monster);
            }
            game.talk(MERCHANT);
            assert_eq!(game.offered(), None, "{id}: one is not enough");
            game.stored.rows.get_mut(&id).unwrap().objective_counts = vec![count];
            game.stored.bag = [(17, (item, count.min(250))), (18, (item, count.saturating_sub(250)))].into_iter().filter(|held| held.1 .1 > 0).collect();
            if count == 500 {
                game.stored.rows.get_mut(&id).unwrap().state = QuestState::Ready;
            }
            // Without a ticket by now.
            game.relog();
            game.talk(MERCHANT);
            let wanted = if count == 500 { QuestTransition::Complete } else { QuestTransition::CompletePart };
            assert_eq!(game.offered(), Some(wanted), "{id}: {count}");
            let before = game.player::<SP, _>(SP::current);
            game.choose(FIRST_CHOICE);
            game.choose(FIRST_CHOICE);
            assert_eq!(game.open_writes(), 1, "a second click changes nothing");
            game.answer(false);
            assert_eq!(game.player::<SP, _>(SP::current) - before, pay, "{id}: {count}");
            assert!(game.stored.bag.is_empty(), "{id}: everything is handed over");
            assert_eq!(pages::earned(&game.stored.rows[&id]), pay, "a restart pays the same");
            paid += 1;
        }
        game.save();
        game.equip(id);
        game.talk(MERCHANT);
        assert_eq!((game.offered(), paid), (None, 3), "{id}: three times are all");
    }
}

/// In a party that shares items the seeds go round, but only among those with a ticket.
#[test]
fn a_party_takes_turns_for_the_seeds() {
    use crate::game::boosters::{plus_for_test, Boosters};
    let mut game = game(&[224]);
    game.accept(224, false);
    let first = game.player;
    let race = game.player::<Player, _>(|player| player.character.race);
    game.enter(77, race);
    let second = game.player;
    let monster = game.rule(224).definition.monsters[0].0;
    let killer = EntityReference(first, *game.app.world().get::<GameEntity>(first).unwrap());
    let mut owners = |game: &mut Game, tickets: [bool; 2]| {
        for (player, ticket) in [first, second].into_iter().zip(tickets) {
            let ticket = if ticket { plus_for_test(24196, i64::MAX) } else { Boosters::default() };
            game.app.world_mut().entity_mut(player).insert(ticket);
        }
        let mut found = vec![];
        for _ in 0..200 {
            game.next_id += 1;
            let object = GameEntity { unique_id: game.next_id, ref_id: monster };
            let target = game.app.world_mut().spawn((Monster { target: None, rarity: game.rarities[0] }, object, place(1000.0))).id();
            game.app.world_mut().resource_mut::<Messages<SpawnDrop>>().clear();
            game.app.world_mut().write_message(EntityDeath { died: EntityReference(target, object), killer: Some(killer) });
            game.app.update();
            game.app.world_mut().despawn(target);
            let fallen: Vec<_> = game.app.world_mut().resource_mut::<Messages<SpawnDrop>>().drain().collect();
            found.extend(fallen.into_iter().map(|drop| drop.owner.unwrap().0));
        }
        found
    };
    game.app.insert_resource(Parties::default());
    let alone = owners(&mut game, [true, true]);
    assert!(!alone.is_empty() && alone.iter().all(|&owner| owner == first));
    game.app.insert_resource(Parties::for_test(&[first, second], 3));
    let shared = owners(&mut game, [true, true]);
    assert!(shared.contains(&second) && shared.windows(2).all(|pair| pair[0] != pair[1]));
    let without = owners(&mut game, [true, false]);
    assert!(!without.is_empty() && without.iter().all(|&owner| owner == first));
}

/// "You can't have more than 30 pieces of Resuscitation potion."
#[test]
fn thirty_resuscitation_potions_are_enough() {
    let mut game = game(&[29]);
    game.accept(29, false);
    game.fulfil(29);
    game.stored.bag.insert(40, (3673, 30));
    game.relog();
    game.talk(7532);
    game.choose(FIRST_CHOICE);
    assert_eq!((game.open_writes(), game.state(29)), (0, Some(QuestState::Ready)));
    game.stored.bag.insert(40, (3673, 29));
    game.relog();
    game.turn_in(29, 7532);
    assert_eq!(game.held(3673), 30);
}

/// The Medicine Supplier hands out the potions once, and they stay when the quest is given up.
#[test]
fn the_medicine_supplier_hands_out_potions() {
    for (id, supplier, race) in [(1117, 38657, Race::European), (1123, 38652, Race::Chinese)] {
        let mut game = game(&[id]);
        game.join(1, race);
        game.accept(id, false);
        for slot in 17..109 {
            game.stored.bag.insert(slot, (1, 250));
        }
        game.relog();
        game.talk(supplier);
        game.choose(FIRST_CHOICE);
        assert_eq!((game.open_writes(), game.state(id)), (0, Some(QuestState::Hunting)), "{id}: a full bag");
        game.stored.bag.clear();
        game.relog();
        game.talk(supplier);
        game.choose(FIRST_CHOICE);
        game.choose(FIRST_CHOICE);
        assert_eq!(game.open_writes(), 1);
        game.answer(false);
        assert_eq!((game.held(38992), game.state(id)), (20, Some(QuestState::Ready)));
        game.talk(supplier);
        assert_eq!(game.offered(), None);
        game.send(AbandonQuest { id });
        game.answer(false);
        assert_eq!(game.held(38992), 20);
    }
}

#[test]
fn a_collection_quest_ends_with_the_last_talisman() {
    let mut game = game(&[717]);
    game.accept(717, false);
    let mut fill = |pages| {
        let mut journal = game.app.world_mut().get_mut::<QuestJournal>(game.player).unwrap();
        journal.book = crate::game::collection::Book::restore(&[(1, pages, chrono::Utc::now()), (2, 0xff, chrono::Utc::now())]);
        game.app.update();
        game.open_writes()
    };
    assert_eq!([0x7f, 0xff, 0xff].map(&mut fill), [0, 1, 1]);
    game.answer(false);
    assert_eq!(game.state(717), Some(QuestState::Ready));
}

/// Every quest whose pay is the one in the tables of the client. The others keep the question.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn the_reward_window_opens_where_the_client_shows_what_is_paid() {
    use silkroad_protocol::quest::QuestRewardWindow;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let real = |rule: &'static HuntDefinition| {
        Some(StarterQuest { data: WorldData::quests().find_id(rule.id)?, ..stand_in_quest(rule) })
    };
    let (shown, asked): (Vec<_>, Vec<_>) = every_rule().filter_map(real).partition(StarterQuest::pays_as_shown);
    let (known, other) = (shown.len(), asked.len());
    println!("{known} with the window, {other} with the question");
    println!("{:?}", shown.iter().map(|quest| (quest.id(), quest.data.level)).collect::<Vec<_>>());
    // A choice of items, amounts that grow with the level, and jobs.
    assert!(shown.iter().all(|quest| !matches!(quest.id(), 1528..=1530) && quest.more.is_none_or(|more| more.job.is_none())));
    let plain: Vec<_> = shown.iter().filter(|quest| {
        let simple = |more: &more::More| more.visits.is_empty() && more.returns.is_empty() && more.deed.is_none();
        quest.definition.collection.is_none() && !quest.delivery() && quest.more.is_none_or(simple) && quest.definition.packages.is_empty()
    }).map(|quest| quest.id()).take(20).collect();
    assert_eq!(plain.len(), 20);
    for window in [true, false] {
        for &id in &plain {
            let rule = every_rule().find(|rule| rule.id == id).unwrap();
            let mut game = Game::new(vec![real(rule).unwrap()]);
            game.app.world_mut().resource_mut::<GameConfig>().systems.reward_window = window;
            game.join(id, rule.race.unwrap_or(Race::Chinese));
            for &previous in rule.previous {
                game.stored.rows.insert(previous, StoredQuest::new(previous, QuestState::Completed));
            }
            let mut row = StoredQuest::new(id, QuestState::Ready);
            row.objective_counts = rule.monsters.iter().map(|monster| monster.1).collect();
            game.stored.rows.insert(id, row);
            game.relog();
            let (client, peer) = skrillax_server::Connection::detached();
            game.app.world_mut().entity_mut(game.player).insert(Client(client));
            game.talk_about(rule.turn_in, id);
            assert_eq!(game.offered(), Some(QuestTransition::Complete), "{id}: {:?}", game.page());
            let (mut windows, mut questions) = (vec![], 0);
            while let Some(packet) = peer.sent() {
                windows.extend(packet.as_packet::<QuestRewardWindow>().map(|window| window.quest));
                questions += usize::from(packet.as_packet::<QuestDialogue>().is_some());
            }
            assert_eq!((windows, questions), if window { (vec![id], 0) } else { (vec![], 1) }, "{id}");
            // Another quest and an item that nobody offered change nothing.
            game.send(SelectQuestReward { quest: id + 1, choices: vec![] });
            game.send(SelectQuestReward { quest: id, choices: vec![1] });
            assert_eq!(game.open_writes(), 0, "{id}");
            // The button closes the NPC (704B) and then asks (7515), as seen with the official client.
            let close = |game: &mut Game| {
                let now = game.app.world().resource::<Time<Real>>().elapsed();
                let player = game.player;
                let mut player = game.app.world_mut().entity_mut(player);
                player.get_mut::<QuestSession>().unwrap().close_conversation(now);
                player.remove::<Target>();
            };
            let ask = |game: &mut Game, quest| game.send(SelectQuestReward { quest, choices: vec![] });
            // Too late, for another quest, and after a new click.
            game.talk_about(rule.turn_in, id);
            close(&mut game);
            game.app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_millis(400));
            ask(&mut game, id);
            game.talk_about(rule.turn_in, id);
            close(&mut game);
            ask(&mut game, id + 1);
            ask(&mut game, id);
            game.talk_about(rule.turn_in, id);
            close(&mut game);
            game.app.world_mut().get_mut::<QuestSession>(game.player).unwrap().end_conversation();
            ask(&mut game, id);
            assert_eq!(game.open_writes(), 0, "{id}");
            game.talk_about(rule.turn_in, id);
            if window {
                close(&mut game);
            }
            while peer.sent().is_some() {}
            ask(&mut game, id);
            ask(&mut game, id);
            assert_eq!(game.open_writes(), 1, "{id}");
            assert!(matches!(game.answer(false), QuestWriteResult::Saved(_)), "{id}");
            let mut pages = 0;
            while let Some(packet) = peer.sent() {
                pages += usize::from(packet.as_packet::<QuestDialogue>().is_some());
            }
            assert_eq!(pages, usize::from(!window), "{id}: a page of an NPC that is closed");
            assert_eq!((game.state(id), game.stored.rows[&id].completions), (Some(QuestState::Completed), 1), "{id}");
        }
    }
}
