use crate::wire_entity::{WireEntityCatalog, WireEntityKind};
use bytes::BytesMut;
use skrillax_packet::Packet;
use skrillax_serde::__internal::byteorder::ReadBytesExt;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;
use std::io::Read;

#[derive(Clone, Eq, PartialEq, Copy, Serialize, Deserialize, ByteSize, Debug)]
pub enum PvpCape {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 1)]
    Red,
    #[silkroad(value = 2)]
    Gray,
    #[silkroad(value = 3)]
    Blue,
    #[silkroad(value = 4)]
    White,
    #[silkroad(value = 5)]
    Yellow,
}

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum AliveState {
    #[silkroad(value = 0)]
    Spawning,
    #[silkroad(value = 1)]
    Alive,
    #[silkroad(value = 2)]
    Dead,
}

/// 1.696 has two jobs (00C0E3A7). Traders became hunters.
#[derive(Clone, Eq, PartialEq, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum JobType {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 1)]
    Hunter,
    #[silkroad(value = 2)]
    Thief,
}

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum PlayerKillState {
    #[silkroad(value = 0xFF)]
    None,
    #[silkroad(value = 1)]
    Purple,
    #[silkroad(value = 2)]
    Red,
}

#[derive(Clone, Eq, PartialEq, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum ActiveScroll {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 1)]
    ReturnScroll,
    #[silkroad(value = 2)]
    JobScroll,
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug)]
pub enum InteractOptions {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 2)]
    Talk { options: Vec<u8> },
}

impl InteractOptions {
    pub fn talk(options: Vec<u8>) -> Self {
        InteractOptions::Talk { options }
    }
}

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum BodyState {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 1)]
    /// `enhanced` is the mode of several players together. The second look of a single player
    /// comes from the berserk level alone (`009DC2F0`, `00A1345F`).
    Berserk { enhanced: bool },
    #[silkroad(value = 2)]
    Untouchable,
    #[silkroad(value = 3)]
    GMInvincible,
    #[silkroad(value = 4)]
    GMInvisible,
    #[silkroad(value = 5)]
    Berserk2,
    #[silkroad(value = 6)]
    Stealth,
    #[silkroad(value = 7)]
    Invisible,
}

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum WeatherType {
    #[silkroad(value = 1)]
    Clear,
    #[silkroad(value = 2)]
    Rain,
    #[silkroad(value = 3)]
    Snow,
}

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum ActionState {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 2)]
    Walking,
    #[silkroad(value = 3)]
    Running,
    #[silkroad(value = 4)]
    Sitting,
}

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Serialize, ByteSize, Deserialize, Debug)]
#[silkroad(size = 2)]
pub enum TargetEntityError {
    // FIXME: this is not quite right.
    #[silkroad(value = 0x04)]
    InvalidTarget,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct TargetMonsterData {
    unknown: u32,
    #[cfg(not(feature = "v657"))]
    interact_data: Option<u8>,
    #[cfg(feature = "v657")]
    option_mask: u64,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub struct TargetNPCData {
    talk_options: Option<InteractOptions>,
}

/// Reader 00DC6520. The mask and the kind of NPC decide about the middle parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StandardNpcTargetMenu {
    pub option_mask: u64,
    /// Read exactly when the mask has the pulley bit (00DC6EC1): 2 open, 0 closed.
    pub gate_state: u16,
    pub flag_war: u8,
    /// Read exactly when the mask has the battle arena bit.
    pub battle_arena: u16,
    /// Follows `battle_arena`. One bit for each Battlefield of Infinity in the
    /// list of its menu entry (00D24060): solo 75 to 105, then party 75 to 105.
    /// Without it the client shows an empty list.
    pub battlefields: u16,
    /// Read exactly for `NPC_SURVIVAL_ARENA_MANAGER`.
    pub survival_arena: Option<SurvivalMenu>,
    /// Read exactly for the specialty traders, see `is_specialty_trader`. 0 or
    /// 1. What it switches is unknown (009256F0).
    pub trader: Option<u8>,
    /// Percent. The client reads it only for an NPC that pays taxes to a
    /// fortress (00DC7374) and ignores it for all others.
    pub fortress_tax: i16,
}

#[derive(Clone, Debug, Deserialize, Serialize, ByteSize, PartialEq, Eq)]
pub struct SurvivalMenu {
    pub entries: Vec<SurvivalMenuEntry>,
}

/// One kind of survival arena in the menu of its manager.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ByteSize, PartialEq, Eq)]
pub struct SurvivalMenuEntry {
    /// 0 party, 1 solo.
    pub kind: u8,
    pub open: Option<SurvivalMenuOpen>,
    /// Past seasons that the ranking window offers. 0 and 0 offers none, and
    /// the window calls the current one season 1 (00E310F0).
    pub first_season: u16,
    pub last_season: u16,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, ByteSize, PartialEq, Eq)]
pub struct SurvivalMenuOpen {
    /// The menu offers to join at 0 and to cancel at anything else (00D1C930).
    pub state: u8,
    /// Seconds after midnight.
    pub closes: Option<u32>,
}

/// The list in 00D98E70.
pub fn is_specialty_trader(code_name: &str) -> bool {
    let name = code_name.strip_prefix("NPC_");
    let town = name.and_then(|name| name.strip_suffix("_COMMERCE1").or_else(|| name.strip_suffix("_COMMERCE2")));
    matches!(town, Some("CH" | "WC" | "EU" | "CA" | "KT" | "SD" | "JUPITER" | "AR"))
}

impl StandardNpcTargetMenu {
    pub fn new(option_mask: u64) -> Self {
        Self {
            option_mask,
            gate_state: 0,
            flag_war: 0,
            battle_arena: 0,
            battlefields: 0,
            survival_arena: None,
            trader: None,
            fortress_tax: 0,
        }
    }

    fn has_pulley(&self) -> bool {
        self.option_mask & (1 << crate::fortress::NPC_MENU_BIT_PULLEY) != 0
    }

    fn has_battle_arena(&self) -> bool {
        self.option_mask & (1 << crate::battle_arena::NPC_MENU_BIT_BATTLE_ARENA) != 0
    }
}

impl ByteSize for StandardNpcTargetMenu {
    fn byte_size(&self) -> usize {
        let arena = if self.has_battle_arena() { 4 } else { 0 };
        let pulley = if self.has_pulley() { 2 } else { 0 };
        11 + arena + pulley + self.survival_arena.as_ref().map_or(0, ByteSize::byte_size) + usize::from(self.trader.is_some())
    }
}

impl Serialize for StandardNpcTargetMenu {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.option_mask.write_to(writer, ctx)?;
        if self.has_pulley() {
            self.gate_state.write_to(writer, ctx)?;
        }
        self.flag_war.write_to(writer, ctx)?;
        if self.has_battle_arena() {
            self.battle_arena.write_to(writer, ctx)?;
            self.battlefields.write_to(writer, ctx)?;
        }
        if let Some(entries) = &self.survival_arena {
            entries.write_to(writer, ctx)?;
        }
        self.trader.map_or(Ok(()), |trader| trader.write_to(writer, ctx))?;
        self.fortress_tax.write_to(writer, ctx)
    }
}

// B045 omits the model ID. Use the spawn catalog and the same Media data
// that identifies specialty traders on the server.
static TRADER_REFS: std::sync::OnceLock<std::collections::HashSet<u32>> = std::sync::OnceLock::new();
pub const SURVIVAL_MANAGER_REF: u32 = 41224;
/// The buildings in front of the Egypt temple. The reader compares their names (`00DC6BA4`, `00DC6BD9`).
pub const TEMPLE_GATES: [u32; 2] = [26993, 26994];
/// The building in front of the Pharaoh's Tomb, the only one with this block (`00DC6A3F`).
pub const TOMB_GATE_BUILDING: u32 = 25593;
/// `STORE_RC_TAHOMET_GATE`, the gate to the peak of Mount Roc.
pub const ROC_GATE_BUILDING: u32 = 24303;
/// The client keeps the numbers in an array of this size.
pub const MAX_TOMB_ENTRIES: usize = 5;

pub fn register_trader_refs<'a>(models: impl Iterator<Item = (u32, &'a str)>) {
    TRADER_REFS.get_or_init(|| models.filter(|(_, name)| is_specialty_trader(name)).map(|(id, _)| id).collect());
}

impl Deserialize for StandardNpcTargetMenu {
    fn read_from<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext) -> Result<Self, SerializationError> {
        Self::read_for(reader, ctx, 0)
    }
}

impl StandardNpcTargetMenu {
    fn read_for<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext, ref_id: u32) -> Result<Self, SerializationError> {
        let mut menu = Self::new(u64::read_from(reader, ctx)?);
        if menu.has_pulley() {
            menu.gate_state = u16::read_from(reader, ctx)?;
        }
        menu.flag_war = u8::read_from(reader, ctx)?;
        if menu.has_battle_arena() {
            menu.battle_arena = u16::read_from(reader, ctx)?;
            menu.battlefields = u16::read_from(reader, ctx)?;
        }
        if ref_id == SURVIVAL_MANAGER_REF {
            menu.survival_arena = Some(SurvivalMenu::read_from(reader, ctx)?);
        } else if TRADER_REFS.get().is_some_and(|refs| refs.contains(&ref_id)) {
            menu.trader = Some(u8::read_from(reader, ctx)?);
        }
        menu.fortress_tax = i16::read_from(reader, ctx)?;
        Ok(menu)
    }
}

pub const NPC_MENU_BIT_TALK_END: u8 = 0;
pub const NPC_MENU_BIT_SHOP: u8 = 1;
pub const NPC_MENU_BIT_TALK_START: u8 = 2;
pub const NPC_MENU_BIT_STORAGE: u8 = 3;
/// Makes the native shop show Repair and Repair All. Requests still use 0x703E.
pub const NPC_MENU_BIT_REPAIR: u8 = 4;
pub const GATE_MENU_BIT_RETURN_POINT: u8 = 7;
pub const GATE_MENU_BIT_TRAVEL: u8 = 8;
pub const NPC_MENU_BIT_WITHDRAW_SKILL: u8 = 10;
/// Adds no menu entry. The open shop takes transports only with it (00DBF3CE, 00CC5FF0, 00C8A7C5).
pub const NPC_MENU_BIT_BUYS_TRANSPORT: u8 = 11;
/// Entries of the menu in `TargetEntityResult::with_gate_rows` (00DC79B7).
pub const GATE_MENU_BIT_ROWS: u8 = 0x1a;
pub const NPC_MENU_BIT_GACHA: u8 = 15;
pub const NPC_MENU_BIT_GACHA_GUIDE: u8 = 16;
pub const NPC_MENU_BIT_AVATAR_MAGIC: u8 = 30;
pub const NPC_MENU_BIT_GACHA_PRE: u8 = 62;

pub const NPC_OPTION_TALK_END: u8 = 0;
pub const NPC_SHOP_OPTION: u8 = 1;
pub const NPC_OPTION_TALK_START: u8 = 2;
pub const NPC_OPTION_STORAGE: u8 = 3;
pub const NPC_OPTION_WITHDRAW_SKILL: u8 = 10;
pub const NPC_OPTION_GACHA_NOMAL: u8 = 15;
pub const NPC_OPTION_GACHA: u8 = 16;
pub const NPC_OPTION_AVATAR_MAGIC: u8 = 30;
pub const NPC_OPTION_GACHA_PRE: u8 = 62;

#[derive(Clone, Debug)]
pub struct TargetSuccessData {
    unique_id: u32,
    health: Option<u32>,
    monster_data: Option<TargetMonsterData>,
    npc_data: Option<TargetNPCData>,
    standard_npc_menu: Option<StandardNpcTargetMenu>,
    gate_menu: Option<(u64, Option<u16>)>,
    /// Traders with hunters, and thieves, behind one of the `TEMPLE_GATES`.
    gate_crowd: Option<(u16, u16)>,
    /// For each way of the `TOMB_GATE_BUILDING` the entries that are left. The client adds both numbers.
    tomb_entries: Option<Vec<(u8, u8)>>,
    /// The lowest and the highest level that the `ROC_GATE_BUILDING` lets in (00DC6D5C).
    gate_levels: Option<(u32, u32)>,
    /// The players inside and the most that fit, for the way to Seth (00DC6C9C).
    gate_places: Option<(u8, u8)>,
    /// One line each, behind a menu with `GATE_MENU_BIT_ROWS`. Any of them sends 705A with `Instance(0)`.
    gate_rows: Option<Vec<GateRow>>,
    /// Players have just the menu. Transports also have a health prefix.
    interaction_menu: Option<u64>,
    /// Behind the menu of a Guardian Stone (00DC6F18). An NPC has the same byte.
    stone_flag: Option<u8>,
}

/// Reader 00D1BC30.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum GateRow {
    /// "Move to the last location."
    #[silkroad(value = 0)]
    LastPlace,
    /// The key of a text.
    #[silkroad(value = 1)]
    Text(String),
    #[silkroad(value = 2)]
    Place { region: u16, position: [i32; 3] },
}

fn has_gate_rows(menu: u64) -> bool {
    menu & 1 << GATE_MENU_BIT_ROWS != 0
}

