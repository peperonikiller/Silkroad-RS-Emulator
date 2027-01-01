use crate::comp::drop::Drop;
use crate::comp::inventory::PlayerInventory;
use crate::comp::gold::GoldPouch;
use crate::comp::exp::{Experienced, Leveled, SP};
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::{Player, StatPoints};
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::config::GameConfig;
use crate::event::{ClientDisconnectedEvent, EntityDeath};
use crate::ext::{CharacterPersistenceResource, DbPool, NpcPositionList};
use crate::game::drop::SpawnDrop;
use crate::game::exp::{apply_gain, LevelUpEvent};
use crate::game::party::{in_range, Parties};
use crate::game::recovery::Recovery;
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::persistence::{flush_inventory, retry_rolled_back, BalanceHold, ProgressionWrites, VitalWrites};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use crate::world::{EntityLookup, WorldData};
use bevy::{
    ecs::{query::QueryData, system::SystemParam},
    prelude::*,
};
use cgmath::{MetricSpace, Vector3};
use silkroad_agent_persistence::{
    quest_day, quest_now, CharacterOwner, CharacterReadError, QuestInventorySlot, QuestJobGain, QuestLimit, QuestState, QuestTerms,
    QuestTransition, QuestWriteResult, StoredQuest, WorldJoinCharacter,
};
use rand::RngExt;
use silkroad_data::npc_pos::NpcPosition;
use silkroad_data::DataEntry;
use silkroad_data::quest::{QuestCategory, QuestDefinition};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_definitions::type_id::{ObjectConsumable, ObjectItem, ObjectType};
use silkroad_game_base::{Inventory, Item, ItemTypeData, LocalPosition, MainInventorySlot, Race, SpawningState, Stats};
use silkroad_protocol::companions::BagItemUpdate;
use silkroad_protocol::inventory::{
    InventoryOperationError, InventoryOperationResult, ItemUseResponse, StorageExpansionUpdate,
};
use silkroad_navmesh::GlobalNavmesh;
use silkroad_protocol::quest::{
    AbandonQuest, AbandonQuestResult, QuestDialogue, QuestDialogueChoices, QuestDialogueSelection, QuestMapMarker,
    QuestNotice, QuestObjective, QuestObjectives, QuestProgress, QuestProgressDetail, QuestProgressUpdate,
    QuestValues, RemoveQuestMarker,
};
use silkroad_protocol::world::{NpcTalkRequest, NPC_MENU_BIT_TALK_START, NPC_OPTION_TALK_START};
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

#[path = "quest_staff.rs"]
mod staff;
pub(crate) use staff::staff_quests;

const FIRST_CHOICE: u8 = 5;
const SECOND_CHOICE: u8 = 6;
const THIRD_CHOICE: u8 = 7;
const ABANDON_NOT_ALLOWED: u8 = 4;
struct CollectionDefinition {
    items: &'static [u32],
    sources: &'static [(u32, u8)],
}

struct HuntDefinition {
    id: u32,
    code: &'static str,
    race: Option<Race>,
    previous: &'static [u32],
    giver: u32,
    turn_in: u32,
    monsters: &'static [(u32, u16)],
    collection: Option<CollectionDefinition>,
    packages: &'static [u32],
    exp: u64,
    sp: u32,
    item_reward: Option<(u32, u16)>,
    turn_in_line: u8,
    ready_line: u8,
}

impl HuntDefinition {
    fn delivery(&self) -> bool {
        self.monsters[0].0 == 0
    }

    /// Objectives that a killed monster counts for, with the chance to credit
    /// each. Several objectives can name the same monster.
    fn credited_by(&self, monster: u32) -> Vec<(usize, u8)> {
        let Some(collection) = &self.collection else {
            return self.monsters.iter().enumerate()
                .filter(|&(_, &(id, _))| id == monster)
                .map(|(index, _)| (index, 100))
                .collect();
        };
        let mut sources = collection.sources.iter().enumerate()
            .filter(|&(_, &(id, _))| id == monster)
            .map(|(index, &(_, chance))| (index, chance));
        if collection.items.len() == 1 {
            // Every source drops the same item.
            sources.next().map(|(_, chance)| (0, chance)).into_iter().collect()
        } else {
            sources.collect()
        }
    }

    fn allowed(&self, race: Race) -> bool {
        self.race.is_none_or(|required| required == race)
    }

    fn unlocked(&self, journal: &QuestJournal) -> bool {
        self.previous.is_empty() || self.previous.iter().any(|&id| journal.done(id))
    }
}

include!("regional_quests.rs");
include!("egypt_data.rs");

/// The guild manager of Jangan, NPC_CH_GENARAL_SP.
const LEEBAEK: u32 = 2021;

#[derive(Clone,Copy)]
enum QuestGold { Fee(u64), Award(u64) }

#[path = "supplier.rs"]
mod supplier;

#[path = "more_quests.rs"]
mod more;
pub(crate) use more::weekend::watch as watch_gift_hours;
pub(crate) use more::{credit_deeds, credit_temple_kills, crowd, is_quarry, temple_union, Dismantled, TEMPLE_POINTS};

#[path = "berserk_quests.rs"]
mod feats;
#[path = "quest_pages.rs"]
mod pages;
pub(crate) use pages::{run_out, watch_scenes};
#[path = "captive_quests.rs"]
mod captive;
pub(crate) use captive::{follow_captor, subdue, Captive, Captured};
pub(crate) use feats::{
    claims_item_use, credit_fights, credit_survivors, drop_supplies, follow_up, send_away, spring_traps, use_item,
};

fn all_rules() -> impl Iterator<Item = &'static HuntDefinition> {
    HUNTS.iter().chain(EGYPT).chain(supplier::rules()).chain(more::rules()).chain(more::LAMPS.iter().map(|m| &m.rule))
}

const INITIAL_INVENTORY_SIZE: usize = 49;
pub(crate) const MALL_BAG_SLOTS: usize = 32;

pub(crate) fn unlocked_capacity(quests: &[StoredQuest], mall: bool) -> usize {
    inventory_size(quests) + if mall { MALL_BAG_SLOTS } else { 0 }
}

fn expansion_slots(id: u32) -> Option<usize> {
    BAG_EXPANSIONS.iter().find_map(|&(ids, slots)| ids.contains(&id).then_some(slots))
}

/// The completed quest row is the durable entitlement. Restoring it before
/// loading items keeps expanded slots valid even after an immediate disconnect.
pub(crate) fn inventory_size(quests: &[StoredQuest]) -> usize {
    INITIAL_INVENTORY_SIZE + BAG_EXPANSIONS.iter()
        .filter(|&&(ids, _)| quests.iter().any(|row| ids.contains(&row.id) && row.state == QuestState::Completed))
        .map(|&(_, slots)| slots)
        .sum::<usize>()
}


#[cfg(test)]
#[path = "regional_quest_tests.rs"]
mod regional_quest_tests;

#[cfg(test)]
#[path = "more_quest_tests.rs"]
mod more_quest_tests;

#[cfg(test)]
#[path = "quest_credit_tests.rs"]
mod quest_credit_tests;

#[derive(Resource, Default)]
pub(crate) struct StarterQuests(Vec<StarterQuest>);

struct StarterQuest {
    definition: &'static HuntDefinition,
    more: Option<&'static more::More>,
    data: &'static QuestDefinition,
    objectives: Vec<HuntObjective>,
    offer_marker: Option<QuestMapMarker>,
    turn_in_markers: Vec<QuestMapMarker>,
    /// Nobody can begin it or go into the Test Arena for it. Whoever has it can give it up.
    closed: bool,
    /// Only for the quests with fixed hours, while one of these is open.
    gift_hour: Option<more::weekend::GiftHour>,
}

struct HuntObjective {
    monster: u32,
    needed: u16,
    text_key: &'static str,
    marker: Option<QuestMapMarker>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Guidance {
    marker: QuestMapMarker,
    monster: Option<u32>,
}

impl StarterQuests {
    /// Without job progress the job quests have nothing to pay with, so `jobs`
    /// leaves them out.
    pub(crate) fn from_world(positions: &NpcPositionList, navmesh: &GlobalNavmesh, jobs: bool) -> Self {
        let ways = super::egypt_temple::with_shrines(super::caves::ways_in(navmesh), navmesh);
        let in_field = |position: &&NpcPosition| navmesh.mesh_for(position.region.into()).is_some();
        // Monsters also count in a cave that players can enter.
        let available = |position: &&NpcPosition| {
            in_field(position)
                || ways.contains_key(&position.region.into()) && (position.x, position.y, position.z) != (0., 0., 0.)
                || (super::instance::in_forgotten(position.region.into()) || super::instance::in_temple(position.region.into())
                    || super::instance::in_arabia_dungeon(position.region.into()))
                    && navmesh.has_region(position.region.into())
        };
        // The marker of a hunt in a cave points at the entrance. Local choice.
        let place_marker = |id: u32, kind: u8, point: &NpcPosition| {
            let mut marker = map_marker(id, kind, point);
            let gate = if let Some(front) = super::instance::front_gate(point.region.into()) {
                WorldData::teleports().get(&front)
            } else {
                ways.get(&point.region.into()).map(|way| way.entrance)
            };
            if let Some(gate) = gate {
                marker.region = gate.spawn_region.id();
                (marker.x, marker.y, marker.z) = (gate.spawn_x.into(), gate.spawn_y.into(), gate.spawn_z.into());
            }
            marker
        };
        let mut quests = Vec::new();
        for definition in all_rules() {
            let more = more::find(definition.id);
            if !jobs && more.is_some_and(|more| more.job.is_some()) {
                continue;
            }
            if supplier::offer(definition.id).is_some_and(|offer| !offer.validated()) {
                tracing::warn!(quest = definition.id, "Unavailable Goods Supplier equipment");
                continue;
            }
            let Some(data) = WorldData::quests().find_id(definition.id) else {
                continue;
            };
            let keys: Vec<&'static str> = more.and_then(more::More::objectives)
                .map_or_else(|| data.objective_keys.iter().map(|key| key.as_str()).collect(), <[_]>::to_vec);
            if more.is_some_and(|more| !more.validated(data)) {
                tracing::warn!(quest = definition.id, "The client publishes another reward or misses an item");
                continue;
            }
            if !feats::exist(definition.id) {
                tracing::warn!(quest = definition.id, "The client misses an item of this quest");
                continue;
            }
            if more.is_none() && definition.code.starts_with("QNO_SD_") && !data.reward.as_ref().is_some_and(|r|
                r.has_basic_reward && !r.has_item_reward && r.exp==definition.exp && r.sp==definition.sp
                && r.sp_exp==0 && r.gold>0) {
                continue;
            }
            if (more.is_none() && data.category != QuestCategory::Normal)
                || data.code != definition.code
                || keys.len() != definition.monsters.len()
            {
                continue;
            }
            if let Some(collection) = &definition.collection {
                if collection.items.iter().any(|&id| !quest_item(id, 1).is_some_and(|item| is_quest_item(&item)))
                {
                    continue;
                }
            }
            if definition.packages.iter().any(|&id| !quest_item(id, 1).is_some_and(|item| is_quest_item(&item)))
                || definition.item_reward.is_some_and(|(id, n)| quest_item(id, n).is_none())
            {
                continue;
            }
            // Some of the later quests are given and rewarded inside of a cave.
            let person = |id: u32| {
                // ShinMoo only stands in his scene. Leebaek opens the way to him.
                let id = if id == super::instance::SHINMOO { LEEBAEK } else { id };
                let mut places = positions.positions_of(id);
                if more.is_some() { places.find(available) } else { places.find(in_field) }
            };
            let anybody = |ids: &[u32]| ids.iter().find_map(|&id| person(id));
            let giver_pos = anybody(more.map_or(&[definition.giver], |more| more.givers));
            let original_giver = giver_pos.or_else(|| positions.positions_of(definition.giver).next());
            let receivers = more.map_or(std::slice::from_ref(&definition.turn_in), |more| more.receivers);
            let turn_in_pos = anybody(receivers);
            let turn_in_markers = receivers.iter().filter_map(|&id| person(id))
                .map(|p| place_marker(definition.id, 3, p)).collect();
            let objectives = definition
                .monsters
                .iter()
                .zip(keys)
                .enumerate()
                .map(|(index, (&(monster, needed), key))| {
                    let visit = more.and_then(|more| more.visits.iter().find(|visit| visit.done & (1 << index) != 0));
                    let also = more.map_or(&[][..], |more| more.also);
                    let hunt_pos = if let Some(visit) = visit { anybody(visit.npcs) }
                        else if monster==0 {turn_in_pos} else {original_giver.and_then(|giver| {
                        let origin = global(giver);
                        let sources = definition.collection.as_ref().filter(|c|c.items.len()==1).map(|collection| collection.sources);
                        sources.into_iter().flatten().map(|&(source, _)| source)
                            .chain(std::iter::once(monster).filter(|_| sources.is_none()))
                            .chain(also.iter().filter(|&&(_, objective)| usize::from(objective) == index).map(|&(id, _)| id))
                            .flat_map(|source| positions.positions_of(source))
                            .filter(available)
                            .min_by(|a, b| global(a).distance2(origin).total_cmp(&global(b).distance2(origin)))
                    })};
                    HuntObjective {
                        monster,
                        needed,
                        text_key: key,
                        // No place leads into the Forgotten World. Its gate stands wherever a hole
                        // was used, so the marker stays with the person. Local choice.
                        marker: hunt_pos.or_else(|| more::lamp_range(definition.id).and(turn_in_pos)).and_then(|point| {
                            if super::instance::in_forgotten(point.region.into()) { turn_in_pos } else { Some(point) }
                        }).map(|point| place_marker(definition.id, 2, point)),
                    }
                })
                .collect();
            quests.push(StarterQuest {
                definition,
                more,
                data,
                objectives,
                offer_marker: giver_pos.map(|p| place_marker(definition.id, 1, p)),
                turn_in_markers,
                closed: false,
                gift_hour: None,
            });
        }
        for quest in &quests {
            tracing::debug!(quest=quest.id(),level=quest.data.level,enabled=quest.can_offer(quest.data.level), "Quest objectives and NPC routing");
        }
        Self(quests)
    }

