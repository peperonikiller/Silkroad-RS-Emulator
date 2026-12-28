//! Official 1.696 Magic POP. The play packet selects a target, never the result.
//! A nonstackable coupon carries the server's draw through logout until exchange.
use crate::comp::{
    exp::Leveled, gold::GoldPouch, inventory::PlayerInventory, net::Client, npc::NPC, player::Player, pos::Position,
    GameEntity, Health,
};
use crate::game::attendance::rewards::text;
use crate::game::crafting::{free, Occupied};
use crate::game::inventory::checkout::{self, Draft, Receipt};
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use pk2_sync::sync::Pk2;
use rand::RngExt;
use silkroad_data::{itemdata::RefItemData, DataMap, FileError};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::inventory::InventoryOperationResult;
use silkroad_protocol::magic_pop::{
    MagicPopOpenRequest, MagicPopOpenResponse, MagicPopPlayRequest, MagicPopPlayResponse,
};
use silkroad_protocol::world::{NPC_MENU_BIT_GACHA, NPC_MENU_BIT_GACHA_GUIDE, NPC_MENU_BIT_GACHA_PRE};
use std::{
    collections::HashMap,
    io::{Read, Seek},
    sync::OnceLock,
};

type Items = &'static DataMap<RefItemData>;
const RED: u32 = 9239;
const GREEN: u32 = 9240;
static CATALOG: OnceLock<Catalog> = OnceLock::new();
struct Catalog {
    machine: u32,
    sets: [u32; 4],
    // 7118 sends the sixth column of GachaItemSet, scoped to the card tier.
    selections: HashMap<(u32, u32), u32>,
    targets: HashMap<(u32, u32), Prize>,
    consolation: HashMap<u32, Vec<u32>>,
}

struct Prize {
    weight: u32,
    level: u8,
    upgrade: u8,
    points: u32,
}

impl Catalog {
    fn parse(map: &str, table: &str) -> Option<Self> {
        let mut mappings = map.lines().filter(|s| s.starts_with("1\t"));
        let mut row = mappings.next()?.split('\t').skip(1);
        let machine = row.next()?.parse().ok()?;
        let sets: [u32; 4] = row
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>()
            .ok()?
            .try_into()
            .ok()?;
        if mappings.next().is_some() {
            return None;
        }
        let mut selections = HashMap::new();
        let mut targets = HashMap::new();
        let mut consolation: HashMap<u32, Vec<u32>> = HashMap::new();
        for line in table.lines().filter(|s| s.starts_with("1\t")) {
            let cols: Vec<_> = line.split('\t').collect();
            let set = cols.get(1)?.parse().ok()?;
            let index = sets.iter().position(|&v| v == set)?;
            let id = cols.get(2)?.parse().ok()?;
            let weight = cols.get(3)?.parse().ok()?;
            if weight > 10000 || matches!(id, RED | GREEN) {
                return None;
            }
            match (index % 2, *cols.get(4)?) {
                (0, "1") => {
                    let selection = cols.get(5)?.parse().ok()?;
                    if selection == 0 || selections.insert((set, selection), id).is_some() {
                        return None;
                    }
                }
                (1, "3") => consolation.entry(set).or_default().push(id),
                _ => return None,
            }
            let (upgrade, points) = match *cols.get(8)? {
                "xxx" | "[BIIV]<O:0>" => (0, 0),
                "[BIIV]<M:str,1,3><M:int,1,3><O:3>" => (3, 3),
                "[BIIV]<M:strv,1,2><M:intv,1,2><O:0>" => (0, 2),
                "[BIIV]<M:strv,1,5><M:intv,1,5><O:0>" => (0, 5),
                _ => return None,
            };
            let level = cols.get(15)?.parse().ok()?;
            if targets
                .insert(
                    (set, id),
                    Prize {
                        weight,
                        level,
                        upgrade,
                        points,
                    },
                )
                .is_some()
            {
                return None;
            }
        }
        for set in [sets[1], sets[3]] {
            if consolation
                .get(&set)?
                .iter()
                .map(|&id| targets[&(set, id)].weight)
                .sum::<u32>()
                != 10000
            {
                return None;
            }
        }
        Some(Self {
            machine,
            sets,
            selections,
            targets,
            consolation,
        })
    }

    fn prize(&self, items: Items, set: u32, id: u32) -> Option<Item> {
        let row = self.targets.get(&(set, id))?;
        let mut item = unit(items, id)?;
        if let ItemTypeData::Equipment {
            ref mut upgrade_level, ..
        } = item.type_data
        {
            *upgrade_level = row.upgrade;
            if row.points > 0 {
                let degree = item.reference.combat.degree().max(1);
                let blues = crate::game::alchemy::stones::pop_options(degree, row.points)?;
                item.magic[..2].copy_from_slice(&blues);
            }
        } else if row.upgrade != 0 || row.points != 0 {
            return None;
        }
        Some(item)
    }

