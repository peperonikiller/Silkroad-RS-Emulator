use crate::community::GuildInformation;
use crate::inventory::{BagContent, CharacterSpawnEquipmentItem, CharacterSpawnItemData};
use crate::movement::{EntityMovementState, Position};
use crate::skill::{HotbarItem, MasteryData, SkillData};
use crate::stall::StallSign;
use crate::wire_entity::{WireEntityCatalog, WireEntityKind};
use crate::world::{EntityState, InteractOptions, JobType, PlayerKillState, PvpCape};
use chrono::{DateTime, Datelike, TimeZone, Timelike, Utc};
use silkroad_definitions::rarity::EntityRarity;
use silkroad_definitions::type_id::{
    ObjectConsumable, ObjectEntity, ObjectItem, ObjectNonPlayer, ObjectNpc, ObjectType,
};
use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Eq, PartialEq, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum GroupSpawnType {
    #[silkroad(value = 1)]
    Spawn,
    #[silkroad(value = 2)]
    Despawn,
}

#[derive(Copy, Clone, Serialize, ByteSize, Deserialize, Debug)]
pub enum DroppedItemSource {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 5)]
    Monster,
    #[silkroad(value = 6)]
    Player,
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x34A5)]
pub struct CharacterSpawnStart;

#[derive(Clone, Serialize, ByteSize, Deserialize, Copy, Debug)]
pub struct ServiceEndTime {
    day: u8,
    year: u8,
    month: u8,
    hour: u8,
    minute: u8,
}

impl<T: TimeZone> From<DateTime<T>> for ServiceEndTime {
    fn from(value: DateTime<T>) -> Self {
        ServiceEndTime {
            day: value.day() as u8,
            year: (value.year() - 2000) as u8,
            month: value.month0() as u8,
            hour: value.hour() as u8,
            minute: value.minute() as u8,
        }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct CollectionBookTheme {
    pub index: u32,
    pub start: PackedSilkroadTime,
    pub pages: u32,
}

/// Read by 00A114E0 for the own character only, right after its name.
#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct JobInformation {
    /// The alias. The client shows it up to the first `@`.
    pub job_name: String,
    /// Class and its tier (00A13970, 00A13B30). Zero shows no class.
    pub job_class: u8,
    pub job_tier: u8,
    pub job_type: JobType,
    pub job_level: u8,
    pub job_exp: u64,
    /// Promotion level (009FA0A0).
    pub job_rank: u8,
}

impl JobInformation {
    pub fn empty() -> Self {
        Self {
            job_name: String::new(),
            job_class: 0,
            job_tier: 0,
            job_type: JobType::None,
            job_level: 0,
            job_exp: 0,
            job_rank: 0,
        }
    }
}

/// Packs a UTC timestamp into the exact `u32` bit layout decoded by `sro_client.exe v1.696`
/// (`0x00DD870E..0x00DD8756`):
/// - bits `0..=5`: `year - 2000` (client adds `100` for `tm_year`)
/// - bits `6..=9`: 1-based `month` (`1..=12`; client subtracts `1` for `tm_mon`)
/// - bits `10..=14`: 1-based `day` (`1..=31`; client writes directly to `tm_mday`)
/// - bits `15..=19`: `hour` (`0..=23`)
/// - bits `20..=25`: `minute` (`0..=59`)
/// - bits `26..=31`: `second` (`0..=59`)
pub fn pack_client_server_time(now: DateTime<Utc>) -> u32 {
    let year = (now.year() - 2000).clamp(0, 63) as u32;
    let month = now.month() & 0x0f;
    let day = now.day() & 0x1f;
    let hour = now.hour() & 0x1f;
    let minute = now.minute() & 0x3f;
    let second = now.second() & 0x3f;
    year | (month << 6) | (day << 10) | (hour << 15) | (minute << 20) | (second << 26)
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x3013)]
#[silkroad(
    after_serialize = "track_character_spawn",
    after_deserialize = "track_character_spawn"
)]
pub struct CharacterSpawn {
    pub time: u32,
    pub ref_id: u32,
    pub scale: u8,
    pub level: u8,
    pub max_level: u8,
    pub exp: u64,
    pub sp_exp: u32,
    pub gold: u64,
    pub sp: u32,
    pub stat_points: u16,
    pub berserk_points: u8,
    pub unknown_1: u32,
    pub hp: u32,
    pub mp: u32,
    pub beginner: bool,
    pub player_kills_today: u8,
    pub player_kills_total: u16,
    pub player_kills_penalty: u32,
    pub berserk_level: u8,
    pub free_pvp: u8,
    pub fortress_war_mark: u8,
    #[cfg(feature = "v657")]
    pub service_end: ServiceEndTime,
    #[cfg(feature = "v594")]
    pub service_end: ExpandedSilkroadTime,
    #[cfg(feature = "v594")]
    pub user_type: u8,
    pub server_max_level: u8,
    pub unknown_2_1: u8,
    pub unknown_2_2: u8,
    pub inventory: BagContent,
    pub avatar_items: BagContent,
    #[cfg(feature = "v594")]
    pub job_bag: BagContent,
    pub specialty_bag: BagContent,
    #[cfg(feature = "v657")]
    pub job_bag: BagContent,
    #[cfg(feature = "v657")]
    pub unknown_5: u8,
    #[cfg(feature = "v594")]
    pub unknown_5: u16,
    #[silkroad(list_type = "break")]
    pub masteries: Vec<MasteryData>,
    pub unknown_6: u8,
    #[silkroad(list_type = "break")]
    pub skills: Vec<SkillData>,
    #[silkroad(size = 2)]
    pub completed_quests: Vec<u32>,
    pub active_quests: Vec<ActiveQuestData>,
    #[cfg(feature = "v657")]
    pub quest_markers: Vec<crate::quest::QuestMapMarker>,
    #[cfg(not(feature = "v657"))]
    pub unknown_8: u8,
    #[silkroad(size = 4)]
    pub collection_book: Vec<CollectionBookTheme>,
    pub unique_id: u32,
    pub position: Position,
    pub movement: EntityMovementState,
    pub entity_state: EntityState,
    pub character_name: String,
    pub job_information: JobInformation,
    pub pvp_state: u8,
    /// The character arrives on a vehicle, whose world ID follows below.
    pub transport_flag: bool,
    pub unknown_8a6: u8,
    #[silkroad(when = "transport_flag")]
    pub transport: Option<u32>,
    /// Another `u32` would follow a value other than zero.
    pub event_mark: u8,
    /// A visual item. Another `u32` would follow a value other than zero.
    pub visual_change: u32,
    /// The own team in the battle arena, 0xFF for none. The client compares it
    /// with `unknown_8fa` of other players (00A0D860).
    pub unknown_8fa: u8,
    /// The same for "Capture the Flag". It counts before the battle arena.
    pub unknown_17: u8,
    pub unknown_18: u64,
    pub jid: u32,
    pub gm: bool,
    pub unknown_19: u32,
    pub hotkeys: Vec<HotbarItem>,
    /// Names the character blocks (0x00DD82D0, 0x00DDCF90 and 0x00DD9840).
    pub blocked_mail: Vec<String>,
    pub blocked_whispers: Vec<String>,
    pub blocked_party_matching: Vec<String>,
    pub unknown_20: u32,
    pub unknown_21: u32,
    /// Alchemy tier byte read at `0x00DD8926` and stored at `[this + 0xB20]` (`0x00925730`).
    /// `0x00903C30` returns it to gate Craft category `10` (`UIIT_STT_HIGH_ALCHEMY` at `0x00EF16FE`
    /// and `0x00EED2F8`, `MK_RC_RUIN_ELEMENT_UPPER` at `0x00EED4AE`), dismantling UI text
    /// (`0x00E16894`, `0x00E220B4`, `0x00E246E7`) when `>= 3`, and degree `> 15` checks when `!= 0`.
    pub unknown_22: u8,
    pub unknown_23: u8,
    /// Active Attendance Event milestones (`sro_client.exe v1.696 @ 0x00DD8BEF -> 0x006D7A70`).
    /// When `time` (server clock) falls within `[start_date..=end_date]` of an active entry,
    /// the client automatically enables the Attendance HUD icon (`0xA9`) and populates `0xAA`.
    #[silkroad(size = 1)]
    pub attendance_events: Vec<AttendanceEventEntry>,
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
pub struct AttendanceEventEntry {
    pub id: u32,
    pub required_days: u32,
    pub active: u8,
    pub kind: u8,
    pub start_date: String,
    pub end_date: String,
    pub name_key: String,
    pub icon_path: String,
}

fn track_character_spawn(packet: &CharacterSpawn, ctx: &SerdeContext) -> Result<(), SerializationError> {
    WireEntityCatalog::for_context(ctx).record_spawn(packet.unique_id, packet.ref_id, wire_entity_kind(packet.ref_id));
    Ok(())
}

impl CharacterSpawn {
    #[allow(clippy::useless_conversion)]
    pub fn new(
        time: u32,
        ref_id: u32,
        scale: u8,
        level: u8,
        max_level: u8,
        exp: u64,
        sp_exp: u32,
        gold: u64,
        sp: u32,
        stat_points: u16,
        berserk_points: u8,
        hp: u32,
        mp: u32,
        beginner: bool,
        player_kills_today: u8,
        player_kills_total: u16,
        player_kills_penalty: u32,
        berserk_level: u8,
        free_pvp: u8,
        fortress_war_mark: u8,
        service_end: DateTime<Utc>,
        _user_type: u8,
        server_max_level: u8,
        inventory: BagContent,
        avatar_items: BagContent,
        masteries: Vec<MasteryData>,
        skills: Vec<SkillData>,
        completed_quests: Vec<u32>,
        active_quests: Vec<ActiveQuestData>,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        character_name: String,
        job_information: JobInformation,
        pvp_state: u8,
        transport: Option<u32>,
        unknown_8fa: u8,
        jid: u32,
        gm: bool,
        hotkeys: Vec<HotbarItem>,
    ) -> Self {
        CharacterSpawn {
            time,
            ref_id,
            scale,
            level,
            max_level,
            exp,
            sp_exp,
            gold,
            sp,
            stat_points,
            berserk_points,
            unknown_1: 0,
            hp,
            mp,
            beginner,
            player_kills_today,
            player_kills_total,
            player_kills_penalty,
            berserk_level,
            free_pvp,
            fortress_war_mark,
            service_end: service_end.try_into().expect("Should be able to expand date time"),
            #[cfg(feature = "v594")]
            user_type: _user_type,
            server_max_level,
            unknown_2_1: 0x07,
            unknown_2_2: 0x01,
            inventory,
            avatar_items,
            specialty_bag: BagContent::empty(),
            job_bag: BagContent::new(0xb, Vec::new()),
            unknown_5: 0,
            unknown_6: 1,
            masteries,
            skills,
            completed_quests,
            active_quests,
            #[cfg(feature = "v657")]
            quest_markers: Vec::new(),
            #[cfg(not(feature = "v657"))]
            unknown_8: 0,
            collection_book: Vec::new(),
            unique_id,
            position,
            movement,
            entity_state,
            character_name,
            job_information,
            pvp_state,
            transport_flag: transport.is_some(),
            unknown_8a6: 0,
            transport,
            event_mark: 0,
            visual_change: 0,
            unknown_8fa,
            unknown_17: 0xFF,
            unknown_18: 0x8000d7,
            jid,
            gm,
            unknown_19: HotbarItem::wire_size(&hotkeys),
            hotkeys,
            blocked_mail: Vec::new(),
            blocked_whispers: Vec::new(),
            blocked_party_matching: Vec::new(),
            unknown_20: 0x0001_0001,
            unknown_21: 2,
            unknown_22: 3,
            unknown_23: 0x9f,
            attendance_events: Vec::new(),
        }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x34A6)]
pub struct CharacterSpawnEnd;

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x3016)]
#[silkroad(after_serialize = "track_entity_despawn", after_deserialize = "track_entity_despawn")]
pub struct EntityDespawn {
    pub entity_id: u32,
}

fn track_entity_despawn(packet: &EntityDespawn, ctx: &SerdeContext) -> Result<(), SerializationError> {
    WireEntityCatalog::for_context(ctx).retire(packet.entity_id);
    Ok(())
}

impl EntityDespawn {
    pub fn new(entity_id: u32) -> Self {
        EntityDespawn { entity_id }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x3015)]
#[silkroad(after_serialize = "track_entity_spawn", after_deserialize = "track_entity_spawn")]
pub struct EntitySpawn {
    pub data: EntityTypeSpawnData,
}

fn track_entity_spawn(packet: &EntitySpawn, ctx: &SerdeContext) -> Result<(), SerializationError> {
    let (unique_id, ref_id) = packet.data.wire_identity();
    WireEntityCatalog::for_context(ctx).record_spawn(unique_id, ref_id, wire_entity_kind(ref_id));
    Ok(())
}

impl EntitySpawn {
    pub fn new(mut spawn_data: EntityTypeSpawnData) -> Self {
        if let EntityTypeSpawnData::Structure { spawn_event, .. }
            | EntityTypeSpawnData::GuardianStone { spawn_event, .. }
            | EntityTypeSpawnData::Captive { spawn_event, .. }
            | EntityTypeSpawnData::GuildSoldier { spawn_event, .. }
            | EntityTypeSpawnData::Escort { spawn_event, .. }
            | EntityTypeSpawnData::Guard { spawn_event, .. } =
            &mut spawn_data
        {
            *spawn_event = Some(0);
        }
        EntitySpawn { data: spawn_data }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x3017)]