    pub(crate) fn available_count(&self, level_cap: u8) -> usize {
        // The generated table is ordered by prerequisite. Exclude downstream
        // deliveries when an earlier quest lacks a reachable NPC or spawn.
        let mut reachable = std::collections::BTreeSet::new();
        for quest in &self.0 {
            if quest.can_offer_up_to(level_cap) && (quest.definition.previous.is_empty() || quest.definition.previous.iter().any(|id| reachable.contains(id))) {
                reachable.insert(quest.id());
            }
        }
        reachable.len()
    }

    /// The quests that somebody of this level could start.
    #[cfg(test)]
    pub(crate) fn offered(&self, level: u8) -> std::collections::BTreeSet<u32> {
        self.0.iter().filter(|quest| quest.can_offer(level)).map(StarterQuest::id).collect()
    }

    fn for_race(&self, race: Race) -> impl Iterator<Item = &StarterQuest> {
        self.0.iter().filter(move |quest| quest.definition.allowed(race))
    }

    fn by_id(&self, id: u32) -> Option<&StarterQuest> {
        self.0.iter().find(|quest| quest.id() == id)
    }

    pub(crate) fn markers(&self, race: Race, level: u8, journal: &QuestJournal, region: u16) -> Vec<QuestMapMarker> {
        if silkroad_definitions::Region::new(region).is_dungeon() {
            return Vec::new();
        }
        let today = quest_day();
        self.for_race(race)
            .filter(|quest|quest.definition.unlocked(journal)).filter_map(|quest| quest.guidance_in(journal, level, today, region))
            .map(|guide| guide.marker)
            .collect()
    }

    /// Same counters and readiness as the in-game journal. No write or NPC interaction.
    pub(crate) fn web_progress(&self, journal: &QuestJournal) -> Vec<serde_json::Value> {
        use crate::management::admin::catalogue::quest_label;
        use serde_json::json;
        let mut active = Vec::new();
        for row in journal.quests.values() {
            if matches!(row.state, QuestState::Completed) { continue }
            let Some(rule) = self.by_id(row.id) else { continue };
            let goals: Vec<_> = rule.objectives.iter().enumerate().map(|(i, goal)| {
                json!({"label": quest_label(&goal.text_key), "current": rule.count(row, i), "needed": goal.needed})
            }).collect();
            active.push(json!({"id":row.id, "name":quest_label(&rule.data.name_key).unwrap_or(&rule.data.code),
                "ready":matches!(row.state, QuestState::Ready), "level":rule.data.level, "goals":goals}));
        }
        active.sort_by_key(|q| (q["ready"] != true, q["id"].as_u64()));
        active
    }

    pub(crate) fn active(&self, journal: &QuestJournal) -> Vec<QuestProgress> {
        journal
            .quests
            .values()
            .filter_map(|stored| self.by_id(stored.id)?.progress(stored))
            .collect()
    }

    pub(crate) fn register_npc(&mut self, spawn: &NpcPosition, uid: u32) {
        for quest in &mut self.0 {
            for marker in quest.offer_marker.iter_mut().chain(&mut quest.turn_in_markers) {
                let point = *marker;
                let expected = match (quest.more, point.kind) {
                    (Some(more), 1) => more.givers,
                    (Some(more), _) => more.receivers,
                    (None, 1) => &[quest.definition.giver],
                    (None, _) => &[quest.definition.turn_in],
                };
                if expected.contains(&spawn.npc_id)
                    && (point.region, point.x, point.y, point.z)
                        == (
                            spawn.region,
                            spawn.x.round() as i32,
                            spawn.y.round() as i32,
                            spawn.z.round() as i32,
                        )
                {
                    *marker = with_link(point, Some(uid));
                }
            }
        }
    }
}

fn global(position: &NpcPosition) -> Vector3<f32> {
    LocalPosition(position.region.into(), Vector3::new(position.x, position.y, position.z))
        .to_global()
        .0
}

fn map_marker(id: u32, kind: u8, point: &NpcPosition) -> QuestMapMarker {
    QuestMapMarker {
        id,
        context: id,
        flags: 0,
        kind,
        region: point.region,
        x: point.x.round() as i32,
        y: point.y.round() as i32,
        z: point.z.round() as i32,
        npc_uid: None,
    }
}

fn with_link(mut marker: QuestMapMarker, uid: Option<u32>) -> QuestMapMarker {
    marker.flags = if uid.is_some() { 2 } else { 0 };
    marker.npc_uid = uid;
    marker
}

fn remove_marker(client: &Client, marker: QuestMapMarker) {
    client.send(RemoveQuestMarker {
        id: marker.id,
        context: marker.context,
    });
}

impl StarterQuest {
    fn id(&self) -> u32 {
        self.definition.id
    }

    fn is_giver(&self, npc: u32) -> bool {
        self.more.map_or(self.definition.giver == npc, |more| more.givers.contains(&npc))
    }

    fn is_receiver(&self, npc: u32) -> bool {
        self.more.map_or(self.definition.turn_in == npc, |more| more.receivers.contains(&npc))
    }

    /// Nothing is left to do but to see the receiver.
    fn delivery(&self) -> bool {
        self.definition.delivery() && self.more.is_none_or(|more| more.visits.is_empty() && more.deed.is_none())
            && feats::of(self.id()).is_none_or(feats::Feat::delivers)
    }

    fn limit(&self) -> QuestLimit {
        self.more.map_or(QuestLimit::Once, |more| more.limit)
    }

    /// Whether the hours of the quest allow it now. Most have none.
    fn in_time(&self) -> bool {
        self.gift_hour.is_some() || !more::weekend::is_gift(self.id())
    }

    /// Whether another character of the account has had this gift already.
    fn had_by_account(&self, journal: &QuestJournal) -> bool {
        self.gift_hour.zip(journal.account_days.get(&self.id())).is_some_and(|(hour, &day)| day >= hour.day)
    }

    /// Whether the player may take the quest as far as its hours and earlier times count.
    fn open(&self, journal: &QuestJournal, today: i32) -> bool {
        let today = self.gift_hour.map_or(today, |hour| hour.day);
        self.in_time() && !self.had_by_account(journal) && self.limit().open(journal.quests.get(&self.id()), today)
            && !self.more.is_some_and(|more| more.taken_elsewhere(journal, today) || !more.has_turn(journal))
    }

    fn terms(&self, row: Option<&StoredQuest>, safe_mode: bool, job: Option<QuestJobGain>) -> QuestTerms {
        let paid = self.definition.exp > 0 || self.skill_points() > 0 || self.more.is_none_or(|more| more.sp_exp > 0)
            || pages::pays_by_count(self.id());
        QuestTerms {
            settle_first: pages::pays_by_count(self.id()),
            limit: self.limit(),
            same_day: self.more.map_or(&[], |more| more.same_day),
            safe_mode,
            settled: self.more.is_some() && !paid || row.is_some_and(pages::waits),
            job,
            berserk_level: feats::level_of(self.id()),
            temple: super::egypt_temple::points_of(self.id()),
            due_at: self.gift_hour.map(|hour| hour.ends),
            day: self.gift_hour.map(|hour| hour.day),
            per_account: more::weekend::is_gift(self.id()),
        }
    }

    /// Objectives that a killed monster counts for, with the chance to credit each.
    fn credited_by(&self, monster: u32) -> Vec<(usize, u8)> {
        if captive::of(self.id()).is_some() {
            // A dead one is of no use.
            return vec![];
        }
        if let Some(range) = more::lamp_range(self.id()) {
            // The client specifies a monster level band, not a fixed species.
            #[cfg(test)]
            if !WorldData::loaded() { return self.definition.credited_by(monster).into_iter().map(|(i, _)| (i, 100)).collect(); }
            return WorldData::characters().find_id(monster)
                .filter(|m| range.contains(&m.level))
                .map_or_else(Vec::new, |_| vec![(0, 1)]); // Local 1% until measured.
        }
        let mut credits = self.definition.credited_by(monster);
        let also = self.more.map_or(&[][..], |more| more.also);
        credits.extend(also.iter().filter(|&&(id, _)| id == monster).map(|&(_, index)| (usize::from(index), 100)));
        credits
    }

    /// Whether this action hands items over.
    fn moves_items(&self, action: QuestTransition) -> bool {
        let packages = !self.definition.packages.is_empty();
        // Somebody on the way hands out the items of some quests.
        let errands = self.more.is_some_and(|more| more.visits.iter().any(|visit| !visit.gives.is_empty()))
            || feats::of(self.id()).is_some_and(|feat| feat.loose_items().next().is_some());
        match action {
            QuestTransition::Accept => (packages || feats::of(self.id()).is_some_and(feats::Feat::equips_at_the_start)) && !self.delivery(),
            QuestTransition::AcceptDelivery => packages,
            QuestTransition::Visit { done, .. } => self.more.and_then(|more| more.visit(done))
                .is_some_and(|visit| !visit.takes.is_empty() || !visit.gives.is_empty()) || pages::handout(self.id()).is_some(),
            QuestTransition::Complete | QuestTransition::CompletePart => {
                packages || errands || self.definition.collection.is_some() || self.definition.item_reward.is_some()
                    || self.more.is_some_and(|more| !more.select.is_empty())
            },
            QuestTransition::Abandon | QuestTransition::Expire => packages || errands || self.definition.collection.is_some(),
            _ => false,
        }
    }

    fn total(&self) -> u16 {
        let counted = if pages::one_is_enough(self.id()) { 1 } else { self.objectives.len() };
        self.objectives[..counted].iter().map(|objective| objective.needed).sum()
    }

    fn skill_points(&self) -> u32 {
        match (self.definition.id, self.data.revised_sky_reward) {
            (1803, true) => 5_000,
            (1805, true) => 15_400,
            _ => self.definition.sp,
        }
    }

    fn gold_reward(&self) -> u64 {
        if self.definition.id == 1805 && self.data.revised_sky_reward {
            return 960_000;
        }
        if let Some(more) = self.more {
            return more.gold;
        }
        if self.definition.code.starts_with("QNO_SD_") {
            self.data.reward.as_ref().map_or(0, |r| r.gold)
        } else { 0 }
    }

    /// Whether the client would show exactly what the server pays. Its window takes everything from
    /// `RefQuestReward.txt`, so every other quest keeps the question.
    fn pays_as_shown(&self) -> bool {
        let gives_items = self.definition.item_reward.is_some() || self.more.is_some_and(|more| !more.select.is_empty());
        let sp_exp = self.more.map_or(0, |more| more.sp_exp);
        self.more.is_none_or(|more| more.job.is_none())
            && !gives_items
            && self.data.reward.as_ref().is_some_and(|shown| {
                shown.visible && shown.has_basic_reward && !shown.has_item_reward && !shown.has_more && !shown.graded
                    && (shown.gold, shown.exp, shown.sp_exp, shown.sp)
                        == (self.gold_reward(), self.definition.exp, sp_exp, self.skill_points())
            })
    }

    fn can_offer(&self, level: u8) -> bool {
        !self.closed
            && level >= self.data.level
            && more::lamp_range(self.id()).is_none_or(|range| range.contains(&level))
            // Only the two original tutorial hunts can start at the turn-in
            // soldier when the introductory NPC is absent from the world.
            && (self.offer_marker.is_some() || matches!(self.id(), 1128 | 1237))
            && self.objectives.iter().all(|objective| objective.marker.is_some())
            && !self.turn_in_markers.is_empty()
    }

    /// Whether somebody could start the quest on a server with this highest level.
    /// A lamp quest is only for a span of levels.
    fn can_offer_up_to(&self, level_cap: u8) -> bool {
        self.can_offer(more::lamp_range(self.id()).map_or(level_cap, |range| level_cap.min(*range.end())))
    }

    fn count(&self, row: &StoredQuest, index: usize) -> u16 {
        let needed = self.objectives[index].needed;
        if pages::one_is_enough(self.id()) && (index == 1) != pages::waits(row) {
            return 0;
        }
        // Ready rows from the original starter release have no count array.
        if row.state == QuestState::Ready {
            return needed;
        }
        row.objective_counts.get(index).copied().unwrap_or(0).min(needed)
    }

    /// The marker of this quest, for somebody with these other quests.
    fn guidance_in(&self, journal: &QuestJournal, level: u8, today: i32, region: u16) -> Option<Guidance> {
        let row = journal.quests.get(&self.id());
        if self.had_by_account(journal)
            || self.more.is_some() && !row.is_some_and(StoredQuest::active) && !self.open(journal, today)
        {
            return None;
        }
        self.guidance(row, level, region)
    }

    fn guidance(&self, row: Option<&StoredQuest>, level: u8, region: u16) -> Option<Guidance> {
        let offered = !row.is_some_and(StoredQuest::active);
        if self.more.is_some_and(|more| offered && !more.shows_offer(row)) {
            return None;
        }
        let (marker, monster) = match row.map(|row| row.state).filter(|_| !offered || self.more.is_none()) {
            None if self.can_offer(level) => (
                self.offer_marker.or_else(|| {
                    self.turn_in_markers.first().copied().map(|mut marker| {
                        marker.kind = 1;
                        marker
                    })
                })?,
                None,
            ),
            Some(QuestState::Hunting) => {
                // Multi-town collections can use any monster in a level range.
                if self.more.is_some_and(|more| more.unmarked()) { return None; }
                let row = row?;
                let (_, objective) = self.objectives.iter().enumerate().find(|(index, objective)| {
                    self.count(row, *index) < objective.needed && objective.marker.is_some()
                })?;
                (objective.marker?, Some(objective.monster))
            },
            Some(QuestState::Ready) => {
                // One marker per quest. Prefer the nearest outdoor region with
                // an eligible receiver, keeping table order for equal distances.
                let here = silkroad_definitions::Region::new(region);
                let marker = self.turn_in_markers.iter().min_by_key(|point| {
                    let there = silkroad_definitions::Region::new(point.region);
                    let dx = i32::from(here.x()) - i32::from(there.x());
                    let dy = i32::from(here.y()) - i32::from(there.y());
                    dx * dx + dy * dy
                })?;
                (*marker, None)
            },
            _ => return None,
        };
        Some(Guidance { marker, monster })
    }