    fn play(
        &self,
        draft: &mut Draft,
        items: Items,
        req: &MagicPopPlayRequest,
        level: u8,
        roll: u32,
        mut fallback: u32,
    ) -> Option<Reply> {
        let slot = draft.inventory.slot_from_raw(req.card_slot).ok()?;
        let card = draft.inventory.get_item_at(slot)?;
        if !matches!(slot, MainInventorySlot::Bag(_))
            || !card.reference.common.service
            || !matches!(card.type_data, ItemTypeData::Consumable { amount: 1 })
            || roll >= 10000
            || fallback >= 10000
        {
            return None;
        }
        let index = match (card.reference.common.type_id, req.card_kind) {
            (TypeId(3, 3, 14, 1), 0) => 0,
            (TypeId(3, 3, 14, 3), 1) | (TypeId(3, 3, 14, 4), 2) => 2,
            _ => return None,
        };
        let mut set = self.sets[index];
        let mut id = *self.selections.get(&(set, req.selection_id))?;
        let selected = self.targets.get(&(set, id))?;
        if level < selected.level {
            return None;
        }
        self.prize(items, set, id)?;
        let win = roll < selected.weight;
        if !win {
            set = self.sets[index + 1];
            id = *self.consolation.get(&set)?.iter().find(|&&entry| {
                let weight = self.targets[&(set, entry)].weight;
                if fallback < weight {
                    return true;
                }
                fallback -= weight;
                false
            })?;
            self.prize(items, set, id)?;
        }
        let mut coupon = unit(items, if win { RED } else { GREEN })?;
        // Keep the set private. The client needs the reward ID and quantity
        // both on pickup and when the bag is sent again on login.
        coupon.variance = Some((u64::from(set) << 32) | u64::from(id));
        replace(draft, req.card_slot, coupon)?;
        Some(Reply::Play { won: win.then_some(id) })
    }

    fn redeem(&self, draft: &mut Draft, items: Items) -> Option<Reply> {
        for raw in 0..draft.inventory.size() as u8 {
            let Ok(slot @ MainInventorySlot::Bag(_)) = draft.inventory.slot_from_raw(raw) else {
                continue;
            };
            let Some(item) = draft.inventory.get_item_at(slot) else {
                continue;
            };
            let (Some(receipt), ItemTypeData::Consumable { amount: 1 }) = (item.variance, item.type_data) else {
                continue;
            };
            let set = (receipt >> 32) as u32;
            let valid = match item.reference.common.ref_id {
                RED => set == self.sets[0] || set == self.sets[2],
                GREEN => set == self.sets[1] || set == self.sets[3],
                _ => false,
            };
            if !valid {
                continue;
            }
            let prize = self.prize(items, set, receipt as u32)?;
            replace(draft, raw, prize)?;
            return Some(Reply::Exchange);
        }
        None
    }
}

pub(super) fn coupon_prize_id(item: &Item) -> Option<u32> {
    let receipt = item.variance?;
    let (set, id) = ((receipt >> 32) as u32, receipt as u32);
    CATALOG.get()?.targets.contains_key(&(set, id)).then_some(id)
}

pub(super) fn unit(items: Items, id: u32) -> Option<Item> {
    let reference = items.find_id(id).filter(|def| def.common.service)?;
    let equipment = PlayerInventory::uses_equipment_data(reference)?;
    let type_data = if equipment {
        ItemTypeData::Equipment {
            upgrade_level: 0,
            durability: None,
        }
    } else {
        ItemTypeData::Consumable { amount: 1 }
    };
    Some(Item {
        reference,
        type_data,
        variance: equipment.then_some(0),
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    })
}

pub(super) fn replace(draft: &mut Draft, raw: u8, item: Item) -> Option<()> {
    let slot = draft.inventory.slot_from_raw(raw).ok()?;
    draft.inventory.take_from_slot(slot, 1).ok()?;
    draft.inventory.put_item_at(slot, item).ok()?;
    draft.debits.push(InventoryOperationResult::success_remove_item(raw));
    draft.debits.push(InventoryOperationResult::success_gain_item(
        raw,
        crate::game::chest::build_item_content_data(&item),
    ));
    Some(())
}

pub(crate) fn load(media: &Pk2<impl Read + Seek>) -> Result<(), FileError> {
    if CATALOG.get().is_none() {
        let map = text(media, "GachaNpcMap.txt")?;
        let data = text(media, "GachaItemSet.txt")?;
        if let Some(catalog) = Catalog::parse(&map, &data) {
            let _ = CATALOG.set(catalog);
        } else {
            tracing::error!("Invalid Magic POP tables. Plays disabled, cards retained.");
        }
    }
    Ok(())
}

