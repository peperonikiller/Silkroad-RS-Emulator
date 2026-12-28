//! Stall decorations (item type 3/3/3/4). Their text says that the stall shows
//! one permanently after its use, so the character keeps it. The client looks
//! the number of the sign up as an item and loads its model (00A13BE8).
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::Health;
use crate::ext::DbPool;
use crate::game::crafting::{free, Occupied};
use crate::game::inventory::checkout::{self, Draft, Progress, Receipt};
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, MainInventorySlot};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

const DECORATION: TypeId = TypeId(3, 3, 3, 4);
const INVALID_ITEM: u16 = 0x1803;
const BUSY: u16 = 0x181e;

/// The item that decorates the stall of this character, 0 without one.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Decoration(pub(in crate::game) u32);

#[derive(Component)]
pub(super) struct Loading(Option<Receiver<Result<Option<i32>, sqlx::Error>>>);

pub(super) fn load(
    mut waiting: Query<(Entity, &Player, Option<&mut Loading>), (With<Client>, Without<Decoration>)>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut cmd: Commands,
) {
    for (entity, player, loading) in &mut waiting {
        let Some(mut loading) = loading else {
            let (pool, character) = ((**pool).clone(), player.character.id as i32);
            let result = writes.enqueue(&tasks, player.user.id, async move {
                sqlx::query_scalar("SELECT item_ref_id FROM character_stall_decorations WHERE character_id = $1")
                    .bind(character)
                    .fetch_optional(&pool)
                    .await
            });
            cmd.entity(entity).try_insert(Loading(Some(result)));
            continue;
        };
        match loading.0.as_mut().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => {},
            Some(Ok(Ok(item))) => {
                cmd.entity(entity).try_remove::<Loading>().try_insert(Decoration(item.unwrap_or(0) as u32));
            },
            // The stall stays plain and no decoration is used up until the next login.
            Some(failed) => {
                tracing::warn!(character = player.character.id, ?failed, "Failed to load the stall decoration");
                loading.0 = None;
            },
        }
    }
}

fn decoration_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    (item.reference.common.type_id == DECORATION).then_some((slot, item))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    decoration_at(bag, request.slot).is_some()
}

pub(super) fn decorate(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut players: Query<(
        &Client,
        &Player,
        &mut PlayerInventory,
        &GoldPouch,
        &Health,
        Option<&Decoration>,
        Occupied,
    )>,
    mut store: checkout::Store,
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, gold, health, shown, occupied)) = players.get_mut(event.player) else {
            continue;
        };
        if !claims_item_use(&bag, &event.input) {
            continue;
        }
        let planned = match shown {
            // The bag of an open stall is busy, so its sign never changes under the visitors.
            Some(shown) if free(player, health, occupied) && !bag.busy() => {
                let mut draft = Draft::new(&bag, *gold);
                plan(&mut draft, &event.input, *shown).map(|used| (draft, used))
            },
            _ => Err(BUSY),
        };
        match planned {
            Ok((draft, used)) => {
                store.submit(event.player, player, &mut bag, draft, Receipt::Decoration(used), client);
            },
            Err(error_code) => client.send(ItemUseResponse::Failure { error_code }),
        }
    }
}

/// Take one decoration and note it, both in one draft.
fn plan(draft: &mut Draft, request: &ItemUseRequest, shown: Decoration) -> Result<ItemUseResponse, u16> {
    let (slot, item) = decoration_at(&draft.inventory, request.slot).ok_or(INVALID_ITEM)?;
    let decoration = Decoration(item.reference.common.ref_id);
    if request.kind() != DECORATION.to_packed_le_bytes() || !item.reference.common.service || decoration == shown {
        return Err(INVALID_ITEM);
    }
    draft.inventory.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    draft.progress = Some(Progress::StallDecoration(decoration));
    let remaining_amount = draft.inventory.get_item_at(slot).map_or(0, Item::stack_size);
    Ok(ItemUseResponse::Success { slot: slot.as_raw(), remaining_amount, type_id: request.type_id })
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_data::{itemdata::RefItemData, DataMap};
    use silkroad_game_base::ItemTypeData;

    fn bag() -> PlayerInventory {
        static ITEMS: std::sync::OnceLock<DataMap<RefItemData>> = std::sync::OnceLock::new();
        let items = ITEMS.get_or_init(|| {
            let def = |id: u32, last: u32| {
                let mut row = vec!["0".to_owned(); 160];
                for (column, value) in [(0, 1), (1, id), (9, 3), (10, 3), (11, 3), (12, last), (57, 50), (58, 2)] {
                    row[column] = value.to_string();
                }
                row[2] = format!("ITEM_{id}");
                row.join("\t").parse().unwrap()
            };
            DataMap::new(vec![def(3847, 4), def(3848, 4), def(9, 3)])
        });
        let mut bag = PlayerInventory::for_test(40);
        for (raw, id, amount) in [(17, 3847, 2), (18, 3848, 1), (19, 9, 1)] {
            let mut item = crate::game::alchemy::processing::output(items, &format!("ITEM_{id}")).unwrap();
            item.type_data = ItemTypeData::Consumable { amount };
            let slot = bag.slot_from_raw(raw).unwrap();
            bag.set_item(slot, item).unwrap();
        }
        bag
    }

    fn ask(slot: u8) -> ItemUseRequest {
        ItemUseRequest { slot, type_id: DECORATION.to_packed_le_bytes(), extra: Vec::new() }
    }

    #[test]
    fn one_decoration_is_used_up_and_replaces_the_old_one() {
        let bag = bag();
        for (slot, item, left) in [(17, 3847, 1), (18, 3848, 0)] {
            let mut draft = Draft::new(&bag, GoldPouch::new(0));
            let used = plan(&mut draft, &ask(slot), Decoration(5)).unwrap();
            assert!(matches!(used, ItemUseResponse::Success { slot: s, remaining_amount, .. } if (s, remaining_amount) == (slot, left)));
            assert_eq!(draft.progress, Some(Progress::StallDecoration(Decoration(item))));
        }
        assert_eq!(bag.get_item_at(bag.slot_from_raw(17).unwrap()).unwrap().stack_size(), 2);
    }

    #[test]
    fn the_same_decoration_and_other_items_are_not_used_up() {
        let bag = bag();
        let refused = |request: &ItemUseRequest, shown| {
            plan(&mut Draft::new(&bag, GoldPouch::new(0)), request, Decoration(shown)).err()
        };
        assert_eq!(refused(&ask(17), 3847), Some(INVALID_ITEM));
        assert_eq!([19, 30, 6, 255].map(|slot| refused(&ask(slot), 0)), [Some(INVALID_ITEM); 4]);
        assert_eq!(refused(&ItemUseRequest { type_id: [0; 4], ..ask(17) }, 0), Some(INVALID_ITEM));
        assert!(claims_item_use(&bag, &ask(17)) && !claims_item_use(&bag, &ask(19)));
    }
}
