use once_cell::sync::OnceCell;
use pk2_sync::sync::Pk2;
use silkroad_data::characterdata::{load_character_map, RefCharacterData};
use silkroad_data::datamap::DataMap;
use silkroad_data::gold::{load_gold_map, GoldMap};
use silkroad_data::itemdata::{load_item_map, RefItemData};
use silkroad_data::level::{load_level_map, LevelMap};
use silkroad_data::masterydata::{load_mastery_map, RefMasteryData};
use silkroad_data::quest::QuestCatalog;
use silkroad_data::skilldata::{load_skill_map, RefSkillData};
use silkroad_data::teleport::{
    load_fortress_gates, load_optional_teleport_map, load_teleport_buildings, load_teleport_links, load_teleport_map,
    OptionalTeleportLocation, TeleportBuilding, TeleportLink, TeleportLocation,
};
use silkroad_data::{DataEntry, FileError};
use silkroad_protocol::world::{
    NPC_MENU_BIT_AVATAR_MAGIC, NPC_MENU_BIT_GACHA, NPC_MENU_BIT_GACHA_GUIDE, NPC_MENU_BIT_GACHA_PRE,
    NPC_MENU_BIT_SHOP, NPC_MENU_BIT_STORAGE, NPC_MENU_BIT_TALK_END, NPC_MENU_BIT_TALK_START,
    NPC_MENU_BIT_WITHDRAW_SKILL,
};
use std::collections::{HashMap, HashSet};
use std::io::Read;

static SHOP_NPCS: OnceCell<HashSet<u32>> = OnceCell::new();
#[path = "shop.rs"]
mod shop;
pub(crate) use shop::ShopOffer;
static NPC_SHOP_ITEMS: OnceCell<shop::Catalog> = OnceCell::new();
static ITEMS: OnceCell<DataMap<RefItemData>> = OnceCell::new();
static CHARACTERS: OnceCell<DataMap<RefCharacterData>> = OnceCell::new();
static SKILLS: OnceCell<DataMap<RefSkillData>> = OnceCell::new();
static LEVELS: OnceCell<LevelMap> = OnceCell::new();
static GOLD: OnceCell<GoldMap> = OnceCell::new();
static MASTERIES: OnceCell<DataMap<RefMasteryData>> = OnceCell::new();
static QUESTS: OnceCell<QuestCatalog> = OnceCell::new();
static TELEPORTS: OnceCell<HashMap<u16, TeleportLocation>> = OnceCell::new();
static OPTIONAL_TELEPORTS: OnceCell<HashMap<u32, OptionalTeleportLocation>> = OnceCell::new();
static TELEPORT_LINKS: OnceCell<Vec<TeleportLink>> = OnceCell::new();
static TELEPORT_BUILDINGS: OnceCell<DataMap<TeleportBuilding>> = OnceCell::new();
static FORTRESS_GATES: OnceCell<HashSet<String>> = OnceCell::new();

pub struct WorldData;

