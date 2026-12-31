//! Character-only monster rewards. Never create a ground drop or an account chest entry.
use super::BoundGrant;
use crate::comp::{gold::GoldPouch, inventory::PlayerInventory, net::Client, player::Player};
use crate::game::alchemy::processing::{deposit, output, ProcessError};
use crate::game::chest::build_item_content_data;
use crate::game::inventory::checkout::{Draft, Receipt, Store};
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::{itemdata::RefItemData, DataMap};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Item, SpawningState};
use silkroad_protocol::inventory::{InventoryOperationError, InventoryOperationResult};
use std::collections::{HashMap, VecDeque};

// One bundle per kill. Busy bags and bags short of slots retain the original
// draw for this session. Never transfer a backlog to another character.
#[derive(Default)]
pub(in crate::game) struct Waiting {
    bundles: VecDeque<Vec<&'static str>>,
    full: bool,
}

pub(in crate::game) fn deliver(
    mut grants: MessageReader<BoundGrant>,
    mut pending: Local<HashMap<(Entity, u32), Waiting>>,
    mut players: Query<(&Player, &Client, &mut PlayerInventory, &GoldPouch)>,
    mut store: Store,
) {
    for grant in grants.read() {
        if grant.items.is_empty() {
            continue;
        }
        if let Ok((player, ..)) = players.get(grant.owner) {
            pending.entry((grant.owner, player.character.id)).or_default().bundles.push_back(grant.items.clone());
        }
    }
    pending.retain(|&(entity, character), waiting| {
        let Ok((player, client, mut bag, gold)) = players.get_mut(entity) else { return false };
        if player.character.id != character {
            return false;
        }
        if player.character.state != SpawningState::Finished || bag.busy() || (waiting.full && !bag.is_changed()) {
            return true;
        }
        let Some(codes) = waiting.bundles.front() else { return false };
        match prepare(&bag, *gold, WorldData::items(), codes, super::mark_bound) {
            Ok(draft) => {
                // Checkout owns this bundle from now on. Its gain packets follow
                // a durable save, and there is no client request to acknowledge.
                store.submit(entity, player, &mut bag, draft, Receipt::Supply(Vec::new()), client);
            }
            Err(ProcessError::Full) => {
                if !waiting.full {
                    client.send(InventoryOperationResult::Failure(InventoryOperationError::InventoryFull));
                    waiting.full = true;
                }
                return true;
            }
            Err(ProcessError::Invalid) => {
                tracing::warn!(character, ?codes, "Rejected invalid bound monster reward");
            }
        }
        waiting.full = false;
        waiting.bundles.pop_front();
        !waiting.bundles.is_empty()
    });
}

fn prepare(
    bag: &PlayerInventory,
    gold: GoldPouch,
    items: &'static DataMap<RefItemData>,
    codes: &[&str],
    mark: impl Fn(&mut Item) -> bool,
) -> Result<Draft, ProcessError> {
    let mut draft = Draft::new(bag, gold);
    let mut touched = Vec::new();
    for code in codes {
        let mut item = output(items, code)?;
        if item.reference.can_trade || !matches!(item.reference.common.type_id, TypeId(3, 3, ..)) || !mark(&mut item) {
            return Err(ProcessError::Invalid);
        }
        // deposit compares variance before merging, so an ordinary copy is
        // never converted into a bound reward or used to launder one.
        deposit(&mut draft.inventory, item, 1, &mut touched)?;
    }
    // deposit stages without tracking. Save and display each final stack once.
    for raw in touched {
        let slot = draft.inventory.slot_from_raw(raw).map_err(|_| ProcessError::Invalid)?;
        let item = *draft.inventory.get_item_at(slot).ok_or(ProcessError::Invalid)?;
        draft.inventory.put_item_at(slot, item).map_err(|_| ProcessError::Invalid)?;
        draft.debits.push(InventoryOperationResult::success_gain_item(raw, build_item_content_data(&item)));
    }
    Ok(draft)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::BOUND_REWARD;
    use crate::game::spend_item::{bag, ticket};
    use silkroad_game_base::ChangeTracked;

    // Keep synthetic references out of the server's bound-reference cache.
    fn mark_fixture(item: &mut Item) -> bool {
        item.variance = Some(BOUND_REWARD);
        true
    }

    fn catalog() -> &'static DataMap<RefItemData> {
        let mut gift = ticket(8, "GIFT", 1).reference.clone();
        gift.can_trade = false;
        let mut sword = ticket(9, "SWORD", 1).reference.clone();
        sword.common.type_id = TypeId(3, 1, 6, 2);
        sword.can_trade = false;
        let ordinary = ticket(10, "PLAIN", 1).reference.clone();
        Box::leak(Box::new(DataMap::new(vec![gift, sword, ordinary])))
    }

    #[test]
    fn bound_stacks_only_merge_with_each_other_and_commit_one_update_per_slot() {
        let items = catalog();
        let mut gift = output(items, "GIFT").unwrap();
        let ordinary = gift;
        gift.variance = Some(BOUND_REWARD);
        let live = bag(&[(17, ordinary), (18, gift)]);
        let mut draft = prepare(&live, GoldPouch::new(9), items, &["GIFT", "GIFT"], mark_fixture).unwrap();
        assert_eq!(draft.debits.len(), 1);
        assert_eq!(draft.inventory.changes().len(), 1);
        for (raw, amount, marker) in [(17, 1, None), (18, 3, Some(BOUND_REWARD))] {
            let slot = draft.inventory.slot_from_raw(raw).unwrap();
            let saved = draft.inventory.get_item_at(slot).unwrap();
            assert_eq!((saved.stack_size(), saved.variance), (amount, marker));
            assert_eq!(live.get_item_at(slot).unwrap().stack_size(), 1);
        }
    }

    #[test]
    fn full_or_invalid_bundles_leave_live_stacks_untouched() {
        let items = catalog();
        let mut gift = ticket(8, "GIFT", 9);
        gift.variance = Some(BOUND_REWARD);
        let mut slots = (17..44).map(|slot| (slot, ticket(10, "PLAIN", 10))).collect::<Vec<_>>();
        slots.push((44, gift));
        let live = bag(&slots);
        let plan = |code| prepare(&live, GoldPouch::new(0), items, &["GIFT", code], mark_fixture);
        assert!(matches!(plan("GIFT"), Err(ProcessError::Full)));
        for bad in ["UNKNOWN", "PLAIN", "SWORD"] {
            assert!(matches!(plan(bad), Err(ProcessError::Invalid)));
        }
        assert_eq!(live.get_item_at(live.slot_from_raw(44).unwrap()).unwrap().stack_size(), 9);
        assert!(matches!(prepare(&live, GoldPouch::new(0), items, &["GIFT"], |_| false), Err(ProcessError::Invalid)));
        assert!(prepare(&live, GoldPouch::new(0), items, &["GIFT"], mark_fixture).is_ok());
    }
}
