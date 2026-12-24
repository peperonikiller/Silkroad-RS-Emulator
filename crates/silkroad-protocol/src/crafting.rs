//! Recipes and crafting in iSRO 1.696 (window 0xDD and the Craft window 0xDC).
//! Every layout names the client function that writes or reads it.
//! A string is a byte string with a u16 length.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// NPC menu bit that shows "Learn recipe" (00D16A90 adds entry 0x46 for it).
/// The client sends the bit number as the option of 7046, and the same number
/// in B046 opens the recipe window (008913B0).
pub const NPC_MENU_BIT_RECIPES: u8 = 0x2a;

/// Writer 00D42430.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7534)]
pub struct LearnRecipeRequest {
    /// Unique ID of the selected NPC.
    pub npc: u32,
    pub recipe: u32,
    pub code: String,
}

/// Reader 00DFE1E0. On success the client adds the recipe itself.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb534)]
pub enum LearnRecipeReply {
    #[silkroad(value = 1)]
    Success { recipe: u32, code: String },
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct KnownRecipe {
    pub recipe: u32,
    /// Seconds until the recipe can be used again.
    pub cooldown: u32,
}

/// Reader 00DF8680. The client drops the list while its recipe window does not
/// exist. A repeated entry changes nothing (00EEEE40 and 00EEEFB0).
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3535)]
pub struct KnownRecipes {
    pub recipes: Vec<KnownRecipe>,
}

/// Writer 00EE1460 for 1 and 00D42270 for 2.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7538)]
pub enum CraftRequest {
    #[silkroad(value = 1)]
    Make { recipe: u32, code: String, slots: Vec<u8>, count: u8 },
    #[silkroad(value = 2)]
    Cancel,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct SlotAmount {
    pub slot: u8,
    /// What the slot holds afterwards. In `spent`, 0 empties the slot.
    pub amount: u16,
}

/// Reader 00DFF680.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb538)]
pub enum CraftReply {
    #[silkroad(value = 1)]
    Accepted(CraftResult),
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum CraftResult {
    /// One finished item. The client lowers its own count by one.
    #[silkroad(value = 1)]
    Finished {
        success: u8,
        /// Only for slots that hold an item already. The client reads that item.
        gained: Vec<SlotAmount>,
        spent: Vec<SlotAmount>,
    },
    #[silkroad(value = 2)]
    Cancelled,
}

/// Texts of 00CD6ED0, category 0x23, shared by both replies.
pub mod codes {
    pub const LEVEL_TOO_LOW: u16 = 0x8803;
    pub const NOT_ENOUGH_GOLD: u16 = 0x8804;
    pub const NO_SUCH_RECIPE: u16 = 0x8805;
    pub const ALREADY_LEARNED: u16 = 0x8806;
    pub const CONDITION_NOT_MET: u16 = 0x8807;
    pub const FAILED: u16 = 0x8808;
    pub const BAG_FULL: u16 = 0x8810;
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<LearnRecipeRequest>()
        .register_incoming::<CraftRequest>()
        .register_outgoing::<LearnRecipeReply>()
        .register_outgoing::<KnownRecipes>()
        .register_outgoing::<CraftReply>()
}