    fn progress(&self, row: &StoredQuest) -> Option<QuestProgress> {
        let content_status = match row.state {
            QuestState::Hunting if row.objective_counts.iter().any(|&count| count > 0) => 7,
            QuestState::Hunting => 1,
            QuestState::Ready => 8,
            QuestState::Completed => return None,
        };
        // The 1.696 globe uses the ready quest's NPC reference list, even
        // when a separate map marker already carries the coordinates.
        let receivers = (row.state == QuestState::Ready).then(|| {
            let ids = self.more.map_or(std::slice::from_ref(&self.definition.turn_in), |more| more.receivers);
            QuestValues(ids.iter().map(|&id| {
                if id == super::instance::SHINMOO { LEEBAEK } else { id }
            }).collect())
        });
        Some(QuestProgress {
            id: self.id(),
            detail: QuestProgressDetail {
                // How often it was done before.
                count: row.completions.min(u16::MAX.into()) as u16,
                state: 0,
                flags: if receivers.is_some() { 0x58 } else { 0x18 },
                timer: None,
                extra: Some(content_status),
                objectives: Some(QuestObjectives(
                    self.objectives
                        .iter()
                        .enumerate()
                        .map(|(index, objective)| QuestObjective {
                            index: index as u8,
                            // An active objective keeps the globe on its hunting area,
                            // even when the ready quest already lists the receiver.
                            display_progress: u8::from(row.state == QuestState::Hunting),
                            text_key: objective.text_key.to_owned(),
                            values: vec![u32::from(self.count(row, index))],
                        })
                        .collect(),
                )),
                extra_values: receivers,
            },
        })
    }

    fn line(&self, number: u8) -> String {
        if let Some(more) = self.more {
            return more.line(self.data, number);
        }
        format!("SN_TALK_{}_{number:02}", self.data.code)
    }

    fn grant_reward(&self, row: &StoredQuest, level: &mut Leveled, exp: &mut Experienced, sp: &mut SP, cap: u8, on_level: impl FnMut(u8)) {
        let sp_exp = self.more.map_or(0, |more| more.sp_exp);
        apply_gain(level, exp, sp, cap, self.definition.exp, sp_exp.into(), None, on_level);
        sp.gain(self.skill_points() + pages::earned(row));
    }
}

#[derive(Component, Default)]
pub(crate) struct QuestJournal {
    quests: BTreeMap<u32, StoredQuest>,
    /// Quest and number of the completion.
    settled: Vec<(u32, u32)>,
    pub(crate) academy_xp_applied: bool,
    /// The day on which a character of the account last had a quest that counts for the account.
    account_days: BTreeMap<u32, i32>,
    /// Open captures without an item to go on with.
    empty_handed: std::collections::BTreeSet<u32>,
    pub(crate) book: super::collection::Book,
}

impl QuestJournal {
    pub(crate) fn restore(loaded: &mut WorldJoinCharacter, rules: &StarterQuests, cap: u8) -> Self {
        let mut journal = Self {
            quests: loaded.quests.iter().map(|row| (row.id, row.clone())).collect(),
            settled: Vec::new(),
            academy_xp_applied: false,
            account_days: loaded.account_quests.iter().copied().collect(),
            empty_handed: Default::default(),
            book: super::collection::Book::restore(&loaded.collections),
        };
        let mut level = Leveled::new(loaded.level, loaded.max_level);
        let mut experience = Experienced::new(loaded.experience, loaded.skill_experience.into());
        let mut sp = SP::new(loaded.skill_points);
        let mut level_ups = 0;
        for row in &loaded.quests {
            if let Some(quest) = rules.by_id(row.id).filter(|_| row.reward_pending) {
                quest.grant_reward(row, &mut level, &mut experience, &mut sp, cap, |_| level_ups += 1);
                journal.settled.push((row.id, row.completions));
            }
        }
        // Recover a committed graduation if the session ended before its progression save.
        if loaded.academy_xp > 0 && level.current_level() < cap {
            apply_gain(&mut level, &mut experience, &mut sp, cap, loaded.academy_xp, 0, None, |_| level_ups += 1);
            journal.academy_xp_applied = true;
        }
        award_level_ups(loaded, level_ups);
        if level.current_level() > loaded.level && loaded.current_hp > 0 {
            let stats = Stats::new_preallocated(loaded.strength, loaded.intelligence);
            loaded.current_hp = stats.max_health(level.current_level());
            loaded.current_mp = stats.max_mana(level.current_level());
        }
        loaded.level = level.current_level();
        loaded.max_level = level.max_level_reached();
        loaded.experience = experience.experience();
        loaded.skill_experience = experience.sp_experience() as u32;
        loaded.skill_points = sp.current();
        journal
    }

    /// Only delivery missions which require a transport carry quest freight.
    pub(crate) fn job_freight(&self, side: silkroad_protocol::world::JobType) -> u32 {
        self.quests.values().filter(|q| q.active() && !q.overdue() && !q.safe_mode
            && more::find(q.id).and_then(|m| m.job.as_ref()).is_some_and(|j| j.transport && j.modes && j.side == side))
            .map(|q| q.objective_counts.iter().map(|&n| u32::from(n)).sum::<u32>().max(1))
            .sum()
    }

    pub(crate) fn has_lamp_mission(&self) -> bool {
        more::LAMP_IDS.iter().any(|id| self.quests.get(id).is_some_and(|q| q.active()))
    }

    pub(crate) fn state(&self, id: u32) -> Option<QuestState> {
        self.quests.get(&id).map(|quest| quest.state)
    }

    fn done(&self, id: u32) -> bool {
        self.quests.get(&id).is_some_and(|quest| quest.completions > 0)
    }

    #[cfg(test)]
    pub(crate) fn note_for_test(&mut self, quest: StoredQuest) {
        self.quests.insert(quest.id, quest);
    }

    #[cfg(test)]
    pub(crate) fn for_test(quest: StoredQuest) -> Self {
        Self { quests: BTreeMap::from([(quest.id, quest)]), ..Self::default() }
    }

    /// Somebody on a job quest in Safe Mode cannot be attacked for the job.
    pub(crate) fn safe_mode(&self) -> bool {
        self.quests.values().any(|quest| quest.safe_mode && quest.active())
    }

    pub(crate) fn completed(&self) -> Vec<u32> {
        self.quests
            .values()
            .filter(|quest| quest.state == QuestState::Completed)
            .map(|quest| quest.id)
            .collect()
    }

    pub(crate) fn settled_rewards(&self) -> Vec<(u32, u32)> {
        self.settled.clone()
    }
}

/// A reward settled while loading earns the same stat points as a live one.
fn award_level_ups(loaded: &mut WorldJoinCharacter, level_ups: u32) {
    let mut points = StatPoints::new(
        Stats::new_preallocated(loaded.strength, loaded.intelligence),
        loaded.stat_points,
    );
    for _ in 0..level_ups {
        points.apply_level_up();
    }
    loaded.strength = points.stats().strength();
    loaded.intelligence = points.stats().intelligence();
    loaded.stat_points = points.remaining_points();
}

#[derive(Component, Default)]
pub(crate) struct QuestSession {
    /// The outcome of a write is unknown. Nothing continues until the reload.
    reload: bool,
    dialogue: Option<Dialogue>,
    /// The turn-in that was open when the client closed the NPC, and when that was.
    closed: Option<(Dialogue, Duration)>,
    pending: VecDeque<QuestWrite>,
    /// What stored changes lead to. `feats::follow_up` does it.
    follow: Vec<feats::Follow>,
    /// Quests whose part in the Test Arena went wrong since the login.
    failed: Vec<u32>,
    /// Quests whose scene was shown since the login.
    seen: Vec<u32>,
    markers: BTreeMap<u32, QuestMapMarker>,
}

impl QuestSession {
    /// Whether a page of a quest waits for an answer.
    pub(super) fn in_conversation(&self) -> bool {
        self.dialogue.is_some()
    }

    pub(super) fn end_conversation(&mut self) {
        self.dialogue = None;
        self.closed = None;
    }

    /// 704B. The reward window sends it just before its 7515, so the answer comes after the end.
    pub(super) fn close_conversation(&mut self, now: Duration) {
        let turn_in = |page: &DialoguePage| matches!(page, DialoguePage::Confirm { action: QuestTransition::Complete, .. });
        self.closed = self.dialogue.take().filter(|dialogue| turn_in(&dialogue.page)).map(|dialogue| (dialogue, now));
    }

    /// Opens that turn-in again for the answer of the window. As long as `ShopTransition`, and once.
    fn reopen(&mut self, now: Duration) -> bool {
        let closed = self.closed.take().filter(|(_, at)| now.saturating_sub(*at) < Duration::from_millis(350));
        let again = self.dialogue.is_none() && closed.is_some();
        if again {
            self.dialogue = closed.map(|(dialogue, _)| dialogue);
        }
        again
    }

    /// The giver has other words for the next try.
    #[cfg(test)]
    pub(super) fn has_failed(&self, quest: u32) -> bool {
        self.failed.contains(&quest)
    }

    pub(super) fn trial_failed(&mut self, quest: u32) {
        if !self.failed.contains(&quest) {
            self.failed.push(quest);
        }
    }

    /// Whether the scene of this quest is new to the player. It is not any more after this.
    pub(super) fn sees(&mut self, quest: u32) -> bool {
        let new = !self.seen.contains(&quest);
        if new {
            self.seen.push(quest);
        }
        new
    }

    /// A change whose answer the test gives.
    #[cfg(test)]
    pub(super) fn write_for_test(&mut self, quest: u32) -> tokio::sync::oneshot::Sender<Result<QuestWriteResult, CharacterReadError>> {
        let (answer, result) = tokio::sync::oneshot::channel();
        self.pending.push_back(QuestWrite {
            input: QuestInput::Dialogue, quest, result, action: QuestTransition::Exchange, inventory: None,
            payment: None, gain: None, follow: None, used: None, due_at: None,
        });
        answer
    }

    #[cfg(test)]
    pub(super) fn settle_for_test(&mut self) {
        self.pending.clear();
    }

    pub(super) fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(crate) fn reset_projection(&mut self, markers: Vec<QuestMapMarker>) {
        self.dialogue = None;
        self.markers = markers.into_iter().map(|marker| (marker.id, marker)).collect();
    }

