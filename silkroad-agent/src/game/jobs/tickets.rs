//! Storage keepers exchange sealed runes. Commerce managers trade tickets for bundles of
//! job equipment, and bundles of the three lower grades become tickets again.
//! The menu entries and the texts are in the client. The amounts are not, so
//! they are local. See docs/systems/jobs.md.
use super::job_type;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::config::GameConfig;
use crate::game::alchemy::processing::ProcessError;
use crate::game::crafting::{free, place, show_gain, Occupied};
use crate::game::inventory::checkout::{self, Draft, Receipt};
use crate::game::target::{Target, MAX_TARGET_DISTANCE};
use crate::input::PlayerInputEvent;
use crate::world::WorldData;
use bevy::prelude::*;
use rand::{Rng, RngExt};
use silkroad_data::itemdata::RefItemData;
use silkroad_data::{DataEntry, DataMap};
use silkroad_game_base::MainInventorySlot;
use silkroad_protocol::quest::{QuestDialogue, QuestDialogueChoices, QuestDialogueSelection};
use silkroad_protocol::world::{JobType, NpcTalkRequest, UnTargetEntityResponse};
use std::time::Duration;

pub(super) const TICKET: &str = "ITEM_TRADE_STATEMENT";
/// All of them have the same text.
const TICKETS: [&str; 3] = [TICKET, "ITEM_MALL_TRADE_STATEMENT", "ITEM_PRE_MALL_TRADE_STATEMENT"];
const PARTS: [&str; 10] =
    ["WEAPON", "ARMOR", "HAT", "SHOULDER", "GLOVE", "PANTS", "SHOES", "RING", "EARRING", "NECKLACE"];
/// Grades and their weights. These are the ones that the Shining Stone recipe
/// of the client has for the stones of the same five grades.
const GRADES: [(char, f64); 5] = [('A', 0.35), ('B', 0.3), ('C', 0.2), ('D', 0.1), ('E', 0.05)];
/// Bundles for one ticket on the way back.
const BUNDLES_PER_TICKET: u16 = 2;
/// The number that the client sends for the first line of a list (30D4).
const FIRST_CHOICE: u8 = 5;
const FIRST_BAG_SLOT: usize = 17;

/// One entry of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum Deal {
    Bundles,
    /// The grade that is taken back.
    Back(char),
    Magic,
    Reinforcement,
}

impl Deal {
    const ALL: [(u8, Deal); 6] = [
        (0x2c, Deal::Bundles),
        (0x2d, Deal::Magic),
        (0x2e, Deal::Reinforcement),
        (0x30, Deal::Back('A')),
        (0x31, Deal::Back('B')),
        (0x32, Deal::Back('C')),
    ];

    /// The number in 7046 is the menu bit (00D2B060).
    fn of(option: u8) -> Option<Deal> {
        Deal::ALL.iter().find(|entry| entry.0 == option).map(|entry| entry.1)
    }

    /// A is the offer, B the choice, C done, D no space and E nothing to exchange.
    fn text(self, line: char) -> String {
        match self {
            Deal::Magic => format!("SN_TALK_TRADE_MAGIC_STONE_{line}"),
            Deal::Reinforcement => format!("SN_TALK_TRADE_UPGRADE_STONE_{line}"),
            Deal::Bundles => format!("SN_TALK_TRADE_{line}"),
            Deal::Back('A') => format!("SN_TALK_TRADE_1_{line}"),
            Deal::Back('B') => format!("SN_TALK_TRADE_2_{line}"),
            Deal::Back(_) => format!("SN_TALK_TRADE_3_{line}"),
        }
    }

    pub(in crate::game) fn say(self, client: &Client, line: char) {
        client.send(QuestDialogue { kind: 1, text_key: self.text(line), choices: None, extra: None });
    }

    fn ask(self, client: &Client) {
        let text_keys = vec![self.text('B'), "SN_TALK_COMMON_EXIT".into()];
        client.send(QuestDialogue {
            kind: 4,
            text_key: self.text('A'),
            choices: Some(QuestDialogueChoices { text_keys }),
            extra: None,
        });
    }
}