pub(in crate::game) enum Reply {
    /// The item behind the red coupon.
    Play { won: Option<u32> },
    Exchange,
}
impl Reply {
    pub(in crate::game) fn send(&self, client: &Client, ok: bool) {
        tracing::info!(play = matches!(self, Self::Play { .. }), ok, "Magic POP reply");
        match self {
            Self::Play { won } => client.send(if ok {
                MagicPopPlayResponse::Success {
                    win_result: if won.is_some() { 1 } else { 2 },
                }
            } else {
                MagicPopPlayResponse::Failure { error_code: 0x1803 }
            }),
            Self::Exchange => client.send(if ok {
                MagicPopOpenResponse::success()
            } else {
                MagicPopOpenResponse::failure(0x1803)
            }),
        }
    }
}

pub(crate) fn handle_magic_pop_play(
    mut plays: MessageReader<PlayerInputEvent<MagicPopPlayRequest>>,
    mut exchanges: MessageReader<PlayerInputEvent<MagicPopOpenRequest>>,
    mut players: Query<(
        &Client,
        &Player,
        &Position,
        &mut PlayerInventory,
        &GoldPouch,
        &Health,
        &Leveled,
        Occupied,
    )>,
    npcs: Query<(&NPC, &Position, &GameEntity)>,
    lookup: Res<EntityLookup>,
    mut store: checkout::Store,
) {
    let requests = plays
        .read()
        .map(|e| (e.player, e.input.npc_unique_id, Some(&e.input)))
        .chain(exchanges.read().map(|e| (e.player, e.input.npc_unique_id, None)));
    for (entity, id, play) in requests {
        let Ok((client, player, here, mut bag, gold, health, level, occupied)) = players.get_mut(entity) else {
            continue;
        };
        let mut reason = "catalog unavailable";
        let plan = (|| {
            let catalog = CATALOG.get()?;
            reason = "machine not found";
            let (npc, place, model) = npcs.get(lookup.get_entity_for_id(id)?).ok()?;
            reason = "inventory busy";
            if bag.busy() {
                return None;
            }
            reason = "player busy";
            if !free(player, health, occupied) {
                return None;
            }
            reason = "out of range";
            if !(here.gap_to(place) < MAX_TARGET_DISTANCE) {
                return None;
            }
            let mut draft = Draft::new(&bag, *gold);
            let reply = if let Some(req) = play {
                let bit = if req.card_kind == 0 {
                    NPC_MENU_BIT_GACHA
                } else {
                    NPC_MENU_BIT_GACHA_PRE
                };
                reason = "machine or menu";
                if model.ref_id != catalog.machine || npc.option_mask & (1 << bit) == 0 {
                    return None;
                }
                reason = "slot, card or prize";
                let mut rng = rand::rng();
                catalog.play(
                    &mut draft,
                    WorldData::items(),
                    req,
                    level.current_level(),
                    rng.random_range(0..10000),
                    rng.random_range(0..10000),
                )?
            } else {
                if npc.option_mask & (1 << NPC_MENU_BIT_GACHA_GUIDE) == 0 {
                    return None;
                }
                catalog.redeem(&mut draft, WorldData::items())?
            };
            Some((draft, reply))
        })();
        if let Some((draft, reply)) = plan {
            tracing::info!(play = play.is_some(), "Magic POP submitting inventory change");
            store.submit(entity, player, &mut bag, draft, Receipt::MagicPop(reply), client);
        } else if let Some(req) = play {
            let card = bag
                .slot_from_raw(req.card_slot)
                .ok()
                .and_then(|slot| bag.get_item_at(slot))
                .map(|v| v.reference.common.ref_id);
            let target_known = CATALOG.get().is_some_and(|cat| {
                let set = cat.sets[if req.card_kind == 0 { 0 } else { 2 }];
                cat.selections.contains_key(&(set, req.selection_id))
            });
            tracing::info!(
                reason,
                machine = id,
                target = req.selection_id,
                target_known,
                slot = req.card_slot,
                tier = req.card_kind,
                ?card,
                "Magic POP play declined"
            );
            Reply::Play { won: None }.send(client, false)
        } else {
            Reply::Exchange.send(client, false)
        }
    }
}