#[silkroad(
    after_serialize = "spawn_start_serialize",
    after_deserialize = "spawn_start_deserialize"
)]
pub struct GroupEntitySpawnStart {
    pub kind: GroupSpawnType,
    pub amount: u16,
    pub unknown_1: u32,
    pub unknown_2: u16,
}

fn spawn_start_serialize(spawn: &GroupEntitySpawnStart, ctx: &SerdeContext) -> Result<(), SerializationError> {
    ctx.set(GroupEntitySpawnCount(spawn.amount as usize));
    ctx.set(match spawn.kind {
        GroupSpawnType::Spawn => GroupEntityType::Spawn,
        GroupSpawnType::Despawn => GroupEntityType::Despawn,
    });
    Ok(())
}

fn spawn_start_deserialize(spawn: &GroupEntitySpawnStart, ctx: &SerdeContext) -> Result<(), SerializationError> {
    ctx.set(GroupEntitySpawnCount(spawn.amount as usize));
    ctx.set(match spawn.kind {
        GroupSpawnType::Spawn => GroupEntityType::Spawn,
        GroupSpawnType::Despawn => GroupEntityType::Despawn,
    });
    Ok(())
}

impl GroupEntitySpawnStart {
    pub fn new(kind: GroupSpawnType, amount: u16) -> Self {
        GroupEntitySpawnStart {
            kind,
            amount,
            unknown_1: 0,
            unknown_2: 0,
        }
    }
}

#[derive(Copy, Clone, Default)]
pub struct GroupEntitySpawnCount(pub usize);

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum GroupEntityType {
    Spawn,
    Despawn,
}

impl From<GroupSpawnType> for GroupEntityType {
    fn from(value: GroupSpawnType) -> Self {
        match value {
            GroupSpawnType::Spawn => GroupEntityType::Spawn,
            GroupSpawnType::Despawn => GroupEntityType::Despawn,
        }
    }
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x3019)]
#[silkroad(
    after_serialize = "track_group_entity_data",
    after_deserialize = "track_group_entity_data"
)]
pub struct GroupEntitySpawnData {
    #[silkroad(
        list_type = "calculated",
        calculate = "ctx.get::<GroupEntitySpawnCount>().unwrap_or_default().0"
    )]
    pub content: Vec<GroupSpawnDataContent>,
}

fn track_group_entity_data(packet: &GroupEntitySpawnData, ctx: &SerdeContext) -> Result<(), SerializationError> {
    let catalog = WireEntityCatalog::for_context(ctx);
    for content in &packet.content {
        match content {
            GroupSpawnDataContent::Spawn { data } => {
                let (unique_id, ref_id) = data.wire_identity();
                catalog.record_spawn(unique_id, ref_id, wire_entity_kind(ref_id));
            },
            GroupSpawnDataContent::Despawn { id } => catalog.retire(*id),
        }
    }
    Ok(())
}

impl GroupEntitySpawnData {
    pub fn new(content: Vec<GroupSpawnDataContent>) -> Self {
        GroupEntitySpawnData { content }
    }
}

/// Takes out the entries that 3019 cannot carry, with their unique and reference IDs. One of
/// them would lose the whole message. A reference that nobody registered stays in.
pub fn take_unwritable(content: &mut Vec<GroupSpawnDataContent>) -> Vec<(u32, u32)> {
    let context = SerdeContext::default();
    context.set(GroupEntityType::Spawn);
    let mut bytes = bytes::BytesMut::new();
    let mut taken = Vec::new();
    content.retain(|entry| {
        let GroupSpawnDataContent::Spawn { data } = entry else { return true };
        let (unique_id, ref_id) = data.wire_identity();
        let known = REF_ID_TO_OBJ.get().is_some_and(|objects| objects.contains_key(&ref_id));
        bytes.clear();
        let fits = !known || data.write_to(&mut bytes, &context).is_ok();
        if !fits {
            taken.push((unique_id, ref_id));
        }
        fits
    });
    taken
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x3018)]
#[silkroad(after_serialize = "spawn_end_serialize", after_deserialize = "spawn_end_deserialize")]
pub struct GroupEntitySpawnEnd;

fn spawn_end_serialize(_packet: &GroupEntitySpawnEnd, ctx: &SerdeContext) -> Result<(), SerializationError> {
    ctx.unset::<GroupEntitySpawnCount>();
    ctx.unset::<GroupEntityType>();
    Ok(())
}

fn spawn_end_deserialize(_packet: &GroupEntitySpawnEnd, ctx: &SerdeContext) -> Result<(), SerializationError> {
    ctx.unset::<GroupEntitySpawnCount>();
    ctx.unset::<GroupEntityType>();
    Ok(())
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
#[silkroad(size = 0)]
pub enum GroupSpawnDataContent {
    #[silkroad(when = "ctx.get::<GroupEntityType>().filter(|t| *t == GroupEntityType::Despawn).is_some()")]
    Despawn { id: u32 },
    #[silkroad(when = "ctx.get::<GroupEntityType>().filter(|t| *t == GroupEntityType::Spawn).is_some()")]
    Spawn { data: EntityTypeSpawnData },
}

impl GroupSpawnDataContent {
    pub fn despawn(id: u32) -> Self {
        GroupSpawnDataContent::Despawn { id }
    }

    pub fn spawn(mut spawn_data: EntityTypeSpawnData) -> Self {
        if let EntityTypeSpawnData::Structure { spawn_event, .. }
            | EntityTypeSpawnData::GuardianStone { spawn_event, .. }
            | EntityTypeSpawnData::Captive { spawn_event, .. }
            | EntityTypeSpawnData::GuildSoldier { spawn_event, .. }
            | EntityTypeSpawnData::Escort { spawn_event, .. }
            | EntityTypeSpawnData::Guard { spawn_event, .. } =
            &mut spawn_data
        {
            *spawn_event = None;
        }
        GroupSpawnDataContent::Spawn { data: spawn_data }
    }
}

#[cfg(feature = "v657")]
pub use crate::quest::QuestProgress as ActiveQuestData;

#[cfg(not(feature = "v657"))]
#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct ActiveQuestData {
    pub id: u32,
    pub repeat_count: u8,
    pub unknown_1: u8,
    pub unknown_2: u16,
    pub kind: u8,
    pub status: u8,
    pub objectives: Vec<ActiveQuestObjectData>,
}

#[cfg(not(feature = "v657"))]
impl ActiveQuestData {
    pub fn new(id: u32, repeat_count: u8, kind: u8, status: u8, objectives: Vec<ActiveQuestObjectData>) -> Self {
        ActiveQuestData {
            id,
            repeat_count,
            unknown_1: 1,
            unknown_2: 0,
            kind,
            status,
            objectives,
        }
    }
}

#[cfg(not(feature = "v657"))]
#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct ActiveQuestObjectData {
    pub index: u8,
    pub incomplete: bool,
    pub name: String,
    pub tasks: Vec<u32>,
    pub task_ids: Vec<u32>,
}

#[cfg(not(feature = "v657"))]
impl ActiveQuestObjectData {
    pub fn new(index: u8, incomplete: bool, name: String, tasks: Vec<u32>, task_ids: Vec<u32>) -> Self {
        ActiveQuestObjectData {
            index,
            incomplete,
            name,
            tasks,
            task_ids,
        }
    }
}

static REF_ID_TO_OBJ: OnceLock<HashMap<u32, ObjectType>> = OnceLock::new();
static TELEPORT_GATES: OnceLock<HashMap<u32, bool>> = OnceLock::new();

pub fn register_ref_id(map: HashMap<u32, ObjectType>) {
    let _ = REF_ID_TO_OBJ.set(map);
}

pub fn register_teleport_gate_refs(gates: HashMap<u32, bool>) {
    let _ = TELEPORT_GATES.set(gates);
}

/// INS_QUEST_TELEPORT, the gate that a Dimension Hole makes.
pub const HOLE_GATE_BUILDING: u32 = 19076;

fn is_hole_gate_ref(id: u32) -> bool {
    id == HOLE_GATE_BUILDING
}

fn is_teleport_gate_ref(id: u32) -> bool {
    TELEPORT_GATES.get().is_some_and(|gates| gates.contains_key(&id))
}

fn wire_entity_kind(ref_id: u32) -> WireEntityKind {
    if is_hole_gate_ref(ref_id) {
        return WireEntityKind::TeleportGate { has_tax: false };
    }
    if let Some(&has_tax) = TELEPORT_GATES.get().and_then(|gates| gates.get(&ref_id)) {
        return WireEntityKind::TeleportGate { has_tax };
    }
    wire_object_kind(REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&ref_id)))
}

pub(crate) fn wire_object_kind(object: Option<&ObjectType>) -> WireEntityKind {
    match object {
        Some(ObjectType::Entity(ObjectEntity::Player)) => WireEntityKind::Player,
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::Monster(_)))) => WireEntityKind::Monster,
        // 00D35640 makes a CICNPC of all of them, also of gate pulleys and
        // dungeon stones. `B045` is therefore the same.
        #[cfg(feature = "v657")]
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::NPC(_)))) => WireEntityKind::StandardNpc,
        #[cfg(not(feature = "v657"))]
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::NPC(_)))) => WireEntityKind::Npc,
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::HumanDefenseTower))) => WireEntityKind::GuardianStone,
        _ => WireEntityKind::Other,
    }
}

fn is_item_ref(id: u32) -> bool {
    let found_ref = REF_ID_TO_OBJ.get().expect("Should have been set").get(&id);
    found_ref
        .map(|obj| matches!(obj, ObjectType::Item(ObjectItem::Consumable(_) | ObjectItem::Summon(_))))
        .unwrap_or(false)
}

fn is_gold_ref(id: u32) -> bool {
    let found_ref = REF_ID_TO_OBJ.get().expect("Should have been set").get(&id);
    found_ref
        .map(|obj| {
            matches!(
                obj,
                ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Currency(
                    silkroad_definitions::type_id::ObjectConsumableCurrency::Gold,
                )))
            )
        })
        .unwrap_or(false)
}

/// Every scroll that keeps a companion (006E7F90): attack, pickup, fellow and
/// transport.
pub(crate) fn is_pet_scroll_ref(id: u32) -> bool {
    use silkroad_definitions::type_id::ObjectSummon;
    cfg!(feature = "v657")
        && matches!(
            REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
            Some(ObjectType::Item(ObjectItem::Summon(ObjectSummon::Scroll(_))))
        )
}

/// A Death Essence (type 3.2.2) names its monster.
pub(crate) fn is_essence_ref(id: u32) -> bool {
    use silkroad_definitions::type_id::ObjectSummon;
    cfg!(feature = "v657")
        && matches!(
            REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
            Some(ObjectType::Item(ObjectItem::Summon(ObjectSummon::Transfer)))
        )
}

/// Only result coupons (3.3.14.2) carry a prize. Entry cards do not.
#[cfg(feature = "v657")]
pub(crate) fn is_magic_pop_result(id: u32) -> bool {
    use silkroad_definitions::type_id::{ObjectConsumable, ObjectConsumableMagicPop};
    matches!(
        REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
        Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::MagicPop(
            ObjectConsumableMagicPop::Result
        ))))
    )
}

/// Trade goods (type 3.3.8) carry the name of their owner after the count.
pub(crate) fn is_trade_goods_ref(id: u32) -> bool {
    use silkroad_definitions::type_id::ObjectConsumable;
    cfg!(feature = "v657")
        && matches!(
            REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
            Some(ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Trade(_))))
        )
}

/// Items on the ground that carry the name of an owner before the world ID:
/// trade goods (3.3.8, 0075C1F0) and quest items (3.3.9, 00AF3960).
pub(crate) fn is_named_drop_ref(id: u32) -> bool {
    use silkroad_definitions::type_id::TypeId;
    is_trade_goods_ref(id)
        || (cfg!(feature = "v657")
            && REF_ID_TO_OBJ
                .get()
                .and_then(|objects| objects.get(&id))
                .is_some_and(|object| matches!(object.type_id(), TypeId(3, 3, 9, _))))
}

/// Outfits that put their wearer into job mode (00A0D2B0): 1 for a hunter,
/// 2 for a thief. Trader outfits and free PvP capes do not.
pub fn job_outfit(type_id: &silkroad_definitions::type_id::TypeId) -> Option<JobType> {
    match type_id {
        silkroad_definitions::type_id::TypeId(3, 1, 7, 3 | 7) => Some(JobType::Hunter),
        silkroad_definitions::type_id::TypeId(3, 1, 7, 2) => Some(JobType::Thief),
        _ => None,
    }
}

pub(crate) fn is_job_outfit_ref(id: u32) -> bool {
    use silkroad_definitions::type_id::{ObjectEquippable, ObjectFlagType};
    matches!(
        REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
        Some(ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Flag(
            ObjectFlagType::OldHunter | ObjectFlagType::OldThief | ObjectFlagType::NewHunter
        ))))
    )
}

pub(crate) fn is_equipment_ref(id: u32) -> bool {
    matches!(
        REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
        Some(ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Trade(_)))
    )
}

pub(crate) fn is_character_ref(id: u32) -> bool {
    let found_ref = REF_ID_TO_OBJ.get().expect("Should have been set").get(&id);
    found_ref
        .map(|obj| matches!(obj, ObjectType::Entity(ObjectEntity::Player)))
        .unwrap_or(false)
}