/// Storage keepers and commerce managers offer distinct exchanges.
pub(super) fn menu(code: &str) -> u64 {
    let keeper = code.contains("_WAREHOUSE");
    if !keeper && !code.ends_with("_COMMERCE1") && !code.ends_with("_COMMERCE2") {
        return 0;
    }
    Deal::ALL.iter()
        .filter(|(_, deal)| matches!(deal, Deal::Magic | Deal::Reinforcement) == keeper)
        .fold(0, |mask, entry| mask | 1 << entry.0)
}

/// An offer that waits for an answer.
#[derive(Component)]
struct Offer {
    npc: Entity,
    deal: Deal,
    expires: Duration,
}

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<NpcTalkRequest>>()
        .add_message::<PlayerInputEvent<QuestDialogueSelection>>()
        .add_systems(
            Update,
            (open, choose)
                .chain()
                .after(checkout::finish)
                .after(crate::game::target::open_npc_shop)
                .run_if(|settings: Res<GameConfig>| settings.systems.jobs),
        );
}

/// The selected NPC, if it makes this deal and the player stands at it.
fn visited(
    npcs: &Query<(&Position, &NPC)>,
    target: Option<&Target>,
    position: &Position,
    deal: Deal,
) -> Option<Entity> {
    let entity = target?.entity();
    let (place, npc) = npcs.get(entity).ok()?;
    let offered = Deal::ALL.iter().any(|&(bit, other)| other == deal && npc.option_mask & 1 << bit != 0);
    (offered && place.gap_to(position) < MAX_TARGET_DISTANCE).then_some(entity)
}

fn open(
    mut requests: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    players: Query<(&Client, &Player, &Position, &Health, Option<&Target>, Occupied)>,
    npcs: Query<(&Position, &NPC)>,
    lookup: Res<crate::world::EntityLookup>,
    time: Res<Time<Real>>,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, player, position, health, target, occupied)) = players.get(event.player) else {
            continue;
        };
        cmd.entity(event.player).try_remove::<Offer>();
        let Some(deal) = Deal::of(event.input.option).filter(|_| free(player, health, occupied)) else {
            continue;
        };
        let npc = visited(&npcs, target, position, deal)
            .filter(|&npc| lookup.get_entity_for_id(event.input.unique_id) == Some(npc));
        if let Some(npc) = npc {
            deal.ask(client);
            let expires = time.elapsed() + Duration::from_secs(60);
            cmd.entity(event.player).try_insert(Offer { npc, deal, expires });
        }
    }
}

fn choose(
    mut requests: MessageReader<PlayerInputEvent<QuestDialogueSelection>>,
    mut players: Query<(
        &Client,
        &Player,
        &Position,
        &Health,
        &mut PlayerInventory,
        &GoldPouch,
        Option<&Target>,
        Occupied,
        &mut Offer,
    )>,
    npcs: Query<(&Position, &NPC)>,
    items: Option<Res<Goods>>,
    time: Res<Time<Real>>,
    mut store: checkout::Store,
    mut cmd: Commands,
) {
    for event in requests.read() {
        let Ok((client, player, position, health, mut bag, gold, target, occupied, mut offer)) =
            players.get_mut(event.player)
        else {
            continue;
        };
        // Commands remove the offer only after this system. Consume it now so
        // a second answer in the same tick cannot undo a cancellation.
        let expires = std::mem::take(&mut offer.expires);
        if expires.is_zero() {
            continue;
        }
        let deal = offer.deal;
        cmd.entity(event.player).try_remove::<Offer>();
        let here = visited(&npcs, target, position, deal) == Some(offer.npc) && time.elapsed() < expires;
        if !here || !free(player, health, occupied) || event.input.selection != FIRST_CHOICE || bag.busy() {
            client.send(UnTargetEntityResponse::new(true));
            continue;
        }
        let items = items.as_deref().map_or_else(WorldData::items, |goods| goods.0);
        let mut draft = Draft::new(&bag, *gold);
        match exchange(&mut draft, items, deal, job_type(player.user.job), &mut rand::rng()) {
            Ok(()) => store.submit(event.player, player, &mut bag, draft, Receipt::Bundles(deal), client),
            Err(line) => deal.say(client, line),
        }
    }
}