#[tokio::test]
#[ignore = "requires 1.696 Media.pk2 and SILKROAD_TEST_DATABASE_URL, temporary tables only"]
async fn magic_pop_packed() -> Result<(), sqlx::Error> {
    use silkroad_game_base::ChangeTracked;
    let pool = checkout::merchant_test_pool().await?;
    sqlx::query("INSERT INTO characters VALUES(1,5,NULL,0)")
        .execute(&pool)
        .await?;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    load(&media).unwrap();
    let items = crate::world::packed_test_items();
    silkroad_protocol::spawn::register_ref_id(items.iter().filter_map(|def| {
        let kind = silkroad_definitions::type_id::ObjectType::from_type_id(&def.common.type_id)?;
        Some((def.common.ref_id, kind))
    }).collect());
    crate::game::alchemy::stones::load_test_catalog();
    let catalog = CATALOG.get().unwrap();
    assert_eq!(catalog.targets.len(), 7816);
    let invalid: Vec<_> = catalog
        .targets
        .keys()
        .filter(|&&(set, id)| catalog.prize(items, set, id).is_none())
        .collect();
    assert!(
        invalid.is_empty(),
        "{} invalid, first {:?}",
        invalid.len(),
        invalid.first()
    );
    for (id, points) in [(10144, 2), (41740, 5)] {
        let flag = catalog.prize(items, 1, id).unwrap();
        assert_eq!(flag.magic[0] >> 32, points);
        assert_eq!(flag.magic[1] >> 32, points);
    }
    assert_eq!(catalog.selections.len(), 7792);
    // 4014 is both an item and a different selection. Never fall back to a raw item ID.
    assert_eq!(catalog.selections.get(&(3, 4014)), Some(&4092));
    for (card, tier, selection_id, id) in [
        (9238, 0, 1, 25833),
        (35511, 0, 1, 25833),
        (42441, 1, 3918, 4014),
        (42684, 2, 3918, 4014),
        (35511, 0, 3841, 10144),
        (35511, 0, 3842, 10145),
        (35511, 0, 3845, 41740),
        (35511, 0, 3846, 41741),
        (35511, 0, 3847, 41742),
        (42441, 1, 8712, 10144),
    ] {
        let set = if tier == 0 { 1 } else { 3 };
        let weight = catalog.targets[&(set, id)].weight;
        for (roll, win) in [(weight - 1, true), (weight, false)] {
            let mut bag = PlayerInventory::for_test(49);
            let raw = if card == 35511 { 47 + u8::from(win) } else { 17 };
            let slot = bag.slot_from_raw(raw).unwrap();
            bag.put_item_at(slot, unit(items, card).unwrap()).unwrap();
            sqlx::query("DELETE FROM character_items").execute(&pool).await?;
            crate::comp::inventory::save_inventory(&pool, 1, &bag.changes(), None).await?;
            let mut draft = Draft::new(&bag, GoldPouch::new(0));
            let req = MagicPopPlayRequest {
                npc_unique_id: 1,
                selection_id,
                card_slot: raw,
                card_kind: tier,
            };
            assert!(catalog
                .play(
                    &mut draft,
                    items,
                    &MagicPopPlayRequest { card_kind: 9, ..req },
                    110,
                    0,
                    0
                )
                .is_none());
            assert!(catalog
                .play(
                    &mut draft,
                    items,
                    &MagicPopPlayRequest {
                        selection_id: if tier == 0 { 8712 } else { 3847 },
                        ..req
                    },
                    110,
                    0,
                    0
                )
                .is_none());
            assert!(matches!(catalog.play(&mut draft,items,&req,110,roll,9999),Some(Reply::Play { won }) if won.is_some()==win));
            let coupon = draft.inventory.get_item_at(slot).unwrap();
            assert_eq!(coupon.reference.common.ref_id, if win { RED } else { GREEN });
            let expected = coupon.variance.unwrap() as u32;
            if win {
                assert_eq!(expected, id)
            }
            assert!(catalog.play(&mut draft, items, &req, 110, 0, 0).is_none());
            checkout::persist_test_draft(&pool, &bag, &mut draft).await?;
            let (stored, receipt): (i32, i64) =
                sqlx::query_as("SELECT item_obj_id,variance FROM character_items WHERE slot=$1")
                    .bind(i16::from(raw))
                    .fetch_one(&pool)
                    .await?;
            let mut bag = PlayerInventory::for_test(49);
            let mut coupon = unit(items, stored as u32).unwrap();
            coupon.variance = Some(receipt as u64);
            let content = crate::game::chest::build_item_content_data(&coupon);
            let result = content.magic_pop_prize.expect("a reloaded coupon needs both prize fields");
            assert_eq!((result.item_id, result.quantity), (expected, 1));
            bag.set_item(slot, coupon).unwrap();
            let mut draft = Draft::new(&bag, GoldPouch::new(0));
            assert!(catalog.redeem(&mut draft, items).is_some());
            assert_eq!(
                draft.inventory.get_item_at(slot).unwrap().reference.common.ref_id,
                expected
            );
            assert!(catalog.redeem(&mut draft, items).is_none());
            checkout::persist_test_draft(&pool, &bag, &mut draft).await?;
            let saved: Vec<i32> = sqlx::query_scalar("SELECT item_obj_id FROM character_items")
                .fetch_all(&pool)
                .await?;
            assert_eq!(saved, vec![expected as i32]);
        }
    }
    Ok(())
}
