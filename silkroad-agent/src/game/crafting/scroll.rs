//! Learning a recipe from its scroll. The client sends an ordinary item use
//! (704C, 00885220) and reads B04C (00DAABA0) as for any other item.
use super::*;

const INVALID_ITEM: u16 = 0x1803;
pub(super) const BUSY: u16 = 0x181e;
const LEVEL_TOO_LOW: u16 = 0x186c;
const ALREADY_LEARNED: u16 = 0x187b;

fn scroll_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    (item.reference.common.type_id == RECIPE_SCROLL).then_some((slot, item))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    scroll_at(bag, request.slot).is_some()
}

pub(super) fn study(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut players: Query<(
        &Client,
        &Player,
        &mut PlayerInventory,
        &GoldPouch,
        &Leveled,
        &Health,
        Option<&KnownRecipes>,
        Occupied,
    )>,
    mut store: checkout::Store,
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, gold, level, health, known, occupied)) = players.get_mut(event.player) else {
            continue;
        };
        if !claims_item_use(&bag, &event.input) {
            continue;
        }
        let planned = match (known, catalog()) {
            (Some(known), Some(catalog)) if free(player, health, occupied) && !bag.busy() => {
                let mut draft = Draft::new(&bag, *gold);
                plan(catalog, &mut draft, &event.input, known, level.current_level()).map(|reply| (draft, reply))
            },
            _ => Err(BUSY),
        };
        match planned {
            Ok((draft, reply)) => {
                store.submit(event.player, player, &mut bag, draft, Receipt::Crafting(reply), client);
            },
            Err(error_code) => client.send(ItemUseResponse::Failure { error_code }),
        }
    }
}

/// Take the scroll and note its recipe, both in one draft.
pub(super) fn plan(
    catalog: &catalog::Catalog,
    draft: &mut Draft,
    request: &ItemUseRequest,
    known: &KnownRecipes,
    level: u8,
) -> Result<Reply, u16> {
    let (slot, item) = scroll_at(&draft.inventory, request.slot).ok_or(INVALID_ITEM)?;
    if request.kind() != RECIPE_SCROLL.to_packed_le_bytes()
        || !request.extra.is_empty()
        || item.stack_size() != 1
        || is_used_scroll(&item)
    {
        return Err(INVALID_ITEM);
    }
    let recipe = catalog
        .scrolls
        .get(&item.reference.common.ref_id)
        .and_then(|recipe| catalog.recipes.get(recipe))
        .ok_or(INVALID_ITEM)?;
    if known.ids.contains(&recipe.id) {
        return Err(ALREADY_LEARNED);
    }
    if level < recipe.level {
        return Err(LEVEL_TOO_LOW);
    }
    draft.inventory.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    draft.progress = Some(Progress::Recipe { recipe: recipe.id });
    Ok(Reply::Studied { slot: slot.as_raw(), type_id: request.type_id, recipe: recipe.id, code: recipe.code.clone() })
}