impl TargetSuccessData {
    fn wire_kind(&self, ctx: &SerdeContext) -> Result<WireEntityKind, SerializationError> {
        WireEntityCatalog::for_context(ctx)
            .lookup(self.unique_id)
            .map(|record| record.kind)
            .ok_or(SerializationError::UnknownVariation(
                u64::from(self.unique_id),
                "WireEntityCatalog unique_id",
            ))
    }

    fn validate_contextual_fields(&self, kind: WireEntityKind) -> Result<(), SerializationError> {
        let monster_expected = kind == WireEntityKind::Monster;
        if self.monster_data.is_some() != monster_expected {
            return Err(SerializationError::ConditionalPresenceMismatch {
                field: "monster_data",
                condition: monster_expected,
                present: self.monster_data.is_some(),
            });
        }

        let npc_expected = kind == WireEntityKind::Npc;
        if self.npc_data.is_some() != npc_expected {
            return Err(SerializationError::ConditionalPresenceMismatch {
                field: "npc_data",
                condition: npc_expected,
                present: self.npc_data.is_some(),
            });
        }

        let menu_expected = kind == WireEntityKind::StandardNpc;
        if self.standard_npc_menu.is_some() != menu_expected {
            return Err(SerializationError::ConditionalPresenceMismatch {
                field: "standard_npc_menu",
                condition: menu_expected,
                present: self.standard_npc_menu.is_some(),
            });
        }

        let gate_expected = matches!(kind, WireEntityKind::TeleportGate { .. });
        if self.gate_menu.is_some() != gate_expected {
            return Err(SerializationError::ConditionalPresenceMismatch {
                field: "gate_menu",
                condition: gate_expected,
                present: self.gate_menu.is_some(),
            });
        }

        let health_expected = matches!(kind, WireEntityKind::Other | WireEntityKind::GuardianStone);
        if (kind == WireEntityKind::Player || health_expected) && self.health.is_some() != health_expected {
            return Err(SerializationError::ConditionalPresenceMismatch {
                field: "health",
                condition: health_expected,
                present: self.health.is_some(),
            });
        }
        let flag_expected = kind == WireEntityKind::GuardianStone;
        if self.stone_flag.is_some() != flag_expected {
            return Err(SerializationError::ConditionalPresenceMismatch {
                field: "stone_flag",
                condition: flag_expected,
                present: self.stone_flag.is_some(),
            });
        }
        let menu_expected = matches!(kind, WireEntityKind::Player | WireEntityKind::Other | WireEntityKind::GuardianStone);
        if self.interaction_menu.is_some() != menu_expected {
            return Err(SerializationError::ConditionalPresenceMismatch {
                field: "interaction_menu",
                condition: menu_expected,
                present: self.interaction_menu.is_some(),
            });
        }

        Ok(())
    }

    pub fn standard_npc_menu(&self) -> Option<&StandardNpcTargetMenu> {
        self.standard_npc_menu.as_ref()
    }

    pub fn gate_menu(&self) -> Option<(u64, Option<u16>)> {
        self.gate_menu
    }

    pub fn tomb_entries(&self) -> Option<&[(u8, u8)]> {
        self.tomb_entries.as_deref()
    }

    pub fn gate_rows(&self) -> Option<&[GateRow]> {
        self.gate_rows.as_deref()
    }
}

fn check_tomb_entries(length: usize) -> Result<(), SerializationError> {
    if length > MAX_TOMB_ENTRIES {
        return Err(SerializationError::LengthOutOfRange {
            field: "tomb entries",
            actual: length,
            maximum: MAX_TOMB_ENTRIES as u64,
            width: 1,
        });
    }
    Ok(())
}

impl ByteSize for TargetSuccessData {
    fn byte_size(&self) -> usize {
        self.unique_id.byte_size()
            + usize::from(self.gate_menu.is_none() && !(self.interaction_menu.is_some() && self.health.is_none()))
            + self.health.as_ref().map(ByteSize::byte_size).unwrap_or(0)
            + self.monster_data.as_ref().map(ByteSize::byte_size).unwrap_or(0)
            + self.npc_data.as_ref().map(ByteSize::byte_size).unwrap_or(0)
            + self.standard_npc_menu.as_ref().map(ByteSize::byte_size).unwrap_or(0)
            + self.gate_crowd.map_or(0, |_| 4)
            + self.tomb_entries.as_ref().map_or(0, |entries| 1 + 2 * entries.len())
            + self.gate_levels.map_or(0, |_| 8)
            + self.gate_places.map_or(0, |_| 2)
            + self.gate_menu.map_or(0, |(_, tax)| if tax.is_some() { 10 } else { 8 })
            + self.gate_rows.as_ref().map_or(0, |rows| 1 + rows.iter().map(ByteSize::byte_size).sum::<usize>())
            + self.interaction_menu.as_ref().map(ByteSize::byte_size).unwrap_or(0)
            + usize::from(self.stone_flag.is_some())
    }
}

impl Serialize for TargetSuccessData {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        let kind = self.wire_kind(ctx)?;
        self.validate_contextual_fields(kind)?;

        self.unique_id.write_to(writer, ctx)?;
        // CICUser skips the entire health block (00DC67CC jumps to 00DC68EB).
        match self.health {
            Some(health) => {
                1u8.write_to(writer, ctx)?;
                health.write_to(writer, ctx)?;
            },
            None if matches!(kind, WireEntityKind::Player | WireEntityKind::TeleportGate { .. }) => {},
            None => 0u8.write_to(writer, ctx)?,
        }

        match kind {
            WireEntityKind::Monster => self
                .monster_data
                .as_ref()
                .expect("validated monster target data")
                .write_to(writer, ctx)?,
            WireEntityKind::Npc => self
                .npc_data
                .as_ref()
                .expect("validated NPC target data")
                .write_to(writer, ctx)?,
            WireEntityKind::StandardNpc => self
                .standard_npc_menu
                .as_ref()
                .expect("validated standard NPC menu")
                .write_to(writer, ctx)?,
            WireEntityKind::TeleportGate { has_tax } => {
                let (menu, tax) = self.gate_menu.expect("validated gate menu");
                if tax.is_some() != has_tax {
                    return Err(SerializationError::ConditionalPresenceMismatch {
                        field: "gate_tax",
                        condition: has_tax,
                        present: tax.is_some(),
                    });
                }
                let ref_id = WireEntityCatalog::for_context(ctx).lookup(self.unique_id).map(|record| record.ref_id);
                let crowd_expected = ref_id.is_some_and(|id| TEMPLE_GATES.contains(&id));
                if self.gate_crowd.is_some() != crowd_expected {
                    return Err(SerializationError::ConditionalPresenceMismatch {
                        field: "gate_crowd",
                        condition: crowd_expected,
                        present: self.gate_crowd.is_some(),
                    });
                }
                let entries_expected = ref_id == Some(TOMB_GATE_BUILDING);
                if self.tomb_entries.is_some() != entries_expected {
                    return Err(SerializationError::ConditionalPresenceMismatch {
                        field: "tomb_entries",
                        condition: entries_expected,
                        present: self.tomb_entries.is_some(),
                    });
                }
                if let Some(entries) = &self.tomb_entries {
                    check_tomb_entries(entries.len())?;
                    (entries.len() as u8).write_to(writer, ctx)?;
                    for (free, bought) in entries {
                        free.write_to(writer, ctx)?;
                        bought.write_to(writer, ctx)?;
                    }
                }
                if let Some((traders, thieves)) = self.gate_crowd {
                    traders.write_to(writer, ctx)?;
                    thieves.write_to(writer, ctx)?;
                }
                let levels_expected = ref_id == Some(ROC_GATE_BUILDING);
                if self.gate_levels.is_some() != levels_expected {
                    return Err(SerializationError::ConditionalPresenceMismatch {
                        field: "gate_levels",
                        condition: levels_expected,
                        present: self.gate_levels.is_some(),
                    });
                }
                if let Some((lowest, highest)) = self.gate_levels {
                    lowest.write_to(writer, ctx)?;
                    highest.write_to(writer, ctx)?;
                }
                let places_expected = ref_id == Some(crate::egypt_temple::SETH_GATE_BUILDING);
                if self.gate_places.is_some() != places_expected {
                    return Err(SerializationError::ConditionalPresenceMismatch {
                        field: "gate_places",
                        condition: places_expected,
                        present: self.gate_places.is_some(),
                    });
                }
                if let Some((inside, most)) = self.gate_places {
                    inside.write_to(writer, ctx)?;
                    most.write_to(writer, ctx)?;
                }
                let rows = self.gate_rows.as_deref().unwrap_or_default();
                if self.gate_rows.is_some() != has_gate_rows(menu) || rows.len() > usize::from(u8::MAX) {
                    return Err(SerializationError::ConditionalPresenceMismatch {
                        field: "gate_rows",
                        condition: has_gate_rows(menu),
                        present: self.gate_rows.is_some(),
                    });
                }
                menu.write_to(writer, ctx)?;
                if let Some(tax) = tax {
                    tax.write_to(writer, ctx)?;
                }
                if has_gate_rows(menu) {
                    (rows.len() as u8).write_to(writer, ctx)?;
                    for row in rows {
                        row.write_to(writer, ctx)?;
                    }
                }
            },
            WireEntityKind::Player | WireEntityKind::Other | WireEntityKind::GuardianStone => {
                self.interaction_menu.expect("validated interaction menu").write_to(writer, ctx)?;
                if let Some(flag) = self.stone_flag {
                    flag.write_to(writer, ctx)?;
                }
            },
        }

        Ok(())
    }
}

impl Deserialize for TargetSuccessData {
    fn read_from<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext) -> Result<Self, SerializationError>
    where
        Self: Sized,
    {
        let unique_id = u32::read_from(reader, ctx)?;
        let record = WireEntityCatalog::for_context(ctx)
            .lookup(unique_id)
            .ok_or(SerializationError::UnknownVariation(
                u64::from(unique_id),
                "WireEntityCatalog unique_id",
            ))?;
        let kind = record.kind;
        let mask = match kind {
            WireEntityKind::Player | WireEntityKind::TeleportGate { .. } => 0,
            _ => u8::read_from(reader, ctx)?,
        };
        let health = match mask {
            0 => None,
            1 => Some(u32::read_from(reader, ctx)?),
            value => {
                return Err(SerializationError::InvalidPresenceMarker {
                    field: "health",
                    value: u64::from(value),
                });
            },
        };

        let mut result = Self {
            unique_id,
            health,
            monster_data: None,
            npc_data: None,
            standard_npc_menu: None,
            gate_menu: None,
            gate_crowd: None,
            tomb_entries: None,
            gate_levels: None,
            gate_places: None,
            gate_rows: None,
            interaction_menu: None,
            stone_flag: None,
        };
        match kind {
            WireEntityKind::Monster => result.monster_data = Some(TargetMonsterData::read_from(reader, ctx)?),
            WireEntityKind::Npc => result.npc_data = Some(TargetNPCData::read_from(reader, ctx)?),
            WireEntityKind::StandardNpc => {
                result.standard_npc_menu = Some(StandardNpcTargetMenu::read_for(reader, ctx, record.ref_id)?);
            },
            WireEntityKind::TeleportGate { has_tax } => {
                if TEMPLE_GATES.contains(&record.ref_id) {
                    result.gate_crowd = Some((u16::read_from(reader, ctx)?, u16::read_from(reader, ctx)?));
                }
                if record.ref_id == TOMB_GATE_BUILDING {
                    let count = usize::from(u8::read_from(reader, ctx)?);
                    check_tomb_entries(count)?;
                    let mut entries = Vec::with_capacity(count);
                    for _ in 0..count {
                        entries.push((u8::read_from(reader, ctx)?, u8::read_from(reader, ctx)?));
                    }
                    result.tomb_entries = Some(entries);
                }
                if record.ref_id == ROC_GATE_BUILDING {
                    result.gate_levels = Some((u32::read_from(reader, ctx)?, u32::read_from(reader, ctx)?));
                }
                if record.ref_id == crate::egypt_temple::SETH_GATE_BUILDING {
                    result.gate_places = Some((u8::read_from(reader, ctx)?, u8::read_from(reader, ctx)?));
                }
                let menu = u64::read_from(reader, ctx)?;
                let tax = if has_tax { Some(u16::read_from(reader, ctx)?) } else { None };
                result.gate_menu = Some((menu, tax));
                if has_gate_rows(menu) {
                    let count = u8::read_from(reader, ctx)?;
                    result.gate_rows = Some((0..count).map(|_| GateRow::read_from(reader, ctx)).collect::<Result<_, _>>()?);
                }
            },
            WireEntityKind::Player | WireEntityKind::Other | WireEntityKind::GuardianStone => {
                result.interaction_menu = Some(u64::read_from(reader, ctx)?);
                if kind == WireEntityKind::GuardianStone {
                    result.stone_flag = Some(u8::read_from(reader, ctx)?);
                }
            },
        }
        Ok(result)
    }
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Debug)]
pub enum TargetEntityResult {
    #[silkroad(value = 2)]
    Failure { error: TargetEntityError },
    #[silkroad(value = 1)]
    Success(TargetSuccessData),
}