    fn project_marker(&mut self, client: &Client, id: u32, next: Option<QuestMapMarker>) {
        if self.markers.get(&id).copied() == next {
            return;
        }
        if let Some(old) = self.markers.remove(&id) {
            remove_marker(client, old);
        }
        if let Some(marker) = next {
            client.send(marker);
            self.markers.insert(id, marker);
        }
    }
}

struct Dialogue {
    npc: Entity,
    page: DialoguePage,
    expires: Duration,
}

#[derive(Debug)]
enum DialoguePage {
    SelectQuest { ids: Vec<u32>, offset: usize },
    Gift { quest: u32, options: Vec<&'static supplier::Gift>, selected: Option<usize> },
    /// The end of a quest that leaves the reward to the player.
    Select { quest: u32, items: Vec<u32> },
    Confirm { quest: u32, action: QuestTransition },
    /// A question whose answers are in `quest_pages.rs`.
    Question { quest: u32 },
    /// Pages with one answer each. The action follows the last one.
    Steps { quest: u32, action: QuestTransition, steps: &'static [feats::Step] },
    /// The client plays a scene. `quest_pages.rs` goes on after it.
    Scene { quest: u32, action: QuestTransition, scene: super::cutscene::Cutscene },
    /// Safe Mode, Danger Mode or no.
    Mode { quest: u32 },
    Message,
}

use silkroad_protocol::quest::{AcceptQuest, AcceptQuestResult, QuestRewardWindow, SelectQuestReward, SelectQuestRewardResult};

#[derive(Clone, Copy, Debug)]
enum QuestInput {
    Staff,
    Dialogue,
    Accept(u32),
    InvalidReward,
    Reward(u32, Option<u32>),
}

impl QuestInput {
    // Window requests can only confirm the server's current NPC offer.
    // An unknown reward list must never be treated as a grant of client item IDs.
    fn matches(self, page: Option<&DialoguePage>) -> bool {
        match (self, page) {
            (Self::Dialogue, _) => true,
            (Self::Reward(id, choice), Some(DialoguePage::Gift { quest, options, selected })) => {
                id == *quest && options.iter().enumerate().any(|(i, gift)| {
                    selected.is_none_or(|n| i == n) && choice.map_or(
                        options.len() == 1, |ref_id| ref_id != 0 && gift.ref_id == ref_id,
                    )
                })
            }
            (Self::Reward(id, Some(choice)), Some(DialoguePage::Select { quest, items })) => {
                id == *quest && items.contains(&choice)
            }
            (Self::Accept(id), Some(DialoguePage::Confirm { quest, action: QuestTransition::Accept })) |
            (Self::Reward(id, None), Some(DialoguePage::Confirm { quest, action: QuestTransition::Complete })) => id == *quest,
            _ => false,
        }
    }

    fn reply(self, client: &Client, success: bool) {
        match self {
            Self::Dialogue | Self::Staff => (),
            Self::Accept(id) => {
                client.send(if success { AcceptQuestResult::Success(id) } else { AcceptQuestResult::Failure(0) });
            }
            Self::Reward(..) | Self::InvalidReward => {
                client.send(if success { SelectQuestRewardResult::Success } else { SelectQuestRewardResult::Failure(2) });
            }
        }
    }
}

#[test]
fn native_quest_confirmation_requires_a_matching_live_offer() {
    let accept = DialoguePage::Confirm { quest: 21, action: QuestTransition::Accept };
    let complete = DialoguePage::Confirm { quest: 21, action: QuestTransition::Complete };
    assert!(QuestInput::Accept(21).matches(Some(&accept)));
    assert!(!QuestInput::Accept(21).matches(None));
    assert!(!QuestInput::Accept(22).matches(Some(&accept)));
    assert!(!QuestInput::Reward(21, None).matches(Some(&accept)));
    assert!(!QuestInput::Reward(21, Some(1)).matches(Some(&complete)));
    assert!(QuestInput::Reward(21, None).matches(Some(&complete)));
}

struct QuestWrite {
    input: QuestInput,
    quest: u32,
    result: Receiver<Result<QuestWriteResult, CharacterReadError>>,
    action: QuestTransition,
    inventory: Option<InventoryPlan>,
    /// Gold to move once the turn-in is stored. The hold stays with the player,
    /// so a disconnect save cannot write the old balance over the new one.
    payment: Option<(QuestGold, BalanceHold)>,
    /// Job experience that is stored with the turn-in.
    gain: Option<QuestJobGain>,
    follow: Option<feats::Follow>,
    /// The clock of a quest that is accepted.
    #[cfg_attr(not(test), allow(dead_code))]
    due_at: Option<i64>,
    /// The answer to the use of an item, which waits for the result.
    used: Option<ItemUseResponse>,
}

#[derive(Message, Clone, Copy)]
pub(crate) struct QuestPickup {
    pub(crate) player: Entity,
    pub(crate) drop: Entity,
    /// The companion and ground object IDs from the pickup order.
    pub(crate) pet: Option<(u32, u32)>,
}

impl QuestPickup {
    fn fail(self, client: &Client, error: InventoryOperationError) {
        if let Some((vehicle, item)) = self.pet {
            let reason = match error {
                InventoryOperationError::LockedByOthers => 0x1812,
                InventoryOperationError::InventoryFull => 0x1807,
                _ => 0x1839,
            };
            client.send(silkroad_protocol::mounts::CompanionResponse::Failure {
                operation: silkroad_protocol::mounts::COMPANION_PICKUP, reason, vehicle, item: Some(item),
            });
        } else {
            client.send(InventoryOperationResult::Failure(error));
        }
    }

    fn finish(self, client: &Client, commands: &mut Commands) {
        commands.entity(self.drop).try_despawn();
        if let Some((vehicle, item)) = self.pet {
            client.send(silkroad_protocol::mounts::CompanionResponse::Success {
                operation: silkroad_protocol::mounts::COMPANION_PICKUP, vehicle, item: Some(item),
            });
        }
    }
}

struct InventoryPlan {
    next: Inventory,
    slots: Vec<QuestInventorySlot>,
    pickup: Option<QuestPickup>,
}

impl InventoryPlan {
    fn new(current: &Inventory, next: Inventory, pickup: Option<QuestPickup>) -> Self {
        let item_data = |item: &Item| (item.reference.ref_id(), item.stack_size());
        let slots = (0..current.size() as u8)
            .filter_map(|slot| {
                let location = current.slot_from_raw(slot).ok()?;
                let before = current.get_item_at(location).map(item_data);
                let after = next.get_item_at(location).map(item_data);
                (before != after).then_some(QuestInventorySlot { slot, before, after })
            })
            .collect();
        Self { next, slots, pickup }
    }

    fn apply(self, inventory: &mut PlayerInventory, client: &Client, used: Option<ItemUseResponse>) {
        let used_slot = match used {
            Some(ItemUseResponse::Success { slot, .. }) => Some(slot),
            _ => None,
        };
        if let Some(answer) = used {
            client.send(answer);
        }
        for change in &self.slots {
            // The answer has told the client about this item already.
            let mut before = change.before;
            if used_slot == Some(change.slot) {
                if change.after.is_none_or(|(id, _)| before.is_some_and(|(old, _)| old == id)) {
                    continue;
                }
                before = None;
            }
            // Fewer of the same item. As a gain the client prints "-1 pieces gained".
            if let (Some((old, before)), Some((new, after))) = (before, change.after) {
                if old == new && after < before {
                    client.send(BagItemUpdate::amount(change.slot, after));
                    continue;
                }
            }
            if before.is_some() && before.map(|(id, _)| id) != change.after.map(|(id, _)| id) {
                client.send(InventoryOperationResult::success_remove_item(change.slot));
            }
            if let Some(item) = self.next.slot_from_raw(change.slot).ok().and_then(|slot| self.next.get_item_at(slot)) {
                client.send(InventoryOperationResult::success_gain_item(
                    change.slot,
                    crate::game::chest::build_item_content_data(item),
                ));
            }
        }
        if self.next.size() > inventory.size() {
            client.send(StorageExpansionUpdate {
                storage_kind: 1,
                new_capacity: self.next.size() as u8,
            });
        }
        inventory.apply_quest_inventory(self.next);
    }
}

fn quest_item(id: u32, amount: u16) -> Option<Item> {
    #[cfg(test)]
    if !WorldData::loaded() {
        return Some(more_quest_tests::stand_in(id, amount));
    }
    let reference = WorldData::items().find_id(id).filter(|item| item.common.service && amount <= item.max_stack_size)?;
    Some(Item { magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, type_data: ItemTypeData::Consumable { amount }, variance: None })
}

pub(crate) fn is_quest_item(item: &Item) -> bool {
    matches!(
        ObjectType::from_type_id(&item.reference.common.type_id),
        Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Quest(_))))
    ) || feats::is_trap(item.reference.ref_id())
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum TurnInFee {
    Free,
    GeneralTokens,
    Gold(u64),
}

impl TurnInFee {
    fn for_quest(id: u32, level: u8, action: QuestTransition) -> Self {
        // SN_TALK_QSP_KT_EXINVENTORY_3_02 and _05 specify a level-dependent
        // price at turn-in. Abandoning or picking up a web must cost nothing.
        if id != 222 || !matches!(action, QuestTransition::Complete) {
            Self::Free
        } else if level <= 70 {
            Self::GeneralTokens
        } else {
            Self::Gold(10_000)
        }
    }
}

// Keep the bonus optional. No free space means the credit carries forward.
// Only So-Ok debits the credit, atomically with exchanging the spare.
fn winter_spare(inventory: &Inventory, plan: InventoryPlan) -> InventoryPlan {
    if plan.next.items().any(|(_, item)| item.reference.ref_id() == 41436) {
        return plan;
    }
    let mut next = plan.next.preview();
    if quest_item(41436, 1).and_then(|item| next.add_item(item)).is_some() {
        InventoryPlan::new(inventory, next, None)
    } else { plan }
}

fn quest_inventory(
    inventory: &Inventory, rule: &StarterQuest, action: QuestTransition, fee: TurnInFee, row: Option<&StoredQuest>,
    prize: Option<u32>,
) -> Option<InventoryPlan> {
    let mut next = inventory.preview();
    let def = rule.definition;
    let visits = rule.more.map_or(&[][..], |more| more.visits);
    let stacks = |id: u32| -> Vec<(MainInventorySlot, u16)> {
        inventory.items().filter(|(_, item)| item.reference.ref_id() == id).map(|(slot, item)| (slot, item.stack_size())).collect()
    };
    // What the quest wants back, with the exact amount. Abandoning takes whatever is there.
    let wanted: Vec<(u32, Option<u16>)> = match action {
        QuestTransition::Accept | QuestTransition::AcceptDelivery => vec![],
        QuestTransition::Visit { done, .. } => {
            rule.more?.visit(done)?.takes.iter().map(|&id| (id, Some(1))).collect()
        },
        QuestTransition::Abandon | QuestTransition::Expire => {
            let mut all = [def.packages, def.collection.as_ref().map_or(&[][..], |c| c.items)].concat();
            all.extend(visits.iter().flat_map(|visit| visit.gives));
            all.into_iter().map(|id| (id, None)).collect()
        },
        QuestTransition::CompletePart => def.collection.as_ref()?.items.iter().enumerate()
            .map(|(index, &id)| Some((id, Some(rule.count(row?, index))))).collect::<Option<_>>()?,
        _ if row.is_some_and(pages::waits) => vec![],
        _ => match (&def.collection, rule.more) {
            (Some(collection), more) => collection.items.iter().zip(&rule.objectives)
                .map(|(&id, objective)| (id, Some(objective.needed)))
                .chain(more.into_iter().flat_map(|more| more.returns).map(|&id| (id, Some(1))))
                .chain(def.packages.iter().map(|&id| (id, Some(1)))).collect(),
            (None, Some(more)) if !visits.is_empty() => more.returns.iter().map(|&id| (id, Some(1))).collect(),
            _ => def.packages.iter().map(|&id| (id, Some(1))).collect(),
        },
    };
    for (id, amount) in wanted {
        let stacks = stacks(id);
        // A winter cleaning credit can leave a spare Dirty Lamp in the bag.
        // Neither completing nor abandoning a later hunt may take that spare.
        if id == 41436 && more::lamp_range(def.id).is_some() {
            if amount.is_some() || row.is_some_and(|q| q.state == QuestState::Ready) {
                let (slot, _) = stacks.first()?;
                next.take_from_slot(*slot, 1).ok()?;
            }
            continue;
        }
        if amount.is_some_and(|amount| stacks.iter().map(|&(_, n)| u32::from(n)).sum::<u32>() != u32::from(amount)) {
            return None;
        }
        for (slot, n) in stacks {
            next.take_from_slot(slot, n).ok()?;
        }
    }
    let given = match action {
        QuestTransition::Accept | QuestTransition::AcceptDelivery => def.packages,
        QuestTransition::Visit { done, .. } => rule.more?.visit(done)?.gives,
        _ => &[],
    };
    for &id in given {
        next.add_item(quest_item(id, 1)?)?;
    }
    if let Some((id, amount)) = pages::handout(def.id).filter(|_| matches!(action, QuestTransition::Visit { .. })) {
        next.add_item(quest_item(id, amount)?)?;
    }
    if let Some(feat) = feats::of(def.id) {
        match action {
            QuestTransition::Accept if feat.equips_at_the_start() => feat.equip(&mut next)?,
            QuestTransition::Complete | QuestTransition::Abandon | QuestTransition::Expire => {
                for (slot, n) in feat.loose_items().flat_map(stacks) {
                    next.take_from_slot(slot, n).ok()?;
                }
            },
            _ => {},
        }
    }
        if matches!(action, QuestTransition::Complete) {
            if pages::has_enough(def.id, inventory) {
                return None;
            }
            if fee == TurnInFee::GeneralTokens {
                let mut remaining = 2;
                let mut stacks: Vec<_> = inventory.items()
                    .filter(|(_, item)| item.reference.ref_id() == 38991)
                    .map(|(slot, item)| (slot, item.stack_size()))
                    .collect();
                stacks.sort_by_key(|(slot, _)| u8::from(*slot));
                for (slot, amount) in stacks {
                    let take = remaining.min(amount);
                    next.take_from_slot(slot, take).ok()?;
                    remaining -= take;
                    if remaining == 0 {
                        break;
                    }
                }
                if remaining != 0 {
                    return None;
                }
            }
            if let Some(slots) = expansion_slots(def.id) {
                next.expand_bag(slots)?;
            }
            if rule.more.is_some_and(|more| !more.select.is_empty()) {
                let prize = prize.filter(|id| rule.more.is_some_and(|more| more.select.iter().any(|item| item.0 == *id)))?;
                next.add_item(supplier::equipment(prize)?)?;
            }
            // The player may have more of these than the quest asks for.
            if let Some((id, mut owed)) = rule.more.and_then(more::More::price) {
                for (slot, n) in stacks(id) {
                    let taken = owed.min(n);
                    if taken > 0 {
                        next.take_from_slot(slot, taken).ok()?;
                    }
                    owed -= taken;
                }
                if owed > 0 {
                    return None;
                }
            }
            let earned = !row.is_some_and(pages::waits);
            for &(id, amount) in def.item_reward.iter().filter(|_| earned).chain(rule.more.map_or(&[][..], |more| more.gifts())) {
                next.add_item(quest_item(id, amount)?)?;
            }
        }
    Some(InventoryPlan::new(inventory,next,None))
}

/// A page of the conversation without an answer.
pub(super) fn show_message(client: &Client, key: String) {
    message(client, key);
}

fn message(client: &Client, key: String) {
    client.send(QuestDialogue {
        kind: 1,
        text_key: key,
        choices: None,
        extra: None,
    });
}

fn close_dialogue(client: &Client) {
    client.send(silkroad_protocol::world::UnTargetEntityResponse::new(true));
}

fn completed_dialogue(client: &Client) {
    message(client, "SN_TALK_COMMON_END".into());
    client.send(QuestNotice {
        text_key: "SN_TALK_COMMON_END".into(),
    });
}

fn choices(client: &Client, key: String, text_keys: Vec<String>) {
    client.send(QuestDialogue {
        kind: 4,
        text_key: key,
        choices: Some(QuestDialogueChoices { text_keys }),
        extra: None,
    });
}

fn confirm(client: &Client, key: String, turn_in: bool) {
    let yes = if turn_in { "SN_TALK_COMMON_REWARD" } else { "SN_TALK_COMMON_ACCEPT" };
    choices(
        client,
        key,
        vec![yes.into(), "SN_TALK_COMMON_DENY".into()],
    );
}

#[derive(QueryData)]
pub(crate) struct QuestPlayer {
    entity: Entity,
    model: &'static GameEntity,
    player: &'static Player,
    client: &'static Client,
    position: &'static Position,
    health: &'static Health,
    level: &'static Leveled,
    target: Option<&'static Target>,
    journal: &'static QuestJournal,
    career: Option<&'static super::jobs::Career>,
    pets: Option<&'static super::companions::PetKeeper>,
    boosters: Option<&'static super::boosters::Boosters>,
}

impl<'a> QuestPlayerItem<'a, '_> {
    pub(super) fn client(&self) -> &'a Client {
        self.client
    }

    pub(super) fn position(&self) -> &'a Position {
        self.position
    }
}

fn valid_npc(player: &QuestPlayerItem<'_, '_>, npc_entity: Entity, npc: &NPC, position: &Position) -> bool {
    player.target.is_some_and(|target| target.entity() == npc_entity) && beside_npc(player, npc, position)
}

fn beside_npc(player: &QuestPlayerItem<'_, '_>, npc: &NPC, position: &Position) -> bool {
    player.player.character.state == SpawningState::Finished
        && !player.health.is_dead()
        && player.position.gap_to(position) < MAX_TARGET_DISTANCE
        && npc.option_mask & (1 << NPC_MENU_BIT_TALK_START) != 0
}