/// The items of the running server. Tests bring their own.
#[derive(Resource)]
struct Goods(&'static DataMap<RefItemData>);

/// Exchanges as much as surely fits. The error is the line to say.
fn exchange(
    draft: &mut Draft,
    items: &'static DataMap<RefItemData>,
    deal: Deal,
    job: JobType,
    rng: &mut impl Rng,
) -> Result<(), char> {
    let wanted: Vec<String> = match deal {
        Deal::Magic | Deal::Reinforcement => {
            let family = if deal == Deal::Magic { "MAGICRUNE" } else { "STRENTHRUNE" };
            ["MALL", "PRE_MALL", "EVENT"].map(|source| format!("ITEM_{source}_TRADE_{family}_SEAL")).to_vec()
        },
        Deal::Bundles => TICKETS.map(String::from).to_vec(),
        // Also those of the other side, which are of no use to the player.
        Deal::Back(_) if job == JobType::None => return Err('E'),
        Deal::Back(grade) => ["HUNTER", "THIEF"]
            .iter()
            .flat_map(|side| PARTS.map(|part| format!("ITEM_TRADE_{side}_{part}_{grade}")))
            .collect(),
    };
    let mut stacks: Vec<_> = draft
        .inventory
        .items()
        .filter(|(slot, item)| {
            matches!(slot, MainInventorySlot::Bag(_)) && wanted.iter().any(|code| code == item.reference.code())
        })
        .map(|(slot, item)| (slot, item.stack_size()))
        .collect();
    stacks.sort_by_key(|(slot, _)| slot.as_raw());
    let held = stacks.iter().map(|stack| u32::from(stack.1)).sum::<u32>();
    let mut touched = Vec::new();
    let gains = match deal {
        Deal::Magic | Deal::Reinforcement => {
            // The native choice says "exchange all". Place the entire result
            // on the draft, including newly freed slots, or discard it all.
            let held = u16::try_from(held).map_err(|_| 'E')?;
            spend(draft, &stacks, u32::from(held))?;
            let mut rolls = std::collections::BTreeMap::new();
            for _ in 0..held {
                *rolls.entry(rune(deal, rng)).or_insert(0u16) += 1;
            }
            rolls.into_iter().collect()
        },
        Deal::Bundles => {
            let side = match job {
                JobType::Hunter => "HUNTER",
                JobType::Thief => "THIEF",
                JobType::None => return Err('E'),
            };
            // Every bundle can be another item, so each needs a slot. This is
            // checked before the roll: a full bag never says anything about it.
            let bag = &draft.inventory;
            let used = bag.items().filter(|(slot, _)| matches!(slot, MainInventorySlot::Bag(_))).count();
            let empty = (bag.size() - FIRST_BAG_SLOT).saturating_sub(used) as u32;
            let count = if held <= empty + stacks.len() as u32 { held } else { held.min(empty) };
            if held > 0 && count == 0 {
                return Err('D');
            }
            spend(draft, &stacks, count)?;
            let mut bundle = || {
                let part = PARTS[rng.random_range(0..PARTS.len())];
                (format!("ITEM_TRADE_{side}_{part}_{}", grade(rng)), 1)
            };
            (0..count).map(|_| bundle()).collect::<Vec<_>>()
        },
        Deal::Back(_) => {
            let tickets = (held / u32::from(BUNDLES_PER_TICKET)).min(u16::MAX.into());
            spend(draft, &stacks, tickets * u32::from(BUNDLES_PER_TICKET))?;
            (tickets > 0).then(|| (TICKET.to_owned(), tickets as u16)).into_iter().collect()
        },
    };
    if gains.is_empty() {
        return Err('E');
    }
    for (code, amount) in &gains {
        place(&mut draft.inventory, items, code, *amount, &mut touched)
            .map_err(|error| if error == ProcessError::Full { 'D' } else { 'E' })?;
    }
    for raw in touched {
        show_gain(draft, raw).ok_or('E')?;
    }
    Ok(())
}

/// Placeholder probabilities until verified server weights are available.
/// Each distinct result in the item catalog currently has the same chance.
fn rune(deal: Deal, rng: &mut impl Rng) -> String {
    let grade = GRADES[rng.random_range(0..GRADES.len())].0;
    if deal == Deal::Reinforcement {
        return format!("ITEM_TRADE_STRENTHRUNE_{grade}");
    }
    let attr = ["STR", "INT", "HP", "MP"][rng.random_range(0..4)];
    let tier = rng.random_range(1..=3);
    format!("ITEM_TRADE_MAGICRUNE_{attr}_{tier}_{grade}")
}

fn grade(rng: &mut impl Rng) -> char {
    let mut left = rng.random::<f64>();
    let hit = GRADES.iter().find(|entry| {
        left -= entry.1;
        left < 0.0
    });
    hit.unwrap_or(&GRADES[0]).0
}

fn spend(draft: &mut Draft, stacks: &[(MainInventorySlot, u16)], mut count: u32) -> Result<(), char> {
    for &(slot, held) in stacks {
        let part = u32::from(held).min(count);
        if part > 0 {
            draft.inventory.take_from_slot(slot, part as u16).map_err(|_| 'E')?;
            draft.show_rest(slot);
            count -= part;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::alchemy::processing::output;
    use silkroad_definitions::TypeId;
    use silkroad_game_base::{Inventory, ItemTypeData};

    fn items() -> &'static DataMap<RefItemData> {
        static ITEMS: std::sync::OnceLock<DataMap<RefItemData>> = std::sync::OnceLock::new();
        ITEMS.get_or_init(|| {
            let sides = ["HUNTER", "THIEF"];
            let bundles = sides.iter().flat_map(|side| {
                PARTS.iter().flat_map(move |part| GRADES.map(|(grade, _)| format!("ITEM_TRADE_{side}_{part}_{grade}")))
            });
            let seals = ["MALL", "PRE_MALL", "EVENT"].into_iter().flat_map(|source| {
                ["MAGICRUNE", "STRENTHRUNE"].map(|kind| format!("ITEM_{source}_TRADE_{kind}_SEAL"))
            });
            let runes = ('A'..='E').flat_map(|grade| {
                let magic = ["STR", "INT", "HP", "MP"].into_iter().flat_map(move |attr| {
                    (1..=3).map(move |tier| format!("ITEM_TRADE_MAGICRUNE_{attr}_{tier}_{grade}"))
                });
                magic.chain([format!("ITEM_TRADE_STRENTHRUNE_{grade}")])
            });
            let codes = TICKETS.iter().map(|code| (*code).to_owned())
                .chain(bundles).chain(seals).chain(runes).chain(["ITEM_OTHER".to_owned()]);
            let list = codes.zip(1u32..).map(|(code, id)| {
                let mut row = vec!["0".to_owned(); 160];
                let TypeId(a, b, c, d) = TypeId(3, 3, 11, 12);
                for (column, value) in [
                    (0, 1),
                    (1, id),
                    (9, a.into()),
                    (10, b.into()),
                    (11, c.into()),
                    (12, d.into()),
                    (57, 50),
                    (58, 2),
                ] {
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
        silkroad_game_base::ChangeTracked::changes(&mut *bag);
        bag
    }

    fn count(bag: &Inventory, part: &str) -> u16 {
        bag.items().filter(|(_, item)| item.reference.code().contains(part)).map(|(_, item)| item.stack_size()).sum()
    }

    fn tried(bag: &PlayerInventory, deal: Deal, job: JobType) -> Result<Draft, char> {
        let mut draft = Draft::new(bag, GoldPouch::new(0));
        exchange(&mut draft, items(), deal, job, &mut rand::rng()).map(|()| draft)
    }

    #[test]
    fn every_ticket_becomes_one_bundle_of_the_own_job() {
        let held = [(17, TICKET, 12), (18, "ITEM_MALL_TRADE_STATEMENT", 3), (19, "ITEM_OTHER", 4)];
        let bag = bag(60, &held);
        for (job, own, other) in [(JobType::Hunter, "HUNTER", "THIEF"), (JobType::Thief, "THIEF", "HUNTER")] {
            let mut draft = tried(&bag, Deal::Bundles, job).ok().unwrap();
            let after = &draft.inventory;
            assert_eq!([own, other, "STATEMENT", "OTHER"].map(|part| count(after, part)), [15, 0, 0, 4]);
            // Everything that is shown is also written.
            let new = after.items().filter(|(_, item)| item.reference.code().contains(own)).count();
            assert_eq!(draft.debits.len(), 2 + new);
            assert!(silkroad_game_base::ChangeTracked::changes(&mut *draft.inventory).len() >= 1 + new);
        }
        assert_eq!(tried(&bag, Deal::Bundles, JobType::None).err(), Some('E'));
        assert_eq!(tried(&bag, Deal::Back('A'), JobType::Hunter).err(), Some('E'));
        assert_eq!(count(&bag, "STATEMENT"), 15, "the live bag waits for the commit");
    }

    #[test]
    fn a_small_bag_exchanges_what_surely_fits_and_a_full_one_nothing() {
        // Four slots, two of them empty.
        let small = bag(21, &[(17, TICKET, 10), (18, "ITEM_OTHER", 1)]);
        let draft = tried(&small, Deal::Bundles, JobType::Hunter).ok().unwrap();
        assert_eq!((count(&draft.inventory, "HUNTER"), count(&draft.inventory, "STATEMENT")), (2, 8));
        let stack = "ITEM_TRADE_HUNTER_RING_A";
        let full = bag(19, &[(17, TICKET, 2), (18, stack, 1)]);
        for _ in 0..50 {
            assert_eq!(tried(&full, Deal::Bundles, JobType::Hunter).err(), Some('D'), "also when the roll would fit");
        }
        // The last ticket leaves its slot to the bundle.
        let last = bag(19, &[(17, TICKET, 1), (18, "ITEM_OTHER", 1)]);
        let draft = tried(&last, Deal::Bundles, JobType::Thief).ok().unwrap();
        assert_eq!((count(&draft.inventory, "THIEF"), count(&draft.inventory, "STATEMENT")), (1, 0));
    }

    #[test]
    fn two_bundles_of_the_named_grade_bring_one_ticket() {
        let held = [
            (17, "ITEM_TRADE_HUNTER_RING_B", 2),
            (18, "ITEM_TRADE_THIEF_HAT_B", 3),
            (19, "ITEM_TRADE_HUNTER_RING_A", 9),
            (20, "ITEM_TRADE_HUNTER_RING_D", 9),
        ];
        let draft = tried(&bag(40, &held), Deal::Back('B'), JobType::Hunter).ok().unwrap();
        assert_eq!(["STATEMENT", "_B", "RING_A", "RING_D"].map(|part| count(&draft.inventory, part)), [2, 1, 9, 9]);
        let one = bag(40, &held[..1].iter().map(|&(raw, code, _)| (raw, code, 1)).collect::<Vec<_>>());
        assert_eq!(tried(&one, Deal::Back('B'), JobType::Hunter).err(), Some('E'));
    }

    #[test]
    fn exchange_all_only_spends_matching_seals_and_waits_for_commit() {
        let before = bag(49, &[
            (17, "ITEM_MALL_TRADE_MAGICRUNE_SEAL", 3),
            (18, "ITEM_PRE_MALL_TRADE_MAGICRUNE_SEAL", 1),
            (19, "ITEM_EVENT_TRADE_MAGICRUNE_SEAL", 2),
            (20, "ITEM_MALL_TRADE_STRENTHRUNE_SEAL", 3),
            (21, "ITEM_PRE_MALL_TRADE_STRENTHRUNE_SEAL", 1),
            (22, "ITEM_EVENT_TRADE_STRENTHRUNE_SEAL", 2),
            (23, TICKET, 4),
        ]);
        for (deal, kind, other) in [
            (Deal::Magic, "MAGICRUNE", "STRENTHRUNE"),
            (Deal::Reinforcement, "STRENTHRUNE", "MAGICRUNE"),
        ] {
            for job in [JobType::None, JobType::Hunter, JobType::Thief] {
                let draft = tried(&before, deal, job).ok().unwrap();
                let after = &draft.inventory;
                assert_eq!(count(after, &format!("{kind}_SEAL")), 0);
                assert_eq!(count(after, &format!("{other}_SEAL")), 6);
                assert_eq!(count(after, &format!("ITEM_TRADE_{kind}_")), 6);
                assert_eq!(count(after, "STATEMENT"), 4);
                assert_eq!(count(&before, "_SEAL"), 12);
                assert_eq!(tried(after, deal, job).err(), Some('E'));
            }
        }
    }

    #[test]
    fn a_seal_frees_its_slot_and_a_failed_batch_leaves_the_bag_intact() {
        use rand::SeedableRng;
        let seal = "ITEM_MALL_TRADE_MAGICRUNE_SEAL";
        let single = bag(18, &[(17, seal, 1)]);
        let draft = tried(&single, Deal::Magic, JobType::None).ok().unwrap();
        assert_eq!(count(&draft.inventory, "ITEM_TRADE_MAGICRUNE_"), 1);
        assert_eq!(draft.debits.len(), 2);
        let full = bag(18, &[(17, seal, 50)]);
        let mut draft = Draft::new(&full, GoldPouch::new(0));
        let mut rng = rand::rngs::StdRng::seed_from_u64(42);
        assert_eq!(exchange(&mut draft, items(), Deal::Magic, JobType::None, &mut rng), Err('D'));
        assert_eq!(count(&full, seal), 50);
        assert_eq!(tried(&full, Deal::Reinforcement, JobType::Thief).err(), Some('E'));
    }

    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn packed_rune_catalog_has_the_seals_and_graded_outputs() {
        let catalog = crate::world::packed_test_items();
        for item in items().iter().filter(|r| r.code().contains("RUNE")) {
            let packed = output(catalog, item.code()).unwrap();
            assert_eq!(packed.reference.max_stack_size, 50, "{}", item.code());
        }
    }

    #[test]
    fn low_grades_are_more_frequent() {
        let mut seen = std::collections::HashMap::<char, u32>::new();
        for _ in 0..10_000 {
            *seen.entry(grade(&mut rand::rng())).or_default() += 1;
        }
        assert!((3_200..3_800).contains(&seen[&'A']) && (350..650).contains(&seen[&'E']), "{seen:?}");
    }

    #[test]
    fn each_entry_of_the_menu_has_its_own_texts() {
        let texts = Deal::ALL.map(|(_, deal)| deal.text('B'));
        assert_eq!(texts, [
            "SN_TALK_TRADE_B", "SN_TALK_TRADE_MAGIC_STONE_B", "SN_TALK_TRADE_UPGRADE_STONE_B",
            "SN_TALK_TRADE_1_B", "SN_TALK_TRADE_2_B", "SN_TALK_TRADE_3_B",
        ]);
        assert_eq!(menu("NPC_CH_COMMERCE1"), 0x7_1000_0000_0000);
        assert_eq!((menu("NPC_SD_M_AREA_HUNTER"), menu("NPC_CH_SMITH")), (0, 0));
        assert_eq!(menu("NPC_CH_WAREHOUSE_M"), (1 << 0x2d) | (1 << 0x2e));
        assert_eq!(Deal::of(0x2d), Some(Deal::Magic));
        assert_eq!(Deal::of(0x2e), Some(Deal::Reinforcement));
        assert_eq!(Deal::of(0x2f), None);
    }

    /// The menu entry, the page and the choice, up to the transaction.
    #[test]
    fn only_the_first_answer_at_the_manager_exchanges_anything() {
        use crate::comp::GameEntity;
        use crate::ext::DbPool;
        use crate::persistence::{ProgressionWrites, VitalWrites};
        use silkroad_game_base::{GlobalPosition, Heading, SpawningState};
        let place = |x: f32| {
            Position::new(GlobalPosition(cgmath::Vector3::new(x, 0.0, 1000.0)), Heading::from(0u16))
        };
        // 0 is a good exchange. The others change one condition each.
        for case in 0..8 {
            let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
            let pool = {
                let _inside = runtime.enter();
                sqlx::postgres::PgPoolOptions::new()
                    .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1))
            };
            let mut app = App::new();
            app.init_resource::<Time<Real>>()
                .init_resource::<checkout::Pending>()
                .init_resource::<ProgressionWrites>()
                .init_resource::<VitalWrites>()
                .init_resource::<crate::world::EntityLookup>()
                .insert_resource(crate::tasks::TaskCreator::from(runtime))
                .insert_resource(DbPool::from(pool))
                .insert_resource(Goods(items()))
                .add_message::<PlayerInputEvent<NpcTalkRequest>>()
                .add_message::<PlayerInputEvent<QuestDialogueSelection>>()
                .add_systems(Update, (crate::game::last_page::dismiss, open, choose).chain());
            let option_mask = if case == 1 { 0 } else { menu("NPC_CH_COMMERCE1") };
            let npc = NPC { raw_heading: 0, menu: crate::comp::npc::NpcMenu::Shop, option_mask, travel: None };
            let npc = app.world_mut().spawn((npc, place(1010.0), GameEntity { unique_id: 7, ref_id: 35148 })).id();
            app.world_mut().resource_mut::<crate::world::EntityLookup>().add_entity(7, npc);
            let (connection, peer) = skrillax_server::Connection::detached();
            let mut player = Player::for_test("trader");
            player.character.state = SpawningState::Finished;
            player.user.job = if case == 2 { 0 } else { 1 };
            let entity = app
                .world_mut()
                .spawn((
                    Client(connection),
                    player,
                    place(1000.0),
                    Health::new(100),
                    bag(40, &[(17, TICKET, 3)]),
                    GoldPouch::new(0),
                    Target::for_test(npc),
                ))
                .id();
            app.world_mut().write_message(PlayerInputEvent::new(entity, NpcTalkRequest { unique_id: 7, option: 0x2c }));
            app.update();
            let page = peer.sent();
            assert_eq!(page.is_some(), case != 1, "case {case}");
            match case {
                3 => *app.world_mut().get_mut::<Position>(entity).unwrap() = place(1900.0),
                4 => *app.world_mut().get_mut::<Health>(entity).unwrap() = Health::new(0),
                5 => app.world_mut().get_mut::<PlayerInventory>(entity).unwrap().exchange_held = true,
                _ => {},
            }
            if case == 6 {
                // A replay in the same tick must not override a cancellation.
                let cancel = QuestDialogueSelection { selection: FIRST_CHOICE + 1 };
                app.world_mut().write_message(PlayerInputEvent::new(entity, cancel));
            } else if case == 7 {
                app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs(60));
            }
            for _ in 0..2 {
                let answer = QuestDialogueSelection { selection: FIRST_CHOICE };
                app.world_mut().write_message(PlayerInputEvent::new(entity, answer));
                app.update();
            }
            let submitted = app.world().get::<PlayerInventory>(entity).unwrap().quest_pending;
            assert_eq!(submitted, case == 0, "case {case}");
            assert_eq!(count(app.world().get::<PlayerInventory>(entity).unwrap(), "STATEMENT"), 3, "case {case}");
            assert!(app.world().get::<Offer>(entity).is_none());
            if case == 2 {
                let page = peer.sent().unwrap();
                assert_eq!(page.as_packet::<QuestDialogue>().unwrap().text_key, "SN_TALK_TRADE_E");
                let answer = QuestDialogueSelection { selection: crate::game::last_page::CONFIRM };
                app.world_mut().write_message(PlayerInputEvent::new(entity, answer));
                app.update();
                assert!(peer.sent().unwrap().as_packet::<UnTargetEntityResponse>().is_some() && peer.sent().is_none());
            }
        }
    }
}