impl TargetEntityResult {
    pub fn failure(error: TargetEntityError) -> Self {
        TargetEntityResult::Failure { error }
    }

    /// A selected peer receives no NPC options or private health data.
    pub fn success_player(unique_id: u32) -> Self {
        Self::interaction(unique_id, None)
    }

    /// A transport: the health and 64 menu options, none of them set (00DC6520).
    /// The monster's extra u32 is absent. The u16 at the end belongs to objects
    /// of a fortress town, and no transport is one.
    pub fn success_transport(unique_id: u32, health: u32) -> Self {
        Self::interaction(unique_id, Some(health))
    }

    /// The Guardian Stone of a battlefield, without any menu option.
    pub fn success_guardian_stone(unique_id: u32, health: u32) -> Self {
        let mut result = Self::interaction(unique_id, Some(health));
        if let Self::Success(data) = &mut result {
            data.stone_flag = Some(0);
        }
        result
    }

    fn interaction(unique_id: u32, health: Option<u32>) -> Self {
        Self::Success(TargetSuccessData {
            unique_id,
            health,
            monster_data: None,
            npc_data: None,
            standard_npc_menu: None,
            gate_menu: None,
            gate_crowd: None,
            tomb_entries: None,
            gate_levels: None,
            gate_places: None,
            gate_rows: None,
            interaction_menu: Some(0),
            stone_flag: None,
        })
    }

    pub fn success_monster(unique_id: u32, health: u32) -> Self {
        TargetEntityResult::Success(TargetSuccessData {
            unique_id,
            health: Some(health),
            monster_data: Some(TargetMonsterData {
                unknown: 0,
                #[cfg(feature = "v657")]
                option_mask: 0,
                #[cfg(not(feature = "v657"))]
                interact_data: Some(5),
            }),
            npc_data: None,
            standard_npc_menu: None,
            gate_menu: None,
            gate_crowd: None,
            tomb_entries: None,
            gate_levels: None,
            gate_places: None,
            gate_rows: None,
            interaction_menu: None,
            stone_flag: None,
        })
    }

    #[cfg(not(feature = "v657"))]
    pub fn success_npc(unique_id: u32) -> Self {
        TargetEntityResult::Success(TargetSuccessData {
            unique_id,
            health: None,
            monster_data: None,
            npc_data: Some(TargetNPCData {
                talk_options: Some(InteractOptions::None),
            }),
            standard_npc_menu: None,
            gate_menu: None,
            gate_crowd: None,
            tomb_entries: None,
            gate_levels: None,
            gate_places: None,
            gate_rows: None,
            interaction_menu: None,
            stone_flag: None,
        })
    }

    pub fn success_standard_npc(unique_id: u32, is_shop: bool) -> Self {
        let mut option_mask = (1u64 << NPC_MENU_BIT_TALK_END) | (1u64 << NPC_MENU_BIT_TALK_START);
        if is_shop {
            option_mask |= 1u64 << NPC_MENU_BIT_SHOP;
        }
        Self::success_standard_npc_with_mask(unique_id, option_mask)
    }

    pub fn success_standard_npc_with_mask(unique_id: u32, option_mask: u64) -> Self {
        Self::success_standard_npc_with_menu(unique_id, StandardNpcTargetMenu::new(option_mask))
    }

    pub fn success_standard_npc_with_menu(unique_id: u32, menu: StandardNpcTargetMenu) -> Self {
        TargetEntityResult::Success(TargetSuccessData {
            unique_id,
            health: None,
            monster_data: None,
            npc_data: None,
            standard_npc_menu: Some(menu),
            gate_menu: None,
            gate_crowd: None,
            tomb_entries: None,
            gate_levels: None,
            gate_places: None,
            gate_rows: None,
            interaction_menu: None,
            stone_flag: None,
        })
    }

    pub fn with_fortress_tax(mut self, percent: i16) -> Self {
        if let Self::Success(TargetSuccessData { standard_npc_menu: Some(menu), .. }) = &mut self {
            menu.fortress_tax = percent;
        }
        self
    }

    /// The two buildings of the Egypt temple show how many players of each job union are inside.
    pub fn with_gate_crowd(mut self, traders: u16, thieves: u16) -> Self {
        if let Self::Success(data) = &mut self {
            data.gate_crowd = Some((traders, thieves));
        }
        self
    }

    /// The building in front of the Pharaoh's Tomb shows the entries that are left for each of its ways:
    /// the free ones, and those from tickets (inferred). At most `MAX_TOMB_ENTRIES`.
    pub fn with_tomb_entries(mut self, entries: Vec<(u8, u8)>) -> Self {
        if let Self::Success(data) = &mut self {
            data.tomb_entries = Some(entries);
        }
        self
    }

    /// The gate to the peak of Mount Roc says "Entering Lv limit".
    pub fn with_gate_levels(mut self, lowest: u32, highest: u32) -> Self {
        if let Self::Success(data) = &mut self {
            data.gate_levels = Some((lowest, highest));
        }
        self
    }

    pub fn with_gate_places(mut self, inside: u8, most: u8) -> Self {
        if let Self::Success(data) = &mut self {
            data.gate_places = Some((inside, most));
        }
        self
    }

    /// The lines of the gate to the Forgotten World.
    pub fn with_gate_rows(mut self, rows: Vec<GateRow>) -> Self {
        if let Self::Success(TargetSuccessData { gate_menu: Some((menu, _)), gate_rows, .. }) = &mut self {
            *menu |= 1 << GATE_MENU_BIT_ROWS;
            *gate_rows = Some(rows);
        }
        self
    }

    pub fn success_teleport_gate(unique_id: u32, menu: u64, tax: Option<u16>) -> Self {
        Self::Success(TargetSuccessData {
            unique_id,
            health: None,
            monster_data: None,
            npc_data: None,
            standard_npc_menu: None,
            gate_menu: Some((menu, tax)),
            gate_crowd: None,
            tomb_entries: None,
            gate_levels: None,
            gate_places: None,
            gate_rows: None,
            interaction_menu: None,
            stone_flag: None,
        })
    }
}

#[derive(Clone, Debug)]
pub struct EntityState {
    pub alive: AliveState,
    pub unknown1: u8,
    pub action_state: ActionState,
    pub body_state: BodyState,
    pub unknown2: u8,
    pub walk_speed: f32,
    pub run_speed: f32,
    /// Legacy field name. For players this is action duration in percent,
    /// not the movement speed used by the server during Berserk.
    pub berserk_speed: f32,
    pub active_buffs: Vec<ActiveBuffData>,
}

impl EntityState {
    /// The 1.696 spawn reader (009DF33E) sets playback to 100 / this value.
    /// Movement modifiers must not stretch attack animations on world entry.
    pub const NORMAL_PLAYER_ACTION_DURATION: f32 = 100.0;

    pub fn new(
        alive: AliveState,
        action_state: ActionState,
        body_state: BodyState,
        walk_speed: f32,
        run_speed: f32,
        berserk_speed: f32,
        active_buffs: Vec<ActiveBuffData>,
    ) -> Self {
        EntityState {
            alive,
            unknown1: 0,
            action_state,
            body_state,
            unknown2: 0,
            walk_speed,
            run_speed,
            berserk_speed,
            active_buffs,
        }
    }
}

/// The body state is one byte here (009DF1F0). Only its change in 30BF has a second one for
/// the berserk mode. The client itself puts 0 in its place after a spawn (009DE8D0).
impl ByteSize for EntityState {
    fn byte_size(&self) -> usize {
        18 + self.active_buffs.iter().map(ByteSize::byte_size).sum::<usize>()
    }
}

impl Serialize for EntityState {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.alive.write_to(writer, ctx)?;
        self.unknown1.write_to(writer, ctx)?;
        self.action_state.write_to(writer, ctx)?;
        let body = writer.len();
        self.body_state.write_to(writer, ctx)?;
        writer.truncate(body + 1);
        self.unknown2.write_to(writer, ctx)?;
        self.walk_speed.write_to(writer, ctx)?;
        self.run_speed.write_to(writer, ctx)?;
        self.berserk_speed.write_to(writer, ctx)?;
        (self.active_buffs.len() as u8).write_to(writer, ctx)?;
        self.active_buffs.iter().try_for_each(|buff| buff.write_to(writer, ctx))
    }
}

impl Deserialize for EntityState {
    fn read_from<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext) -> Result<Self, SerializationError> {
        Ok(EntityState {
            alive: AliveState::read_from(reader, ctx)?,
            unknown1: u8::read_from(reader, ctx)?,
            action_state: ActionState::read_from(reader, ctx)?,
            // The 0 stands for the byte that only 30BF has.
            body_state: BodyState::read_from(&mut &[u8::read_from(reader, ctx)?, 0][..], ctx)?,
            unknown2: u8::read_from(reader, ctx)?,
            walk_speed: f32::read_from(reader, ctx)?,
            run_speed: f32::read_from(reader, ctx)?,
            berserk_speed: f32::read_from(reader, ctx)?,
            active_buffs: {
                let count = u8::read_from(reader, ctx)?;
                (0..count).map(|_| ActiveBuffData::read_from(reader, ctx)).collect::<Result<_, _>>()?
            },
        })
    }
}

/// Skills whose buff carries one more byte: did its bearer cast it? The 1.696
/// client reads that byte in B0BD (00DCDA90) and in the buff list of a spawn
/// (009DF1F0) when the skill has the parameter `efta`. These are the songs and
/// dances of the bard and the group recovery of the cleric.
const ROLE_SKILLS: [std::ops::RangeInclusive<u32>; 15] = [
    9746..=9766, 9777..=9785, 9932..=9969, 10228..=10241, 36767..=36782,
    36803..=36824, 37128..=37129, 37132..=37133, 37136..=37137, 37140..=37141,
    37144..=37145, 37148..=37149, 37152..=37153, 37156..=37157, 37168..=37170,
];

pub fn buff_has_role(skill_id: u32) -> bool {
    ROLE_SKILLS.iter().any(|range| range.contains(&skill_id))
}

/// Skills with `hitm`, all ranks of Scorn. The client reads the player who
/// scorned the bearer (00DCDC04) and turns the own character to that player.
/// If it does not know them it stops (00DCDCA9), so they have to be in sight.
const SCORN_SKILLS: std::ops::RangeInclusive<u32> = 7921..=7928;

pub fn buff_names_scorner(skill_id: u32) -> bool {
    SCORN_SKILLS.contains(&skill_id)
}

/// Skills that ask for RPBU, STDU or DTDR (`getv`): hiding and poison of the
/// rogue, damage over time of the warlock. The client reads the milliseconds
/// that a passive adds to the time in the data (00DCDBB1, 00B83320).
const LONGER_SKILLS: [std::ops::RangeInclusive<u32>; 13] = [
    7929..=7938, 7957..=7967, 9105..=9265, 35905..=35906, 36434..=36438,
    36444..=36448, 36454..=36458, 36464..=36468, 36474..=36478, 36484..=36488,
    36494..=36498, 36504..=36508, 37078..=37079,
];

pub fn buff_has_added_time(skill_id: u32) -> bool {
    LONGER_SKILLS.iter().any(|range| range.contains(&skill_id))
}

/// The client only compares the byte with 1: 1 draws the effects of the caster,
/// everything else those of a receiver (00A20A29). Without the byte it assumes 2.
const OWN_BUFF: u8 = 1;
const RECEIVED_BUFF: u8 = 2;

/// One buff of somebody who comes into sight.
#[derive(Clone, Copy, Debug)]
pub struct ActiveBuffData {
    pub id: u32,
    pub token: u32,
    /// The bearer cast it, as in [`BuffAdded`].
    pub own: bool,
}

impl ActiveBuffData {
    pub fn new(id: u32, token: u32) -> Self {
        ActiveBuffData { id, token, own: false }
    }

    pub fn owned(self, own: bool) -> Self {
        Self { own, ..self }
    }
}

impl ByteSize for ActiveBuffData {
    fn byte_size(&self) -> usize {
        8 + usize::from(buff_has_role(self.id))
    }
}

impl Serialize for ActiveBuffData {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        self.id.write_to(writer, ctx)?;
        self.token.write_to(writer, ctx)?;
        if buff_has_role(self.id) {
            (if self.own { OWN_BUFF } else { RECEIVED_BUFF }).write_to(writer, ctx)?;
        }
        Ok(())
    }
}

impl Deserialize for ActiveBuffData {
    fn read_from<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext) -> Result<Self, SerializationError> {
        let buff = Self::new(u32::read_from(reader, ctx)?, u32::read_from(reader, ctx)?);
        Ok(buff.owned(buff_has_role(buff.id) && u8::read_from(reader, ctx)? == OWN_BUFF))
    }
}