// 1.696 monster reader 009E89B2 consumes one extra appearance selector
// for job hunters and thieves. Without it the next group entry loses its tag.
fn has_job_appearance(id: u32) -> bool {
    use silkroad_definitions::type_id::ObjectMonster;
    cfg!(feature = "v657")
        && matches!(
            REF_ID_TO_OBJ.get().and_then(|map| map.get(&id)),
            Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::Monster(
                ObjectMonster::Thief | ObjectMonster::Hunter
            ))))
        )
}

fn is_monster_ref(id: u32) -> bool {
    let found_ref = REF_ID_TO_OBJ.get().expect("Should have been set").get(&id);
    found_ref
        .map(|obj| {
            matches!(
                obj,
                ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::Monster(_)))
            )
        })
        .unwrap_or(false)
}

fn is_companion_ref(id: u32, wanted: &[silkroad_definitions::type_id::ObjectPet]) -> bool {
    matches!(REF_ID_TO_OBJ.get().and_then(|map| map.get(&id)),
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::Pet(kind)))) if wanted.contains(kind))
}

/// Horses, and the battering ram and catapult of a fortress war (types 1.2.3.1,
/// .10 and .11). 009D27D0 and 009D1E90 read nothing more for any of them.
pub(crate) fn is_riding_vehicle_ref(id: u32) -> bool {
    use silkroad_definitions::type_id::ObjectPet;
    is_companion_ref(id, &[ObjectPet::Vehicle, ObjectPet::BatteringRam, ObjectPet::Catapult])
}

/// A guild mercenary (type 1.2.3.5).
pub(crate) fn is_guild_soldier_ref(id: u32) -> bool {
    is_companion_ref(id, &[silkroad_definitions::type_id::ObjectPet::GuildSoldier])
}

/// A transport for trade goods (type 1.2.3.2).
pub(crate) fn is_transport_ref(id: u32) -> bool {
    is_companion_ref(id, &[silkroad_definitions::type_id::ObjectPet::TradeVehicle])
}

/// An attack pet (type 1.2.3.3).
pub(crate) fn is_attack_pet_ref(id: u32) -> bool {
    is_companion_ref(id, &[silkroad_definitions::type_id::ObjectPet::AttackPet])
}

/// A pickup pet (type 1.2.3.4).
pub(crate) fn is_ability_pet_ref(id: u32) -> bool {
    is_companion_ref(id, &[silkroad_definitions::type_id::ObjectPet::AbilityPet])
}

/// A monster that a player leads to somebody for a quest (type 1.2.3.6).
pub(crate) fn is_captive_ref(id: u32) -> bool {
    is_companion_ref(id, &[silkroad_definitions::type_id::ObjectPet::QuestCOS])
}

/// Somebody who goes with a player for a quest (types 1.2.3.7 and 1.2.3.8).
pub(crate) fn is_escort_ref(id: u32) -> bool {
    use silkroad_definitions::type_id::ObjectPet;
    is_companion_ref(id, &[ObjectPet::QuestNPCCOS, ObjectPet::Unknown])
}

/// Attack pets and fellow pets: a level, orders and a state byte in 3015.
pub(crate) fn is_fighting_pet_ref(id: u32) -> bool {
    is_attack_pet_ref(id) || is_fellow_ref(id)
}

/// A fellow pet (type 1.2.3.9).
pub(crate) fn is_fellow_ref(id: u32) -> bool {
    is_companion_ref(id, &[silkroad_definitions::type_id::ObjectPet::AttackVehiclePet])
}

/// Companions with a name of their own (00754C80).
pub(crate) fn is_named_companion_ref(id: u32) -> bool {
    is_attack_pet_ref(id) || is_ability_pet_ref(id) || is_fellow_ref(id)
}

/// Every type 1.2.2, also gate pulleys and dungeon stones. All are `CICNPC` (00D35640).
fn is_npc_ref(id: u32) -> bool {
    let found_ref = REF_ID_TO_OBJ.get().expect("Should have been set").get(&id);
    found_ref
        .map(|obj| {
            matches!(
                obj,
                ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::NPC(_)))
            )
        })
        .unwrap_or(false)
}

fn is_portal_ref(id: u32) -> bool {
    let found_ref = REF_ID_TO_OBJ.get().expect("Should have been set").get(&id);
    found_ref
        .map(|obj| {
            matches!(
                obj,
                ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::NPC(ObjectNpc::GateStructure)))
            )
        })
        .unwrap_or(false)
}

/// Parts of a fortress (type 1.2.5, `CICATStruct`).
fn is_structure_ref(id: u32) -> bool {
    matches!(
        REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::FortificationStructure(_))))
    )
}

/// The Guardian Stone of a battlefield (type 1.2.6, `CICMuhanGuardStruct`).
fn is_guardian_stone_ref(id: u32) -> bool {
    matches!(
        REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::HumanDefenseTower)))
    )
}

/// Guards of a fortress (type 1.2.4, `CICGuard`, test 009D3C10).
fn is_guard_ref(id: u32) -> bool {
    matches!(
        REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::FortressWar(_))))
    )
}

/// A camp has the guild that built it behind the rest (009CDCBF).
fn is_camp_ref(id: u32) -> bool {
    use silkroad_definitions::type_id::ObjectFortificationStructure::Headquarters;
    matches!(
        REF_ID_TO_OBJ.get().and_then(|objects| objects.get(&id)),
        Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::FortificationStructure(Headquarters))))
    )
}

/// 009CDCF3 and 009CDD5F. The name is only there if the number is not 0.
#[derive(Clone, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
pub struct CampGuild {
    pub guild: u32,
    #[silkroad(when = "guild != 0")]
    pub name: Option<String>,
}

/// A new character object in the client has this in both team bytes (009F1956).
pub const NO_TEAM: u8 = 0xFF;

/// 30B8 sets the same value at +0x539.
const STALL_FLAG: u8 = 3;

/// What others see of a player in a job outfit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct JobMarks {
    /// Title in the job (setter 00A13970, the same as for the own `job_class`).
    pub class: u8,
    /// Rank inside the class (setter 00A13B30, the same as for `job_tier`).
    pub tier: u8,
    /// The character level. 00A0DE68 compares it with the own one, and the
    /// target window shows it (00CE47C0).
    pub level: u8,
}

fn wears_job_outfit(equipment: &[CharacterSpawnEquipmentItem]) -> bool {
    equipment.iter().any(|item| is_job_outfit_ref(item.item_id))
}

/// Stands where every other object has its number in the data.
pub const SKILL_OBJECT_REF: u32 = u32::MAX;
/// Bits 4 to 9 must be 5 and bits 10 to 15 must be 2. Anything else ends the client.
const SKILL_OBJECT_KIND: u32 = 5 << 4 | 2 << 10;

/// State bits of a fortress structure (009CD580 and 009CD6E0).
pub const STRUCTURE_DESTROYED: u16 = 1;
pub const STRUCTURE_OPEN: u16 = 2;

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
#[silkroad(size = 4)]
pub enum EntityTypeSpawnData {
    /// A trap or field on the ground (`CISkillObj`). The client compares the
    /// first number with FFFFFFFF at 00DDD15C and checks the kind at 00DDD185.
    /// 00D5A600 and 00D363A0 read the rest. Only the single 3015 packet has one
    /// more byte (00D5A970), so never send this variant there.
    #[silkroad(when = "tag == SKILL_OBJECT_REF")]
    SkillObject {
        #[silkroad(tag)]
        ref_id: u32,
        kind: u32,
        skill_id: u32,
        unique_id: u32,
        position: Position,
    },
    #[silkroad(when = "is_gold_ref(tag)")]
    GoldItem {
        #[silkroad(tag)]
        ref_id: u32,
        amount: u32,
        unique_id: u32,
        position: Position,
        owner: Option<u32>,
        rarity: u8,
    },
    #[silkroad(when = "is_equipment_ref(tag)")]
    EquipmentItem {
        #[silkroad(tag)]
        ref_id: u32,
        upgrade: u8,
        unique_id: u32,
        position: Position,
        owner: Option<u32>,
        rarity: u8,
    },
    #[silkroad(when = "is_item_ref(tag)")]
    ConsumableItem {
        #[silkroad(tag)]
        ref_id: u32,
        // 00D383A5 reads it before the world ID and position (00D3845C).
        #[silkroad(when = "is_named_drop_ref(tag)")]
        owner_name: Option<String>,
        unique_id: u32,
        position: Position,
        owner: Option<u32>,
        rarity: u8,
    },
    #[silkroad(when = "is_character_ref(tag)")]
    Character {
        #[silkroad(tag)]
        ref_id: u32,
        scale: u8,
        berserk_level: u8,
        pvp_cape: PvpCape,
        // Read in this order at 00A11490 (+0x990) and 00A114C5 (+0x8A5). The
        // reader of the own character (009F7D10) names both fields.
        fortress_war_mark: u8,
        beginner: bool,
        inventory_size: u8,
        equipment: Vec<CharacterSpawnEquipmentItem>,
        avatar_inventory_size: u8,
        avatar_items: Vec<CharacterSpawnItemData>,
        look: Option<crate::world::Look>,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        name: String,
        /// Only with a job outfit, whatever job the player has (00A1182B to 00A118C4).
        #[silkroad(when = "wears_job_outfit(&equipment)")]
        job: Option<JobMarks>,
        pk_state: PlayerKillState,
        unknown_33e: u8,
        unknown_8a6: u8,
        unknown_8aa: u8,
        stall_flag: u8,
        /// The guild name, read at 00A11A9E. The title of the member is in `guild`.
        guild_title: String,
        guild: GuildInformation,
        // 00A11D04 compares the flag with 3 and then reads the title at
        // 00A11D51 and the decoration at 00A11D6E.
        #[silkroad(when = "stall_flag == STALL_FLAG")]
        stall: Option<StallSign>,
        /// Seconds left of the bar over the character. 00A11F1D hands the byte to
        /// 00A12B80, the same setter that `CountdownStart` (3041) uses. Zero for none.
        unknown_8a4: u8,
        unknown_336: u8,
        unknown_344: u32,
        /// 00A12129. Zero for none.
        title: u32,
        /// Team in the battle arena (00A121DE). 0 red, 1 blue, 0xFF none.
        unknown_8fa: u8,
        /// Team in "Capture the Flag" (00A121F6), with the same values.
        unknown_8f9: u8,
    },
    // CICCos subtypes 1, 10 and 11 have no owner name or owner UID. The final event
    // byte belongs to the single 3015 path only. Never batch this variant.
    #[silkroad(when = "is_riding_vehicle_ref(tag)")]
    RidingHorse {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        spawn_event: u8,
    },
    // CICCos 009D27D0 reads the two names and job type, then one byte
    // only for the attack pet. 009D237D reads the owner before the event.
    #[silkroad(when = "is_named_companion_ref(tag)")]
    Companion {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        name: String,
        owner_name: String,
        job_type: u8,
        #[silkroad(when = "is_fighting_pet_ref(tag)")]
        attack_state: Option<u8>,
        owner: u32,
        spawn_event: u8,
    },
    // CICCos subtype 2 has no name of its own. `state` goes to 009E1A50, the
    // same setter that takes the free PvP state of a character.
    #[silkroad(when = "is_transport_ref(tag)")]
    Transport {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        owner_name: String,
        owner_job: u8,
        state: u8,
        owner: u32,
        spawn_event: u8,
    },
    // CICCos subtype 6: 009D27D0 reads only the name of the owner, and 009D1E90
    // the world ID of the owner behind it.
    #[silkroad(when = "is_captive_ref(tag)")]
    Captive {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        owner_name: String,
        owner: u32,
        /// Only the single 3015 packet has it, as for a structure.
        #[silkroad(when = "ctx.get::<GroupEntityType>().is_none()")]
        spawn_event: Option<u8>,
    },
    // CICCos subtype 5: 009D27D0 reads the same as for a transport. 009D1E90
    // reads the character whose body it has, and the owner behind it.
    #[silkroad(when = "is_guild_soldier_ref(tag)")]
    GuildSoldier {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        owner_name: String,
        owner_job: u8,
        state: u8,
        /// Character reference. The mercenary has no model of its own. With 0
        /// the client takes the one of the player who watches.
        body: u32,
        owner: u32,
        /// Only the single 3015 packet has it, as for a structure.
        #[silkroad(when = "ctx.get::<GroupEntityType>().is_none()")]
        spawn_event: Option<u8>,
    },
    // CICCos subtypes 7 and 8: 009D27D0 returns before the name of the owner, and 009D1E90 reads
    // the world ID of the owner.
    #[silkroad(when = "is_escort_ref(tag)")]
    Escort {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        owner: u32,
        /// Only the single 3015 packet has it, as for a captive.
        #[silkroad(when = "ctx.get::<GroupEntityType>().is_none()")]
        spawn_event: Option<u8>,
    },
    #[silkroad(when = "is_npc_ref(tag)")]
    NPC {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
    },
    /// 009CDA30. The health stands before the world ID. The client takes the
    /// maximum from its own data.
    #[silkroad(when = "is_structure_ref(tag)")]
    Structure {
        #[silkroad(tag)]
        ref_id: u32,
        health: u32,
        /// Row of eventzonedata.txt.
        structure: u32,
        /// `STRUCTURE_DESTROYED` and `STRUCTURE_OPEN`.
        state: u16,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        #[silkroad(when = "is_camp_ref(tag)")]
        camp: Option<CampGuild>,
        /// Only the single 3015 packet has it (00DDD24B). The constructors of
        /// the two packets set it.
        #[silkroad(when = "ctx.get::<GroupEntityType>().is_none()")]
        spawn_event: Option<u8>,
    },
    /// 009EADD0: the health, and then the same as for an NPC. The client takes the maximum from
    /// its own data.
    #[silkroad(when = "is_guardian_stone_ref(tag)")]
    GuardianStone {
        #[silkroad(tag)]
        ref_id: u32,
        health: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        /// Only the single 3015 packet has it, as for a structure.
        #[silkroad(when = "ctx.get::<GroupEntityType>().is_none()")]
        spawn_event: Option<u8>,
    },
    /// 009D3EB0. The name is read even if the number is 0.
    #[silkroad(when = "is_guard_ref(tag)")]
    Guard {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        guild: u32,
        guild_name: String,
        /// As for a structure (00DDD24B).
        #[silkroad(when = "ctx.get::<GroupEntityType>().is_none()")]
        spawn_event: Option<u8>,
    },
    #[silkroad(when = "is_monster_ref(tag)")]
    Monster {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        rarity: EntityRarity,
        unknown: u32,
        #[silkroad(when = "has_job_appearance(tag)")]
        job_appearance: Option<u8>,
    },
    /// Reader 00D59CC0, as for every gate. This kind has a name where the others have a number.
    #[silkroad(when = "is_hole_gate_ref(tag)")]
    HoleGate {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        flags: [u8; 2],
        /// 1: only the owner sees it (00D5B890).
        condition: u8,
        /// 6: the owner is a character. 7 would be the number of a party, without a string.
        kind: u8,
        owner: String,
        /// The item. The client takes the levels and the difficulty from it.
        hole: u32,
    },
    #[silkroad(when = "is_teleport_gate_ref(tag)")]
    TeleportGate {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        structure_flags: [u8; 3],
        state: u8,
        runtime_data: [u32; 2],
    },
    #[silkroad(when = "is_portal_ref(tag)")]
    Portal {
        #[silkroad(tag)]
        ref_id: u32,
        unique_id: u32,
        position: Position,
        unknown_1: u8,
        unknown_2: u8,
        unknown_3: u32,
        unknown_4: u8,
        unknown_5: u8,
        data: PortalData,
    },
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum PortalData {
    #[silkroad(value = 1)]
    General { unknown_1: u32, unknown_2: u32 },
}

impl EntityTypeSpawnData {
    fn wire_identity(&self) -> (u32, u32) {
        match self {
            EntityTypeSpawnData::GoldItem { ref_id, unique_id, .. }
            | EntityTypeSpawnData::EquipmentItem { ref_id, unique_id, .. }
            | EntityTypeSpawnData::ConsumableItem { ref_id, unique_id, .. }
            | EntityTypeSpawnData::Character { ref_id, unique_id, .. }
            | EntityTypeSpawnData::NPC { ref_id, unique_id, .. }
            | EntityTypeSpawnData::RidingHorse { ref_id, unique_id, .. }
            | EntityTypeSpawnData::Companion { ref_id, unique_id, .. }
            | EntityTypeSpawnData::Transport { ref_id, unique_id, .. }
            | EntityTypeSpawnData::Captive { ref_id, unique_id, .. }
            | EntityTypeSpawnData::GuildSoldier { ref_id, unique_id, .. }
            | EntityTypeSpawnData::Escort { ref_id, unique_id, .. }
            | EntityTypeSpawnData::Monster { ref_id, unique_id, .. }
            | EntityTypeSpawnData::Structure { ref_id, unique_id, .. }
            | EntityTypeSpawnData::GuardianStone { ref_id, unique_id, .. }
            | EntityTypeSpawnData::Guard { ref_id, unique_id, .. }
            | EntityTypeSpawnData::TeleportGate { ref_id, unique_id, .. }
            | EntityTypeSpawnData::HoleGate { ref_id, unique_id, .. }
            | EntityTypeSpawnData::Portal { ref_id, unique_id, .. }
            | EntityTypeSpawnData::SkillObject { ref_id, unique_id, .. } => (*unique_id, *ref_id),
        }
    }