fn quest_page(
    quest: &StarterQuest,
    player: &QuestPlayerItem<'_, '_>,
    npc: u32,
    parties: &Parties,
) -> Option<(Option<QuestTransition>, u8)> {
    if let Some(offer) = supplier::offer(quest.id()) {
        return (offer.vendors.contains(&npc)
            && quest.definition.allowed(player.player.character.race)
            && player.journal.state(quest.id()).is_none()
            && quest.can_offer(player.level.current_level()))
            .then_some((Some(QuestTransition::ClaimGift), 1));
    }
    let id = quest.id();
    let row = player.journal.quests.get(&id).filter(|row| row.active());
    let (at_giver, at_receiver) = (quest.is_giver(npc), quest.is_receiver(npc));
    if let (Some(more), Some(row)) = (quest.more, row) {
        let next = more.next_visit(row);
        if pages::any_order(id) {
            if let Some(visit) = more.visits.iter().find(|visit| visit.npcs.contains(&npc)) {
                let made = row.state != QuestState::Hunting
                    || row.objective_counts.get(visit.done.trailing_zeros() as usize).is_some_and(|&count| count > 0);
                return Some(if made { (None, visit.after) } else {
                    (Some(QuestTransition::Visit { done: visit.done, total: quest.total() }), visit.speech)
                });
            }
        }
        // Somebody on the way that is also the giver or receiver is met as such otherwise.
        if row.state == QuestState::Hunting && more.visits.get(next).is_some_and(|visit| visit.npcs.contains(&npc)) {
            let visit = &more.visits[next];
            return Some((Some(QuestTransition::Visit { done: visit.done, total: quest.total() }), visit.speech));
        }
        if let Some(visit) = more.visits[..next].iter().rev().find(|visit| visit.npcs.contains(&npc)) {
            if !at_giver && !at_receiver {
                return Some((None, visit.after));
            }
        }
    }
    if let Some(hint) = pages::hint(id, npc).filter(|_| row.is_some()) {
        return Some((None, hint));
    }
    if !at_giver && !at_receiver {
        return None;
    }
    if let Some(feat) = feats::of(id).filter(|feat| at_giver && feat.shows_the_way(player.journal)) {
        let &(line, _) = feat.steps(false)?.first()?;
        return Some((Some(QuestTransition::Exchange), line));
    }
    let job = quest.more.and_then(|more| more.job.as_ref());
    let unfit = match job.map(|job| {
        job.fitness(player.player.user.job, player.career, player.pets.is_some_and(super::companions::PetKeeper::leads_transport))
    }) {
        None | Some(more::Fitness::Fit) => None,
        Some(more::Fitness::Unfit(line)) => Some((None, line)),
        Some(more::Fitness::Stranger) => return None,
    };
    match row.map(|row| row.state) {
        None if (at_giver || quest.offer_marker.is_none())
            && quest.open(player.journal, quest_day())
            && quest.definition.unlocked(player.journal)
            && quest.can_offer(player.level.current_level())
            && pages::entitled(id, player.boosters) =>
        {
            let line = quest.more.map_or(1, |more| if player.journal.done(id) { more.lines.again } else { more.lines.offer });
            let shares = parties.formed(player.entity).is_some_and(|(.., settings)| settings & 3 == 3);
            let alone = quest.more.and_then(more::More::party_line).filter(|_| !shares).map(|line| (None, line));
            unfit.or(alone).or(Some((Some(QuestTransition::Accept), line)))
        },
        Some(QuestState::Ready) if at_receiver && quest.in_time() && !quest.had_by_account(player.journal) => {
            unfit.or(Some((Some(QuestTransition::Complete), quest.definition.turn_in_line)))
        },
        Some(QuestState::Ready) => Some((None, row.and_then(pages::ready).or(more::weekend::late(id)).unwrap_or(quest.definition.ready_line))),
        Some(QuestState::Hunting) => {
            let part = job.and_then(|job| job.part).filter(|_| {
                at_receiver && row.is_some_and(|row| row.objective_counts.iter().any(|&count| count > 0))
            });
            if let Some((line, _)) = part {
                return unfit.or(Some((Some(QuestTransition::CompletePart), line)));
            }
            if at_receiver && row.is_some_and(|row| pages::earned(row) > 0) {
                return Some((Some(QuestTransition::CompletePart), quest.definition.turn_in_line));
            }
            if let Some(&(line, _)) = feats::of(id).filter(|_| at_giver).and_then(|feat| feat.steps(false)?.first()) {
                return Some((Some(QuestTransition::Exchange), line));
            }
            if let Some(page) = row.filter(|_| at_giver).and_then(|row| captive::page(row, player.journal)) {
                return Some(page);
            }
            if let Some(line) = row.and_then(pages::progress) {
                return Some((None, line));
            }
            Some((None, quest.more.map_or(if at_giver { 4 } else { 5 }, |more| more.lines.progress)))
        },
        _ => None,
    }
}

/// The first of these pages. The answer below it is a speech of the quest or the plain "OK".
fn show_steps(client: &Client, quest: &StarterQuest, action: QuestTransition, steps: &'static [feats::Step]) -> Option<DialoguePage> {
    let &(line, answer) = steps.first()?;
    let answer = if answer == 0 { "SN_TALK_COMMON_OK".into() } else { quest.line(answer) };
    choices(client, quest.line(line), vec![answer]);
    Some(DialoguePage::Steps { quest: quest.id(), action, steps })
}

fn show_quest(
    quest: &StarterQuest, player: &QuestPlayerItem<'_, '_>, npc: u32, parties: &Parties, session: &QuestSession,
    window: bool,
) -> Option<DialoguePage> {
    let (action, line) = quest_page(quest, player, npc, parties)?;
    let steps = action.and_then(|action| {
        let feat = feats::of(quest.id());
        let steps = match action {
            QuestTransition::Exchange => feat.and_then(|feat| feat.steps(session.failed.contains(&quest.id()))),
            QuestTransition::Complete => feat.map(|feat| feat.pill),
            _ => None,
        };
        let row = player.journal.quests.get(&quest.id());
        [steps.unwrap_or(&[]), captive::steps(quest.id(), action), pages::steps(quest.id(), action, row)]
            .into_iter()
            .map(|steps| if session.seen.contains(&quest.id()) { pages::rest(quest.id(), action, steps) } else { steps })
            .find_map(|steps| show_steps(player.client, quest, action, steps))
    });
    if steps.is_some() {
        return steps;
    }
    if let Some(answers) = pages::question(quest.id()).filter(|_| action == Some(QuestTransition::Accept)) {
        let labels = answers.map(|line| if line == 0 { "SN_TALK_COMMON_DENY".into() } else { quest.line(line) }).collect();
        choices(player.client, quest.line(1), labels);
        return Some(DialoguePage::Question { quest: quest.id() });
    }
    if matches!(action, Some(QuestTransition::ClaimGift)) {
        let options = supplier::offer(quest.id())?.choices(player.model.ref_id);
        if options.is_empty() {
            return None;
        }
        let mut labels: Vec<_> = options.iter().map(|gift| gift.label.to_owned()).collect();
        labels.push("SN_TALK_COMMON_EXIT".into());
        choices(player.client, quest.data.name_key.clone(), labels);
        return Some(DialoguePage::Gift { quest: quest.id(), options, selected: None });
    }
    if matches!(action, Some(QuestTransition::Accept))
        && quest.more.and_then(|more| more.job.as_ref()).is_some_and(|job| job.modes)
    {
        let modes = ["SN_TALK_COMMON_SAFE", "SN_TALK_COMMON_DANGER", "SN_TALK_COMMON_DENY"];
        choices(player.client, quest.line(line), modes.map(String::from).to_vec());
        return Some(DialoguePage::Mode { quest: quest.id() });
    }
    if let Some(more) = quest.more.filter(|more| {
        matches!(action, Some(QuestTransition::Complete)) && !more.select.is_empty()
    }) {
        let (items, mut labels): (Vec<_>, Vec<_>) =
            more.choices(player.player.character.race).into_iter().map(|(id, name)| (id, name.to_owned())).unzip();
        labels.push("SN_TALK_COMMON_EXIT".into());
        choices(player.client, quest.line(line), labels);
        return Some(DialoguePage::Select { quest: quest.id(), items });
    }
    if let Some(action) = action {
        if matches!(action, QuestTransition::Visit { .. }) {
            choices(player.client, quest.line(line), vec!["SN_TALK_COMMON_OK".into()]);
        } else {
            let turn_in = matches!(action, QuestTransition::Complete | QuestTransition::CompletePart);
            let earned = player.journal.quests.get(&quest.id()).map_or(0, pages::earned);
            if window && matches!(action, QuestTransition::Complete) && earned == 0 && quest.pays_as_shown() {
                player.client.send(QuestRewardWindow { quest: quest.id(), unused: 0, text_key: quest.line(line) });
            } else {
                confirm(player.client, quest.line(line), turn_in);
            }
        }
        Some(DialoguePage::Confirm {
            quest: quest.id(),
            action,
        })
    } else {
        message(player.client, quest.line(line));
        Some(DialoguePage::Message)
    }
}

// Both clients resolve these keys in their own Media pack. NpcChat has many
// references to missing _PS lines, so only reference keys present in speech data.
fn npc_lines(code: &str) -> (&'static str, &'static str) {
    static LINES: std::sync::OnceLock<BTreeMap<&str, (&str, &str)>> = std::sync::OnceLock::new();
    LINES.get_or_init(|| {
        include_str!("../../data/npc-dialogue-1696.tsv").lines().filter_map(|row| {
            let (name, text) = row.split_once('\t')?;
            Some((name, text.split_once('\t')?))
        }).collect()
    }).get(code).copied().unwrap_or(("SN_TALK_COMMON_EXIT", "SN_NPC_CH_SMITH_QS"))
}

const PAGE_SIZE: usize = 5;
#[derive(Debug, PartialEq)]
enum PageChoice {
    Quest(u32),
    Page(usize),
    End,
}

fn quest_choices(ids: &[u32], offset: usize) -> Vec<PageChoice> {
    let mut entries: Vec<_> = ids.iter().copied().skip(offset).take(PAGE_SIZE).map(PageChoice::Quest).collect();
    if offset >= PAGE_SIZE {
        entries.push(PageChoice::Page(offset - PAGE_SIZE));
    }
    if offset + PAGE_SIZE < ids.len() {
        entries.push(PageChoice::Page(offset + PAGE_SIZE));
    }
    entries.push(PageChoice::End);
    entries
}

fn quest_list(client: &Client, rules: &StarterQuests, npc_id: u32, ids: Vec<u32>, offset: usize) -> Option<DialoguePage> {
    let (greeting, prompt) = npc_lines(WorldData::character_code(npc_id).unwrap_or_default());
    if ids.is_empty() {
        choices(client, greeting.into(), vec!["SN_TALK_COMMON_EXIT".into()]);
        return Some(DialoguePage::Message);
    }
    let labels = quest_choices(&ids, offset).into_iter().map(|entry| Some(match entry {
        PageChoice::Quest(id) => rules.by_id(id)?.data.name_key.clone(),
        PageChoice::Page(n) if n < offset => "SN_TALK_COMMON_PREVIOUS".into(),
        PageChoice::Page(_) => "SN_TALK_COMMON_NEXT".into(),
        PageChoice::End => "SN_TALK_COMMON_EXIT".into(),
    })).collect::<Option<Vec<_>>>()?;
    choices(client, prompt.into(), labels);
    Some(DialoguePage::SelectQuest { ids, offset })
}

#[test]
fn npc_dialogue_uses_local_keys_and_stable_page_choices() {
    use PageChoice::*;
    assert_eq!(npc_lines("NPC_CH_SMITH"), ("SN_NPC_CH_SMITH_BS", "SN_NPC_CH_SMITH_QS"));
    assert_eq!(npc_lines("NPC_CH_GACHA_OPERATOR").0, "SN_NPC_CH_GACHA_OPERATOR_BS");
    assert_eq!(npc_lines("NPC_BOSS_DUNGEON_PRIEST").0, "SN_BOSS_DUNGEON_ALCHEMIST_BS");
    assert_eq!(npc_lines("NPC_RUSTY_RAT"), ("SN_NPC_RUSTY_RAT_BS", "SN_NPC_RUSTY_RAT_BS"));
    assert_eq!(npc_lines("missing").0, "SN_TALK_COMMON_EXIT");
    let ids = [99, 14, 56, 55, 12, 374];
    assert_eq!(quest_choices(&ids, 0)[5..], [Page(5), End]);
    assert_eq!(quest_choices(&ids, 5), [Quest(374), Page(0), End]);
}

pub(crate) fn open_dialogue(
    mut talks: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    mut players: Query<(QuestPlayer, &mut QuestSession), Without<Recovery>>,
    npcs: Query<(&NPC, &Position, &GameEntity), (Without<super::events::HoldsEvent>, Without<super::treasure_boxes::TreasureBox>)>,
    lookup: Res<EntityLookup>,
    rules: Res<StarterQuests>,
    parties: Res<Parties>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
) {
    for event in talks.read() {
        let Ok((player, mut session)) = players.get_mut(event.player) else {
            continue;
        };
        tracing::info!(
            character_id = player.player.character.id,
            target_unique_id = event.input.unique_id,
            option = event.input.option,
            "Handling NpcTalkRequest for quest"
        );
        session.dialogue = None;
        if event.input.option != NPC_OPTION_TALK_START || !session.pending.is_empty() {
            continue;
        }
        let Some(npc_entity) = lookup.get_entity_for_id(event.input.unique_id) else {
            continue;
        };
        let Ok((npc, position, identity)) = npcs.get(npc_entity) else {
            continue;
        };
        if !valid_npc(&player, npc_entity, npc, position) {
            continue;
        }
        let candidates: Vec<_> = rules
            .for_race(player.player.character.race)
            .filter(|quest| quest_page(quest, &player, identity.ref_id, &parties).is_some())
            .collect();
        let page = match candidates.as_slice() {
            [quest] => show_quest(quest, &player, identity.ref_id, &parties, &session, settings.systems.reward_window),
            _ => quest_list(player.client, &rules, identity.ref_id, candidates.iter().map(|q| q.id()).collect(), 0),
        };
        session.dialogue = page.map(|page| Dialogue {
            npc: npc_entity,
            page,
            expires: time.elapsed() + Duration::from_secs(60),
        });
    }
}

#[derive(SystemParam)]
pub(crate) struct QuestWrites<'w> {
    repository: Res<'w, CharacterPersistenceResource>,
    tasks: Res<'w, TaskCreator>,
    writes: ResMut<'w, ProgressionWrites>,
    vitals: ResMut<'w, VitalWrites>,
    server: Res<'w, ServerId>,
    pool: Res<'w, DbPool>,
}