/// B0BD as the 1.696 client reads it (00DCDA90): role, added time and scorner
/// only for the skills above, and the time left only with timer mode 0. The
/// list of buffs in a spawn message has the role alone (009DF1F0).
#[cfg(feature = "v657")]
#[derive(Clone, Copy, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0xB0BD)]
pub struct BuffAdded {
    pub entity: u32,
    pub skill_id: u32,
    pub token: u32,
    /// The bearer cast it. Written only for skills with a role byte.
    pub own: bool,
    /// Milliseconds that a passive added to the time in the data. The time left
    /// contains them. Written only for skills with an added time.
    pub longer_ms: u32,
    /// Unique ID of the player who scorned the bearer. Written only for Scorn.
    pub scorned_by: u32,
    /// Milliseconds, or `None` for a buff that lasts until it is switched off.
    pub remaining_ms: Option<u32>,
}

#[cfg(feature = "v657")]
impl ByteSize for BuffAdded {
    fn byte_size(&self) -> usize {
        let words = [buff_has_added_time(self.skill_id), buff_names_scorner(self.skill_id), self.remaining_ms.is_some()];
        13 + usize::from(buff_has_role(self.skill_id)) + 4 * words.into_iter().filter(|&written| written).count()
    }
}

#[cfg(feature = "v657")]
impl Serialize for BuffAdded {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        for word in [self.entity, self.skill_id, self.token] {
            word.write_to(writer, ctx)?;
        }
        if buff_has_role(self.skill_id) {
            (if self.own { OWN_BUFF } else { RECEIVED_BUFF }).write_to(writer, ctx)?;
        }
        if buff_has_added_time(self.skill_id) {
            self.longer_ms.write_to(writer, ctx)?;
        }
        if buff_names_scorner(self.skill_id) {
            self.scorned_by.write_to(writer, ctx)?;
        }
        u8::from(self.remaining_ms.is_none()).write_to(writer, ctx)?;
        self.remaining_ms.map_or(Ok(()), |left| left.write_to(writer, ctx))
    }
}

#[cfg(feature = "v657")]
impl Deserialize for BuffAdded {
    fn read_from<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext) -> Result<Self, SerializationError> {
        let (entity, skill_id) = (u32::read_from(reader, ctx)?, u32::read_from(reader, ctx)?);
        let token = u32::read_from(reader, ctx)?;
        let own = buff_has_role(skill_id) && u8::read_from(reader, ctx)? == OWN_BUFF;
        let longer_ms = if buff_has_added_time(skill_id) { u32::read_from(reader, ctx)? } else { 0 };
        let scorned_by = if buff_names_scorner(skill_id) { u32::read_from(reader, ctx)? } else { 0 };
        let timed = u8::read_from(reader, ctx)? == 0;
        let remaining_ms = if timed { Some(u32::read_from(reader, ctx)?) } else { None };
        Ok(Self { entity, skill_id, token, own, longer_ms, scorned_by, remaining_ms })
    }
}

/// The same packet for a buff that runs out. It is also what a reader of B0BD
/// gets: an endless buff arrives with timer mode 1 and no time left.
#[cfg(feature = "v657")]
#[derive(Clone, Copy, Packet, Debug)]
#[packet(opcode = 0xB0BD)]
pub struct TimedItemBuffAdded {
    pub entity: u32,
    pub skill_id: u32,
    pub token: u32,
    pub timer_mode: u8,
    /// Remaining duration in milliseconds (`0` = full duration).
    /// `sro_client.exe` computes `elapsed = total_ms - remaining_ms` when non-zero.
    pub remaining_ms: u32,
}

#[cfg(feature = "v657")]
impl From<TimedItemBuffAdded> for BuffAdded {
    fn from(buff: TimedItemBuffAdded) -> Self {
        let TimedItemBuffAdded { entity, skill_id, token, timer_mode, remaining_ms } = buff;
        Self { entity, skill_id, token, own: false, longer_ms: 0, scorned_by: 0, remaining_ms: (timer_mode == 0).then_some(remaining_ms) }
    }
}

#[cfg(feature = "v657")]
impl ByteSize for TimedItemBuffAdded {
    fn byte_size(&self) -> usize {
        BuffAdded::from(*self).byte_size()
    }
}

#[cfg(feature = "v657")]
impl Serialize for TimedItemBuffAdded {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        BuffAdded::from(*self).write_to(writer, ctx)
    }
}

#[cfg(feature = "v657")]
impl Deserialize for TimedItemBuffAdded {
    fn read_from<T: Read + ReadBytesExt>(reader: &mut T, ctx: &SerdeContext) -> Result<Self, SerializationError> {
        let BuffAdded { entity, skill_id, token, remaining_ms, .. } = BuffAdded::read_from(reader, ctx)?;
        Ok(Self {
            entity,
            skill_id,
            token,
            timer_mode: remaining_ms.is_none().into(),
            remaining_ms: remaining_ms.unwrap_or(0),
        })
    }
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0xB072)]
pub struct SingleBuffRemoved {
    pub count: u8,
    pub token: u32,
}

/// The mark of the trace skill, for the caster alone (00DCECA0). It ends with B072.
/// Skills with other data have one more number, but not this one.
#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0xB0BE)]
pub struct TraceStarted {
    pub skill_id: u32,
    pub token: u32,
    pub target: u32,
    pub name: String,
}

/// Where a traced player is, also out of sight (00DCC5E0, 01056410).
#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x3028)]
pub struct TracePosition {
    pub position: crate::movement::Position,
    pub entity: u32,
}

/// The model of a transformed player, here and in the spawn (00A110DF).
#[derive(Clone, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
pub struct Look {
    pub model: u32,
    #[silkroad(when = "crate::spawn::is_character_ref(model)")]
    pub person: Option<CopiedBody>,
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Debug, PartialEq, Eq)]
pub struct CopiedBody {
    /// Unknown. Taken to be the scale, which stands here in the spawn too.
    pub scale: u8,
    pub items: Vec<u32>,
}

/// A player looks like somebody else (00DB8710). It names no time and no skill:
/// the client goes back when the buff of the skill ends.
#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x3207)]
pub struct LookChanged {
    pub entity: u32,
    pub look: Look,
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x3020)]
pub struct CelestialUpdate {
    pub unique_id: u32,
    pub moon_position: u16,
    pub hour: u8,
    pub minute: u8,
}

// 1.696 handler 00DD3AE0. Unlike 3020 this does not initialize the player.
#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x3027)]
pub struct CelestialSync {
    pub day: u16,
    pub hour: u8,
    pub minute: u8,
}

impl CelestialUpdate {
    pub fn new(unique_id: u32, moon_position: u16, hour: u8, minute: u8) -> Self {
        CelestialUpdate {
            unique_id,
            moon_position,
            hour,
            minute,
        }
    }
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x34F2)]
pub enum LunarEventInfo {
    #[silkroad(value = 2)]
    Progress { flags: u8, count: u32, mission: u32, current: u32, total: u32 },
    #[silkroad(value = 3)]
    Visibility { mission: u32, visible: u8 },
}

impl LunarEventInfo {
    pub const SNOW_FLAKES: u32 = 30_001;

    pub fn snow_flakes(current: u32, total: u32) -> Self {
        Self::Progress { flags: 3, count: 1, mission: Self::SNOW_FLAKES, current, total }
    }

    pub fn hide_snow_flakes() -> Self {
        Self::Visibility { mission: Self::SNOW_FLAKES, visible: 0 }
    }

    pub fn new(current: u32, total: u32) -> Self {
        Self::Progress { flags: 3, count: 1, mission: 30_005, current, total }
    }
}

#[test]
fn winter_counter_packets() {
    let mut buf = BytesMut::new();
    for (message, expected) in [
        (LunarEventInfo::snow_flakes(10, 1000), &[2,3,1,0,0,0,49,117,0,0,10,0,0,0,232,3,0,0][..]),
        (LunarEventInfo::hide_snow_flakes(), &[3,49,117,0,0,0][..]),
    ] {
        buf.clear();
        message.write_to(&mut buf, &SerdeContext::default()).unwrap();
        assert_eq!(&buf[..], expected);
    }
}

#[derive(Copy, Clone, Serialize, ByteSize, Deserialize, Debug)]
pub struct CooldownInfo {
    pub ref_id: u32,
    pub cooldown: u32,
}

#[derive(Serialize, ByteSize, Deserialize, Default, Clone, Packet, Debug)]
#[packet(opcode = 0x3077)]
pub struct CharacterFinished {
    pub item_cooldowns: Vec<CooldownInfo>,
    pub skill_cooldowns: Vec<CooldownInfo>,
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x3809)]
pub struct WeatherUpdate {
    pub kind: WeatherType,
    pub speed: u8,
}

impl WeatherUpdate {
    pub fn new(kind: WeatherType, speed: u8) -> Self {
        WeatherUpdate { kind, speed }
    }
}

/// What a bonus notice of 300C is about. The client also knows 1 gold, 2 items, 4 job
/// experience, 5 party experience and 6 giants. It shows nothing for another number.
pub mod bonus {
    pub const EXPERIENCE: u8 = 3;
}

#[derive(Clone, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x300C)]
#[silkroad(size = 2)]
pub enum GameNotification {
    #[silkroad(value = 0xc05)]
    UniqueSpawned { ref_id: u32 },
    #[silkroad(value = 0xc06)]
    UniqueKilled { ref_id: u32, player: String },
    /// "[%s] entering has only %d minutes left." (00DA1797) 0 is Anubis with Isis, 1 Haroeris with
    /// Seth and 2 Selkis with Neith.
    #[silkroad(value = 0xc17)]
    ShrineOpensIn { shrines: u8, minutes: u8 },
    /// "Experience point increase event has begun." for `bonus::EXPERIENCE` (00DA0198)
    #[silkroad(value = 0xc0e)]
    BonusStarted { kind: u8 },
    /// "Experience point increase event has ended." (00DA04A8)
    #[silkroad(value = 0xc0f)]
    BonusEnded { kind: u8 },
    /// "%s is able to enter [%s]." (00DA0E7C)
    #[silkroad(value = 0xc18)]
    ShrineOpen {
        shrines: u8,
        entrants: crate::egypt_temple::TempleUnion,
        #[silkroad(when = "shrines < 2")]
        times: Option<crate::egypt_temple::TempleTimes>,
    },
    /// "After %d minute, instance dungeon will vanish." (00D9E880)
    #[silkroad(value = 0xc1a)]
    DungeonCloses { minutes: u8 },
    /// "Party master chooses %s difficulty." The number of the world in gameworlddata.txt: 57 to
    /// 59 for the Pharaoh's Tomb (00DA089E).
    #[silkroad(value = 0xc1b)]
    TombDepthChosen { world: u16 },
}

impl GameNotification {
    pub fn uniquespawned(ref_id: u32) -> Self {
        GameNotification::UniqueSpawned { ref_id }
    }

    pub fn uniquekilled(ref_id: u32, killer: String) -> Self {
        GameNotification::UniqueKilled { ref_id, player: killer }
    }
}

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum MovementTypeUpdate {
    #[silkroad(value = 3)]
    Running,
    #[silkroad(value = 2)]
    Walking,
    #[silkroad(value = 0)]
    Standing,
    #[silkroad(value = 4)]
    Sitting,
}

#[derive(Copy, Clone, Serialize, ByteSize, Deserialize, Debug)]
pub enum UpdatedState {
    #[silkroad(value = 0)]
    Life(AliveState),
    #[silkroad(value = 1)]
    Movement(MovementTypeUpdate),
    #[silkroad(value = 4)]
    Body(BodyState),
    #[silkroad(value = 7)]
    Pvp(u8),
    #[silkroad(value = 8)]
    Battle(bool),
    #[silkroad(value = 11)]
    Scroll(u8),
    /// 1.696 reader 00DDA3E0 consumes seconds only when the look starts.
    #[silkroad(value = 0x14)]
    BerserkLook(BerserkLookState),
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum BerserkLookState {
    #[silkroad(value = 0)]
    Ended { item: u32 },
    #[silkroad(value = 1)]
    Active { item: u32, seconds: u32 },
}

/// The sender clicks the appearance icon. Validate both state bytes before removal.
#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x7619)]
pub struct CancelBerserkLook {
    pub state: u8,
    pub active: u8,
    pub item: u32,
}

/// The berserk rank of a player. The client changes the name of the rank over the head
/// (`hwanleveldata.txt`) and, above 0, uses the second berserk look (`00DDC880`, `009DC2F0`).
#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0x30DF)]
pub struct BerserkLevelUpdate {
    pub unique_id: u32,
    pub level: u8,
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Packet, Debug)]
#[packet(opcode = 0x30BF)]
pub struct EntityUpdateState {
    pub unique_id: u32,
    pub update: UpdatedState,
}

impl EntityUpdateState {
    pub fn berserk_look(unique_id: u32, item: u32, seconds: Option<u32>) -> Self {
        let look = match seconds {
            Some(seconds) => BerserkLookState::Active { item, seconds },
            None => BerserkLookState::Ended { item },
        };
        Self { unique_id, update: UpdatedState::BerserkLook(look) }
    }

    pub fn life(unique_id: u32, new: AliveState) -> Self {
        EntityUpdateState {
            unique_id,
            update: UpdatedState::Life(new),
        }
    }

    pub fn movement(unique_id: u32, new: MovementTypeUpdate) -> Self {
        EntityUpdateState {
            unique_id,
            update: UpdatedState::Movement(new),
        }
    }