    /// The gate of a Dimension Hole for the character with this name.
    pub fn hole_gate(unique_id: u32, position: Position, owner: String, hole: u32) -> Self {
        let ref_id = HOLE_GATE_BUILDING;
        EntityTypeSpawnData::HoleGate { ref_id, unique_id, position, flags: [0; 2], condition: 1, kind: 6, owner, hole }
    }

    pub fn skill_object(skill_id: u32, unique_id: u32, position: Position) -> Self {
        EntityTypeSpawnData::SkillObject { ref_id: SKILL_OBJECT_REF, kind: SKILL_OBJECT_KIND, skill_id, unique_id, position }
    }

    pub fn gold(ref_id: u32, amount: u32, unique_id: u32, position: Position, owner: Option<u32>, rarity: u8) -> Self {
        EntityTypeSpawnData::GoldItem {
            ref_id,
            amount,
            unique_id,
            position,
            owner,
            rarity,
        }
    }

    pub fn character(
        ref_id: u32,
        scale: u8,
        berserk_level: u8,
        pvp_cape: PvpCape,
        beginner: bool,
        inventory_size: u8,
        equipment: Vec<CharacterSpawnEquipmentItem>,
        avatar_inventory_size: u8,
        avatar_items: Vec<CharacterSpawnItemData>,
        look: Option<crate::world::Look>,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        name: String,
        pk_state: PlayerKillState,
        mut guild_title: String,
        mut guild: GuildInformation,
    ) -> Self {
        guild.hidden = wears_job_outfit(&equipment);
        let job = guild.hidden.then(JobMarks::default);
        // The client still reads this field, but the outfit hides the guild.
        if guild.hidden {
            guild_title.clear();
        }
        EntityTypeSpawnData::Character {
            ref_id,
            scale,
            berserk_level,
            pvp_cape,
            fortress_war_mark: 0,
            beginner,
            inventory_size,
            equipment,
            avatar_inventory_size,
            avatar_items,
            look,
            unique_id,
            position,
            movement,
            entity_state,
            name,
            job,
            pk_state,
            unknown_33e: 0,
            unknown_8a6: 0,
            unknown_8aa: 0,
            stall_flag: 0,
            guild_title,
            guild,
            stall: None,
            unknown_8a4: 0,
            unknown_336: 0,
            unknown_344: 0,
            title: 0,
            unknown_8fa: NO_TEAM,
            unknown_8f9: NO_TEAM,
        }
    }

    /// The level of the character. Only sent for a player in a job outfit.
    pub fn with_level(mut self, level: u8) -> Self {
        if let EntityTypeSpawnData::Character { job: Some(job), .. } = &mut self {
            job.level = level;
        }
        self
    }

    /// The title in front of the name.
    pub fn with_title(mut self, worn: u32) -> Self {
        if let EntityTypeSpawnData::Character { title, .. } = &mut self {
            *title = worn;
        }
        self
    }

    /// The seconds left of a running countdown, for somebody who arrives later.
    pub fn with_countdown(mut self, seconds: u8) -> Self {
        if let EntityTypeSpawnData::Character { unknown_8a4, .. } = &mut self {
            *unknown_8a4 = seconds;
        }
        self
    }

    /// The teams in the battle arena and in "Capture the Flag", or [`NO_TEAM`].
    pub fn with_teams(mut self, battle: u8, capture: u8) -> Self {
        if let EntityTypeSpawnData::Character { unknown_8fa, unknown_8f9, .. } = &mut self {
            (*unknown_8fa, *unknown_8f9) = (battle, capture);
        }
        self
    }

    /// Shows the stall of a player to somebody who arrives later.
    pub fn with_stall(mut self, sign: Option<StallSign>) -> Self {
        if let EntityTypeSpawnData::Character { stall_flag, stall, .. } = &mut self {
            *stall_flag = if sign.is_some() { STALL_FLAG } else { 0 };
            *stall = sign;
        }
        self
    }

    pub fn structure(
        ref_id: u32,
        health: u32,
        structure: u32,
        state: u16,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        camp: Option<CampGuild>,
    ) -> Self {
        EntityTypeSpawnData::Structure {
            ref_id,
            health,
            structure,
            state,
            unique_id,
            position,
            movement,
            entity_state,
            interaction_options: InteractOptions::None,
            camp,
            spawn_event: None,
        }
    }

    pub fn guard(
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        (guild, guild_name): (u32, String),
    ) -> Self {
        EntityTypeSpawnData::Guard {
            ref_id,
            unique_id,
            position,
            movement,
            entity_state,
            interaction_options: InteractOptions::None,
            guild,
            guild_name,
            spawn_event: None,
        }
    }

    pub fn monster(
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
        rarity: EntityRarity,
        unknown: u32,
    ) -> Self {
        EntityTypeSpawnData::Monster {
            ref_id,
            unique_id,
            position,
            movement,
            entity_state,
            interaction_options,
            rarity,
            unknown,
            // Stable across visibility changes. The client reduces this
            // selector modulo the number of available appearances.
            job_appearance: has_job_appearance(ref_id).then_some(unique_id as u8),
        }
    }

    pub fn npc(
        ref_id: u32,
        unique_id: u32,
        position: Position,
        movement: EntityMovementState,
        entity_state: EntityState,
        interaction_options: InteractOptions,
    ) -> Self {
        EntityTypeSpawnData::NPC {
            ref_id,
            unique_id,
            position,
            movement,
            entity_state,
            interaction_options,
        }
    }

    pub fn consumable_item(
        ref_id: u32,
        unique_id: u32,
        position: Position,
        owner: Option<u32>,
        rarity: u8,
    ) -> Self {
        EntityTypeSpawnData::ConsumableItem {
            ref_id,
            owner_name: is_named_drop_ref(ref_id).then(String::new),
            unique_id,
            position,
            owner,
            rarity,
        }
    }

    /// The name on trade goods. Other items have none.
    pub fn with_owner_name(mut self, name: &str) -> Self {
        if let EntityTypeSpawnData::ConsumableItem { owner_name: Some(owner), .. } = &mut self {
            name.clone_into(owner);
        }
        self
    }