impl QuestWrites<'_> {
    fn transition(&mut self, player: &Player, quest: u32, action: QuestTransition, terms: QuestTerms) -> QuestWrite {
        let due_at = terms.due_at;
        let work = self.store(player, quest, action, vec![], terms);
        let result = self.writes.enqueue(&self.tasks, player.user.id, work);
        QuestWrite { quest, result, action, inventory: None, payment: None, gain: None, follow: None, used: None, due_at, input: QuestInput::Dialogue }
    }

    /// Lock the bag, and the wallet if gold moves, until the result is applied.
    /// Returns nothing if another transaction is still using the wallet.
    fn transition_inventory(
        &mut self, player: &Player, quest: u32, action: QuestTransition,
        inventory: &mut PlayerInventory, plan: InventoryPlan, payment: Option<(u64, QuestGold)>, terms: QuestTerms,
    ) -> Option<QuestWrite> {
        flush_inventory(&mut self.writes, &self.tasks, &self.pool, player, inventory);
        let slots = plan.slots.clone();
        let (gain, due_at) = (terms.job, terms.due_at);
        let (result, payment) = if let Some((balance, gold)) = payment {
            let paid = match gold {
                QuestGold::Fee(price) => QuestTransition::CompletePaid { balance, price },
                QuestGold::Award(gold) => QuestTransition::CompleteReward { balance, gold },
            };
            let work = self.store(player, quest, paid, slots, terms);
            let (result, hold) = self.writes
                .enqueue_wallet(&mut self.vitals, &self.tasks, player.user.id, player.character.id, work)?
                .into_parts();
            (result, Some((gold, hold)))
        } else {
            let work = self.store(player, quest, action, slots, terms);
            (self.writes.enqueue(&self.tasks, player.user.id, work), None)
        };
        inventory.quest_pending = true;
        Some(QuestWrite { quest, result, action, inventory: Some(plan), payment, gain, follow: None, used: None, due_at, input: QuestInput::Dialogue })
    }

    fn store(
        &self, player: &Player, quest: u32, action: QuestTransition, slots: Vec<QuestInventorySlot>, terms: QuestTerms,
    ) -> impl Future<Output = Result<QuestWriteResult, CharacterReadError>> + Send + 'static {
        let repository = self.repository.clone();
        let owner = CharacterOwner {
            user_id: player.user.id,
            server_id: self.server.0,
        };
        let character = player.character.id;
        async move {
            if matches!(action, QuestTransition::CreditKill { .. }) {
                // The monster is gone, so the player cannot repeat this one.
                return retry_rolled_back(|| {
                    repository.transition_quest_on(owner, character, quest, action, slots.clone(), terms.clone())
                })
                .await;
            }
            repository.transition_quest_on(owner, character, quest, action, slots, terms).await
        }
    }
}

pub(crate) fn select_dialogue(
    mut accepts: MessageReader<PlayerInputEvent<AcceptQuest>>,
    mut rewards: MessageReader<PlayerInputEvent<SelectQuestReward>>,
    mut choices: MessageReader<PlayerInputEvent<QuestDialogueSelection>>,
    mut players: Query<(QuestPlayer, &mut QuestSession, &mut PlayerInventory, &GoldPouch), Without<Recovery>>,
    seasons: Option<Res<super::events::seasonal::Seasonal>>,
    claims: Query<&super::events::claims::Claims>,
    npcs: Query<(&NPC, &Position, &GameEntity)>,
    rules: Res<StarterQuests>,
    parties: Res<Parties>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    progress: Query<crate::persistence::Progress>,
    mut writes: QuestWrites,
) {
    let selections = choices.read().map(|e| (e.player, e.input.selection, QuestInput::Dialogue))
        .chain(accepts.read().map(|e| (e.player, FIRST_CHOICE, QuestInput::Accept(e.input.quest))))
        .chain(rewards.read().map(|e| (e.player, FIRST_CHOICE,
            match e.input.choices.as_slice() {
                [] => QuestInput::Reward(e.input.quest, None),
                [one] => QuestInput::Reward(e.input.quest, Some(*one)),
                _ => QuestInput::InvalidReward,
            })));
    for (entity, selection, input) in selections {
        let Ok((player, mut session, mut inventory, gold)) = players.get_mut(entity) else {
            continue;
        };
        // The window has closed the NPC already.
        let from_window = settings.systems.reward_window && matches!(input, QuestInput::Reward(_, None)) && session.reopen(time.elapsed());
        tracing::info!(
            character_id = player.player.character.id,
            selection, input = ?input,
            dialogue = ?session.dialogue.as_ref().map(|d| &d.page),
            "Received QuestDialogueSelection"
        );
        if !session.pending.is_empty() || !input.matches(session.dialogue.as_ref().map(|d| &d.page)) {
            input.reply(player.client, false);
            continue;
        }
        // Nothing can be answered during a scene.
        let Some(dialogue) = session.dialogue.take_if(|dialogue| !matches!(dialogue.page, DialoguePage::Scene { .. })) else {
            continue;
        };
        let Ok((npc, position, identity)) = npcs.get(dialogue.npc) else {
            input.reply(player.client, false);
            close_dialogue(player.client);
            continue;
        };
        let valid = if from_window { beside_npc(&player, npc, position) } else { valid_npc(&player, dialogue.npc, npc, position) };
        if time.elapsed() >= dialogue.expires || !valid {
            input.reply(player.client, false);
            close_dialogue(player.client);
            continue;
        }
        let page = match dialogue.page {
            DialoguePage::Steps { quest, action, .. } if selection == FIRST_CHOICE && pages::film(quest, action).is_some_and(|film| {
                let shown = settings.systems.scenes && session.sees(quest);
                if shown {
                    let now = time.elapsed();
                    let scene = super::cutscene::Cutscene::play(player.client, film.name, film.seconds, now);
                    let page = DialoguePage::Scene { quest, action, scene };
                    session.dialogue = Some(Dialogue { npc: dialogue.npc, page, expires: Duration::MAX });
                }
                shown
            }) => continue,
            DialoguePage::Steps { quest, action, steps } if selection == FIRST_CHOICE => {
                let next = rules.by_id(quest).and_then(|rule| show_steps(player.client, rule, action, &steps[1..]));
                if next.is_some() {
                    session.dialogue = next.map(|page| Dialogue {
                        npc: dialogue.npc, page, expires: time.elapsed() + Duration::from_secs(60),
                    });
                    continue;
                }
                if action == QuestTransition::Accept {
                    // The offer itself comes after the story.
                    let Some(rule) = rules.by_id(quest) else { continue };
                    confirm(player.client, rule.line(rule.more.map_or(1, |more| more.lines.offer)), false);
                    session.dialogue = Some(Dialogue {
                        npc: dialogue.npc, page: DialoguePage::Confirm { quest, action },
                        expires: time.elapsed() + Duration::from_secs(60),
                    });
                    continue;
                }
                DialoguePage::Confirm { quest, action }
            },
            // There is only one answer.
            DialoguePage::Steps { .. } => DialoguePage::Message,
            page => page,
        };
        let mut prize = None;
        let mut waits = false;
        let (page, selection) = match page {
            DialoguePage::Question { quest } => {
                let accept = DialoguePage::Confirm { quest, action: QuestTransition::Accept };
                let answer = selection.checked_sub(FIRST_CHOICE).and_then(|n| pages::answer(quest, n.into()));
                let still = |rule: &&StarterQuest| {
                    quest_page(rule, &player, identity.ref_id, &parties).is_some_and(|(now, _)| now == Some(QuestTransition::Accept))
                };
                match (answer, rules.by_id(quest).filter(still)) {
                    (Some(pages::Answer::Offer), Some(rule)) => {
                        confirm(player.client, rule.line(rule.more.map_or(1, |more| more.lines.offer)), false);
                        session.dialogue = Some(Dialogue {
                            npc: dialogue.npc, page: accept, expires: time.elapsed() + Duration::from_secs(60),
                        });
                        continue;
                    },
                    (Some(pages::Answer::Leave(line)), Some(rule)) => {
                        message(player.client, rule.line(line));
                        session.dialogue = Some(Dialogue {
                            npc: dialogue.npc, page: DialoguePage::Message, expires: time.elapsed() + Duration::from_secs(60),
                        });
                        continue;
                    },
                    (Some(pages::Answer::Accept), _) => (accept, FIRST_CHOICE),
                    (Some(pages::Answer::Wait), _) => {
                        waits = true;
                        (accept, FIRST_CHOICE)
                    },
                    (Some(pages::Answer::Refuse), _) => (accept, SECOND_CHOICE),
                    _ => (DialoguePage::Message, selection),
                }
            },
            page => (page, selection),
        };
        let (page, selection) = match page {
            DialoguePage::Select { quest, items } => {
                prize = match input {
                    QuestInput::Reward(_, item) => item,
                    _ => selection.checked_sub(FIRST_CHOICE).and_then(|n| items.get(usize::from(n)).copied()),
                };
                let answer = if prize.is_some() { FIRST_CHOICE } else { SECOND_CHOICE };
                (DialoguePage::Confirm { quest, action: QuestTransition::Complete }, answer)
            },
            page => (page, selection),
        };
        match page {
            DialoguePage::SelectQuest { ids, offset } => {
                let selected = selection.checked_sub(FIRST_CHOICE)
                    .and_then(|i| quest_choices(&ids, offset).into_iter().nth(i.into()));
                let page = match selected {
                    Some(PageChoice::Quest(id)) => rules.by_id(id).and_then(|quest| show_quest(quest, &player, identity.ref_id, &parties, &session, settings.systems.reward_window)),
                    Some(PageChoice::Page(page)) => quest_list(player.client, &rules, identity.ref_id, ids, page),
                    _ => None,
                };
                if page.is_none() {
                    close_dialogue(player.client);
                }
                session.dialogue = page.map(|page| Dialogue {
                    npc: dialogue.npc,
                    page,
                    expires: time.elapsed() + Duration::from_secs(60),
                });
            },
            DialoguePage::Gift { quest, options, selected } => {
                let Some(rule) = rules.by_id(quest) else { input.reply(player.client, false); continue };
                if inventory.busy() || quest_page(rule, &player, identity.ref_id, &parties).is_none() {
                    input.reply(player.client, false);
                    close_dialogue(player.client);
                    continue;
                }
                let index = match input {
                    QuestInput::Reward(_, Some(item)) => options.iter().position(|g| g.ref_id == item),
                    QuestInput::Reward(_, None) if options.len() == 1 => Some(0),
                    QuestInput::Dialogue if selected.is_none() => selection.checked_sub(FIRST_CHOICE).map(usize::from),
                    QuestInput::Dialogue if selection == FIRST_CHOICE => selected,
                    _ => None,
                };
                let Some((index, gift)) = index.and_then(|n| options.get(n).map(|&g| (n, g))) else {
                    input.reply(player.client, false);
                    close_dialogue(player.client);
                    continue;
                };
                if selected.is_none() && matches!(input, QuestInput::Dialogue) {
                    let label = if gift.ref_id == 0 { rule.data.name_key.clone() } else { gift.label.into() };
                    confirm(player.client, label, true);
                    session.dialogue = Some(Dialogue {
                        npc: dialogue.npc,
                        page: DialoguePage::Gift { quest, options, selected: Some(index) },
                        expires: time.elapsed() + Duration::from_secs(60),
                    });
                    continue;
                }
                let Some(plan) = supplier::plan(&inventory, gift) else {
                    input.reply(player.client, false);
                    message(player.client, rule.line(4));
                    session.dialogue = Some(Dialogue { page: DialoguePage::Message, ..dialogue });
                    continue;
                };
                let Some(write) = writes.transition_inventory(player.player, quest, QuestTransition::ClaimGift,
                    &mut inventory, plan, None, QuestTerms::default())
                else {
                    input.reply(player.client, false);
                    continue;
                };
                // ClaimGift delivers the same final message as a normal turn-in.
                // Keep only its dismiss action, never the one-time reward choice.
                session.dialogue = Some(Dialogue {
                    npc: dialogue.npc,
                    page: DialoguePage::Message,
                    expires: time.elapsed() + Duration::from_secs(60),
                });
                session.pending.push_back(QuestWrite { input, ..write });
            },
            page @ (DialoguePage::Confirm { .. } | DialoguePage::Mode { .. }) => {
                // The mode is one more choice than a plain confirmation has.
                let (quest, action, modes) = match page {
                    DialoguePage::Confirm { quest, action } => (quest, action, false),
                    DialoguePage::Mode { quest } => (quest, QuestTransition::Accept, true),
                    _ => continue,
                };
                let safe_mode = modes && selection == FIRST_CHOICE;
                let selection = match selection {
                    SECOND_CHOICE if modes => FIRST_CHOICE,
                    THIRD_CHOICE if modes => SECOND_CHOICE,
                    other => other,
                };
                let Some(rule) = rules.by_id(quest) else { input.reply(player.client, false); continue };
                let is_deny = selection == SECOND_CHOICE;
                let is_confirm = selection == FIRST_CHOICE;
                if is_deny {
                    if matches!(action, QuestTransition::Accept) {
                        message(player.client, rule.line(rule.more.map_or(3, |more| more.lines.refused)));
                        session.dialogue = Some(Dialogue {
                            npc: dialogue.npc,
                            page: DialoguePage::Message,
                            expires: time.elapsed() + Duration::from_secs(60),
                        });
                    } else {
                        close_dialogue(player.client);
                    }
                    continue;
                }
                if is_confirm
                    && quest_page(rule, &player, identity.ref_id, &parties).is_some_and(|(now, _)| now == Some(action))
                {
                    if matches!(action, QuestTransition::Exchange | QuestTransition::Supply) {
                        let captive = captive::has_spares(quest);
                        let refused = if captive {
                            captive::asked(rule, player.player, &mut session, &mut inventory, &mut writes)
                        } else {
                            feats::asked(rule, &player, &mut session, &mut inventory, &mut writes)
                        };
                        match refused {
                            Some(line) => {
                                message(player.client, rule.line(line));
                                session.dialogue = Some(Dialogue {
                                    npc: dialogue.npc,
                                    page: DialoguePage::Message,
                                    expires: time.elapsed() + Duration::from_secs(60),
                                });
                            },
                            // The next page follows when the change is stored.
                            None if matches!(session.pending.back().and_then(|write| write.follow), Some(feats::Follow::Say(..))) => {
                                session.dialogue = Some(Dialogue {
                                    npc: dialogue.npc,
                                    page: DialoguePage::Message,
                                    expires: time.elapsed() + Duration::from_secs(60),
                                });
                            },
                            None => close_dialogue(player.client),
                        }
                        continue;
                    }
                    let action=if matches!(action,QuestTransition::Accept) && rule.delivery(){QuestTransition::AcceptDelivery}else{action};
                    let row = player.journal.quests.get(&quest);
                    let turn_in = matches!(action, QuestTransition::Complete | QuestTransition::CompletePart);
                    let gain = rule.more.and_then(|more| more.job.as_ref()).zip(row).zip(player.career).filter(|_| turn_in)
                        .and_then(|((job, row), career)| {
                            let pay = job.pay(row, matches!(action, QuestTransition::CompletePart));
                            super::jobs::for_quest(career, pay, player.level.current_level())
                        });
                    let mut terms = rule.terms(row, safe_mode, gain);
                    if matches!(action, QuestTransition::Accept) {
                        terms.due_at = pages::due(quest, waits);
                    }
                    if (turn_in || pages::pays_by_count(quest)) && row.is_some_and(|row| row.completions > 0) {
                        // The last reward has to be settled before the next one is stored.
                        if let Ok(progress) = progress.get(entity) {
                            let QuestWrites { repository, tasks, writes, .. } = &mut writes;
                            crate::persistence::save_progression(writes, tasks, repository, player.player, progress);
                        }
                    }
                    let write = if rule.moves_items(action)
                        || (matches!(action, QuestTransition::Complete) && (rule.gold_reward() > 0 || expansion_slots(quest).is_some()))
                    {
                        if inventory.busy() {
                            input.reply(player.client, false);
                            continue;
                        }
                        let fee = TurnInFee::for_quest(quest, player.level.current_level(), action);
                        let payment = match fee {
                            TurnInFee::Gold(price) if price > gold.amount() => {
                                input.reply(player.client, false);
                                message(player.client, rule.line(5));
                                continue;
                            }
                            TurnInFee::Gold(price) => Some((gold.amount(), QuestGold::Fee(price))),
                            TurnInFee::Free if matches!(action,QuestTransition::Complete) && rule.gold_reward()>0 =>
                                Some((gold.amount(), QuestGold::Award(rule.gold_reward()))),
                            _ => None,
                        };
                        let Some(plan) = quest_inventory(&inventory, rule, action, fee, row, prize) else {
                            input.reply(player.client, false);
                            let visit = match action {
                                QuestTransition::Visit { done, .. } => rule.more.and_then(|more| more.visit(done)),
                                _ => None,
                            };
                            let no_reward = pages::no_reward(quest, &inventory).filter(|_| turn_in);
                            let line = if let Some(visit) = visit { visit.full }
                                else if let Some(line) = no_reward { line }
                                else if let Some(more) = rule.more {
                                    let paid = more.price().is_none_or(|(item, n)| more::held(&inventory, item) >= n.into());
                                    if paid { more.lines.full } else { more.lines.progress }
                                }
                                else if fee == TurnInFee::GeneralTokens { 5 }
                                else if matches!(action, QuestTransition::AcceptDelivery) { 4 }
                                else { rule.definition.turn_in_line + 1 };
                            message(player.client, rule.line(line));
                            session.dialogue = Some(Dialogue {
                                npc: dialogue.npc,
                                page: DialoguePage::Message,
                                expires: time.elapsed() + Duration::from_secs(60),
                            });
                            continue;
                        };
                        let plan = if matches!(action, QuestTransition::Complete)
                            && more::lamp_range(quest).is_some()
                            && seasons.as_ref().zip(claims.get(entity).ok()).is_some_and(|(s, c)| {
                                s.has_cleaning_credit(player.player.character.id as u32, c)
                            })
                        {
                            winter_spare(&inventory, plan)
                        } else { plan };
                        let Some(write) = writes.transition_inventory(
                            player.player, quest, action, &mut inventory, plan, payment, terms,
                        ) else {
                            input.reply(player.client, false);
                            continue;
                        };
                        write
                    } else {
                        writes.transition(player.player, quest, action, terms)
                    };
                    session.pending.push_back(QuestWrite { input, ..write });
                    session.dialogue = (!from_window).then(|| Dialogue {
                        npc: dialogue.npc,
                        page: DialoguePage::Message,
                        expires: time.elapsed() + Duration::from_secs(60),
                    });
                } else {
                    input.reply(player.client, false);
                    close_dialogue(player.client);
                }
            },
            DialoguePage::Message | DialoguePage::Steps { .. } | DialoguePage::Scene { .. } | DialoguePage::Select { .. } | DialoguePage::Question { .. } => {
                close_dialogue(player.client);
            },
        }
    }
}