    pub fn body(unique_id: u32, new: BodyState) -> Self {
        EntityUpdateState {
            unique_id,
            update: UpdatedState::Body(new),
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x7045)]
pub struct TargetEntity {
    pub unique_id: u32,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xB045)]
pub struct TargetEntityResponse {
    pub result: TargetEntityResult,
}

impl TargetEntityResponse {
    pub fn new(result: TargetEntityResult) -> Self {
        TargetEntityResponse { result }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x7046)]
pub struct NpcTalkRequest {
    pub unique_id: u32,
    pub option: u8,
}

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xB046)]
pub enum NpcTalkResponse {
    #[silkroad(value = 1)]
    Success { option: u8 },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0x704B)]
pub struct UnTargetEntity {
    pub unique_id: u32,
}

#[derive(Serialize, ByteSize, Copy, Clone, Deserialize, Packet, Debug)]
#[packet(opcode = 0xB04B)]
pub struct UnTargetEntityResponse {
    pub success: bool,
}

impl UnTargetEntityResponse {
    pub fn new(success: bool) -> Self {
        UnTargetEntityResponse { success }
    }
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug)]
#[silkroad(size = 2)]
pub enum EntityBarUpdateSource {
    #[silkroad(value = 0x01)]
    Damage,
    #[silkroad(value = 0x10)]
    Regen,
    #[silkroad(value = 0x20)]
    Potion,
    #[silkroad(value = 0x80)]
    LevelUp,
}

/// The client reads a level only for these state bits (009E0C60). Bits 0 to 5,
/// 12 and 23 have none. One byte too many would shift every level after it.
pub const STATES_WITH_LEVEL: u32 = 0x017F_EFC0;

// Maybe this should be a bitflag?
#[derive(Serialize, ByteSize, Deserialize, Clone, Debug)]
pub enum EntityBarUpdates {
    #[silkroad(value = 0)]
    None,
    #[silkroad(value = 1)]
    HP { amount: u32 },
    #[silkroad(value = 2)]
    MP { amount: u32 },
    #[silkroad(value = 3)]
    Both { hp: u32, mp: u32 },
    #[silkroad(value = 4)]
    Status {
        effects: u32,
        /// Only for the bits of `STATES_WITH_LEVEL`. Use `EntityBarUpdates::status`.
        #[silkroad(list_type = "calculated", calculate = "(effects & STATES_WITH_LEVEL).count_ones()")]
        levels: Vec<u8>,
    },
    #[silkroad(value = 5)]
    Unknown { unknown: u64 },
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Packet, Debug)]
#[packet(opcode = 0x3057)]
pub struct EntityBarsUpdate {
    pub unique_id: u32,
    pub source: EntityBarUpdateSource,
    pub updates: EntityBarUpdates,
}

/// Owner status table in 1.696 (30D2). One record per set bit, in bit order.
/// The client allocates its status slots here before processing 3057.
#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, Packet)]
#[packet(opcode = 0x30D2)]
pub struct PersonalStatus {
    pub effects: u32,
    #[silkroad(list_type = "calculated", calculate = "effects.count_ones()")]
    pub entries: Vec<StatusDetail>,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug)]
pub struct StatusDetail {
    /// 1.696 subtracts elapsed from total, both in 100 ms units.
    pub duration_ticks: u32,
    pub elapsed_ticks: u16,
    pub value: u16,
}

#[test]
fn personal_status_has_no_uid_or_count_and_uses_eight_bytes_per_effect() {
    let ctx = SerdeContext::default();
    let mut bytes = bytes::BytesMut::new();
    let data = [8, 64, 0, 0, 60, 0, 0, 0, 1, 0, 1, 0, 30, 0, 0, 0, 10, 0, 5, 0];
    let packet = PersonalStatus::read_from(&mut &data[..], &ctx).unwrap();
    assert_eq!(packet.entries.len(), 2);
    assert_eq!(packet.entries[1].duration_ticks, 30);
    assert_eq!(packet.entries[1].elapsed_ticks, 10);
    assert_eq!(packet.entries[1].value, 5);
    packet.write_to(&mut bytes, &ctx).unwrap();
    assert_eq!(&bytes[..], &data);
    assert!(PersonalStatus::read_from(&mut &data[..19], &ctx).is_err());
}

impl EntityBarUpdates {
    /// `levels` holds one level for every set bit, from the lowest bit up.
    pub fn status(effects: u32, levels: &[u8]) -> Self {
        let bits = (0..u32::BITS).map(|bit| 1 << bit).filter(|bit| effects & bit != 0);
        let shown = bits.zip(levels).filter(|(bit, _)| STATES_WITH_LEVEL & bit != 0);
        Self::Status { effects, levels: shown.map(|(_, &level)| level).collect() }
    }
}

impl EntityBarsUpdate {
    pub fn hp(unique_id: u32, source: EntityBarUpdateSource, hp: u32) -> Self {
        EntityBarsUpdate {
            unique_id,
            source,
            updates: EntityBarUpdates::HP { amount: hp },
        }
    }

    pub fn mp(unique_id: u32, source: EntityBarUpdateSource, mp: u32) -> Self {
        EntityBarsUpdate {
            unique_id,
            source,
            updates: EntityBarUpdates::MP { amount: mp },
        }
    }
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x304E)]
pub enum CharacterPointsUpdate {
    #[silkroad(value = 1)]
    Gold { amount: u64, display: bool },
    #[silkroad(value = 2)]
    SP { amount: u32, display: bool },
    #[silkroad(value = 3)]
    StatPoints(u16),
    /// With a source the client keeps the new points at that object, and they fly
    /// to the player when it dies (00DDAC30, 009E1400, 009D8020). With 0 the
    /// gauge changes at once.
    #[silkroad(value = 4)]
    Berserk { amount: u8, source: u32 },
    /// "[%d]of AP points gained." (00DDB3B2)
    #[silkroad(value = 0x10)]
    TemplePoints { amount: u32 },
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x70A7)]
pub struct BerserkRequest(pub u8);

/// Why the berserk mode does not start (00DD4BE0). The client stops on a success, which it
/// sees in the body state instead. It has a text for one code only (group 19 at 00CD88DF).
#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug, PartialEq, Eq)]
#[packet(opcode = 0xB0A7)]
pub enum BerserkResponse {
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

impl BerserkResponse {
    /// "Berserk gage cannot be used under the transformation state." (00CDAFE9)
    pub const TRANSFORMED: Self = Self::Failure { code: 5 };
}

impl CharacterPointsUpdate {
    pub fn sp(amount: u32) -> CharacterPointsUpdate {
        Self::SP { amount, display: false }
    }

    /// Shows the gauge of the player at once.
    pub fn berserk(amount: u8) -> CharacterPointsUpdate {
        Self::Berserk { amount, source: 0 }
    }
}

#[test]
fn bonus_notices_and_the_berserk_refusal_match_the_client() {
    fn wire(packet: impl Serialize) -> Vec<u8> {
        let mut bytes = bytes::BytesMut::new();
        packet.write_to(&mut bytes, &SerdeContext::default()).unwrap();
        bytes.to_vec()
    }
    let kind = bonus::EXPERIENCE;
    assert_eq!(wire(GameNotification::BonusStarted { kind }), [0x0E, 0x0C, 3]);
    assert_eq!(wire(GameNotification::BonusEnded { kind }), [0x0F, 0x0C, 3]);
    assert_eq!(wire(BerserkResponse::TRANSFORMED), [2, 5, 0]);
}

#[test]
fn a_gauge_without_a_kill_has_no_source() {
    for amount in [0, 5] {
        let mut bytes = bytes::BytesMut::new();
        CharacterPointsUpdate::berserk(amount).write_to(&mut bytes, &SerdeContext::default()).unwrap();
        assert_eq!(&bytes[..], &[4, amount, 0, 0, 0, 0]);
    }
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x3036)]
pub struct PlayerPickupAnimation {
    pub entity: u32,
    pub rotation: u8,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x3038)]
pub struct CharacterEquipmentUpdate {
    pub entity: u32,
    pub slot: u8,
    pub item_id: u32,
    pub upgrade_level: u8,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x3039)]
pub struct CharacterEquipmentRemove {
    pub entity: u32,
    pub slot: u8,
    pub item_id: u32,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x3054)]
pub struct LevelUpEffect {
    /// Unique ID of the entity that levelled up
    pub entity: u32,
}

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x3091)]
pub struct EmoteRequest(pub u8);

// 1.696 uses the same opcode in both directions. The agent supplies the actor.
#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x3091)]
pub struct Emote {
    pub uid: u32,
    pub action: u8,
}

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x7402)]
pub struct AppearanceRequest(pub u8);

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0xB402)]
pub struct AppearanceUpdate {
    pub uid: u32,
    pub flags: u8,
}

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x70EA)]
pub struct UpdateGameGuide(pub u64);

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0xB0EA)]
pub enum GameGuideResponse {
    #[silkroad(value = 1)]
    Success(u64),
    #[silkroad(value = 2)]
    Failure(u16),
}

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x7050)]
pub struct IncreaseStr;

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0xB050)]
pub enum IncreaseStrResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure(u16),
}

#[derive(Deserialize, Serialize, ByteSize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0x7051)]
pub struct IncreaseInt;

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Packet, Debug)]
#[packet(opcode = 0xB051)]
pub enum IncreaseIntResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure(u16),
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug, Packet)]
#[packet(opcode = 0x30d6)]
pub struct AddQuestMarker {
    pub marker_id: u32,
    pub quest_id: u32,
    pub unknown: u8,
    pub kind: QuestMarkLevel,
    pub region: u16,
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub npc_unique_id: u32,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug)]
pub enum QuestMarkLevel {
    #[silkroad(value = 1)]
    New,
    #[silkroad(value = 2)]
    Open,
    #[silkroad(value = 3)]
    Complete,
    #[silkroad(value = 4)]
    Hard,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, Packet)]
#[packet(opcode = 0x385E)]
pub struct GuildMatchingList {
    unknown: u8,
    entries: Vec<GuildMatchingEntry>,
    footer: [u8; 5],
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug)]
pub struct GuildMatchingEntry {
    matching_id: u32,
    guild_name: String,
    guild_captain_level: u32,
    guild_captain_name: String,
    message: String,

    flags_a: u32,
    member_count: u32,
    flags_b: u32,
    unknown_string: String,
}

pub trait StatPacketRegistryExt {
    fn register_stat_packets(self) -> Self;
}

impl StatPacketRegistryExt for PacketRegistryBuilder {
    fn register_stat_packets(self) -> Self {
        self.register::<IncreaseStr>()
            .register::<IncreaseInt>()
            .register::<IncreaseStrResponse>()
            .register::<IncreaseIntResponse>()
    }
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3053)]
pub struct RebirthRequest {
    pub mode: u8,
}

#[cfg(feature = "v657")]
impl RebirthRequest {
    pub const RETURN_POINT: u8 = 0x81;
    pub const PRESENT_POINT: u8 = 0x82;
    pub fn available_at(self, level: u8) -> bool {
        self.mode == Self::RETURN_POINT || (self.mode == Self::PRESENT_POINT && (1..=10).contains(&level))
    }
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x34B5)]
pub struct WorldReset {
    pub region: u16,
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x34B6)]
pub struct WorldResetReady;

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7059)]
pub struct SetReturnPoint {
    pub unique_id: u32,
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB059)]
pub enum SetReturnPointResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum GateTravelTarget {
    #[silkroad(value = 2)]
    City(u32),
    #[silkroad(value = 3)]
    Instance(u8),
    #[silkroad(value = 5)]
    Other(u8),
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x705A)]
pub struct GateTravel {
    pub unique_id: u32,
    pub target: GateTravelTarget,
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB05A)]
pub enum GateTravelResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: u16 },
}

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x705B)]
pub struct CancelReturn;

#[cfg(feature = "v657")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB05B)]
pub enum CancelReturnResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure(u16),
}

pub trait WorldPacketRegistryExt {
    fn register_world_packets(self) -> Self;
}