    pub fn equipable_item(
        ref_id: u32,
        upgrade: u8,
        unique_id: u32,
        position: Position,
        owner: Option<u32>,
        rarity: u8,
    ) -> Self {
        EntityTypeSpawnData::EquipmentItem {
            ref_id,
            upgrade,
            unique_id,
            position,
            owner,
            rarity,
        }
    }
}

pub trait SpawnPacketRegistryExt {
    fn register_spawn_packets(self) -> Self;
}

impl SpawnPacketRegistryExt for PacketRegistryBuilder {
    fn register_spawn_packets(self) -> Self {
        self.register::<CharacterSpawnStart>()
            .register::<CharacterSpawn>()
            .register::<CharacterSpawnEnd>()
            .register::<EntityDespawn>()
            .register::<EntitySpawn>()
            .register::<GroupEntitySpawnStart>()
            .register::<GroupEntitySpawnData>()
            .register::<GroupEntitySpawnEnd>()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::wire_entity::{WireEntityRecord, WireEntityStatus};

    fn item_spawn(unique_id: u32) -> EntityTypeSpawnData {
        EntityTypeSpawnData::gold(9000, 1, unique_id, Position::new(1, 2.0, 3.0, 4.0, 5), None, 0)
    }

    /// 00DDD140, 00D5A600 and 00D363A0 read the fields in this order.
    #[test]
    fn a_skill_on_the_ground_has_the_layout_of_the_client() {
        let object = EntityTypeSpawnData::skill_object(8793, 77, Position::new(1, 2.0, 3.0, 4.0, 5));
        let mut bytes = bytes::BytesMut::new();
        object.write_to(&mut bytes, &SerdeContext::default()).unwrap();
        let mut expected = vec![0xFF; 4];
        for number in [0x850u32, 8793, 77] {
            expected.extend(number.to_le_bytes());
        }
        expected.extend(1u16.to_le_bytes());
        for place in [2.0f32, 3.0, 4.0] {
            expected.extend(place.to_le_bytes());
        }
        expected.extend(5u16.to_le_bytes());
        assert_eq!(bytes[..], expected[..]);
        assert_eq!(object.byte_size(), expected.len());
    }

    /// 00D59CC0 reads four bytes, a string because the fourth is 6, and the item.
    #[test]
    fn the_gate_of_a_hole_names_its_owner() {
        ensure_test_ref_ids();
        let gate = EntityTypeSpawnData::hole_gate(77, Position::new(1, 2.0, 3.0, 4.0, 5), "Ann".into(), 33214);
        let context = SerdeContext::default();
        WireEntityCatalog::install(&context);
        let mut bytes = bytes::BytesMut::new();
        gate.write_to(&mut bytes, &context).unwrap();
        let mut expected = [19076u32, 77].map(u32::to_le_bytes).concat();
        expected.extend(1u16.to_le_bytes());
        for place in [2.0f32, 3.0, 4.0] {
            expected.extend(place.to_le_bytes());
        }
        expected.extend(5u16.to_le_bytes());
        expected.extend([0, 0, 1, 6, 3, 0, b'A', b'n', b'n']);
        expected.extend(33214u32.to_le_bytes());
        assert_eq!(bytes[..], expected[..]);
        assert_eq!(gate.byte_size(), expected.len());
        assert_eq!(wire_entity_kind(HOLE_GATE_BUILDING), WireEntityKind::TeleportGate { has_tax: false });
        assert!(matches!(
            EntityTypeSpawnData::read_from(&mut &bytes[..], &context).unwrap(),
            EntityTypeSpawnData::HoleGate { unique_id: 77, condition: 1, kind: 6, hole: 33214, owner, .. } if owner == "Ann"
        ));
    }

    #[test]
    fn grouped_spawns_are_tracked_and_despawns_become_tombstones() {
        let context = SerdeContext::default();
        let catalog = WireEntityCatalog::install(&context);
        let spawn = GroupEntitySpawnData::new(vec![GroupSpawnDataContent::spawn(item_spawn(77))]);

        track_group_entity_data(&spawn, &context).unwrap();
        assert_eq!(
            catalog.lookup(77),
            Some(WireEntityRecord {
                ref_id: 9000,
                kind: WireEntityKind::Other,
                status: WireEntityStatus::Active,
            })
        );

        let despawn = GroupEntitySpawnData::new(vec![GroupSpawnDataContent::despawn(77)]);
        track_group_entity_data(&despawn, &context).unwrap();
        assert_eq!(catalog.lookup(77).unwrap().status, WireEntityStatus::Retired);
    }

    #[test]
    fn a_visibility_respawn_reactivates_a_tombstone() {
        let context = SerdeContext::default();
        let catalog = WireEntityCatalog::install(&context);
        let despawn = EntityDespawn::new(77);
        let spawn = EntitySpawn::new(item_spawn(77));

        track_entity_spawn(&spawn, &context).unwrap();
        track_entity_despawn(&despawn, &context).unwrap();
        assert_eq!(catalog.lookup(77).unwrap().status, WireEntityStatus::Retired);

        track_entity_spawn(&spawn, &context).unwrap();
        assert_eq!(catalog.lookup(77).unwrap().status, WireEntityStatus::Active);
    }

    #[test]
    fn entity_despawn_hooks_retire_on_encode_and_decode() {
        let encode_context = SerdeContext::default();
        let encode_catalog = WireEntityCatalog::install(&encode_context);
        encode_catalog.record_spawn(77, 9000, WireEntityKind::Other);
        let mut bytes = bytes::BytesMut::new();

        EntityDespawn::new(77).write_to(&mut bytes, &encode_context).unwrap();

        assert_eq!(bytes.as_ref(), &[77, 0, 0, 0]);
        assert_eq!(encode_catalog.lookup(77).unwrap().status, WireEntityStatus::Retired);

        let decode_context = SerdeContext::default();
        let decode_catalog = WireEntityCatalog::install(&decode_context);
        decode_catalog.record_spawn(77, 9000, WireEntityKind::Other);
        EntityDespawn::read_from(&mut std::io::Cursor::new(bytes), &decode_context).unwrap();

        assert_eq!(decode_catalog.lookup(77).unwrap().status, WireEntityStatus::Retired);
    }

    pub(crate) const TEST_ABILITY_PET: u32 = 90_004;
    pub(crate) const TEST_TRANSPORT: u32 = 90_002;
    pub(crate) const TEST_ATTACK_PET: u32 = 90_003;
    pub(crate) const TEST_FELLOW: u32 = 90_009;
    pub(crate) const TEST_TRADE_GOODS: u32 = 90_021;
    const TEST_HEART: u32 = 22554;
    const TEST_GATE: u32 = 22507;
    const TEST_GUARDIAN_STONE: u32 = 39_628;
    /// STRUCTURE_GATE_PULLEY_BJ_01, a dungeon stone and an ordinary NPC (types 1.2.2.1, .3 and .0).
    const TEST_PULLEY: u32 = 24149;
    const TEST_STONE: u32 = 42400;
    const TEST_SMITH: u32 = 990_122;
    const TEST_CAMP: u32 = 90_031;
    const TEST_GUARDS: [(u32, u8); 2] = [(19334, 4), (19742, 1)];
    const TEST_QUEST_ITEM: u32 = 90_022;
    const TEST_OTHER_QUEST_ITEM: u32 = 90_023;
    const TEST_EQUIPPED_GEAR: [u32; 8] = [10955, 12053, 12089, 14501, 12161, 12125, 12017, 12197];

    pub(crate) fn ensure_test_ref_ids() {
        // The runtime registry is write-once. Every spawn test needs the same catalog.
        crate::runtime::initialize_equipment_ids(std::collections::HashSet::from(TEST_EQUIPPED_GEAR));
        let mut map = HashMap::new();
        map.insert(14717, ObjectType::Entity(ObjectEntity::Player));
        map.insert(
            1,
            ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Currency(
                silkroad_definitions::type_id::ObjectConsumableCurrency::Gold,
            ))),
        );
        map.insert(
            3632,
            ObjectType::Item(ObjectItem::Equippable(
                silkroad_definitions::type_id::ObjectEquippable::Weapon(
                    silkroad_definitions::type_id::ObjectWeaponType::Sword,
                ),
            )),
        );
        map.insert(
            5,
            ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Recovery(
                silkroad_definitions::type_id::ObjectConsumableRecovery::HP,
            ))),
        );
        // MOB_CH_MANGNYANG and a Death Essence.
        map.insert(1933, ObjectType::Entity(ObjectEntity::NonPlayer(silkroad_definitions::type_id::ObjectNonPlayer::Monster(
            silkroad_definitions::type_id::ObjectMonster::General,
        ))));
        map.insert(10364, ObjectType::Item(ObjectItem::Summon(silkroad_definitions::type_id::ObjectSummon::Transfer)));
        map.insert(
            80_001,
            ObjectType::Item(ObjectItem::Trade(silkroad_definitions::type_id::ObjectItemTrade::HunterWeapon)),
        );
        for (id, kind) in [(6106, 3), (7493, 4)] {
            let ty = silkroad_definitions::type_id::TypeId(1, 2, 3, kind);
            map.insert(id, ObjectType::from_type_id(&ty).unwrap());
        }
        for (id, kind) in [(7488, 1), (7489, 2), (43087, 4)] {
            let ty = silkroad_definitions::type_id::TypeId(3, 2, 1, kind);
            map.insert(id, ObjectType::from_type_id(&ty).unwrap());
        }
        for (id, kind) in [(2191, 1), (TEST_TRANSPORT, 2), (TEST_ATTACK_PET, 3), (TEST_ABILITY_PET, 4), (9282, 5), (22656, 6), (22658, 7), (22657, 8), (TEST_FELLOW, 9), (33739, 10), (33738, 11)] {
            let ty = silkroad_definitions::type_id::TypeId(1, 2, 3, kind);
            map.insert(id, ObjectType::from_type_id(&ty).unwrap());
        }
        map.insert(
            TEST_TRADE_GOODS,
            ObjectType::from_type_id(&silkroad_definitions::type_id::TypeId(3, 3, 8, 1)).unwrap(),
        );
        for (id, kind) in [(TEST_QUEST_ITEM, 1), (TEST_OTHER_QUEST_ITEM, 7)] {
            let ty = silkroad_definitions::type_id::TypeId(3, 3, 9, kind);
            map.insert(id, ObjectType::from_type_id(&ty).unwrap());
        }
        for (id, kind) in TEST_OUTFITS {
            let ty = silkroad_definitions::type_id::TypeId(3, 1, 7, kind);
            map.insert(id, ObjectType::from_type_id(&ty).unwrap());
        }
        for (id, kind) in [(TEST_HEART, 1), (TEST_GATE, 3), (TEST_CAMP, 5)] {
            let ty = silkroad_definitions::type_id::TypeId(1, 2, 5, kind);
            map.insert(id, ObjectType::from_type_id(&ty).unwrap());
        }
        for (id, kind) in [(TEST_PULLEY, 1), (TEST_STONE, 3), (TEST_SMITH, 0)] {
            let ty = silkroad_definitions::type_id::TypeId(1, 2, 2, kind);
            map.insert(id, ObjectType::from_type_id(&ty).unwrap());
        }
        let stone = silkroad_definitions::type_id::TypeId(1, 2, 6, 0);
        map.insert(TEST_GUARDIAN_STONE, ObjectType::from_type_id(&stone).unwrap());
        for (id, kind) in TEST_GUARDS {
            let ty = silkroad_definitions::type_id::TypeId(1, 2, 4, kind);
            map.insert(id, ObjectType::from_type_id(&ty).unwrap());
        }
        for (id, kind) in [(9238, 1), (9239, 2), (9240, 2), (35511, 1)] {
            let ty = silkroad_definitions::type_id::TypeId(3, 3, 14, kind);
            map.insert(id, ObjectType::from_type_id(&ty).unwrap());
        }
        register_ref_id(map);
    }

    fn part_of_a_fortress(unique_id: u32, state: u16) -> EntityTypeSpawnData {
        structure(TEST_GATE, unique_id, state, None)
    }

    fn structure(ref_id: u32, unique_id: u32, state: u16, camp: Option<CampGuild>) -> EntityTypeSpawnData {
        use crate::world::{ActionState, AliveState, BodyState};
        EntityTypeSpawnData::structure(
            ref_id,
            464_000,
            140,
            state,
            unique_id,
            Position::new(17486, 535.8, 1378.6, 96.05, 32702),
            EntityMovementState::standing(crate::movement::MovementType::Walking, 0, 32702),
            EntityState::new(AliveState::Alive, ActionState::None, BodyState::None, 0.0, 0.0, 0.0, Vec::new()),
            camp,
        )
    }

    fn connection() -> SerdeContext {
        let context = SerdeContext::default();
        WireEntityCatalog::install(&context);
        context
    }

    /// The reader of the client: 009CDA30, inside it 009DF1F0 and 009DEDB0.
    fn part_as_the_client_reads_it(unique_id: u32, state: u16) -> Vec<u8> {
        let mut bytes = Vec::new();
        for number in [TEST_GATE, 464_000, 140] {
            bytes.extend(number.to_le_bytes());
        }
        bytes.extend(state.to_le_bytes());
        // 00D363A0
        bytes.extend(unique_id.to_le_bytes());
        bytes.extend(17486u16.to_le_bytes());
        for place in [535.8f32, 1378.6, 96.05] {
            bytes.extend(place.to_le_bytes());
        }
        bytes.extend(32702u16.to_le_bytes());
        // 009D48B0: no destination, walking, one byte, the angle again
        bytes.extend([0, 0, 0]);
        bytes.extend(32702u16.to_le_bytes());
        // Five single states, three speeds, no buffs
        bytes.extend([1, 0, 0, 0, 0]);
        bytes.extend([0; 12]);
        bytes.push(0);
        // 009DEDB0
        bytes.push(0);
        bytes
    }

    #[test]
    fn a_structure_has_the_layout_of_the_client() {
        ensure_test_ref_ids();
        let context = connection();
        let mut bytes = bytes::BytesMut::new();
        let packet = EntitySpawn::new(part_of_a_fortress(77, STRUCTURE_OPEN));
        packet.write_to(&mut bytes, &context).unwrap();
        // 00DDD24B reads the spawn event only here.
        let expected = [part_as_the_client_reads_it(77, 2), vec![0]].concat();
        assert_eq!(bytes[..], expected[..]);
        assert_eq!(packet.byte_size(), expected.len());
        let mut cursor = std::io::Cursor::new(bytes.as_ref());
        let read = EntitySpawn::read_from(&mut cursor, &connection()).unwrap();
        assert_eq!(cursor.position() as usize, expected.len());
        assert!(matches!(
            read.data,
            EntityTypeSpawnData::Structure { unique_id: 77, health: 464_000, structure: 140, spawn_event: Some(0), .. }
        ));
    }

    /// 009EADD0: as a structure, without the place and the state behind the health.
    #[test]
    fn a_guardian_stone_has_the_layout_of_the_client() {
        use crate::world::{ActionState, AliveState, BodyState};
        ensure_test_ref_ids();
        let stone = || EntityTypeSpawnData::GuardianStone {
            ref_id: TEST_GUARDIAN_STONE,
            health: 464_000,
            unique_id: 77,
            position: Position::new(17486, 535.8, 1378.6, 96.05, 32702),
            movement: EntityMovementState::standing(crate::movement::MovementType::Walking, 0, 32702),
            entity_state: EntityState::new(AliveState::Alive, ActionState::None, BodyState::None, 0.0, 0.0, 0.0, Vec::new()),
            interaction_options: InteractOptions::None,
            spawn_event: None,
        };
        let part = part_as_the_client_reads_it(77, 0);
        let expected = [&TEST_GUARDIAN_STONE.to_le_bytes()[..], &part[4..8], &part[14..], &[0]].concat();
        let context = connection();
        let mut bytes = bytes::BytesMut::new();
        let packet = EntitySpawn::new(stone());
        packet.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes[..], expected[..]);
        assert_eq!(packet.byte_size(), expected.len());
        assert_eq!(WireEntityCatalog::for_context(&context).lookup(77).unwrap().kind, WireEntityKind::GuardianStone);
        let mut cursor = std::io::Cursor::new(bytes.as_ref());
        let read = EntitySpawn::read_from(&mut cursor, &connection()).unwrap();
        assert_eq!(cursor.position() as usize, expected.len());
        assert!(matches!(read.data, EntityTypeSpawnData::GuardianStone { health: 464_000, spawn_event: Some(0), .. }));
    }

    fn someone(ref_id: u32, unique_id: u32) -> EntityTypeSpawnData {
        use crate::world::{ActionState, AliveState, BodyState};
        EntityTypeSpawnData::npc(
            ref_id,
            unique_id,
            Position::new(17488, 429.6, 1378.0, 251.9, 0),
            EntityMovementState::standing(crate::movement::MovementType::Running, 0, 0),
            EntityState::new(AliveState::Alive, ActionState::None, BodyState::None, 0.0, 0.0, 0.0, Vec::new()),
            InteractOptions::None,
        )
    }

    /// The client makes a CICNPC of every type 1.2.2 (00D35640) and reads them all alike.
    #[test]
    fn a_pulley_and_a_dungeon_stone_are_read_like_any_npc() {
        ensure_test_ref_ids();
        let bytes_of = |ref_id| {
            let context = connection();
            let mut start = bytes::BytesMut::new();
            GroupEntitySpawnStart::new(GroupSpawnType::Spawn, 2).write_to(&mut start, &context).unwrap();
            let group = GroupEntitySpawnData::new(vec![
                GroupSpawnDataContent::spawn(someone(ref_id, 77)),
                GroupSpawnDataContent::spawn(part_of_a_fortress(78, 0)),
            ]);
            let mut bytes = bytes::BytesMut::new();
            group.write_to(&mut bytes, &context).unwrap();
            let reader = connection();
            GroupEntitySpawnStart::read_from(&mut std::io::Cursor::new(start.as_ref()), &reader).unwrap();
            let read = GroupEntitySpawnData::read_from(&mut std::io::Cursor::new(bytes.as_ref()), &reader).unwrap();
            assert!(matches!(
                read.content[..],
                [
                    GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::NPC { unique_id: 77, .. } },
                    GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::Structure { unique_id: 78, .. } },
                ]
            ));
            bytes[4..].to_vec()
        };
        let smith = bytes_of(TEST_SMITH);
        assert_eq!(bytes_of(TEST_PULLEY), smith);
        assert_eq!(bytes_of(TEST_STONE), smith);
    }

    /// One entry that does not fit used to take all the others with it.
    #[test]
    fn an_entry_that_cannot_be_written_leaves_the_others() {
        ensure_test_ref_ids();
        let mut group = vec![
            GroupSpawnDataContent::spawn(someone(TEST_SMITH, 77)),
            GroupSpawnDataContent::spawn(someone(TEST_GATE, 78)),
            GroupSpawnDataContent::spawn(part_of_a_fortress(79, 0)),
        ];
        assert_eq!(take_unwritable(&mut group), [(78, TEST_GATE)]);
        let left: Vec<_> = group
            .iter()
            .map(|entry| match entry {
                GroupSpawnDataContent::Spawn { data } => data.wire_identity().0,
                GroupSpawnDataContent::Despawn { id } => *id,
            })
            .collect();
        assert_eq!(left, [77, 79]);
        assert!(take_unwritable(&mut group).is_empty());
        let mut gone = vec![GroupSpawnDataContent::despawn(5)];
        assert!(take_unwritable(&mut gone).is_empty() && gone.len() == 1);
    }

    #[test]
    fn what_follows_a_structure_in_a_group_keeps_its_place() {
        ensure_test_ref_ids();
        let context = connection();
        let mut start = bytes::BytesMut::new();
        GroupEntitySpawnStart::new(GroupSpawnType::Spawn, 3).write_to(&mut start, &context).unwrap();
        let gold = || EntityTypeSpawnData::gold(1, 250, 1001, Position::new(17486, 1.0, 2.0, 3.0, 0), None, 0);
        let group = GroupEntitySpawnData::new(vec![
            GroupSpawnDataContent::spawn(part_of_a_fortress(77, STRUCTURE_DESTROYED)),
            GroupSpawnDataContent::spawn(part_of_a_fortress(78, 0)),
            GroupSpawnDataContent::spawn(gold()),
        ]);
        let mut bytes = bytes::BytesMut::new();
        group.write_to(&mut bytes, &context).unwrap();
        let mut last = bytes::BytesMut::new();
        gold().write_to(&mut last, &connection()).unwrap();
        let expected =
            [part_as_the_client_reads_it(77, 1), part_as_the_client_reads_it(78, 0), last.to_vec()].concat();
        assert_eq!(bytes[..], expected[..]);
        assert_eq!(group.byte_size(), expected.len());

        let reader = connection();
        GroupEntitySpawnStart::read_from(&mut std::io::Cursor::new(start.as_ref()), &reader).unwrap();
        let mut cursor = std::io::Cursor::new(bytes.as_ref());
        let read = GroupEntitySpawnData::read_from(&mut cursor, &reader).unwrap();
        assert_eq!(cursor.position() as usize, expected.len());
        assert!(matches!(
            read.content[..],
            [
                GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::Structure { unique_id: 77, spawn_event: None, .. } },
                GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::Structure { unique_id: 78, .. } },
                GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::GoldItem { unique_id: 1001, .. } },
            ]
        ));
    }

    /// 009CDCF3 reads the guild before 00DDD24B reads the spawn event.
    #[test]
    fn a_camp_names_its_guild() {
        ensure_test_ref_ids();
        assert!(!is_camp_ref(TEST_GATE) && !is_structure_ref(14717));
        let part = |unique_id| {
            let mut bytes = part_as_the_client_reads_it(unique_id, 0);
            bytes[..4].copy_from_slice(&TEST_CAMP.to_le_bytes());
            bytes
        };
        let nobody = CampGuild { guild: 0, name: None };
        let guild = CampGuild { guild: 9, name: Some("Ab".into()) };
        for (camp, tail) in [(nobody, vec![0, 0, 0, 0]), (guild, vec![9, 0, 0, 0, 2, 0, b'A', b'b'])] {
            let packet = EntitySpawn::new(structure(TEST_CAMP, 77, 0, Some(camp.clone())));
            let mut bytes = bytes::BytesMut::new();
            packet.write_to(&mut bytes, &connection()).unwrap();
            let expected = [part(77), tail, vec![0]].concat();
            assert_eq!(bytes[..], expected[..]);
            assert_eq!(packet.byte_size(), expected.len());
            let read = EntitySpawn::read_from(&mut std::io::Cursor::new(bytes.as_ref()), &connection()).unwrap();
            assert!(matches!(read.data, EntityTypeSpawnData::Structure { camp: Some(found), .. } if found == camp));
        }
    }

    /// 009D3EB0: like a structure, but without the health, place and state in front.
    #[test]
    fn a_guard_names_its_guild() {
        use crate::world::{ActionState, AliveState, BodyState};
        ensure_test_ref_ids();
        for (ref_id, _) in TEST_GUARDS {
            for (guild, tail) in [((9, "Ab".into()), vec![9, 0, 0, 0, 2, 0, b'A', b'b']), ((0, String::new()), vec![0; 6])] {
                let guard = EntityTypeSpawnData::guard(
                    ref_id,
                    77,
                    Position::new(17486, 535.8, 1378.6, 96.05, 32702),
                    EntityMovementState::standing(crate::movement::MovementType::Walking, 0, 32702),
                    EntityState::new(AliveState::Alive, ActionState::None, BodyState::None, 0.0, 0.0, 0.0, Vec::new()),
                    guild,
                );
                let body = part_as_the_client_reads_it(77, 0)[14..].to_vec();
                let expected = [ref_id.to_le_bytes().to_vec(), body, tail].concat();
                let mut bytes = bytes::BytesMut::new();
                let single = EntitySpawn::new(guard.clone());
                single.write_to(&mut bytes, &connection()).unwrap();
                assert_eq!(bytes[..], [&expected[..], &[0]].concat()[..]);
                assert_eq!(single.byte_size(), bytes.len());
                let read = EntitySpawn::read_from(&mut std::io::Cursor::new(bytes.as_ref()), &connection()).unwrap();
                assert!(matches!(read.data, EntityTypeSpawnData::Guard { unique_id: 77, spawn_event: Some(0), .. }));

                let context = connection();
                let mut start = bytes::BytesMut::new();
                GroupEntitySpawnStart::new(GroupSpawnType::Spawn, 1).write_to(&mut start, &context).unwrap();
                let mut bytes = bytes::BytesMut::new();
                let group = GroupEntitySpawnData::new(vec![GroupSpawnDataContent::spawn(guard)]);
                group.write_to(&mut bytes, &context).unwrap();
                assert_eq!(bytes[..], expected[..], "no event in a group");
            }
        }
    }

    #[cfg(feature = "v657")]
    #[test]
    fn goods_on_the_ground_name_their_owner_before_the_world_id() {
        ensure_test_ref_ids();
        let ctx = SerdeContext::default();
        let drop = |reference| {
            EntityTypeSpawnData::consumable_item(reference, 77, Position::new(1, 0., 0., 0., 0), None, 0)
                .with_owner_name("Al")
        };
        let wire = |item: EntityTypeSpawnData| {
            let mut bytes = bytes::BytesMut::new();
            item.write_to(&mut bytes, &ctx).unwrap();
            bytes.to_vec()
        };
        for reference in [TEST_TRADE_GOODS, TEST_QUEST_ITEM, TEST_OTHER_QUEST_ITEM] {
            let mut expected = reference.to_le_bytes().to_vec();
            expected.extend([2, 0, b'A', b'l', 77, 0, 0, 0]);
            // Region, three coordinates, heading, no owner, rarity.
            expected.extend([1, 0]);
            expected.extend([0; 12 + 2 + 2]);
            assert_eq!(wire(drop(reference)), expected);
        }
        let potion = wire(drop(5));
        assert_eq!(potion[..8], [5, 0, 0, 0, 77, 0, 0, 0]);
        assert_eq!(potion.len(), 26);
    }

    /// Trader, thief, hunter, free PvP cape, hunter.
    const TEST_OUTFITS: [(u32, u8); 5] = [(90_011, 1), (90_012, 2), (90_013, 3), (90_015, 5), (90_017, 7)];

    #[test]
    fn own_job_data_follows_the_client_read_order() {
        let context = SerdeContext::default();
        let write = |job: &JobInformation| {
            let mut bytes = bytes::BytesMut::new();
            job.write_to(&mut bytes, &context).unwrap();
            assert_eq!(bytes.len(), job.byte_size());
            bytes.to_vec()
        };
        // 00A114E0: alias, class, tier, job, level, experience, rank.
        assert_eq!(
            write(&JobInformation {
                job_name: "Al".into(),
                job_class: 1,
                job_tier: 2,
                job_type: JobType::Thief,
                job_level: 41,
                job_exp: 0x0102,
                job_rank: 3,
            }),
            [2, 0, b'A', b'l', 1, 2, 2, 41, 2, 1, 0, 0, 0, 0, 0, 0, 3]
        );
        // The earlier order had the same number of bytes up to the last two
        // marks: fourteen here, then eleven. Now fifteen, then ten.
        assert_eq!(write(&JobInformation::empty()), [0; 15]);
        assert_eq!((JobType::Hunter, JobType::Thief), (JobType::read_from(&mut &[1u8][..], &context).unwrap(),
            JobType::read_from(&mut &[2u8][..], &context).unwrap()));
    }

    #[test]
    fn job_outfits_hide_the_guild_block_from_the_client() {
        ensure_test_ref_ids();
        let spawn = |outfit: Option<u32>| {
            EntityTypeSpawnData::character(
                14717, 68, 0, PvpCape::None, false, 49,
                outfit.into_iter().map(|id| CharacterSpawnEquipmentItem::new(id, 0)).collect(),
                5, vec![], None, 1514,
                Position::new(25000, 887.0, 0.0, 1055.0, 0),
                EntityMovementState::standing(crate::movement::MovementType::Running, 0, 0),
                EntityState::new(
                    crate::world::AliveState::Alive, crate::world::ActionState::None,
                    crate::world::BodyState::None, 16.0, 50.0, 100.0, vec![],
                ),
                "Alias".into(), PlayerKillState::None, String::new(),
                GuildInformation::new(7, "Guild".into(), 0, 0, 0, 0),
            )
            .with_level(63)
        };
        let context = SerdeContext::default();
        let write = |data: &EntityTypeSpawnData| {
            let mut bytes = bytes::BytesMut::new();
            data.write_to(&mut bytes, &context).unwrap();
            assert_eq!(bytes.len(), data.byte_size());
            bytes
        };
        let plain = write(&spawn(None)).len();
        const OUTFIT: usize = 5;
        const GUILD: usize = 4 + 2 + 5 + 14;
        const MARKS: usize = 3;
        for (id, kind) in TEST_OUTFITS {
            let hidden = matches!(kind, 2 | 3 | 7);
            assert_eq!(job_outfit(&silkroad_definitions::type_id::TypeId(3, 1, 7, kind)).is_some(), hidden);
            let bytes = write(&spawn(Some(id)));
            assert_eq!(bytes.len(), if hidden { plain + OUTFIT + MARKS - GUILD } else { plain + OUTFIT }, "type {kind}");
            let name = bytes.windows(7).position(|part| part == b"\x05\0Alias").unwrap() + 7;
            // Class, tier and level. Then the three bytes that every player has.
            assert_eq!(bytes[name..].starts_with(&[0, 0, 63, 0xff, 0, 0]), hidden, "type {kind}");
            let mut cursor = std::io::Cursor::new(bytes.as_ref());
            let EntityTypeSpawnData::Character { guild, job, .. } =
                EntityTypeSpawnData::read_from(&mut cursor, &context).unwrap() else { panic!("Expected character") };
            assert_eq!(cursor.position() as usize, bytes.len());
            assert_eq!((guild.hidden, guild.id), (hidden, if hidden { 0 } else { 7 }));
            assert_eq!(job, hidden.then_some(JobMarks { class: 0, tier: 0, level: 63 }));
        }
        // An outfit must not hide the guild of the next character.
        let bytes = write(&spawn(None));
        let EntityTypeSpawnData::Character { guild, .. } =
            EntityTypeSpawnData::read_from(&mut std::io::Cursor::new(bytes.as_ref()), &context).unwrap()
            else { panic!("Expected character") };
        assert_eq!(guild.name, "Guild");
    }

    #[test]
    fn companion_spawns_and_owner_info_preserve_native_field_boundaries() {
        use crate::mounts::*;
        use crate::world::{ActionState, AliveState, BodyState};
        use crate::movement::MovementType;
        ensure_test_ref_ids();
        let ctx = SerdeContext::default();
        for (reference, attack) in [(6106, true), (7493, false)] {
            let info = RidingInfo {
                vehicle: 20, reference, hp: 101, max_hp: 101,
                growth: attack.then_some(PetGrowth { experience: 0, level: 1, satiety: 10_000 }),
                pet: Some(PetInfo { name: "Pet".into(), settings: 0 }),
                inventory_slots: 0, items: None, source: Some(PetSource { slot: 21, owner: 7 }), cargo_owner: None, fellow: None, fellow_source: None,
            };
            let mut bytes = bytes::BytesMut::new();
            info.write_to(&mut bytes, &ctx).unwrap();
            assert_eq!(bytes.len(), if attack { 44 } else { 31 });
            assert!(bytes.ends_with(b"\x03\x00Pet\0\x07\0\0\0\x15"));
            let mut data = &bytes[..];
            let decoded = RidingInfo::read_from(&mut data, &ctx).unwrap();
            assert!(data.is_empty());
            assert_eq!(decoded.source.unwrap().slot, 21);
            assert_eq!(decoded.growth.is_some(), attack);
            let packet = EntityTypeSpawnData::Companion {
                ref_id: reference, unique_id: 20, owner: 7, position: Position::new(1, 2., 3., 4., 5),
                movement: EntityMovementState::Standing { movement_type: MovementType::Running, unknown: 0, angle: 0 },
                entity_state: EntityState {
                    alive: AliveState::Alive, unknown1: 0, action_state: ActionState::None, body_state: BodyState::None,
                    unknown2: 0, walk_speed: 50., run_speed: 75., berserk_speed: 75., active_buffs: vec![],
                },
                interaction_options: InteractOptions::None, name: "Pet".into(), owner_name: "Hero".into(),
                job_type: 0, attack_state: attack.then_some(1), spawn_event: 0,
            };
            bytes.clear();
            packet.write_to(&mut bytes, &ctx).unwrap();
            let tail = if attack { &b"Hero\0\x01\x07\0\0\0\0"[..] } else { &b"Hero\0\x07\0\0\0\0"[..] };
            assert!(bytes.ends_with(tail));
            let mut data = &bytes[..];
            assert!(matches!(EntityTypeSpawnData::read_from(&mut data, &ctx).unwrap(),
                EntityTypeSpawnData::Companion { owner: 7, attack_state, .. } if attack_state.is_some() == attack));
            assert!(data.is_empty());
            assert!(EntityTypeSpawnData::read_from(&mut &bytes[..bytes.len()-1], &ctx).is_err());
        }
    }

    #[test]
    fn a_captive_names_its_owner_and_ends_differently_in_a_group() {
        use crate::movement::MovementType;
        use crate::world::{ActionState, AliveState, BodyState};
        ensure_test_ref_ids();
        let captive = || EntityTypeSpawnData::Captive {
            ref_id: 22656, unique_id: 20, position: Position::new(1, 2., 3., 4., 5),
            movement: EntityMovementState::Standing { movement_type: MovementType::Running, unknown: 0, angle: 0 },
            entity_state: EntityState {
                alive: AliveState::Alive, unknown1: 0, action_state: ActionState::None, body_state: BodyState::None,
                unknown2: 0, walk_speed: 23., run_speed: 100., berserk_speed: 100., active_buffs: vec![],
            },
            interaction_options: InteractOptions::None, owner_name: "Hero".into(), owner: 7, spawn_event: None,
        };
        let mut single = bytes::BytesMut::new();
        EntitySpawn::new(captive()).data.write_to(&mut single, &SerdeContext::default()).unwrap();
        assert!(single.ends_with(b"\x04\0Hero\x07\0\0\0\0"));
        let mut data = &single[..];
        assert!(matches!(EntityTypeSpawnData::read_from(&mut data, &SerdeContext::default()).unwrap(),
            EntityTypeSpawnData::Captive { ref_id: 22656, owner: 7, spawn_event: Some(0), .. }));
        assert!(data.is_empty());
        let mut group = bytes::BytesMut::new();
        let context = SerdeContext::default();
        context.set(GroupEntityType::Spawn);
        GroupSpawnDataContent::spawn(captive()).write_to(&mut group, &context).unwrap();
        assert_eq!(group[..], single[..single.len() - 1]);
    }

    #[test]
    fn a_mercenary_names_its_body_and_owner_and_a_siege_vehicle_nothing() {
        use crate::movement::MovementType;
        use crate::world::{ActionState, AliveState, BodyState};
        ensure_test_ref_ids();
        let entity_state = || EntityState {
            alive: AliveState::Alive, unknown1: 0, action_state: ActionState::None, body_state: BodyState::None,
            unknown2: 0, walk_speed: 20., run_speed: 50., berserk_speed: 100., active_buffs: vec![],
        };
        let movement = || EntityMovementState::Standing { movement_type: MovementType::Running, unknown: 0, angle: 0 };
        let position = || Position::new(1, 2., 3., 4., 5);
        let bytes = |data: EntityTypeSpawnData| {
            let mut bytes = bytes::BytesMut::new();
            EntitySpawn::new(data).data.write_to(&mut bytes, &SerdeContext::default()).unwrap();
            bytes
        };
        let soldier = || EntityTypeSpawnData::GuildSoldier {
            ref_id: 9282, unique_id: 20, position: position(), movement: movement(), entity_state: entity_state(),
            interaction_options: InteractOptions::None, owner_name: "Hero".into(), owner_job: 1, state: 2,
            body: 1907, owner: 7, spawn_event: None,
        };
        let single = bytes(soldier());
        assert!(single.ends_with(b"\x04\0Hero\x01\x02\x73\x07\0\0\x07\0\0\0\0"));
        let mut data = &single[..];
        assert!(matches!(EntityTypeSpawnData::read_from(&mut data, &SerdeContext::default()).unwrap(),
            EntityTypeSpawnData::GuildSoldier { body: 1907, owner: 7, spawn_event: Some(0), .. }));
        assert!(data.is_empty());
        let mut group = bytes::BytesMut::new();
        let context = SerdeContext::default();
        context.set(GroupEntityType::Spawn);
        GroupSpawnDataContent::spawn(soldier()).write_to(&mut group, &context).unwrap();
        assert_eq!(group[..], single[..single.len() - 1]);

        let vehicle = |ref_id| bytes(EntityTypeSpawnData::RidingHorse {
            ref_id, unique_id: 20, position: position(), movement: movement(), entity_state: entity_state(),
            interaction_options: InteractOptions::None, spawn_event: 0,
        });
        for engine in [33738, 33739] {
            let engine = vehicle(engine);
            assert_eq!(engine[4..], vehicle(2191)[4..]);
            assert!(matches!(EntityTypeSpawnData::read_from(&mut &engine[..], &SerdeContext::default()),
                Ok(EntityTypeSpawnData::RidingHorse { .. })));
        }
    }

    #[test]
    fn an_escort_has_no_name_of_its_owner() {
        use crate::movement::MovementType;
        use crate::world::{ActionState, AliveState, BodyState};
        ensure_test_ref_ids();
        for ref_id in [22657, 22658] {
            let escort = || EntityTypeSpawnData::Escort {
                ref_id, unique_id: 20, position: Position::new(1, 2., 3., 4., 5),
                movement: EntityMovementState::Standing { movement_type: MovementType::Running, unknown: 0, angle: 0 },
                entity_state: EntityState {
                    alive: AliveState::Alive, unknown1: 0, action_state: ActionState::None, body_state: BodyState::None,
                    unknown2: 0, walk_speed: 23., run_speed: 100., berserk_speed: 100., active_buffs: vec![],
                },
                interaction_options: InteractOptions::None, owner: 7, spawn_event: None,
            };
            let mut single = bytes::BytesMut::new();
            EntitySpawn::new(escort()).data.write_to(&mut single, &SerdeContext::default()).unwrap();
            // The end of the state, no buffs, no options, the owner and the event.
            assert!(single.ends_with(&[&100f32.to_le_bytes()[..], b"\0\0\x07\0\0\0\0"].concat()));
            let mut data = &single[..];
            assert!(matches!(EntityTypeSpawnData::read_from(&mut data, &SerdeContext::default()).unwrap(),
                EntityTypeSpawnData::Escort { owner: 7, spawn_event: Some(0), .. }));
            assert!(data.is_empty());
            let mut group = bytes::BytesMut::new();
            let context = SerdeContext::default();
            context.set(GroupEntityType::Spawn);
            GroupSpawnDataContent::spawn(escort()).write_to(&mut group, &context).unwrap();
            assert_eq!(group[..], single[..single.len() - 1]);
        }
    }

    #[cfg(feature = "v657")]
    #[test]
    fn unused_pet_scrolls_preserve_following_stack_and_reject_unhandled_states() {
        use crate::inventory::*;
        ensure_test_ref_ids();
        let context = SerdeContext::default();
        let mut wire = bytes::BytesMut::new();
        for (id, count) in [(7489, 1), (7488, 1), (5, 300)] {
            let item = ItemContentData::new_expendable(id, ExpendableItemContentData::new(count));
            let start = wire.len();
            item.write_to(&mut wire, &context).unwrap();
            assert_eq!(wire.len() - start, item.byte_size());
        }
        assert_eq!(&wire[..], &[0x41, 0x1d, 0, 0, 1, 0x40, 0x1d, 0, 0, 1, 5, 0, 0, 0, 44, 1]);
        let mut input = &wire[..];
        for id in [7489, 7488] {
            let item = ItemContentData::read_from(&mut input, &context).unwrap();
            assert_eq!(item.res_id, id);
            assert!(matches!(item.pet_state, Some(PetScrollState::Unused)));
            assert!(item.expendable_data.is_none());
        }
        let next = ItemContentData::read_from(&mut input, &context).unwrap();
        assert_eq!(next.expendable_data.unwrap().stack_size, 300);
        assert!(input.is_empty());
        wire[4] = 5;
        assert!(ItemContentData::read_from(&mut &wire[..], &context).is_err());
    }

    #[test]
    fn job_equipment_preserves_the_next_bag_entry_without_an_explicit_gear_id() {
        use crate::inventory::*;
        ensure_test_ref_ids();
        let context = SerdeContext::default();
        let gear = EquipmentItemContentData::new(
            4, 8, 32,
            vec![InventoryItemMagicData { packed: (2_u64 << 32) | 11 }],
            InventoryItemBindingData::sockets(&[-1, 0, -1]),
            InventoryItemBindingData::advanced(2),
            InventoryItemBindingData::new(3, 0),
            InventoryItemBindingData::new(4, 0),
        );
        let mut wire = bytes::BytesMut::new();
        ItemContentData::new_equipment(80_001, gear).write_to(&mut wire, &context).unwrap();
        ItemContentData::new_expendable(5, ExpendableItemContentData::new(17))
            .write_to(&mut wire, &context)
            .unwrap();
        let mut input = &wire[..];
        let first = ItemContentData::read_from(&mut input, &context).unwrap().equipment_data.unwrap();
        assert_eq!(first.magic[0].packed, (2_u64 << 32) | 11);
        assert_eq!(first.bindings_1.entries[0].slot, 1);
        assert_eq!(first.bindings_2.entries[0].packed, 2_u64 << 32);
        let next = ItemContentData::read_from(&mut input, &context).unwrap();
        assert_eq!(next.expendable_data.unwrap().stack_size, 17);
        assert!(input.is_empty());
    }

    #[test]
    fn multi_item_group_spawn_roundtrip_matches_v1696_cicitem() {
        ensure_test_ref_ids();
        let context = SerdeContext::default();
        let _catalog = WireEntityCatalog::install(&context);
        let start = GroupEntitySpawnStart::new(GroupSpawnType::Spawn, 3);
        let mut start_bytes = bytes::BytesMut::new();
        start.write_to(&mut start_bytes, &context).unwrap();

        let gold = EntityTypeSpawnData::gold(1, 250, 1001, Position::new(25000, 100.0, 10.0, 200.0, 0), None, 0);
        let equip = EntityTypeSpawnData::equipable_item(
            3632,
            3,
            1002,
            Position::new(25000, 102.0, 10.0, 200.0, 0),
            Some(500),
            0,
        );
        let potion = EntityTypeSpawnData::consumable_item(
            5,
            1003,
            Position::new(25000, 104.0, 10.0, 200.0, 0),
            None,
            0,
        );

        let group = GroupEntitySpawnData::new(vec![
            GroupSpawnDataContent::spawn(gold),
            GroupSpawnDataContent::spawn(equip),
            GroupSpawnDataContent::spawn(potion),
        ]);
        let mut bytes = bytes::BytesMut::new();
        group.write_to(&mut bytes, &context).unwrap();
        // Matches CICItem::ReadSpawn (0x00D38280) with no 0x3015-only source/source_id trailer:
        // Gold(None)=30B, Equipment(Some)=31B, Consumable(None)=26B -> 87B total.
        assert_eq!(bytes.len(), 30 + 31 + 26);

        let decode_ctx = SerdeContext::default();
        let _decode_catalog = WireEntityCatalog::install(&decode_ctx);
        GroupEntitySpawnStart::read_from(&mut std::io::Cursor::new(start_bytes.as_ref()), &decode_ctx).unwrap();
        let mut cursor = std::io::Cursor::new(bytes.as_ref());
        let decoded = GroupEntitySpawnData::read_from(&mut cursor, &decode_ctx).unwrap();
        assert_eq!(cursor.position() as usize, bytes.len());
        assert_eq!(decoded.content.len(), 3);
    }

    /// 0x00DD8680 reads the hot keys, three name lists, two u32 and two u8,
    /// then the attendance events.
    #[test]
    fn block_lists_sit_between_hotkeys_and_attendance() {
        let bag = || BagContent::new(5, Vec::new());
        let mut spawn = CharacterSpawn::new(
            0, 1907, 0, 1, 1, 0, 0, 0, 0, 0, 0, 1, 1, false, 0, 0, 0, 0, 0, 0,
            Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap(),
            0, 110, bag(), bag(), vec![], vec![], vec![], vec![], 7,
            Position::new(25000, 1.0, 2.0, 3.0, 0),
            EntityMovementState::standing(crate::movement::MovementType::Running, 0, 0),
            EntityState::new(
                crate::world::AliveState::Alive,
                crate::world::ActionState::None,
                crate::world::BodyState::None,
                16.0, 50.0, 100.0, vec![],
            ),
            "Tester".into(), JobInformation::empty(), 0, None, 0xff, 1, false, vec![],
        );
        let ctx = SerdeContext::default();
        let _catalog = WireEntityCatalog::install(&ctx);
        let encode = |spawn: &CharacterSpawn| {
            let mut bytes = bytes::BytesMut::new();
            spawn.write_to(&mut bytes, &ctx).unwrap();
            bytes.to_vec()
        };
        let rest = [1, 0, 1, 0, 2, 0, 0, 0, 3, 0x9f, 0];
        let empty = encode(&spawn);
        assert!(empty.ends_with(&[&[0; 4][..], &rest].concat()));
        spawn.blocked_mail = vec!["A".into()];
        spawn.blocked_party_matching = vec!["Bc".into()];
        let filled = encode(&spawn);
        let start = empty.len() - rest.len() - 3;
        assert_eq!(filled[..start], empty[..start]);
        assert_eq!(filled[start..], [&[1, 1, 0, b'A', 0, 1, 2, 0, b'B', b'c'][..], &rest].concat());
    }

    /// 009DF1F0 reads the same bytes in every body state. A second byte behind the berserk
    /// state moved all that follows, so the client took 0x42, the end of the speed 100.0,
    /// for the number of buffs and closed at the first one (009DF4F7).
    #[test]
    fn the_berserk_mode_does_not_move_the_rest_of_a_spawn() {
        use crate::world::{ActionState, AliveState, BodyState};
        ensure_test_ref_ids();
        let context = connection();
        let position = || Position::new(25000, 887.0, -35.0, 1055.0, 0);
        let standing = || EntityMovementState::standing(crate::movement::MovementType::Running, 0, 0);
        let state = |body| {
            let buffs = vec![crate::world::ActiveBuffData::new(7131, 9)];
            EntityState::new(AliveState::Alive, ActionState::None, body, 32.0, 100.0, 100.0, buffs)
        };
        let own = |body| {
            let bag = || BagContent::new(5, Vec::new());
            let spawn = CharacterSpawn::new(
                0, 1907, 0, 1, 1, 0, 0, 0, 0, 0, 0, 1, 1, false, 0, 0, 0, 0, 0, 0,
                Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap(),
                0, 110, bag(), bag(), vec![], vec![], vec![], vec![], 7,
                position(), standing(), state(body),
                "Tester".into(), JobInformation::empty(), 0, None, 0xff, 1, false, vec![],
            );
            let mut bytes = bytes::BytesMut::new();
            spawn.write_to(&mut bytes, &context).unwrap();
            assert_eq!(bytes.len(), spawn.byte_size());
            bytes.to_vec()
        };
        let other = |body| {
            let spawn = EntityTypeSpawnData::character(
                14717, 68, 0, PvpCape::None, true, 49, vec![], 5, vec![], None, 1514,
                position(), standing(), state(body),
                "Tester".into(), PlayerKillState::None, String::new(), GuildInformation::default(),
            );
            let mut bytes = bytes::BytesMut::new();
            spawn.write_to(&mut bytes, &context).unwrap();
            assert_eq!(bytes.len(), spawn.byte_size());
            bytes.to_vec()
        };
        let ways: [&dyn Fn(BodyState) -> Vec<u8>; 2] = [&own, &other];
        for bytes_of in ways {
            let calm = bytes_of(BodyState::None);
            for (body, code) in [(BodyState::Berserk { enhanced: false }, 1), (BodyState::Stealth, 6)] {
                let bytes = bytes_of(body);
                assert_eq!(bytes.len(), calm.len(), "{body:?}");
                let changed: Vec<_> = (0..calm.len()).filter(|&at| bytes[at] != calm[at]).collect();
                assert_eq!(changed.len(), 1, "{body:?}");
                // The state, one flag, then the walking speed.
                assert_eq!(bytes[changed[0]..changed[0] + 6], [&[code, 0][..], &32f32.to_le_bytes()].concat());
            }
        }
        let bytes = other(BodyState::Berserk { enhanced: false });
        let mut input = &bytes[..];
        let read = EntityTypeSpawnData::read_from(&mut input, &context).unwrap();
        assert!(input.is_empty());
        let EntityTypeSpawnData::Character { entity_state, .. } = read else { unreachable!() };
        assert_eq!(entity_state.body_state, BodyState::Berserk { enhanced: false });
        assert_eq!((entity_state.walk_speed, entity_state.active_buffs[0].id), (32.0, 7131));
    }

    /// The change of the state has the second byte, and only for the berserk mode (00DDA3E0).
    #[test]
    fn a_change_to_the_berserk_mode_keeps_its_second_byte() {
        use crate::world::{BodyState, EntityUpdateState};
        for (body, rest) in [
            (BodyState::None, &[4, 0][..]),
            (BodyState::Stealth, &[4, 6]),
            (BodyState::Berserk { enhanced: false }, &[4, 1, 0]),
            (BodyState::Berserk { enhanced: true }, &[4, 1, 1]),
        ] {
            let mut bytes = bytes::BytesMut::new();
            let update = EntityUpdateState::body(7, body);
            update.write_to(&mut bytes, &SerdeContext::default()).unwrap();
            assert_eq!(bytes[..], [&[7, 0, 0, 0][..], rest].concat());
            assert_eq!(update.byte_size(), bytes.len());
        }
    }

    /// 00A114E0 reads the title and the decoration between the guild and the
    /// byte at 00A11F0E, and only behind the value 3.
    #[test]
    fn a_stall_adds_its_sign_right_after_the_guild() {
        ensure_test_ref_ids();
        let ctx = SerdeContext::default();
        let spawn = || {
            EntityTypeSpawnData::character(
                14717, 68, 0, PvpCape::None, true, 49, vec![], 5, vec![], None, 1514,
                Position::new(25000, 887.0, -35.0, 1055.0, 0),
                EntityMovementState::standing(crate::movement::MovementType::Running, 0, 0),
                EntityState::new(
                    crate::world::AliveState::Alive,
                    crate::world::ActionState::None,
                    crate::world::BodyState::None,
                    16.0, 50.0, 100.0, vec![],
                ),
                "Tester".into(), PlayerKillState::None, String::new(), GuildInformation::default(),
            )
        };
        let bytes = |data: &EntityTypeSpawnData| {
            let mut out = bytes::BytesMut::new();
            data.write_to(&mut out, &ctx).unwrap();
            assert_eq!(out.len(), data.byte_size());
            out.to_vec()
        };
        let plain = bytes(&spawn());
        let sign = StallSign { title: "ab".into(), decoration: 9 };
        let seller = bytes(&spawn().with_stall(Some(sign.clone())));
        // Behind the guild: two bytes, two u32 and two more bytes.
        let tail = plain.len() - 12;
        assert_eq!(seller[tail..tail + 8], [2, 0, b'a', b'b', 9, 0, 0, 0]);
        assert_eq!(seller[tail + 8..], plain[tail..]);
        // A look stands behind the avatar items, one flag byte and then the block of 3207.
        let person = crate::world::CopiedBody { scale: 68, items: vec![3632] };
        for (look, block) in [
            (crate::world::Look { model: 1933, person: None }, &[1, 0x8d, 7, 0, 0][..]),
            (crate::world::Look { model: 14717, person: Some(person) }, &[1, 0x7d, 0x39, 0, 0, 68, 1, 0x30, 0x0e, 0, 0]),
        ] {
            let mut changed = spawn();
            let EntityTypeSpawnData::Character { look: place, .. } = &mut changed else { unreachable!() };
            *place = Some(look.clone());
            let changed = bytes(&changed);
            let at = (0..).find(|&i| plain[i] != changed[i]).unwrap();
            assert_eq!(changed[at..at + block.len()], *block);
            assert_eq!(changed[at + block.len()..], plain[at + 1..]);
            let mut input = &changed[..];
            let decoded = EntityTypeSpawnData::read_from(&mut input, &ctx).unwrap();
            assert!(input.is_empty());
            assert!(matches!(decoded, EntityTypeSpawnData::Character { look: Some(read), .. } if read == look));
        }
        let flag: Vec<_> = (0..tail).filter(|&i| plain[i] != seller[i]).collect();
        assert_eq!(flag.len(), 1);
        assert_eq!((plain[flag[0]], seller[flag[0]]), (0, STALL_FLAG));
        let mut input = &seller[..];
        let decoded = EntityTypeSpawnData::read_from(&mut input, &ctx).unwrap();
        assert!(input.is_empty());
        assert!(matches!(decoded, EntityTypeSpawnData::Character { stall: Some(read), .. } if read == sign));
    }

    #[test]
    fn character_spawn_wire_roundtrip_matches_v1696_cicuser() {
        ensure_test_ref_ids();

        let equipment = TEST_EQUIPPED_GEAR.into_iter().map(|id| CharacterSpawnEquipmentItem::new(id, 0)).collect();
        let mut char_spawn = EntityTypeSpawnData::character(
            14717,
            68,
            0,
            PvpCape::None,
            true,
            49,
            equipment,
            5,
            vec![],
            None,
            1514,
            Position::new(25000, 887.0, -35.498436, 1055.0, 65535),
            EntityMovementState::standing(crate::movement::MovementType::Running, 0, 65535),
            EntityState::new(
                crate::world::AliveState::Alive,
                crate::world::ActionState::None,
                crate::world::BodyState::None,
                16.0,
                50.0,
                100.0,
                vec![],
            ),
            "Tester".to_string(),
            PlayerKillState::None,
            String::new(),
            GuildInformation::empty(),
        );

        let context = SerdeContext::default();
        let mut bytes = bytes::BytesMut::new();
        char_spawn.write_to(&mut bytes, &context).unwrap();

        assert_eq!(bytes.len(), 144);
        // Scale, berserk level, cape, fortress war mark, beginner mark and bag size.
        assert_eq!(&bytes[4..10], &[68, 0, 0, 0, 1, 49]);

        let mut cursor = std::io::Cursor::new(bytes.as_ref());
        let decoded = EntityTypeSpawnData::read_from(&mut cursor, &context).unwrap();
        assert_eq!(cursor.position(), 144);

        if let EntityTypeSpawnData::Character { ref_id, name, unique_id, beginner, .. } = decoded {
            assert_eq!(ref_id, 14717);
            assert_eq!(name, "Tester");
            assert_eq!(unique_id, 1514);
            assert!(beginner);
        } else {
            panic!("Expected EntityTypeSpawnData::Character");
        }

        let EntityTypeSpawnData::Character { equipment, .. } = &mut char_spawn else { unreachable!() };
        equipment.push(CharacterSpawnEquipmentItem::new(62, 0));
        let mut bytes = bytes::BytesMut::new();
        char_spawn.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes.len(), 148);
        assert_eq!(bytes[10], 9);
        // Arrow ID, avatar size and count, mask flag, and the observing client's next UID read.
        assert_eq!(&bytes[51..62], &[62, 0, 0, 0, 5, 0, 0, 234, 5, 0, 0]);
        bytes.extend_from_slice(&14717u32.to_le_bytes());
        let mut cursor = std::io::Cursor::new(bytes.as_ref());
        let decoded = EntityTypeSpawnData::read_from(&mut cursor, &context).unwrap();
        assert_eq!(cursor.position(), 148);
        assert_eq!(u32::read_from(&mut cursor, &context).unwrap(), 14717);
        let EntityTypeSpawnData::Character { equipment, .. } = decoded else { panic!("Expected character") };
        assert_eq!(equipment.last(), Some(&CharacterSpawnEquipmentItem { item_id: 62, upgrade_level: None }));
    }
}