impl WorldData {
    /// The real characters, for tests that compute damage against monsters.
    #[cfg(test)]
    pub(crate) fn load_characters_for_test() -> &'static DataMap<RefCharacterData> {
        CHARACTERS.get_or_init(|| {
            let archive = pk2_sync::sync::readonly::Pk2::open_readonly(
                std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), super::BLOWFISH_KEY,
            ).unwrap();
            load_character_map(&archive).unwrap()
        })
    }

    /// None also while no data is loaded, as in most tests.
    pub(crate) fn skill(ref_id: u32) -> Option<&'static RefSkillData> {
        SKILLS.get()?.find_id(ref_id)
    }

    /// None also while no data is loaded, as in most tests.
    pub(crate) fn character_code(ref_id: u32) -> Option<&'static str> {
        CHARACTERS.get()?.find_id(ref_id).map(|character| character.common.id.as_str())
    }

    /// What the character row says, whatever the living monster is. None without data.
    pub(crate) fn character_rarity(ref_id: u32) -> Option<silkroad_definitions::rarity::EntityRarity> {
        CHARACTERS.get()?.find_id(ref_id).map(|character| character.rarity)
    }

    pub(crate) fn loaded() -> bool {
        ITEMS.get().is_some() && CHARACTERS.get().is_some() && GOLD.get().is_some()
    }

    pub(crate) fn load_data_from(media_pk2: &Pk2<impl std::io::Read + std::io::Seek>) -> Result<(), FileError> {
        let levels = load_level_map(media_pk2)?;
        let gold = load_gold_map(media_pk2)?;
        let characters = load_character_map(media_pk2)?;
        let items = load_item_map(media_pk2)?;
        crate::game::attendance::load(media_pk2, &items);
        crate::mall::catalog::load(media_pk2, &items);
        crate::game::magic_pop::load(media_pk2)?;
        crate::game::alchemy::stones::load(media_pk2)?;
        if let Err(error) = crate::game::jobs::load_tables(media_pk2) {
            tracing::warn!(%error, "Job tables are missing. Nobody can be promoted.");
        }
        crate::game::crafting::catalog::load(media_pk2, &items);
        crate::game::item_exchange::catalog::load(media_pk2, &items);
        crate::game::item_boxes::load(media_pk2, &items);
        crate::game::avatar_options::load(media_pk2);
        crate::game::consignment::catalog::load(media_pk2);
        crate::game::titles::catalog::load(media_pk2);
        crate::game::devil::load(media_pk2, &items)?;
        crate::game::sets::load(media_pk2)?;
        crate::game::companions::load_fellow_growth(media_pk2);
        let mut shop_group = Vec::new();
        media_pk2
            .open_file("/server_dep/silkroad/textdata/refshopgroup.txt")
            .map_err(FileError::from)?
            .read_to_end(&mut shop_group)?;
        let shop_group = if let Some(utf16) = shop_group.strip_prefix(&[0xFF, 0xFE]) {
            let units = utf16
                .chunks_exact(2)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
                .collect::<Vec<_>>();
            String::from_utf16_lossy(&units)
        } else {
            String::from_utf8_lossy(&shop_group)
                .trim_start_matches('\u{feff}')
                .to_owned()
        };
        let shop_npcs = shop_group
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                if fields.next() != Some("1") {
                    return None;
                }
                let npc = characters.find_code(fields.nth(3)?)?;
                npc.common.service.then_some(npc.ref_id())
            })
            .collect();
        let skills = load_skill_map(media_pk2)?;
        crate::game::boosters::tickets::load(media_pk2,&items,&skills)?;
        let masteries = load_mastery_map(media_pk2)?;
        let quests = QuestCatalog::load(media_pk2)?;
        crate::management::admin::catalogue::load_labels(media_pk2, &quests);
        let teleports = load_teleport_map(media_pk2)?;
        let optional_teleports = load_optional_teleport_map(media_pk2)?;
        let teleport_links = load_teleport_links(media_pk2)?;
        let teleport_buildings = load_teleport_buildings(media_pk2)?;
        let fortress_gates = load_fortress_gates(media_pk2)?;

        let _ = LEVELS.set(levels);
        let _ = GOLD.set(gold);
        let _ = CHARACTERS.set(characters);
        let _ = ITEMS.set(items);
        let _ = SHOP_NPCS.set(shop_npcs);
        let _ = SKILLS.set(skills);
        let _ = MASTERIES.set(masteries);
        let _ = QUESTS.set(quests);
        let _ = TELEPORTS.set(teleports);
        let _ = OPTIONAL_TELEPORTS.set(optional_teleports);
        let _ = TELEPORT_LINKS.set(teleport_links);
        let _ = TELEPORT_BUILDINGS.set(teleport_buildings);
        let _ = FORTRESS_GATES.set(fortress_gates);
        let _ = NPC_SHOP_ITEMS.set(shop::catalog());
        Ok(())
    }

    pub(crate) fn shop_goods(id:u32)->impl Iterator<Item=(u8,u8,&'static ShopOffer)>{
        NPC_SHOP_ITEMS.get().into_iter().flat_map(|c| c.iter()).filter_map(move |(&(npc,tab,slot),o)|
            (npc==id).then_some((tab,slot,o)))
    }

    pub(crate) fn get_npc_shop_item(npc_ref_id: u32, tab: u8, slot: u8) -> Option<&'static ShopOffer> {
        NPC_SHOP_ITEMS
            .get()
            .and_then(|shops| shops.get(&(npc_ref_id, tab, slot)))
    }

    /// What the shops ask for one piece of an item that costs gold alone.
    /// The lowest price counts, so that nobody earns by buying and selling.
    pub(crate) fn shop_price(item: u32) -> Option<u64> {
        NPC_SHOP_ITEMS.get()?.values()
            .filter(|offer| offer.item_id == item && offer.units == 1 && offer.gold > 0
                && offer.tokens.is_empty() && offer.guild_points == 0 && offer.honor_points == 0)
            .map(|offer| offer.gold)
            .min()
    }

    pub(crate) fn sells_honor_goods(npc_ref_id: u32) -> bool {
        let sells = |(&(npc, ..), offer): (&(u32, u8, u8), &ShopOffer)| npc == npc_ref_id && offer.honor_points > 0;
        NPC_SHOP_ITEMS.get().is_some_and(|shops| shops.iter().any(sells))
    }

    pub fn has_npc_shop(ref_id: u32) -> bool {
        SHOP_NPCS
            .get()
            .expect("Shop groups should have been set")
            .contains(&ref_id)
    }

    pub fn compute_npc_option_mask(has_shop: bool, code_name: &str) -> u64 {
        let is_warehouse = code_name.contains("_WAREHOUSE");
        let is_gacha_machine = code_name.contains("_GACHA_MACHINE");
        let is_gacha_guide = code_name.ends_with("_GACHA_OPERATOR");

        let mut mask = 1u64 << NPC_MENU_BIT_TALK_END;
        // Premium Service Manager. Hidden while renaming is switched off.
        if code_name == "NPC_CH_EVENT_KISAENG2" {
            mask |= silkroad_protocol::renaming::NPC_MENU_MASK;
        }
        if silkroad_protocol::local_guild::is_guild_manager(code_name) {
            // Guild management and the merchant tabs are independent services.
            mask |= silkroad_protocol::local_guild::CREATE_MASK;
        }
        // No generic quest dialogue for decorations or the arena's state-dependent greeting.
        if !is_gacha_machine && !matches!(code_name,
            "NPC_EU_EVENT_CARNIVAL_OBJECT_2011" | "NPC_COS_P_CIRCUSBEAR" | "NPC_SURVIVAL_ARENA_MANAGER"
        ) {
            mask |= 1u64 << NPC_MENU_BIT_TALK_START;
        }
        if has_shop && !is_warehouse && !is_gacha_machine {
            mask |= 1u64 << NPC_MENU_BIT_SHOP;
            if crate::game::inventory::is_repair_vendor(code_name) {
                mask |= 1u64 << silkroad_protocol::world::NPC_MENU_BIT_REPAIR;
            }
            if code_name.contains("_POTION") {
                mask |= 1u64 << NPC_MENU_BIT_WITHDRAW_SKILL;
            }
            if code_name.contains("_SMITH") {
                mask |= 1u64 << NPC_MENU_BIT_AVATAR_MAGIC;
            }
            // Without this bit the client refuses the sale of a transport by itself.
            if crate::game::companions::is_stable(code_name) {
                mask |= 1u64 << silkroad_protocol::world::NPC_MENU_BIT_BUYS_TRANSPORT;
            }
        }
        if is_warehouse {
            mask |= 1u64 << NPC_MENU_BIT_STORAGE;
        }
        // Lottery tickets and the Genie have their own dialogue, not a POP machine.
        if is_gacha_guide {
            mask |= 1u64 << NPC_MENU_BIT_GACHA_GUIDE;
        }
        if is_gacha_machine {
            mask |= (1u64 << NPC_MENU_BIT_GACHA)
                | (1u64 << NPC_MENU_BIT_GACHA_PRE)
                | (1u64 << NPC_MENU_BIT_GACHA_GUIDE);
        }
        mask
    }

    pub fn npc_option_mask(ref_id: u32, code_name: &str) -> u64 {
        Self::compute_npc_option_mask(Self::has_npc_shop(ref_id), code_name)
    }

    pub fn items() -> &'static DataMap<RefItemData> {
        ITEMS.get().expect("Items should have been set")
    }

    pub fn characters() -> &'static DataMap<RefCharacterData> {
        CHARACTERS.get().expect("Characters should have been set")
    }

    pub fn skills() -> &'static DataMap<RefSkillData> {
        SKILLS.get().expect("Skills should have been set")
    }

    /// No requirement is available before the level table has been loaded.
    pub(crate) fn level_exp(level: u8) -> Option<u64> {
        LEVELS.get()?.get_exp_for_level(level)
    }

    pub fn levels() -> &'static LevelMap {
        LEVELS.get().expect("Levels should have been set")
    }

    pub fn quests() -> &'static QuestCatalog {
        QUESTS.get().expect("Quests should have been set")
    }

    pub fn gold() -> &'static GoldMap {
        GOLD.get().expect("Gold should have been set")
    }

    pub(crate) fn teleports() -> &'static HashMap<u16, TeleportLocation> {
        TELEPORTS.get().expect("Teleports should have been set")
    }

    pub(crate) fn optional_teleports() -> &'static HashMap<u32, OptionalTeleportLocation> {
        OPTIONAL_TELEPORTS
            .get()
            .expect("Optional teleports should have been set")
    }

    pub(crate) fn gate_links() -> &'static [TeleportLink] {
        TELEPORT_LINKS.get().expect("Teleport links loaded")
    }

    pub(crate) fn city_gate(code: &str) -> bool {
        matches!(code, "GATE_CH" | "GATE_WC" | "GATE_KT" | "GATE_EU" | "GATE_CA" | "GATE_SD1" | "GATE_SD2" |
            "GATE_AR" | "GATE_AR_M" | "GATE_AR_N" | "GATE_AR_W" | "GATE_AR_S")
    }

    pub(crate) fn return_gates() -> impl Iterator<Item = (&'static TeleportLocation, &'static TeleportBuilding, bool)> {
        let buildings = TELEPORT_BUILDINGS.get().expect("Teleport buildings loaded");
        let fortresses = FORTRESS_GATES.get().expect("Fortress data loaded");
        Self::teleports().values().filter_map(move |gate| {
            let building = buildings.find_id(u32::from(gate.npc_id?.get()))?;
            (gate.active
                && building.common.service
                && (building.common.type_id == silkroad_definitions::TypeId(4, 1, 1, 0)
                    && (gate.respawn_point || Self::city_gate(&gate.code) || crate::game::caves::is_entrance(gate)
                        || [crate::game::instance::TOMB_GATE, crate::game::instance::HIDEOUT_GATE].contains(&gate.ref_id))
                    || building.common.type_id == silkroad_definitions::TypeId(4, 1, 1, 1)
                        && crate::game::fortress::catalog::is_gate(gate.ref_id)))
                .then(|| (gate, building, fortresses.contains(&gate.code)))
        })
    }

    /// A building that teleports.
    pub(crate) fn gate_building(id: u32) -> Option<&'static TeleportBuilding> {
        TELEPORT_BUILDINGS.get()?.find_id(id).filter(|building| building.common.service)
    }

    pub fn masteries() -> &'static DataMap<RefMasteryData> {
        MASTERIES.get().expect("Masteries should have been set")
    }
}