pub(crate) fn abandon(
    mut requests: MessageReader<PlayerInputEvent<AbandonQuest>>,
    mut players: Query<(QuestPlayer, &mut QuestSession, &mut PlayerInventory), Without<Recovery>>,
    rules: Res<StarterQuests>,
    mut writes: QuestWrites,
) {
    for request in requests.read() {
        let Ok((player, mut session, mut inventory)) = players.get_mut(request.player) else {
            continue;
        };
        let id = request.input.id;
        tracing::info!(
            character_id = player.player.character.id,
            quest = id,
            state = ?player.journal.state(id),
            "Received AbandonQuest request"
        );
        if player.player.character.state != SpawningState::Finished
            || player.health.is_dead()
            || inventory.busy()
            || rules.by_id(id).is_none()
            || !matches!(player.journal.state(id), Some(QuestState::Hunting | QuestState::Ready))
            || session
                .pending
                .iter()
                .any(|pending| pending.quest == id && !matches!(pending.action, QuestTransition::CreditKill { .. }))
        {
            tracing::warn!(
                character_id = player.player.character.id,
                quest = id,
                state = ?player.journal.state(id),
                "Rejecting AbandonQuest request"
            );
            player.client.send(AbandonQuestResult::Failure(ABANDON_NOT_ALLOWED));
            continue;
        }
        session.dialogue = None;
        let write = if let Some(rule) = rules.by_id(id).filter(|rule| rule.moves_items(QuestTransition::Abandon)) {
            let Some(plan) = quest_inventory(&inventory,rule,QuestTransition::Abandon,TurnInFee::Free,player.journal.quests.get(&id),None) else {
                player.client.send(AbandonQuestResult::Failure(ABANDON_NOT_ALLOWED));
                continue;
            };
            let Some(write) =
                writes.transition_inventory(player.player, id, QuestTransition::Abandon, &mut inventory, plan, None, QuestTerms::default())
            else {
                player.client.send(AbandonQuestResult::Failure(ABANDON_NOT_ALLOWED));
                continue;
            };
            write
        } else {
            writes.transition(player.player, id, QuestTransition::Abandon, QuestTerms::default())
        };
        session.pending.push_back(write);
    }
}

pub(crate) fn pickup(
    mut pickups: MessageReader<QuestPickup>,
    mut players: Query<(&Player, &Client, &GameEntity, &Health, &QuestJournal, &mut QuestSession, &mut PlayerInventory), Without<Recovery>>,
    mut drops: Query<&mut Drop>,
    rules: Res<StarterQuests>,
    mut writes: QuestWrites,
) {
    for event in pickups.read() {
        let Ok((player, client, actor, health, journal, mut session, mut inventory)) = players.get_mut(event.player) else { continue };
        let Some((mut drop, id, rule)) = drops.get_mut(event.drop).ok().and_then(|drop| {
            let id = drop.quest_id?;
            let rule = rules.by_id(id).filter(|rule| rule.definition.allowed(player.character.race))?;
            Some((drop, id, rule))
        }) else {
            event.fail(client, InventoryOperationError::CannotBePicked);
            continue;
        };
        if !drop.owned_by(actor, player.character.id) {
            event.fail(client, InventoryOperationError::LockedByOthers);
            continue;
        }
        if drop.claimed || health.is_dead() || player.character.state != SpawningState::Finished
            || inventory.busy() || !session.pending.is_empty()
            || journal.state(id) != Some(QuestState::Hunting)
        {
            event.fail(client, InventoryOperationError::CannotBePicked);
            continue;
        }
        let item = drop.item.reference.ref_id();
        let index = rule.definition.collection.as_ref().and_then(|c| c.items.iter().position(|&wanted| wanted == item))
            .filter(|&index| rule.count(&journal.quests[&id], index) < rule.objectives[index].needed);
        let action = index.map(|index| (QuestTransition::Collect { index: index as u8, needed: rule.objectives[index].needed, total: rule.total() }, None))
            .or_else(|| feats::pick_up(id, item, &inventory));
        let Some((action, follow)) = action else {
            event.fail(client, InventoryOperationError::CannotBePicked);
            continue;
        };
        let mut next: Inventory = inventory.preview();
        if next.add_item(drop.item).is_none() {
            event.fail(client, InventoryOperationError::InventoryFull);
            continue;
        }
        let plan = InventoryPlan::new(&inventory, next, Some(*event));
        let Some(write) = writes.transition_inventory(
            player, id, action, &mut inventory, plan, None, QuestTerms::default(),
        ) else {
            event.fail(client, InventoryOperationError::CannotBePicked);
            continue;
        };
        drop.claimed = true;
        session.pending.push_back(QuestWrite { follow, ..write });
    }
}

/// The last member of a party that got an item of a quest, by party, quest and
/// objective.
type QuestTurns = std::collections::HashMap<(u32, u32, usize), Entity>;

/// All nearby members share hunt credit. Only parties sharing both experience
/// and items get a rotation ID for quest collections.
fn hunting_party(parties: &Parties, killer: Entity, near: impl Fn(Entity) -> bool) -> (Option<u32>, Vec<Entity>) {
    let Some((id, members, settings)) = parties.formed(killer) else { return (None, vec![killer]) };
    let rotation = (settings & 3 == 3).then_some(id);
    (rotation, members.iter().copied().filter(|&member| member == killer || near(member)).collect())
}

/// The first one after the last recipient who still needs the item.
fn next_in_turn(members: &[Entity], needy: &[Entity], last: Option<Entity>) -> Option<Entity> {
    let start = last.and_then(|last| members.iter().position(|&member| member == last)).map_or(0, |index| index + 1);
    members.iter().cycle().skip(start).take(members.len()).copied().find(|member| needy.contains(member))
}

pub(crate) fn credit_kills(
    config: Option<Res<crate::config::GameConfig>>,
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<(&GameEntity, &Position, &Monster)>,
    mut players: Query<
        (&Player, &GameEntity, &QuestJournal, &mut QuestSession, &Position, &Health, Option<&super::boosters::Boosters>),
        Without<Recovery>,
    >,
    rules: Res<StarterQuests>,
    parties: Res<Parties>,
    mut bags: Query<&mut PlayerInventory>,
    mut turns: Local<QuestTurns>,
    mut writes: QuestWrites,
    mut drops: MessageWriter<SpawnDrop>,
) {
    for death in deaths.read() {
        let Some(killer) = death.killer else { continue };
        let Ok((identity, position, monster)) = monsters.get(death.died.0) else {
            continue;
        };
        let Ok((_, actor, _, _, stands, ..)) = players.get(killer.0) else {
            continue;
        };
        if *actor != killer.1 || *identity != death.died.1 {
            continue;
        }
        let (party, nearby) = hunting_party(&parties, killer.0, |member| {
            players.get(member).is_ok_and(|(player, _, _, _, place, health, _)| {
                player.character.state == SpawningState::Finished && !health.is_dead() && in_range(stands, place)
            })
        });
        for quest in &rules.0 {
            let credits = quest.credited_by(identity.ref_id);
            if credits.is_empty() || !pages::counts(quest.id(), monster.rarity) {
                continue;
            }
            let id = quest.id();
            let hunts = |member: &Entity| {
                players.get(*member).is_ok_and(|(player, _, journal, session, _, _, boosters)| {
                    quest.definition.allowed(player.character.race)
                        && pages::drops_for(id, boosters)
                        && journal.quests.get(&id).is_some_and(|row| row.state == QuestState::Hunting && !pages::waits(row))
                        && !session
                            .pending
                            .iter()
                            .any(|pending| pending.quest == id && matches!(pending.action, QuestTransition::Abandon | QuestTransition::Expire))
                })
            };
            let members = if quest.definition.collection.is_some() && party.is_none() {
                std::slice::from_ref(&killer.0)
            } else {
                nearby.as_slice()
            };
            let hunters: Vec<Entity> = members.iter().copied().filter(hunts).collect();
            if hunters.is_empty() {
                continue;
            }
            for (index, chance) in credits {
                let needed = quest.objectives[index].needed;
                if let Some(collection) = &quest.definition.collection {
                    let needs = |member: &Entity| {
                        players.get(*member).is_ok_and(|(_, _, journal, ..)| {
                            journal.quests.get(&id).is_some_and(|row| quest.count(row, index) < needed)
                        })
                    };
                    let needy: Vec<Entity> = hunters.iter().copied().filter(needs).collect();
                    let chance = pages::collection_chance(
                        config.as_ref().is_some_and(|cfg| cfg.loot.community_quest_rates),
                        id, identity.ref_id, collection.items[index], chance,
                    );
                    if needy.is_empty() || rand::rng().random_range(0..100) >= chance {
                        continue;
                    }
                    let last = party.and_then(|party| turns.get(&(party, id, index)).copied());
                    let Some(owner) = next_in_turn(members, &needy, last) else { continue };
                    let Ok((_, owner_object, ..)) = players.get(owner) else { continue };
                    if let Some(item) = quest_item(collection.items[index], 1) {
                        if more::lamp_range(id).is_some() {
                            // The lamp and quest objective must commit together, even on disconnect.
                            let Ok((player, _, _, mut session, ..)) = players.get_mut(owner) else { continue };
                            let Ok(mut bag) = bags.get_mut(owner) else { continue };
                            if bag.busy() || session.pending.iter().any(|w| w.quest == id) { continue; }
                            let mut next: Inventory = bag.preview();
                            if next.add_item(item).is_none() { continue; }
                            let plan = InventoryPlan::new(&bag, next, None);
                            let action = QuestTransition::Collect { index: 0, needed: 1, total: 1 };
                            if let Some(write) = writes.transition_inventory(player, id, action, &mut bag, plan, None, QuestTerms::default()) {
                                session.pending.push_back(write);
                                if let Some(party) = party { turns.insert((party, id, index), owner); }
                            }
                            continue;
                        }
                        let place = position.position().to_local();
                        tracing::info!(quest = id, item = collection.items[index], owner = owner_object.unique_id, %place, "A monster leaves a quest item");
                        drops.write(SpawnDrop {
                            shared_party: None,
                            item,
                            origin: *position,
                            fallback_y: position.position().y,
                            owner: Some(EntityReference(owner, *owner_object)),
                            quest_id: Some(id),
                            trader: None,
                        });
                        if let Some(party) = party {
                            turns.retain(|(party, ..), _| parties.active_loot_party(*party));
                            turns.insert((party, id, index), owner);
                        }
                    }
                    continue;
                }
                for &hunter in &hunters {
                    let Ok((player, _, journal, mut session, ..)) = players.get_mut(hunter) else { continue };
                    let Some(row) = journal.quests.get(&id) else { continue };
                    if row.overdue() {
                        continue;
                    }
                    let queued = session.pending.iter().filter(|pending| pending.quest == id
                        && matches!(pending.action, QuestTransition::CreditKill { index: other, .. } if usize::from(other) == index)).count();
                    if usize::from(quest.count(row, index)) + queued >= usize::from(needed) {
                        continue;
                    }
                    session.pending.push_back(writes.transition(
                        player,
                        id,
                        QuestTransition::CreditKill { index: index as u8, needed, total: quest.total() },
                        QuestTerms::default(),
                    ));
                }
            }
        }
    }
}

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct QuestProjection {
    entity: Entity,
    identity: &'static GameEntity,
    client: &'static Client,
    player: &'static Player,
    position: &'static Position,
    recovery: Option<&'static Recovery>,
    journal: &'static mut QuestJournal,
    inventory: &'static mut PlayerInventory,
    gold: &'static mut GoldPouch,
    session: &'static mut QuestSession,
    level: &'static mut Leveled,
    exp: &'static mut Experienced,
    sp: &'static mut SP,
    career: Option<&'static mut super::jobs::Career>,
}