impl WorldPacketRegistryExt for PacketRegistryBuilder {
    fn register_world_packets(self) -> Self {
        #[cfg(feature = "v657")]
        let registry = self
            .register::<crate::quest::QuestDialogue>()
            .register::<crate::quest::QuestRewardWindow>()
            .register::<crate::quest::QuestDialogueSelection>()
            .register::<crate::quest::AcceptQuest>()
            .register::<crate::quest::AcceptQuestResult>()
            .register::<crate::quest::SelectQuestReward>()
            .register::<crate::quest::SelectQuestRewardResult>()
            .register::<crate::quest::AbandonQuest>()
            .register::<crate::quest::AbandonQuestResult>()
            .register::<crate::quest::QuestProgressUpdate>()
            .register::<crate::quest::QuestMapMarker>()
            .register::<crate::quest::RemoveQuestMarker>()
            .register::<crate::quest::QuestNotice>()
            .register::<crate::quest::GatheringStarted>()
            .register::<crate::quest::CancelGathering>()
            .register::<crate::quest::GatheringStopped>()
            .register::<crate::quest::PlayScene>()
            .register::<crate::quest::EndScene>()
            // One encoder for each opcode: the server sends `BuffAdded`, and a
            // client reads the older type.
            .register_outgoing::<BuffAdded>()
            .register_incoming::<TimedItemBuffAdded>()
            .register::<SingleBuffRemoved>()
            .register::<TraceStarted>()
            .register::<TracePosition>()
            .register::<LookChanged>()
            .register::<RebirthRequest>()
            .register::<WorldReset>()
            .register::<WorldResetReady>()
            .register::<SetReturnPoint>()
            .register::<SetReturnPointResult>()
            .register::<GateTravel>()
            .register::<GateTravelResult>()
            .register::<CancelReturn>()
            .register::<CancelReturnResult>()
            .register::<crate::magic_pop::MagicPopOpenRequest>()
            .register::<crate::magic_pop::MagicPopOpenResponse>()
            .register::<crate::magic_pop::MagicPopPlayRequest>()
            .register::<crate::magic_pop::MagicPopPlayResponse>();
        #[cfg(not(feature = "v657"))]
        let registry = self.register::<AddQuestMarker>();
        registry.register::<TargetEntity>()
            .register::<UnTargetEntity>()
            .register_incoming::<EmoteRequest>()
            .register_outgoing::<Emote>()
            .register_incoming::<AppearanceRequest>()
            .register_outgoing::<AppearanceUpdate>()
            .register_incoming::<UpdateGameGuide>()
            .register::<TargetEntityResponse>()
            .register::<NpcTalkRequest>()
            .register::<NpcTalkResponse>()
            .register::<UnTargetEntityResponse>()
            .register::<PersonalStatus>()
            .register::<EntityBarsUpdate>()
            .register::<LevelUpEffect>()
            .register::<PlayerPickupAnimation>()
            .register::<CharacterEquipmentUpdate>()
            .register::<CharacterEquipmentRemove>()
            .register_outgoing::<GameGuideResponse>()
            .register::<EntityUpdateState>()
            .register::<BerserkLevelUpdate>()
            .register::<CharacterPointsUpdate>()
            .register::<BerserkRequest>()
            .register_incoming::<CancelBerserkLook>()
            .register::<BerserkResponse>()
            .register::<WeatherUpdate>()
            .register::<GameNotification>()
            .register::<CharacterFinished>()
            .register::<GuildMatchingList>()
            .register::<CelestialUpdate>()
            .register::<CelestialSync>()
            .register::<LunarEventInfo>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire_entity::WireEntityCatalog;
    use std::io::Cursor;

    fn written(value: &impl Serialize) -> Vec<u8> {
        let mut out = BytesMut::new();
        value.write_to(&mut out, &SerdeContext::default()).unwrap();
        out.to_vec()
    }

    #[test]
    fn the_messages_of_a_trace_have_the_layout_of_the_client() {
        let start = TraceStarted { skill_id: 7949, token: 0x0102, target: 0x0304, name: "ab".into() };
        assert_eq!(written(&start), [0x0d, 0x1f, 0, 0, 2, 1, 0, 0, 4, 3, 0, 0, 2, 0, b'a', b'b']);
        let place = TracePosition { position: crate::movement::Position::new(25000, 1.0, 2.0, -1.0, 0x4000), entity: 0x0304 };
        let expected = [0xa8, 0x61, 0, 0, 0x80, 0x3f, 0, 0, 0, 0x40, 0, 0, 0x80, 0xbf, 0, 0x40, 4, 3, 0, 0];
        assert_eq!(written(&place), expected);
    }

    #[test]
    fn a_new_look_names_clothes_only_for_a_person() {
        crate::spawn::tests::ensure_test_ref_ids();
        let monster = LookChanged { entity: 5, look: Look { model: 1933, person: None } };
        assert_eq!(written(&monster), [5, 0, 0, 0, 0x8d, 7, 0, 0]);
        let form = crate::dungeon::FormTaken { entity: 5, look: monster.look.clone(), skills: vec![1, 0x0203] };
        assert_eq!(written(&form), [5, 0, 0, 0, 0x8d, 7, 0, 0, 2, 1, 0, 0, 0, 3, 2, 0, 0]);
        let body = CopiedBody { scale: 34, items: vec![1, 0x0203] };
        let person = LookChanged { entity: 5, look: Look { model: 14717, person: Some(body) } };
        let bytes = written(&person);
        assert_eq!(bytes, [5, 0, 0, 0, 0x7d, 0x39, 0, 0, 34, 2, 1, 0, 0, 0, 3, 2, 0, 0]);
        for look in [monster, person] {
            let bytes = written(&look);
            let mut input = &bytes[..];
            assert_eq!(LookChanged::read_from(&mut input, &SerdeContext::default()).unwrap(), look);
            assert!(input.is_empty());
        }
    }

    #[test]
    #[cfg(feature = "v657")]
    fn an_essence_has_its_monster_in_place_of_a_count() {
        use crate::inventory::ItemContentData;
        crate::spawn::tests::ensure_test_ref_ids();
        let mut essence = ItemContentData::new_expendable(10364, crate::inventory::ExpendableItemContentData::new(1));
        assert!(essence.expendable_data.is_none());
        essence.essence_of = Some(1933);
        let bytes = written(&essence);
        assert_eq!(bytes[bytes.len() - 8..], [0x7c, 0x28, 0, 0, 0x8d, 7, 0, 0]);
        let mut input = &bytes[..];
        let read = ItemContentData::read_from(&mut input, &SerdeContext::default()).unwrap();
        assert!(input.is_empty());
        assert_eq!(read.essence_of, Some(1933));
    }

    #[test]
    fn player_selection_has_no_health_mask_and_leaves_the_next_npc_reply_intact() {
        use silkroad_definitions::type_id::{ObjectEntity, ObjectType};
        let kind = crate::spawn::wire_object_kind(Some(&ObjectType::Entity(ObjectEntity::Player)));
        let context = context_with(778, kind);
        WireEntityCatalog::for_context(&context).record_spawn(200, 0, WireEntityKind::StandardNpc);
        let mut bytes = BytesMut::new();
        let player = TargetEntityResult::success_player(778);
        player.write_to(&mut bytes, &context).unwrap();
        assert_eq!(&bytes[..], &[1, 10, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(player.byte_size(), bytes.len());
        TargetEntityResult::success_standard_npc_with_mask(200, 5).write_to(&mut bytes, &context).unwrap();
        let mut input = Cursor::new(&bytes);
        let TargetEntityResult::Success(peer) = TargetEntityResult::read_from(&mut input, &context).unwrap() else {
            panic!("missing player reply");
        };
        assert_eq!((peer.health, peer.interaction_menu), (None, Some(0)));
        assert_eq!(input.position(), 13);
        let TargetEntityResult::Success(npc) = TargetEntityResult::read_from(&mut input, &context).unwrap() else {
            panic!("missing NPC reply");
        };
        assert_eq!(npc.standard_npc_menu().unwrap().option_mask, 5);
        assert_eq!(input.position(), bytes.len() as u64);
        assert!(TargetEntityResult::success_transport(778, 1).write_to(&mut BytesMut::new(), &context).is_err());
    }

    #[test]
    fn a_selected_transport_is_answered_with_its_health_and_an_empty_menu() {
        let context = context_with(42, WireEntityKind::Other);
        let mut bytes = BytesMut::new();
        let reply = TargetEntityResult::success_transport(42, 700);
        reply.write_to(&mut bytes, &context).unwrap();
        assert_eq!(&bytes[..], &[1, 42, 0, 0, 0, 1, 188, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(reply.byte_size(), bytes.len());

        let mut rest = Cursor::new(&bytes);
        let TargetEntityResult::Success(decoded) = TargetEntityResult::read_from(&mut rest, &context).unwrap() else {
            panic!("expected successful target");
        };
        assert_eq!(rest.position(), bytes.len() as u64);
        assert_eq!((decoded.health, decoded.interaction_menu), (Some(700), Some(0)));
    }

    #[test]
    fn a_selected_guardian_stone_has_one_more_byte_than_a_transport() {
        let context = context_with(42, WireEntityKind::GuardianStone);
        let mut bytes = BytesMut::new();
        let reply = TargetEntityResult::success_guardian_stone(42, 700);
        reply.write_to(&mut bytes, &context).unwrap();
        assert_eq!(&bytes[..], &[1, 42, 0, 0, 0, 1, 188, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(reply.byte_size(), bytes.len());
        let mut rest = Cursor::new(&bytes);
        assert!(TargetEntityResult::read_from(&mut rest, &context).is_ok());
        assert_eq!(rest.position(), bytes.len() as u64);
        assert!(TargetEntityResult::success_transport(42, 700).write_to(&mut BytesMut::new(), &context).is_err());
    }

    fn context_with(unique_id: u32, kind: WireEntityKind) -> SerdeContext {
        let context = SerdeContext::default();
        WireEntityCatalog::install(&context).record_spawn(unique_id, 1000, kind);
        context
    }

    #[cfg(feature = "v657")]
    #[test]
    fn timed_item_buff_packets_match_v657_layout() {
        let context = SerdeContext::default();
        let added = TimedItemBuffAdded {
            entity: 42,
            skill_id: 3974,
            token: 123,
            timer_mode: 0,
            remaining_ms: 0,
        };
        let mut bytes = BytesMut::new();
        added.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes.as_ref(), &[42, 0, 0, 0, 0x86, 0x0f, 0, 0, 123, 0, 0, 0, 0, 0, 0, 0, 0]);

        bytes.clear();
        SingleBuffRemoved { count: 1, token: 123 }.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes.as_ref(), &[1, 123, 0, 0, 0]);
    }

    /// Reads B0BD in the order of 00DCDA90 and returns (role, timer mode, time left).
    #[cfg(feature = "v657")]
    fn as_the_client_reads(bytes: &[u8]) -> (Option<u8>, u8, Option<u32>) {
        let skill = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let (role, rest) = if buff_has_role(skill) { (Some(bytes[12]), &bytes[13..]) } else { (None, &bytes[12..]) };
        let left = (rest[0] == 0).then(|| u32::from_le_bytes(rest[1..5].try_into().unwrap()));
        assert_eq!(rest.len(), if left.is_some() { 5 } else { 1 }, "bytes left over or missing");
        (role, rest[0], left)
    }

    #[cfg(feature = "v657")]
    #[test]
    fn songs_tell_the_client_whose_they_are_and_endless_buffs_have_no_time() {
        let context = SerdeContext::default();
        // skill, own, time left, bytes behind the token
        for (skill_id, own, remaining_ms, tail) in [
            (9746, true, None, vec![1, 1]),
            (9746, false, None, vec![2, 1]),
            (10228, true, Some(300_000), vec![1, 0, 0xe0, 0x93, 4, 0]),
            (10228, false, Some(300_000), vec![2, 0, 0xe0, 0x93, 4, 0]),
            (1168, true, None, vec![1]),
            (7212, true, Some(300_000), vec![0, 0xe0, 0x93, 4, 0]),
        ] {
            let sent = BuffAdded { entity: 1, skill_id, token: 3, own, longer_ms: 0, scorned_by: 0, remaining_ms };
            let mut bytes = BytesMut::new();
            sent.write_to(&mut bytes, &context).unwrap();
            assert_eq!((&bytes[12..], sent.byte_size()), (&tail[..], bytes.len()), "{skill_id}");
            let (role, _, left) = as_the_client_reads(&bytes);
            assert_eq!((role, left), (buff_has_role(skill_id).then_some(if own { 1 } else { 2 }), remaining_ms));
            let read = TimedItemBuffAdded::read_from(&mut Cursor::new(&bytes), &context).unwrap();
            assert_eq!((read.skill_id, read.token), (skill_id, 3));
            assert_eq!((read.timer_mode, read.remaining_ms), (remaining_ms.is_none().into(), remaining_ms.unwrap_or(0)));
        }
    }

    /// Hiding, poison and Scorn in the order of 00DCDA90. Without the scorner the
    /// client took the time left for a player, knew nobody with that number and
    /// closed (00DCDCA9).
    #[cfg(feature = "v657")]
    #[test]
    fn scorn_names_the_rogue_and_passives_their_added_time() {
        let context = SerdeContext::default();
        for (skill_id, word) in [(7921, 0x0102_0304), (7928, 0x0102_0304), (7929, 12_000), (7957, 4_000), (9105, 0)] {
            let scorn = buff_names_scorner(skill_id);
            let sent = BuffAdded {
                entity: 1, skill_id, token: 3, own: false, remaining_ms: Some(3_000),
                longer_ms: if scorn { 0 } else { word }, scorned_by: if scorn { word } else { 0 },
            };
            let mut bytes = BytesMut::new();
            sent.write_to(&mut bytes, &context).unwrap();
            let tail = [&word.to_le_bytes()[..], &[0], &3_000u32.to_le_bytes()].concat();
            assert_eq!((&bytes[12..], sent.byte_size()), (&tail[..], bytes.len()), "{skill_id}");
            assert_eq!(BuffAdded::read_from(&mut Cursor::new(&bytes), &context).unwrap(), sent);
        }
    }

    /// Without the role byte the client takes the timer mode for the role and
    /// the low byte of the time left for the timer mode.
    #[cfg(feature = "v657")]
    #[test]
    fn a_song_without_the_role_byte_was_misread() {
        let left = 30_000u32.to_le_bytes();
        let old = [&[1, 0, 0, 0, 0x12, 0x26, 0, 0, 3, 0, 0, 0, 0][..], &left].concat();
        assert!(buff_has_role(9746));
        assert_eq!((old[12], old[13]), (0, 0x30), "role 0, timer mode 0x30: no time is read");
    }

    #[test]
    fn a_spawn_lists_songs_with_their_role_byte() {
        let context = SerdeContext::default();
        let mut bytes = BytesMut::new();
        for (id, token, own) in [(9746, 5, true), (9746, 7, false), (7212, 6, true)] {
            let buff = ActiveBuffData::new(id, token).owned(own);
            let before = bytes.len();
            buff.write_to(&mut bytes, &context).unwrap();
            assert_eq!(bytes.len() - before, buff.byte_size());
        }
        assert_eq!(bytes.as_ref(), [
            0x12, 0x26, 0, 0, 5, 0, 0, 0, 1, 0x12, 0x26, 0, 0, 7, 0, 0, 0, 2, 0x2c, 0x1c, 0, 0, 6, 0, 0, 0,
        ]);
        let mut rest = Cursor::new(&bytes);
        let read: Vec<_> = (0..3).map(|_| ActiveBuffData::read_from(&mut rest, &context).unwrap()).map(|b| (b.id, b.token, b.own)).collect();
        assert_eq!(read, [(9746, 5, true), (9746, 7, false), (7212, 6, false)]);
    }

    #[test]
    fn celestial_sync_matches_join_clock_suffix() {
        let context = SerdeContext::default();
        let mut join = BytesMut::new();
        let mut update = BytesMut::new();
        CelestialUpdate::new(123, 0x1234, 23, 59).write_to(&mut join, &context).unwrap();
        let value = CelestialSync { day: 0x1234, hour: 23, minute: 59 };
        value.write_to(&mut update, &context).unwrap();
        assert_eq!(&update[..], &[0x34, 0x12, 23, 59]);
        assert_eq!(&join[4..], &update[..]);
        assert_eq!(CelestialSync::read_from(&mut std::io::Cursor::new(update), &context).unwrap(), value);
    }

    #[test]
    fn character_equipment_update_matches_wire_layout() {
        let context = SerdeContext::default();
        let update = CharacterEquipmentUpdate {
            entity: 0x0182_B09A,
            slot: 3,
            item_id: 30_121,
            upgrade_level: 0,
        };
        let mut bytes = BytesMut::new();

        update.write_to(&mut bytes, &context).unwrap();

        assert_eq!(bytes.as_ref(), &[0x9A, 0xB0, 0x82, 0x01, 0x03, 0xA9, 0x75, 0, 0, 0]);
        assert_eq!(update.byte_size(), bytes.len());

        let decoded = CharacterEquipmentUpdate::read_from(&mut Cursor::new(bytes), &context).unwrap();
        assert_eq!(decoded.entity, update.entity);
        assert_eq!(decoded.slot, update.slot);
        assert_eq!(decoded.item_id, update.item_id);
        assert_eq!(decoded.upgrade_level, update.upgrade_level);
    }

    #[test]
    fn character_equipment_remove_matches_wire_layout() {
        let context = SerdeContext::default();
        let remove = CharacterEquipmentRemove {
            entity: 0x0182_B09A,
            slot: 3,
            item_id: 30_121,
        };
        let mut bytes = BytesMut::new();

        remove.write_to(&mut bytes, &context).unwrap();

        assert_eq!(bytes.as_ref(), &[0x9A, 0xB0, 0x82, 0x01, 0x03, 0xA9, 0x75, 0, 0]);
        assert_eq!(remove.byte_size(), bytes.len());

        let decoded = CharacterEquipmentRemove::read_from(&mut Cursor::new(bytes), &context).unwrap();
        assert_eq!(decoded.entity, remove.entity);
        assert_eq!(decoded.slot, remove.slot);
        assert_eq!(decoded.item_id, remove.item_id);
    }

    #[test]
    fn monster_target_success_round_trips_without_a_wire_discriminator() {
        let context = context_with(42, WireEntityKind::Monster);
        let target = TargetSuccessData {
            unique_id: 42,
            health: Some(100),
            monster_data: Some(TargetMonsterData {
                unknown: 0,
                #[cfg(feature = "v657")]
                option_mask: 0,
                #[cfg(not(feature = "v657"))]
                interact_data: Some(5),
            }),
            npc_data: None,
            standard_npc_menu: None,
            gate_menu: None,
            gate_crowd: None,
            tomb_entries: None,
            gate_levels: None,
            gate_places: None,
            gate_rows: None,
            interaction_menu: None,
            stone_flag: None,
        };
        let mut bytes = BytesMut::new();

        target.write_to(&mut bytes, &context).unwrap();

        #[cfg(feature = "v657")]
        assert_eq!(bytes.as_ref(), &[42, 0, 0, 0, 1, 100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        #[cfg(not(feature = "v657"))]
        assert_eq!(bytes.as_ref(), &[42, 0, 0, 0, 1, 100, 0, 0, 0, 0, 0, 0, 0, 1, 5]);
        assert_eq!(target.byte_size(), bytes.len());

        let decoded = TargetSuccessData::read_from(&mut Cursor::new(&bytes), &context).unwrap();
        assert_eq!(decoded.unique_id, 42);
        assert_eq!(decoded.health, Some(100));
        #[cfg(feature = "v657")]
        assert_eq!(decoded.monster_data.as_ref().unwrap().option_mask, 0);
        #[cfg(not(feature = "v657"))]
        #[cfg(feature = "v657")]
        assert_eq!(decoded.monster_data.as_ref().unwrap().option_mask, 0);
        #[cfg(not(feature = "v657"))]
        assert_eq!(decoded.monster_data.unwrap().interact_data, Some(5));
        assert!(decoded.npc_data.is_none());
    }

    #[cfg(feature = "v657")]
    #[test]
    fn pulleys_and_dungeon_stones_answer_like_every_npc() {
        use silkroad_definitions::{type_id::ObjectType, TypeId};
        for kind in 0..=3 {
            let object = ObjectType::from_type_id(&TypeId(1, 2, 2, kind));
            let kind = crate::spawn::wire_object_kind(object.as_ref());
            assert_eq!(kind, WireEntityKind::StandardNpc);
            let context = context_with(7, kind);
            let target = TargetEntityResult::success_standard_npc_with_mask(7, 1);
            let mut bytes = BytesMut::new();
            target.write_to(&mut bytes, &context).unwrap();
            // u32 ID, u8 mask, u64 menu, u8, and the tax that only taxed NPCs read.
            assert_eq!(bytes.as_ref(), &[1, 7, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(target.byte_size(), bytes.len());
        }
    }

    #[cfg(not(feature = "v657"))]
    #[test]
    fn npc_target_success_round_trips_without_a_wire_discriminator() {
        let context = context_with(7, WireEntityKind::Npc);
        let target = TargetSuccessData {
            unique_id: 7,
            health: None,
            monster_data: None,
            npc_data: Some(TargetNPCData {
                talk_options: Some(InteractOptions::None),
            }),
            standard_npc_menu: None,
            gate_menu: None,
            gate_crowd: None,
            tomb_entries: None,
            gate_levels: None,
            gate_places: None,
            gate_rows: None,
            interaction_menu: None,
            stone_flag: None,
        };
        let mut bytes = BytesMut::new();

        target.write_to(&mut bytes, &context).unwrap();

        assert_eq!(bytes.as_ref(), &[7, 0, 0, 0, 0, 1, 0]);
        assert_eq!(target.byte_size(), bytes.len());

        let decoded = TargetSuccessData::read_from(&mut Cursor::new(&bytes), &context).unwrap();
        assert_eq!(decoded.unique_id, 7);
        assert!(decoded.health.is_none());
        assert!(decoded.monster_data.is_none());
        assert!(matches!(
            decoded.npc_data.unwrap().talk_options,
            Some(InteractOptions::None)
        ));
    }

    #[test]
    fn standard_merchant_target_has_shop_bit_without_flag_war_or_tax() {
        let context = context_with(7, WireEntityKind::StandardNpc);
        let target = TargetEntityResult::success_standard_npc(7, true);
        let mut bytes = BytesMut::new();
        target.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes.as_ref(), &[1, 7, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(target.byte_size(), bytes.len());
        let TargetEntityResult::Success(decoded) =
            TargetEntityResult::read_from(&mut Cursor::new(&bytes), &context).unwrap()
        else {
            panic!("expected successful target");
        };
        let menu = decoded.standard_npc_menu().unwrap();
        assert_eq!(
            menu.option_mask,
            (1u64 << NPC_MENU_BIT_TALK_END) | (1u64 << NPC_MENU_BIT_SHOP) | (1u64 << NPC_MENU_BIT_TALK_START)
        );
        assert_eq!(menu.flag_war, 0);
        assert_eq!(menu.fortress_tax, 0);
    }

    /// 00D98E70 compares the code name with these 16 names.
    #[test]
    fn npc_spawn_determines_extra_menu_fields_before_tax() {
        register_trader_refs([(7070, "NPC_CH_COMMERCE1")].into_iter());
        let ctx = SerdeContext::default();
        let catalog = WireEntityCatalog::install(&ctx);
        for model in [7070, SURVIVAL_MANAGER_REF, 1000] {
            catalog.record_spawn(7495, model, WireEntityKind::StandardNpc);
            let mut menu = StandardNpcTargetMenu::new(3);
            menu.fortress_tax = 7;
            if model == 7070 {
                menu.trader = Some(1);
            } else if model == SURVIVAL_MANAGER_REF {
                menu.survival_arena = Some(SurvivalMenu {
                    entries: vec![SurvivalMenuEntry {
                        kind: 1,
                        open: Some(SurvivalMenuOpen { state: 0, closes: Some(77700) }),
                        first_season: 1,
                        last_season: 3,
                    }],
                });
            }
            let target = TargetEntityResult::success_standard_npc_with_menu(7495, menu.clone());
            let mut bytes = BytesMut::new();
            target.write_to(&mut bytes, &ctx).unwrap();
            let mut reader = Cursor::new(&bytes);
            let TargetEntityResult::Success(decoded) = TargetEntityResult::read_from(&mut reader, &ctx).unwrap() else {
                panic!("expected successful selection");
            };
            assert_eq!(decoded.standard_npc_menu(), Some(&menu));
            assert_eq!(reader.position() as usize, bytes.len());
        }
    }

    #[test]
    fn only_specialty_traders_carry_one_more_byte() {
        for name in ["NPC_CH_COMMERCE1", "NPC_JUPITER_COMMERCE2", "NPC_AR_COMMERCE1"] {
            assert!(is_specialty_trader(name), "{name}");
        }
        for name in ["NPC_CH_SMITH", "NPC_XX_COMMERCE1", "NPC_CH_COMMERCE3", "NPC_SURVIVAL_ARENA_MANAGER"] {
            assert!(!is_specialty_trader(name), "{name}");
        }
        let context = context_with(7495, WireEntityKind::StandardNpc);
        let mut menu = StandardNpcTargetMenu::new(3);
        (menu.trader, menu.fortress_tax) = (Some(0), 7);
        let target = TargetEntityResult::success_standard_npc_with_menu(7495, menu);
        let mut bytes = BytesMut::new();
        target.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes.as_ref(), &[1, 0x47, 0x1D, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0]);
        assert_eq!(bytes.len(), target.byte_size());
    }

    /// 00DC6EC1.
    #[test]
    fn a_pulley_shows_the_state_of_its_gate() {
        let context = context_with(7495, WireEntityKind::StandardNpc);
        let mut menu = StandardNpcTargetMenu::new(1 << 0x1d);
        menu.gate_state = 2;
        let target = TargetEntityResult::success_standard_npc_with_menu(7495, menu.clone());
        let mut bytes = BytesMut::new();
        target.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes.as_ref(), &[1, 0x47, 0x1D, 0, 0, 0, 0, 0, 0, 0x20, 0, 0, 0, 0, 2, 0, 0, 0, 0]);
        assert_eq!(bytes.len(), target.byte_size());
        let decoded = TargetEntityResult::read_from(&mut Cursor::new(&bytes), &context).unwrap();
        let TargetEntityResult::Success(decoded) = decoded else { panic!("expected successful target") };
        assert_eq!(decoded.standard_npc_menu(), Some(&menu));
    }

    #[test]
    fn standard_smith_target_includes_repair_and_avatar_magic() {
        let context = context_with(7495, WireEntityKind::StandardNpc);
        let option_mask = (1u64 << NPC_MENU_BIT_TALK_END)
            | (1u64 << NPC_MENU_BIT_SHOP)
            | (1u64 << NPC_MENU_BIT_TALK_START)
            | (1u64 << NPC_MENU_BIT_REPAIR)
            | (1u64 << NPC_MENU_BIT_AVATAR_MAGIC);
        let target = TargetEntityResult::success_standard_npc_with_mask(7495, option_mask).with_fortress_tax(7);
        let mut bytes = BytesMut::new();
        target.write_to(&mut bytes, &context).unwrap();
        assert_eq!(
            bytes.as_ref(),
            &[1, 0x47, 0x1D, 0, 0, 0, 0x17, 0, 0, 0x40, 0, 0, 0, 0, 0, 7, 0]
        );
        let TargetEntityResult::Success(decoded) =
            TargetEntityResult::read_from(&mut Cursor::new(&bytes), &context).unwrap()
        else {
            panic!("expected successful target");
        };
        let menu = decoded.standard_npc_menu().unwrap();
        assert_eq!(menu.option_mask, 0x4000_0017);
    }

    #[test]
    fn the_market_npc_menu_and_its_option_match_the_client() {
        use crate::consignment::NPC_MENU_BIT_MARKET;
        let context = context_with(7495, WireEntityKind::StandardNpc);
        let target = TargetEntityResult::success_standard_npc_with_mask(7495, 5 | 1 << NPC_MENU_BIT_MARKET);
        let mut bytes = BytesMut::new();
        target.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes.as_ref(), &[1, 0x47, 0x1D, 0, 0, 0, 5, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0]);
        let talk = NpcTalkRequest { unique_id: 7495, option: NPC_MENU_BIT_MARKET };
        crate::codec_test::exact(0x7046, talk, &[0x47, 0x1D, 0, 0, 0x21]);
        crate::codec_test::exact(0xB046, NpcTalkResponse::Success { option: NPC_MENU_BIT_MARKET }, &[1, 0x21]);
    }

    #[test]
    fn gacha_and_withdraw_skill_bits_match_isro_client() {
        assert_eq!(NPC_MENU_BIT_WITHDRAW_SKILL, 10);
        assert_eq!(NPC_OPTION_WITHDRAW_SKILL, 10);
        assert_eq!(NPC_MENU_BIT_GACHA, 15);
        assert_eq!(NPC_OPTION_GACHA_NOMAL, 15);
        assert_eq!(NPC_MENU_BIT_GACHA_GUIDE, 16);
        assert_eq!(NPC_OPTION_GACHA, 16);
        assert_eq!(NPC_MENU_BIT_GACHA_PRE, 62);
        assert_eq!(NPC_OPTION_GACHA_PRE, 62);
    }

    #[test]
    fn retired_metadata_can_still_decode_delayed_packets() {
        let context = context_with(42, WireEntityKind::Monster);
        WireEntityCatalog::for_context(&context).retire(42);
        #[cfg(feature = "v657")]
        let bytes = [42, 0, 0, 0, 1, 100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        #[cfg(not(feature = "v657"))]
        let bytes = [42, 0, 0, 0, 1, 100, 0, 0, 0, 0, 0, 0, 0, 1, 5];

        let decoded = TargetSuccessData::read_from(&mut Cursor::new(bytes), &context).unwrap();

        assert_eq!(decoded.unique_id, 42);
        assert!(decoded.monster_data.is_some());
    }

    #[test]
    fn gates_have_no_health_mask_in_front_of_their_menu() {
        for (tax, tail) in [(None, &[][..]), (Some(10), &[10, 0][..])] {
            let context = context_with(42, WireEntityKind::TeleportGate { has_tax: tax.is_some() });
            let result = TargetEntityResult::success_teleport_gate(42, 0x0102, tax);
            let mut bytes = BytesMut::new();
            result.write_to(&mut bytes, &context).unwrap();
            assert_eq!(bytes.as_ref(), [&[1, 42, 0, 0, 0, 2, 1, 0, 0, 0, 0, 0, 0][..], tail].concat());
            assert_eq!(result.byte_size(), bytes.len());
            let mut rest = &bytes[..];
            let TargetEntityResult::Success(gate) = TargetEntityResult::read_from(&mut rest, &context).unwrap() else {
                panic!("a gate answers with a success");
            };
            assert!(rest.is_empty());
            assert_eq!((gate.unique_id, gate.health, gate.gate_menu()), (42, None, Some((0x0102, tax))));
        }
    }

    #[test]
    fn temple_gates_have_two_numbers_in_front_of_their_menu() {
        for ref_id in TEMPLE_GATES {
            let context = SerdeContext::default();
            WireEntityCatalog::install(&context).record_spawn(42, ref_id, WireEntityKind::TeleportGate { has_tax: false });
            let plain = TargetEntityResult::success_teleport_gate(42, 0x0102, None);
            assert!(plain.write_to(&mut BytesMut::new(), &context).is_err());
            let result = plain.with_gate_crowd(3, 0x0104);
            let mut bytes = BytesMut::new();
            result.write_to(&mut bytes, &context).unwrap();
            assert_eq!(bytes.as_ref(), [1, 42, 0, 0, 0, 3, 0, 4, 1, 2, 1, 0, 0, 0, 0, 0, 0]);
            assert_eq!(result.byte_size(), bytes.len());
            let mut rest = &bytes[..];
            let TargetEntityResult::Success(gate) = TargetEntityResult::read_from(&mut rest, &context).unwrap() else {
                panic!("a gate answers with a success");
            };
            assert!(rest.is_empty());
            assert_eq!((gate.gate_crowd, gate.gate_menu()), (Some((3, 0x0104)), Some((0x0102, None))));
        }
    }

    #[test]
    fn the_gate_of_mount_roc_has_its_levels_in_front_of_the_menu() {
        let context = SerdeContext::default();
        WireEntityCatalog::install(&context).record_spawn(42, ROC_GATE_BUILDING, WireEntityKind::TeleportGate { has_tax: false });
        let plain = TargetEntityResult::success_teleport_gate(42, 0x0101, None);
        assert!(plain.write_to(&mut BytesMut::new(), &context).is_err());
        let result = plain.with_gate_levels(80, 110);
        let mut bytes = BytesMut::new();
        result.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes.as_ref(), [1, 42, 0, 0, 0, 80, 0, 0, 0, 110, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(result.byte_size(), bytes.len());
        let mut rest = &bytes[..];
        let TargetEntityResult::Success(gate) = TargetEntityResult::read_from(&mut rest, &context).unwrap() else {
            panic!("a gate answers with a success");
        };
        assert!(rest.is_empty());
        assert_eq!((gate.gate_levels, gate.gate_menu()), (Some((80, 110)), Some((0x0101, None))));
    }

    #[test]
    fn the_tomb_has_its_entries_in_front_of_the_menu() {
        let context = SerdeContext::default();
        let kind = WireEntityKind::TeleportGate { has_tax: false };
        WireEntityCatalog::install(&context).record_spawn(42, TOMB_GATE_BUILDING, kind);
        let gate = |entries: Vec<(u8, u8)>| {
            TargetEntityResult::success_teleport_gate(42, 0x0101, None).with_tomb_entries(entries)
        };
        let menu = [1, 1, 0, 0, 0, 0, 0, 0];
        for (entries, block) in [(vec![], &[0][..]), (vec![(2, 0), (1, 0), (0, 3)], &[3, 2, 0, 1, 0, 0, 3])] {
            let result = gate(entries.clone());
            let mut bytes = BytesMut::new();
            result.write_to(&mut bytes, &context).unwrap();
            assert_eq!(bytes.as_ref(), [&[1, 42, 0, 0, 0], block, &menu[..]].concat());
            assert_eq!(result.byte_size(), bytes.len());
            let mut rest = &bytes[..];
            let TargetEntityResult::Success(read) = TargetEntityResult::read_from(&mut rest, &context).unwrap() else {
                panic!("a gate answers with a success");
            };
            assert!(rest.is_empty());
            assert_eq!((read.tomb_entries(), read.gate_menu()), (Some(&entries[..]), Some((0x0101, None))));
        }
        // The client has room for five, and no other building has the block.
        assert!(gate(vec![(1, 0); 5]).write_to(&mut BytesMut::new(), &context).is_ok());
        assert!(gate(vec![(1, 0); 6]).write_to(&mut BytesMut::new(), &context).is_err());
        let six = [&[1, 42, 0, 0, 0, 6][..], &[0; 20]].concat();
        assert!(TargetEntityResult::read_from(&mut &six[..], &context).is_err());
        let plain = TargetEntityResult::success_teleport_gate(42, 0x0101, None);
        assert!(plain.write_to(&mut BytesMut::new(), &context).is_err());
        assert!(gate(vec![]).write_to(&mut BytesMut::new(), &context_with(42, kind)).is_err());
    }

    #[test]
    fn a_gate_can_have_lines_behind_its_menu() {
        let context = context_with(42, WireEntityKind::TeleportGate { has_tax: false });
        let rows = vec![GateRow::Text("AB".into()), GateRow::LastPlace, GateRow::Place { region: 0x6162, position: [1, -1, 2] }];
        let result = TargetEntityResult::success_teleport_gate(42, 1, None).with_gate_rows(rows.clone());
        let mut bytes = BytesMut::new();
        result.write_to(&mut bytes, &context).unwrap();
        let lines = [3, 1, 2, 0, b'A', b'B', 0, 2, 0x62, 0x61, 1, 0, 0, 0, 255, 255, 255, 255, 2, 0, 0, 0];
        assert_eq!(bytes.as_ref(), [&[1, 42, 0, 0, 0, 1, 0, 0, 4, 0, 0, 0, 0][..], &lines].concat());
        assert_eq!(result.byte_size(), bytes.len());
        let mut rest = &bytes[..];
        let TargetEntityResult::Success(gate) = TargetEntityResult::read_from(&mut rest, &context).unwrap() else {
            panic!("a gate answers with a success");
        };
        assert!(rest.is_empty());
        assert_eq!((gate.gate_rows(), gate.gate_menu()), (Some(&rows[..]), Some((0x0400_0001, None))));
        // The client reads the lines because of the menu bit alone.
        let bare = TargetEntityResult::success_teleport_gate(42, 1 << GATE_MENU_BIT_ROWS, None);
        assert!(bare.write_to(&mut BytesMut::new(), &context).is_err());
    }

    #[test]
    fn the_way_to_seth_counts_the_players_inside() {
        use crate::egypt_temple::SETH_GATE_BUILDING;
        let kind = WireEntityKind::TeleportGate { has_tax: false };
        let context = SerdeContext::default();
        WireEntityCatalog::install(&context).record_spawn(42, SETH_GATE_BUILDING, kind);
        let gate = TargetEntityResult::success_teleport_gate(42, 1, None).with_gate_rows(vec![GateRow::LastPlace]);
        assert!(gate.write_to(&mut BytesMut::new(), &context).is_err(), "the client always reads both numbers");
        let gate = gate.with_gate_places(3, 32);
        let mut bytes = BytesMut::new();
        gate.write_to(&mut bytes, &context).unwrap();
        assert_eq!(bytes.as_ref(), [1, 42, 0, 0, 0, 3, 32, 1, 0, 0, 4, 0, 0, 0, 0, 1, 0]);
        assert_eq!(gate.byte_size(), bytes.len());
        let mut rest = &bytes[..];
        assert!(TargetEntityResult::read_from(&mut rest, &context).is_ok() && rest.is_empty());
    }

    #[test]
    fn unknown_ids_fail_before_serialization_guesses_a_layout() {
        let context = SerdeContext::default();
        WireEntityCatalog::install(&context);
        let target = TargetSuccessData {
            unique_id: 99,
            health: Some(100),
            monster_data: Some(TargetMonsterData {
                unknown: 0,
                #[cfg(feature = "v657")]
                option_mask: 0,
                #[cfg(not(feature = "v657"))]
                interact_data: Some(5),
            }),
            npc_data: None,
            standard_npc_menu: None,
            gate_menu: None,
            gate_crowd: None,
            tomb_entries: None,
            gate_levels: None,
            gate_places: None,
            gate_rows: None,
            interaction_menu: None,
            stone_flag: None,
        };
        let mut bytes = BytesMut::new();

        assert!(matches!(
            target.write_to(&mut bytes, &context),
            Err(SerializationError::UnknownVariation(99, _))
        ));
        assert!(bytes.is_empty());
    }
}

#[cfg(test)]
mod social_wire_tests {
    use super::*;
    use crate::inventory::ConsignmentResponse;

    #[test]
    fn v1696_social_requests_have_no_actor_and_replies_include_it() {
        let ctx = SerdeContext::default();
        let mut bytes = bytes::BytesMut::new();
        let uid = 0x01020304;
        let mut input = &[6u8][..];
        let action = EmoteRequest::read_from(&mut input, &ctx).unwrap().0;
        assert!(input.is_empty());
        assert_eq!(action, 6);
        assert!(EmoteRequest::read_from(&mut &[][..], &ctx).is_err());
        Emote { uid, action }.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.as_ref(), &[4, 3, 2, 1, 6]);
        bytes.clear();
        AppearanceUpdate { uid, flags: 0x11 }.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.as_ref(), &[4, 3, 2, 1, 0x11]);
        bytes.clear();
        GameGuideResponse::Success(1u64 << 63).write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.as_ref(), &[1, 0, 0, 0, 0, 0, 0, 0, 128]);
        bytes.clear();
        ConsignmentResponse::success_empty().write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.as_ref(), &[1, 0]);
    }
}