#[cfg(test)]
mod tests {
    use super::WorldData;

    #[test]
    fn smith_npc_option_mask_matches_client_menu_order() {
        assert_eq!(WorldData::compute_npc_option_mask(true, "NPC_CH_GENARAL_SP"), 0x2007);
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_CH_GENARAL_SP"), 0x2005);
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_EU_GUILD"), 0x2005);
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_CH_QT_GENARAL_SP"), 5);
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_SD_GUILD_AGENT3"), 5);
        assert_eq!(WorldData::compute_npc_option_mask(true, "NPC_EU_SMITH"), 0x4000_0017);
        assert_eq!(WorldData::compute_npc_option_mask(true, "NPC_CH_SMITH"), 0x4000_0017);
    }

    #[test]
    fn jangan_event_roles_do_not_inherit_unrelated_menus() {
        for code in ["NPC_CH_TICKET", "NPC_CH_LOTTERY", "NPC_GACHA_LAMP_GENIE", "NPC_CH_EVENT_CLOWN_BALLOON"] {
            assert_eq!(WorldData::compute_npc_option_mask(false, code), 5, "{code}");
        }
        for code in ["NPC_COS_P_CIRCUSBEAR", "NPC_EU_EVENT_CARNIVAL_OBJECT_2011"] {
            assert_eq!(WorldData::compute_npc_option_mask(false, code), 1, "{code}");
        }
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_CH_GACHA_OPERATOR"), 5 | 1 << 16);
    }

    #[test]
    fn potion_warehouse_and_standard_npc_option_masks_match_client() {
        assert_eq!(WorldData::compute_npc_option_mask(true, "NPC_CH_POTION"), 0x0407);
        assert_eq!(WorldData::compute_npc_option_mask(true, "NPC_CH_HORSE"), 0x0807);
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_CH_HORSE"), 0x05);
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_CH_WAREHOUSE_M"), 0x0D);
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_CH_EVENT_KISAENG2"), 0x1C_0000_0005);
        assert_eq!(WorldData::compute_npc_option_mask(true, "NPC_EU_ARMOR"), 0x17);
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_EU_SMITH"), 0x05);
        assert_eq!(WorldData::compute_npc_option_mask(true, "NPC_EU_STABLE"), 0x07);
        assert_eq!(WorldData::compute_npc_option_mask(false, "NPC_CH_SOLDIER_EAST1"), 0x05);
        assert_eq!(
            WorldData::compute_npc_option_mask(false, "NPC_KT_GACHA_MACHINE"),
            (1u64 << 0) | (1u64 << 15) | (1u64 << 16) | (1u64 << 62)
        );
    }
}