pub(crate) fn apply_writes(
    mut players: Query<QuestProjection>,
    rules: Res<StarterQuests>,
    config: Res<GameConfig>,
    mut level_ups: MessageWriter<LevelUpEvent>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
    mut drops: Query<(Entity, &mut Drop)>,
    mut commands: Commands,
) {
    for mut player in &mut players {
        if player.recovery.is_some() || player.player.character.state != SpawningState::Finished {
            continue;
        }
        while !player.session.reload {
            let Some(pending) = player.session.pending.front_mut() else { break };
            let (id, action, result) = (pending.quest, pending.action, pending.result.try_recv());
            if matches!(result, Err(TryRecvError::Empty)) {
                break;
            }
            if matches!(result, Ok(Ok(QuestWriteResult::Uncertain))) {
                // Keep the bag and wallet locked through the final save, then
                // let the player load whatever the database really has.
                tracing::warn!(
                    character_id = player.player.character.id, quest = id,
                    "Quest commit was not acknowledged. Reload required.",
                );
                player.session.reload = true;
                disconnect.write(ClientDisconnectedEvent(player.entity));
                break;
            }
            let input = pending.input;
            let inventory = pending.inventory.take();
            let payment = pending.payment.take();
            let gain = pending.gain;
            let (follow, used) = (pending.follow, pending.used);
            player.session.pending.pop_front();
            if inventory.is_some() {
                player.inventory.quest_pending = false;
            }
            let Some(quest) = rules.by_id(id) else { continue };
            let previous = player.journal.quests.get(&id);
            let old_state = previous.map(|row| row.state);
            let today = quest_day();
            let old_guide = quest.guidance_in(&player.journal, player.level.current_level(), today, player.position.position().region().id());
            let committed = matches!(&result, Ok(Ok(QuestWriteResult::Saved(row))) if
                previous != Some(row) && matches!((action, row.state),
                    (QuestTransition::Accept | QuestTransition::AcceptDelivery, QuestState::Hunting | QuestState::Ready)
                    | (QuestTransition::Complete | QuestTransition::CompletePart | QuestTransition::ClaimGift, QuestState::Completed)));
            if matches!(input, QuestInput::Staff) {
                let applied = committed || matches!(&result, Ok(Ok(QuestWriteResult::Abandoned(_))))
                    || (action == QuestTransition::ResetHunt && matches!(&result, Ok(Ok(QuestWriteResult::Saved(_)))));
                let outcome = if applied { "saved" } else { "unchanged" };
                player.client.send(silkroad_protocol::gm::GmResponse::success_message(format!("Quest #{id} {outcome}.")));
            }
            input.reply(player.client, committed);
            let message_key = match result {
                Ok(Ok(QuestWriteResult::Abandoned(left))) => {
                    player.journal.quests.remove(&id);
                    if let Some(row) = left {
                        player.journal.quests.insert(id, row);
                    }
                    if matches!(action, QuestTransition::Expire) {
                        player.session.follow.extend(follow);
                    } else {
                        player.client.send(AbandonQuestResult::Success(id));
                    }
                    player.client.send(QuestProgressUpdate::Remove(id));
                    if let Some(plan) = inventory {
                        plan.apply(&mut player.inventory, player.client, None);
                    }
                    clear_collection_drops(&mut drops, &mut commands, player.identity, player.player.character.id, id);
                    None
                },
                Ok(Ok(QuestWriteResult::Saved(row))) => {
                    if matches!(action, QuestTransition::Exchange | QuestTransition::Supply) {
                        player.journal.quests.insert(id, row);
                        if let Some(plan) = inventory {
                            if let Some(pickup) = plan.pickup {
                                pickup.finish(player.client, &mut commands);
                            }
                            plan.apply(&mut player.inventory, player.client, used);
                        }
                        player.session.follow.extend(follow);
                        continue;
                    }
                    if previous == Some(&row) {
                        continue;
                    }
                    let state = row.state;
                    if let Some((change, _hold)) = payment {
                        match change {
                            QuestGold::Fee(price) => player.gold.spend(price),
                            QuestGold::Award(gold) => player.gold.gain(gold),
                        }
                    }
                    if let Some(plan) = inventory {
                        if let Some(pickup) = plan.pickup {
                            pickup.finish(player.client, &mut commands);
                        }
                        plan.apply(&mut player.inventory, player.client, used);
                    }
                    player.session.follow.extend(follow);
                    let level = feats::level_of(id);
                    if state == QuestState::Completed && level > 0 {
                        player.session.follow.push(feats::Follow::Rank(level));
                    }
                    if state != QuestState::Hunting && quest.definition.collection.is_some() {
                        clear_collection_drops(&mut drops, &mut commands, player.identity, player.player.character.id, id);
                    }
                    if let (Some(gain), Some(career)) = (gain, player.career.as_mut()) {
                        player.client.send(career.grown(super::jobs::Gain { before: gain.before, after: gain.after }));
                    }
                    let reward = (id, row.completions);
                    if row.reward_pending && !player.journal.settled.contains(&reward) {
                        let target = EntityReference(player.entity, *player.identity);
                        quest.grant_reward(
                            &row,
                            &mut player.level,
                            &mut player.exp,
                            &mut player.sp,
                            config.max_level,
                            |level| {
                                level_ups.write(LevelUpEvent { target, level });
                            },
                        );
                        // Only one completion of a quest can wait to be stored as settled.
                        player.journal.settled.retain(|&(other, _)| other != id);
                        player.journal.settled.push(reward);
                    }
                    let points = super::egypt_temple::points_of(id).filter(|_| state == QuestState::Completed);
                    if let Some(points) = points {
                        player.client.send(silkroad_protocol::world::CharacterPointsUpdate::TemplePoints { amount: points.amount });
                    }
                    match quest.progress(&row) {
                        Some(progress) if old_state.is_none_or(|old| old == QuestState::Completed) => player.client.send(QuestProgressUpdate::Add(progress)),
                        Some(progress) => player.client.send(QuestProgressUpdate::Update(progress)),
                        None => player.client.send(QuestProgressUpdate::Complete(id)),
                    }
                    let danger = quest.more.and_then(|more| more.job.as_ref())
                        .filter(|job| job.modes && !row.safe_mode).map(|job| job.danger);
                    let (accepted, ready) = (pages::accepted(&row), pages::ready(&row));
                    player.journal.quests.insert(id, row);
                    match (action, state) {
                        (QuestTransition::Accept, QuestState::Hunting) | (QuestTransition::AcceptDelivery,QuestState::Ready) => {
                            Some(quest.line(danger.or(accepted).unwrap_or(quest.more.map_or(2, |more| more.lines.accepted))))
                        },
                        (QuestTransition::Visit { done, .. }, _) => {
                            let visit = quest.more.and_then(|more| more.visit(done));
                            let notice = visit.and_then(|visit| visit.notice)
                                .or((state == QuestState::Ready).then_some(quest.definition.ready_line));
                            if let Some(line) = notice {
                                player.client.send(QuestNotice { text_key: quest.line(line) });
                            }
                            // Some say everything on the first page.
                            let more = visit.filter(|visit| visit.given != visit.speech);
                            if more.is_none() {
                                close_dialogue(player.client);
                            }
                            more.map(|visit| quest.line(visit.given))
                        },
                        (QuestTransition::CreditKill { .. } | QuestTransition::Collect { .. } | QuestTransition::Waited { .. }, QuestState::Ready) => {
                            Some(quest.line(ready.unwrap_or(quest.definition.ready_line)))
                        },
                        (QuestTransition::Complete | QuestTransition::CompletePart | QuestTransition::ClaimGift, QuestState::Completed) => Some("SN_TALK_COMMON_END".into()),
                        _ => None,
                    }
                },
                other => {
                    tracing::warn!(
                        ?other,
                        character_id = player.player.character.id,
                        quest = id,
                        "Quest transition could not be loaded"
                    );
                    if let Some(pickup) = inventory.and_then(|plan| plan.pickup) {
                        if let Ok((_, mut ground)) = drops.get_mut(pickup.drop) {
                            ground.claimed = false;
                        }
                        pickup.fail(player.client, InventoryOperationError::CannotBePicked);
                    }
                    if used.is_some() {
                        player.client.send(ItemUseResponse::Failure { error_code: 0x181e });
                    }
                    if matches!(action, QuestTransition::Abandon) {
                        player.client.send(AbandonQuestResult::Failure(ABANDON_NOT_ALLOWED));
                    }
                    if let Some(line) = more::weekend::late(id).filter(|_| matches!(action, QuestTransition::Complete)) {
                        message(player.client, quest.line(line));
                    }
                    continue;
                },
            };
            let new_guide = quest.guidance_in(&player.journal, player.level.current_level(), today, player.position.position().region().id());
            if old_guide != new_guide && !player.position.position().region().is_dungeon() {
                player
                    .session
                    .project_marker(player.client, id, new_guide.map(|guide| guide.marker));
            }
            if let Some(key) = message_key.filter(|_| !matches!(input, QuestInput::Staff)) {
                if key == "SN_TALK_COMMON_END" {
                    // Nobody talks to the NPC any more after the reward window.
                    if matches!(input, QuestInput::Reward(..)) && !player.session.in_conversation() {
                        player.client.send(QuestNotice { text_key: key });
                    } else {
                        completed_dialogue(player.client);
                    }
                } else if matches!(action, QuestTransition::CreditKill { .. } | QuestTransition::Collect { .. } | QuestTransition::Waited { .. }) {
                    player.client.send(QuestNotice { text_key: key });
                } else {
                    message(player.client, key);
                }
            }
        }
    }
}

fn clear_collection_drops(
    drops: &mut Query<(Entity, &mut Drop)>,
    commands: &mut Commands,
    owner: &GameEntity,
    character: u32,
    id: u32,
) {
    for (entity, mut drop) in drops {
        if drop.owned_by(owner, character) && drop.quest_id == Some(id) && !drop.claimed {
            drop.claimed = true;
            commands.entity(entity).try_despawn();
        }
    }
}

pub(crate) fn refresh_hunt_guidance(
    mut players: Query<
        (
            &Player,
            &Client,
            &Position,
            &Visibility,
            &Leveled,
            &QuestJournal,
            &mut QuestSession,
        ),
        Without<Recovery>,
    >,
    monsters: Query<(&Health, &Position, &GameEntity), With<Monster>>,
    rules: Res<StarterQuests>,
) {
    let today = quest_day();
    for (player, client, position, visibility, level, journal, mut session) in &mut players {
        if player.character.state != SpawningState::Finished || position.position().region().is_dungeon() {
            continue;
        }
        for quest in rules.for_race(player.character.race) {
            let id = quest.id();
            if !quest.definition.unlocked(journal){continue;}
            let marker = quest
                .guidance_in(journal, level.current_level(), today, position.position().region().id())
                .map(|guide| {
                    let Some(monster_ref) = guide.monster else {
                        return guide.marker;
                    };
                    let previous = session.markers.get(&id).and_then(|marker| marker.npc_uid);
                    let candidate = visibility
                        .entities_in_radius
                        .iter()
                        .filter_map(|reference| {
                            let matches = if more::lamp_range(id).is_some() {
                                !quest.credited_by(reference.1.ref_id).is_empty()
                            } else { quest.definition.collection.as_ref().filter(|c|c.items.len()==1).map_or(
                                reference.1.ref_id == monster_ref,
                                |collection| collection.sources.iter().any(|&(source, _)| source == reference.1.ref_id),
                            ) || quest.more.is_some_and(|more| more.also.iter().any(|&(id, index)| {
                                id == reference.1.ref_id
                                    && quest.definition.monsters.get(usize::from(index)).is_some_and(|hunted| hunted.0 == monster_ref)
                            }))
                            };
                            if !matches {
                                return None;
                            }
                            let (health, target, identity) = monsters.get(reference.0).ok()?;
                            (*identity == reference.1 && !health.is_dead())
                                .then_some((identity.unique_id, position.distance_to(target)))
                        })
                        .min_by(|a, b| {
                            (Some(a.0) != previous)
                                .cmp(&(Some(b.0) != previous))
                                .then_with(|| a.1.total_cmp(&b.1))
                                .then_with(|| a.0.cmp(&b.0))
                        });
                    with_link(guide.marker, candidate.map(|(uid, _)| uid))
                });
            session.project_marker(client, id, marker);
        }
    }
}
