//! Hold inventory moves, merchant, portable repair and storage replies until all changes commit.
//! The worn item, token stacks and sale history stay unchanged on rollback.
use super::*;
use crate::game::companions::{storage as pet_storage, PetKeeper, PetSale};
use crate::chat::guild_extras::{spend, Bill, Spent};
use crate::event::ClientDisconnectedEvent;
use crate::game::announcements;
use crate::game::chest::Vault;
use crate::game::exchange::storage::refused;
use crate::game::guild_storage::{self, GuildStorage};
#[path = "storage_checkout.rs"]
mod storage;
#[path = "mall_expansion.rs"]
mod expansion;
pub(super) use expansion::Expansion;
use expansion::Capacity;
#[path = "progress_checkout.rs"]
mod progress;
pub(in crate::game) use progress::Progress;
use progress::ProgressParts;
use crate::persistence::BalanceWrite;
use silkroad_agent_persistence::storage_slot;
use silkroad_game_base::InventoryChange;
use silkroad_protocol::companions::BagItemUpdate;
use storage::StorageEdit;
use tokio::sync::oneshot::error::TryRecvError;

#[cfg(test)]
#[path = "checkout_tests.rs"]
mod tests;
#[cfg(test)]
pub(in crate::game) use tests::merchant_test_pool;

pub(in crate::game) enum Receipt {
    Artifact(ItemUseResponse),
    Styria(Option<silkroad_protocol::battle_arena::ArenaPayout>),
    Alchemy {
        reply: Box<crate::game::alchemy::Reply>,
        reveal_at: Duration,
    },
    Expansion {
        used: ItemUseResponse,
        update: silkroad_protocol::inventory::StorageExpansionUpdate,
        family: u32,
        cooldown: Duration,
    },
    MagicPop(crate::game::magic_pop::Reply),
    Spirit(ItemUseResponse),
    SpiritBoost(ItemUseResponse, BagItemUpdate),
    Trade(InventoryOperationResponseData),
    Restore(InventoryOperationResponseData),
    Repair(Vec<ItemDurabilityUpdate>),
    /// Server-initiated shop visit. Bag and wallet updates are handled at commit.
    Supply(Vec<ItemDurabilityUpdate>),
    Berserk {
        used: ItemUseResponse,
        family: u32,
        cooldown: Duration,
    },
    Hammer {
        used: ItemUseResponse,
        updates: Vec<ItemDurabilityUpdate>,
        family: u32,
        cooldown: Duration,
    },
    Withdrawal(crate::game::withdrawal::Reply),
    Crafting(crate::game::crafting::Reply),
    ItemExchange(silkroad_protocol::item_exchange::ItemExchangeReply),
    EquipmentExchange(silkroad_protocol::item_exchange::EquipmentExchangeReply),
    Event(crate::game::events::Reply),
    Avatar(crate::game::avatar_options::Reply),
    Scroll(crate::game::boosters::Reply),
    Hole(crate::game::instance::HoleReply),
    /// The commerce manager says how it went.
    Bundles(crate::game::jobs::tickets::Deal),
    Box(crate::game::item_boxes::Reply),
    /// A treasure box that stands in the tomb.
    Treasure(crate::game::treasure_boxes::Found),
    Decoration(ItemUseResponse),
    /// The entry into the Dungeon of Vicious Shadows. Its answer comes from there.
    Ticket(crate::game::instance::TicketReply),
}

impl Receipt {
    fn start_cooldown(&self, timers: &mut crate::game::hwan::Timers, now: Duration) {
        if matches!(self, Self::Alchemy { .. }) {
            // Bound repeated submissions after completion as the wire has no request ID.
            timers.alchemy_until = now + Duration::from_millis(750);
        }
        if let Self::Expansion { family, cooldown, .. } | Self::Hammer { family, cooldown, .. } | Self::Berserk { family, cooldown, .. } = self {
            timers.items.insert(*family, now + *cooldown);
        }
    }

    fn send(self, client: &Client) {
        match self {
            Self::Alchemy { reply, .. } => reply.send(client),
            Self::Withdrawal(reply) => reply.send(client),
            Self::Crafting(reply) => reply.send(client),
            Self::ItemExchange(reply) => client.send(reply),
            Self::EquipmentExchange(reply) => client.send(reply),
            Self::Artifact(reply) => client.send(reply),
            Self::Styria(reply) => { if let Some(event) = reply { client.send(silkroad_protocol::battle_arena::BattleArenaEvent::Finished(event)); } },
            Self::Event(reply) => reply.send(client),
            Self::Avatar(reply) => reply.send(client),
            Self::Scroll(reply) => reply.send(client),
            Self::Hole(reply) => reply.send(client),
            Self::Bundles(deal) => deal.say(client, 'C'),
            Self::Box(reply) => reply.send(client),
            Self::Treasure(found) => found.send(client),
            Self::Decoration(used) => client.send(used),
            Self::Ticket(_) => {},
            Self::Expansion { used, update, .. } => {
                client.send(used);
                client.send(update);
            },
            Self::MagicPop(reply) => reply.send(client, true),
            Self::Spirit(used) => client.send(used),
            Self::SpiritBoost(used, update) => {
                client.send(used);
                client.send(update);
            },
            Self::Berserk { used, .. } => {
                client.send(used);
                client.send(silkroad_protocol::world::CharacterPointsUpdate::berserk(5));
            },
            Self::Trade(reply) => client.send(InventoryOperationResult::Success(reply)),
            Self::Restore(reply) => {
                client.send(InventoryOperationResult::Success(reply));
                client.send(BuybackResponse::Success);
            },
            Self::Supply(updates) => {
                for update in updates {
                    client.send(update);
                }
            },
            Self::Repair(updates) => {
                for update in updates {
                    client.send(update);
                }
                client.send(ItemRepairResponse::Success);
            },
            Self::Hammer { used, updates, .. } => {
                client.send(used);
                for update in updates {
                    client.send(update);
                }
            },
        }
    }

    fn reject(&self, client: &Client) {
        match self {
            Self::Alchemy { reply, .. } => reply.reject(client),
            Self::MagicPop(reply) => reply.send(client, false),
            Self::Withdrawal(reply) => reply.reject(client),
            Self::Crafting(reply) => reply.reject(client),
            Self::ItemExchange(_) => client.send(crate::game::item_exchange::refusal(InventoryOperationError::Busy)),
            Self::EquipmentExchange(_) => {
                client.send(crate::game::item_exchange::equipment::refusal(InventoryOperationError::Busy))
            },
            Self::Artifact(_) => client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM }),
            Self::Styria(_) => {},
            Self::Event(reply) => reply.reject(client),
            Self::Bundles(deal) => deal.say(client, 'E'),
            Self::Box(reply) => reply.reject(client),
            Self::Treasure(_) => crate::game::treasure_boxes::close(client),
            Self::Decoration(_) => client.send(ItemUseResponse::Failure { error_code: 0x181e }),
            Self::Avatar(reply) => reply.reject(client),
            Self::Scroll(reply) => reply.reject(client),
            Self::Trade(_) => client.send(InventoryOperationResult::Failure(InventoryOperationError::Busy)),
            Self::Restore(_) => client.send(BuybackResponse::Failure { error_code: 0x181e }),
            Self::Ticket(_) => {},
            Self::Supply(_) => {}, // No client request to reject. The loop verifies the result.
            Self::Repair(_) => client.send(ItemRepairResponse::Failure { error_code: 0x181e }),
            Self::Expansion { .. } | Self::Spirit(_) | Self::SpiritBoost(..) | Self::Hammer { .. } | Self::Berserk { .. }
            | Self::Hole(_) => {
                client.send(ItemUseResponse::Failure { error_code: 0x181e });
            },
        }
    }
}

pub(in crate::game) struct Draft {
    pub inventory: PlayerInventory,
    pub gold: GoldPouch,
    pub debits: Vec<InventoryOperationResult>,
    /// Stacks that only got smaller. Sent after `debits`.
    pub(in crate::game) amounts: Vec<BagItemUpdate>,
    pub(super) pet_sale: Option<PetSale>,
    pub(super) pet_transfer: Option<pet_storage::Transfer>,
    before: u64,
    expansion: Option<Capacity>,
    storage: Option<StorageEdit>,
    /// Set when `storage` is the room of this guild.
    guild: Option<u32>,
    /// Character progress that changes together with the bag and gold.
    pub(in crate::game) progress: Option<Progress>,
    pub bill: Option<Bill>,
    /// Honor points of the character.
    pub honor: u32,
    /// Already part of the change in gold.
    pub tax: Option<crate::game::fortress::Tax>,
}

impl Draft {
    pub(super) fn storage_gold(
        inventory: &PlayerInventory,
        gold: GoldPouch,
        chest: &AccountChest,
        request: InventoryOperationRequest,
    ) -> Result<(Self, Receipt), InventoryOperationError> {
        let (deposit, amount, reply) = match request {
            InventoryOperationRequest::DepositGold { amount } => {
                (true, amount, InventoryOperationResponseData::DepositGold { amount })
            },
            InventoryOperationRequest::WithdrawGold { amount } => {
                (false, amount, InventoryOperationResponseData::WithdrawGold { amount })
            },
            _ => return Err(InventoryOperationError::InvalidTarget),
        };
        let mut draft = Self::new(inventory, gold);
        draft.storage = Some(StorageEdit::Gold(chest.plan_gold(&mut draft.gold, deposit, amount)?));
        Ok((draft, Receipt::Trade(reply)))
    }

    pub(super) fn berserk_refill(
        inventory: &PlayerInventory,
        gold: GoldPouch,
        request: &ItemUseRequest,
        level: u8,
        from: u8,
        reuse: (u32, u32),
    ) -> Result<(Self, Receipt), u16> {
        let (slot, item) = usable_slot(inventory, request, level)?;
        let reference = item.reference;
        // The same subtype also contains a deferred mall item (41709).
        if from >= 5 || !reference.common.service || reference.params[0] != 5
            || !matches!(reference.common.ref_id, 5921 | 10485 | 23274 | 23441 | 24336 | 24778 | 32897 | 40377 | 40378 | 41617)
            || request.kind() != BERSERK_REFILL_TYPE || !request.is_for(reference.common.type_id)
            || !request.extra.is_empty()
            || !matches!(item.type_data, ItemTypeData::Consumable { amount } if (1..=reference.max_stack_size).contains(&amount))
        {
            return Err(INVALID_ITEM);
        }
        let mut draft = Self::new(inventory, gold);
        draft.inventory.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
        let remaining_amount = draft.inventory.get_item_at(slot).map_or(0, Item::stack_size);
        draft.progress = Some(Progress::Berserk { from, lent: false });
        let receipt = Receipt::Berserk {
            used: ItemUseResponse::Success {
                slot: request.slot & 0x7f,
                remaining_amount,
                type_id: request.type_id,
            },
            family: reuse.0,
            cooldown: Duration::from_millis(reuse.1.into()),
        };
        Ok((draft, receipt))
    }

    pub(super) fn hammer(
        inventory: &PlayerInventory,
        gold: GoldPouch,
        request: &ItemUseRequest,
        level: u8,
        family: u32,
        cooldown_ms: u32,
    ) -> Result<(Self, Receipt), u16> {
        let mut draft = Self::new(inventory, gold);
        let (updates, remaining_amount) = take_repair_hammer(&mut draft.inventory, request, level)?;
        draft.refresh_repair_limits(inventory, &updates);
        let receipt = Receipt::Hammer {
            used: ItemUseResponse::Success {
                slot: request.slot & 0x7f,
                remaining_amount,
                type_id: request.type_id,
            },
            updates,
            family,
            cooldown: Duration::from_millis(cooldown_ms.into()),
        };
        Ok((draft, receipt))
    }

    pub(super) fn refresh_repair_limits(&mut self, before: &PlayerInventory, updates: &[ItemDurabilityUpdate]) {
        for update in updates {
            let Ok(slot) = self.inventory.slot_from_raw(update.slot) else { continue };
            let Some(item) = self.inventory.get_item_at(slot).filter(|i| honor_weapon(i)) else { continue };
            // B034/06 displays a pickup in 1.696. The normal 3052 update
            // already covers repairs that change only durability.
            if before.get_item_at(slot).is_some_and(|old| old.magic_options() == item.magic_options()) {
                continue;
            }
            let data = crate::game::chest::build_item_content_data(item);
            self.debits.push(InventoryOperationResult::success_gain_item(update.slot, data));
        }
    }

    /// Show a bag slot after something was taken from it.
    pub(in crate::game) fn show_rest(&mut self, slot: MainInventorySlot) {
        self.show_left(slot, self.inventory.get_item_at(slot).map(|item| item.stack_size()));
    }

    /// The same with the amount that is left of the stack.
    pub(in crate::game) fn show_left(&mut self, slot: MainInventorySlot, left: Option<u16>) {
        let raw = slot.as_raw();
        match left {
            Some(amount) => self.amounts.push(BagItemUpdate::amount(raw, amount)),
            None => self.debits.push(InventoryOperationResult::success_remove_item(raw)),
        }
    }

    pub(in crate::game) fn new(inventory: &PlayerInventory, gold: GoldPouch) -> Self {
        Self {
            inventory: inventory.merchant_preview(),
            gold,
            debits: Vec::new(),
            amounts: Vec::new(),
            before: gold.amount(),
            expansion: None,
            storage: None,
            guild: None,
            progress: None,
            bill: None,
            honor: 0,
            tax: None,
            pet_sale: None,
            pet_transfer: None,
        }
    }
}

#[derive(Clone, sqlx::FromRow, PartialEq, Eq)]
struct Stored {
    slot: i16,
    item_obj_id: i32,
    amount: i16,
    upgrade_level: i16,
    magic: Vec<i64>,
    advanced: i16,
    sockets: Vec<i64>,
    variance: Option<i64>,
    durability: Option<i32>,
}

impl Stored {
    fn at(slot: i16, item: &Item) -> Self {
        Self {
            slot,
            item_obj_id: item.reference.common.ref_id as i32,
            amount: item.type_data.amount() as i16,
            upgrade_level: i16::from(item.type_data.upgrade_level().unwrap_or_default()),
            magic: item.saved_magic(),
            advanced: i16::from(item.advanced),
            sockets: item.sockets.to_vec(),
            variance: item.variance.map(|v| v as i64),
            durability: item.type_data.durability().map(|v| v as i32),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ExpectedItem {
    row: Stored,
    consumable: bool,
}

impl ExpectedItem {
    fn at(slot: i16, item: &Item) -> Self {
        Self {
            row: Stored::at(slot, item),
            consumable: matches!(item.type_data, ItemTypeData::Consumable { .. }),
        }
    }

    fn matches_all(expected: &[Self], actual: Vec<Stored>) -> bool {
        expected.len() == actual.len() && expected.iter().zip(actual).all(|(item, row)| item.matches(row))
    }

    fn matches(&self, mut actual: Stored) -> bool {
        // Login omits durability on consumables. Older console grants wrote
        // zero instead of NULL. On equipment zero still means broken.
        if self.consumable && actual.durability == Some(0) {
            actual.durability = None;
        }
        self.row == actual
    }
}

struct Commit {
    account: i32,
    character: u32,
    pet_sale: Option<PetSale>,
    pet_transfer: Option<pet_storage::Transfer>,
    before: i64,
    after: u64,
    expansion: Option<Capacity>,
    storage: Option<StorageEdit>,
    vault: Vault,
    bill: Option<Bill>,
    honor: u32,
    tax: Option<crate::game::fortress::Tax>,
    slots: Vec<i16>,
    expected: Vec<ExpectedItem>,
    changes: Vec<InventoryChange>,
    progress: Option<Progress>,
}

#[derive(Debug)]
enum Outcome {
    Saved,
    Pets(Box<pet_storage::Update>),
    RolledBack,
    Reload,
}

impl Commit {
    fn prepare(account: i32, character: u32, live: &Inventory, draft: &mut Draft) -> Option<Self> {
        let changes = draft.inventory.changes();
        if draft.gold.amount() > i64::MAX as u64 {
            return None;
        }
        // A payment may remove a token and reuse the same cell. Check its
        // pre-payment value once, then apply both changes in their original order.
        let mut slots = std::collections::BTreeMap::new();
        let mut remember = |slot: MainInventorySlot| {
            let raw = i16::from(storage_slot(u8::from(slot)));
            slots
                .entry(raw)
                .or_insert_with(|| live.get_item_at(slot).map(|item| ExpectedItem::at(raw, item)));
        };
        for change in &changes {
            match *change {
                InventoryChange::AddItem { slot, .. }
                | InventoryChange::ChangeTypeData { slot, .. }
                | InventoryChange::RemoveItem { slot } => remember(slot),
                InventoryChange::MoveItem {
                    source_slot,
                    target_slot,
                }
                | InventoryChange::Swap {
                    first_slot: source_slot,
                    second_slot: target_slot,
                } => {
                    remember(source_slot);
                    remember(target_slot);
                },
            }
        }
        let bag: Vec<_> = slots.keys().copied().collect();
        if let Some(transfer) = &draft.storage {
            if !transfer.valid(&bag, draft.before, draft.gold.amount()) {
                return None;
            }
        } else if changes.is_empty() && draft.progress.is_none() {
            return None;
        }
        Some(Self {
            account,
            character,
            pet_sale: draft.pet_sale,
            pet_transfer: draft.pet_transfer,
            before: i64::try_from(draft.before).ok()?,
            after: draft.gold.amount(),
            expansion: draft.expansion,
            storage: draft.storage.clone(),
            vault: match draft.guild {
                Some(guild) => Vault::Guild { guild: guild as i32, holder: character as i32 },
                None => Vault::Account(account),
            },
            bill: draft.bill,
            honor: draft.honor,
            tax: draft.tax,
            slots: bag,
            expected: slots.into_values().flatten().collect(),
            changes,
            progress: draft.progress.clone(),
        })
    }

    async fn write(&self, pool: &sqlx::PgPool) -> Result<Outcome, sqlx::Error> {
        // A concurrent vital save can abort SERIALIZABLE before commit.
        // Retry only a confirmed serialization failure, with the same rolled
        // result and the same preconditions. Never replay an uncertain commit.
        for _ in 0..2 {
            let result = self.write_once(pool).await;
            if !matches!(&result, Err(error) if refused(error)) {
                return result;
            }
        }
        self.write_once(pool).await
    }

    async fn write_once(&self, pool: &sqlx::PgPool) -> Result<Outcome, sqlx::Error> {
        let mut tx = pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
            .execute(&mut *tx)
            .await?;
        if let Some(bill) = self.bill {
            // First, because every guild command takes this lock before a character.
            if !spend(&mut tx, bill, self.character as i32).await? {
                tx.rollback().await?;
                return Ok(Outcome::RolledBack);
            }
        }
        if self.honor > 0 {
            // Academies are locked before a character in the same way.
            if !crate::game::academy::spend_honor(&mut tx, self.character as i32, self.honor).await? {
                tx.rollback().await?;
                return Ok(Outcome::RolledBack);
            }
        }
        let owner = sqlx::query(
            "SELECT id FROM characters WHERE id=$1 AND user_id=$2 AND gold=$3 AND deletion_end IS NULL FOR UPDATE",
        )
        .bind(self.character as i32)
        .bind(self.account)
        .bind(self.before)
        .fetch_optional(&mut *tx)
        .await?;
        if owner.is_none() {
            tx.rollback().await?;
            return Ok(Outcome::Reload);
        }
        if !self.slots.is_empty() {
            let actual = sqlx::query_as::<_, Stored>(
                "SELECT slot, item_obj_id, amount, upgrade_level, variance, durability, magic, advanced, sockets FROM character_items
                 WHERE character_id=$1 AND slot = ANY($2) ORDER BY slot FOR UPDATE",
            )
            .bind(self.character as i32)
            .bind(&self.slots)
            .fetch_all(&mut *tx)
            .await?;
            if !ExpectedItem::matches_all(&self.expected, actual) {
                tx.rollback().await?;
                return Ok(Outcome::Reload);
            }
        }
        if let Some(change) = self.expansion {
            if !change.write(&mut tx, self.account, self.character as i32).await? {
                tx.rollback().await?;
                return Ok(Outcome::RolledBack);
            }
        }
        if let Some(sale) = self.pet_sale {
            if !sale.write(&mut tx, self.character as i32).await? {
                tx.rollback().await?;
                return Ok(Outcome::Reload);
            }
        }
        if let Some(transfer) = &self.storage {
            if let Vault::Guild { guild, holder } = self.vault {
                if !guild_storage::permitted(&mut tx, guild, holder).await? {
                    tx.rollback().await?;
                    return Ok(Outcome::RolledBack);
                }
            }
            if !transfer.write(&mut tx, self.vault).await? {
                tx.rollback().await?;
                return Ok(Outcome::Reload);
            }
        }
        let pets = if let Some(pets) = self.pet_transfer {
            if self.storage.is_none() || !matches!(self.vault, Vault::Account(_)) {
                tx.rollback().await?;
                return Ok(Outcome::RolledBack);
            }
            Some(pets.write(&mut tx, self.account, self.character).await?)
        } else {
            None
        };
        if let Some(progress) = &self.progress {
            if !progress.write(&mut tx, self.character as i32).await? {
                tx.rollback().await?;
                // Losing the final pair in a giveaway changes no character
                // state. It is an ordinary refusal, not an inventory mismatch.
                if matches!(progress, Progress::Event(claim) if claim.limited_supply()) {
                    return Ok(Outcome::RolledBack);
                }
                return Ok(Outcome::Reload);
            }
        }
        if let Some(tax) = self.tax {
            tax.write(&mut tx).await?;
        }
        let balance = (self.before != self.after as i64).then_some(self.after);
        crate::comp::inventory::apply_inventory_tx(&mut tx, self.character, &self.changes, balance).await?;
        match tx.commit().await {
            Ok(()) => Ok(pets.map_or(Outcome::Saved, |update| Outcome::Pets(Box::new(update)))),
            Err(error) if refused(&error) => Err(error),
            // A connection loss at COMMIT cannot safely be treated as a rollback.
            Err(_) => Ok(Outcome::Reload),
        }
    }
}

/// Exercise the real checkout preconditions and writes from feature tests.
#[cfg(test)]
pub(in crate::game) async fn persist_test_draft(
    pool: &sqlx::PgPool, live: &PlayerInventory, draft: &mut Draft,
) -> Result<(), sqlx::Error> {
    let commit = Commit::prepare(5, 1, live, draft).expect("no tracked inventory changes");
    assert!(matches!(commit.write(pool).await?, Outcome::Saved));
    Ok(())
}

struct Order {
    entity: Entity,
    draft: Draft,
    receipt: Receipt,
    write: BalanceWrite<Outcome, 1>,
    discarding: bool,
}

#[derive(Resource, Default)]
pub(crate) struct Pending(Vec<Order>);

impl Pending {
    pub(in crate::game) fn refilling(&self, entity: Entity) -> bool {
        self.0.iter().any(|job| job.entity == entity && matches!(job.draft.progress, Some(Progress::Berserk { .. })))
    }
}

#[cfg(test)]
impl Pending {
    /// Answers the oldest order in place of the database.
    pub(in crate::game) fn answer_for_test(&mut self, saved: bool) {
        let (answer, result) = tokio::sync::oneshot::channel();
        assert!(answer.send(if saved { Outcome::Saved } else { Outcome::RolledBack }).is_ok());
        self.0.first_mut().expect("an order").write.result = result;
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Store<'w> {
    pub(in crate::game) progression: ResMut<'w, ProgressionWrites>,
    pub(in crate::game) vitals: ResMut<'w, VitalWrites>,
    pub(in crate::game) tasks: Res<'w, TaskCreator>,
    pub(in crate::game) pool: Res<'w, DbPool>,
    orders: ResMut<'w, Pending>,
}

impl Store<'_> {
    pub(in crate::game) fn submit(
        &mut self,
        entity: Entity,
        player: &Player,
        inventory: &mut PlayerInventory,
        draft: Draft,
        receipt: Receipt,
        client: &Client,
    ) {
        crate::persistence::flush_inventory(&mut self.progression, &self.tasks, &self.pool, player, inventory);
        if let Err(receipt) = self.start(entity, player.user.id, player.character.id, inventory, draft, receipt) {
            receipt.reject(client);
        }
    }

    fn start(
        &mut self,
        entity: Entity,
        account: i32,
        character: u32,
        inventory: &mut PlayerInventory,
        mut draft: Draft,
        receipt: Receipt,
    ) -> Result<(), Receipt> {
        if inventory.busy() {
            return Err(receipt);
        }
        let Some(commit) = Commit::prepare(account, character, inventory, &mut draft) else {
            return Err(receipt);
        };
        let pool = (**self.pool).clone();
        let Some(write) =
            self.progression
                .enqueue_wallet(&mut self.vitals, &self.tasks, account, character, async move {
                    commit.write(&pool).await.unwrap_or_else(|error| {
                        let state = error.as_database_error().and_then(|db| db.code());
                        tracing::warn!(
                            sqlstate = state.as_deref().unwrap_or("unknown"),
                            "Inventory transaction rolled back"
                        );
                        Outcome::RolledBack
                    })
                })
        else {
            return Err(receipt);
        };
        inventory.quest_pending = true;
        self.orders.0.push(Order {
            entity,
            draft,
            receipt,
            write,
            discarding: false,
        });
        Ok(())
    }
}

pub(crate) fn finish(
    mut pending: ResMut<Pending>,
    mut vitals: ResMut<VitalWrites>,
    time: Res<Time>,
    mut players: Query<(
        &mut PlayerInventory,
        &mut GoldPouch,
        Option<&Client>,
        Option<&mut Player>,
        ProgressParts,
        Option<&mut AccountChest>,
        Option<&mut GuildStorage>,
        Option<&mut crate::comp::player::StatPoints>,
    )>,
    mut keepers: Query<&mut PetKeeper>,
    entities: Query<Entity>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
    mut cmd: Commands,
    mut spent: Option<ResMut<Spent>>,
    mut honor: Option<ResMut<crate::game::academy::HonorSpent>>,
) {
    for i in (0..pending.0.len()).rev() {
        let job = &mut pending.0[i];
        let entity = job.entity;
        if job.discarding {
            if !entities.contains(entity) {
                pending.0.swap_remove(i).write.release(&mut vitals);
            }
            continue;
        }
        // The write runs immediately. Hold its single result, the inventory
        // lock and all debit packets together until the yellow bar completes.
        // A disconnected entity needs no animation, just reconciliation.
        if matches!(&job.receipt, Receipt::Alchemy { reveal_at, .. } if time.elapsed() < *reveal_at)
            && entities.contains(entity)
        {
            continue;
        }
        let result = match job.write.result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Outcome::Reload,
            Ok(outcome) => outcome,
        };
        let (result, pets) = match result {
            Outcome::Pets(update) if keepers.contains(entity) => (Outcome::Saved, Some(update)),
            Outcome::Pets(_) => (Outcome::Reload, None),
            other => (other, None),
        };
        let stale_chest = matches!(result, Outcome::Saved)
            && job.draft.storage.as_ref().is_some_and(
                |transfer| match (players.get(entity), job.draft.guild) {
                    (Ok((.., Some(room), _)), Some(guild)) => room.guild != guild || !transfer.matches(&room.room),
                    (Ok((.., Some(chest), _, _)), None) => !transfer.matches(chest),
                    _ => true,
                },
            );
        if (matches!(result, Outcome::Reload) || stale_chest) && entities.contains(entity) {
            // Keep the wallet fenced through the disconnect save, as in player exchange.
            tracing::warn!("Inventory state diverged or commit acknowledgement was lost. Reload required.");
            job.discarding = true;
            disconnect.write(ClientDisconnectedEvent(entity));
            continue;
        }
        let Order {
            draft, mut receipt, write, ..
        } = pending.0.swap_remove(i);
        if let (Outcome::Saved, Receipt::Event(crate::game::events::Reply::Seasonal(Some(season)))) = (&result, &receipt) {
            crate::game::events::seasonal::contribute(&mut cmd, *season);
        }
        if let (Outcome::Saved, Receipt::Hole(reply)) = (&result, &mut receipt) {
            reply.paid();
        }
        if let (Outcome::Saved, Receipt::Ticket(reply)) = (&result, &mut receipt) {
            reply.paid();
        }
        if let (Outcome::Saved, Some(bill), Some(spent)) = (&result, draft.bill, &mut spent) {
            spent.0.push(bill.guild);
        }
        if let Ok((mut bag, mut wallet, client, mut player, mut parts, mut chest, guild_room, mut stats)) = players.get_mut(entity) {
            bag.quest_pending = false;
            // A recipe and an event count have no hold. The one that is there belongs to another transaction.
            if draft.progress.as_ref().is_some_and(Progress::moves_points) {
                cmd.entity(entity).try_remove::<crate::persistence::ProgressHold>();
            }
            if matches!(receipt, Receipt::Crafting(crate::game::crafting::Reply::Crafted { .. })) && !matches!(result, Outcome::Saved) {
                cmd.entity(entity).try_remove::<crate::game::crafting::Crafting>();
            }
            if matches!(result, Outcome::Saved) {
                // Refresh the alias only for a committed slot change. Loading a
                // saved outfit and rejected inventory writes must never warp.
                if let Some(change) = crate::game::jobs::ChangingOutfit::between(&bag, &draft.inventory) {
                    cmd.entity(entity).try_insert(change);
                }
                if let Some(update) = pets {
                    if let (Ok(mut keeper), Some(room)) = (keepers.get_mut(entity), chest.as_deref_mut()) {
                        update.apply(&mut keeper, room);
                    }
                }
                if let Some(sale) = draft.pet_sale {
                    if let Ok(mut keeper) = keepers.get_mut(entity) {
                        sale.apply(&mut keeper);
                    }
                }
                if let Some(Capacity::Storage { .. }) = draft.expansion {
                    if let Some(room) = chest.as_deref_mut() {
                        room.expand_capacity(expansion::STORAGE_SLOTS);
                        room.mark_dirty_if_loaded();
                    }
                }
                if let Some(transfer) = draft.storage {
                    if matches!(transfer, StorageEdit::Items { bag_slot: Some(_), .. }) {
                        bag.accept_merchant(draft.inventory);
                    }
                    if draft.guild.is_some() {
                        if let Some(mut storage) = guild_room {
                            transfer.apply(&mut storage.room);
                        }
                    } else if let Some(mut chest) = chest {
                        transfer.apply(&mut chest);
                    }
                } else {
                    bag.accept_merchant(draft.inventory);
                }
                if matches!(&receipt, Receipt::Alchemy { reply, .. } if matches!(**reply, crate::game::alchemy::Reply::Dismantle)) {
                    cmd.entity(entity).try_insert(crate::game::quest::Dismantled);
                }
                if matches!(receipt, Receipt::Withdrawal(crate::game::withdrawal::Reply::Reset)) {
                    cmd.entity(entity).try_insert(crate::game::withdrawal::SkillsReset);
                }
                if let Receipt::Treasure(found) = receipt {
                    cmd.entity(entity).try_insert(found);
                }
                if let Receipt::Scroll(crate::game::boosters::Reply::Rise { experience, .. }) = receipt {
                    cmd.entity(entity).try_insert(crate::game::boosters::Risen(experience));
                }
                if let Some(news) = player.as_ref().and_then(|player| announcements::of_receipt(&receipt, &player.character.name)) {
                    cmd.write_message(news);
                }
                if matches!(&receipt, Receipt::Styria(Some(silkroad_protocol::battle_arena::ArenaPayout::Styria {
                    result: silkroad_protocol::battle_arena::BattleResult::Win, ..
                }))) {
                    cmd.write_message(crate::game::titles::Achieved { player: entity, deed: crate::game::titles::catalog::Deed::StyriaWin });
                }
                if let Some(progress) = draft.progress {
                    if let (Progress::Styria(gain), Some(client)) = (&progress, client) {
                        client.send(silkroad_protocol::jobs::JobProgress::new(gain.after.0, gain.after.1));
                    }
                    if let (Progress::Stats { strength, intelligence, .. }, Some(points)) = (&progress, stats.as_mut()) {
                        points.take_back(*strength, *intelligence);
                    }
                    progress.apply(&mut parts, player.as_deref_mut());
                }
                if draft.before != draft.gold.amount() {
                    *wallet = draft.gold;
                }
                if let Some(mut player) = player {
                    receipt.start_cooldown(&mut player.timers, time.elapsed());
                    if let Some(honor) = honor.as_mut().filter(|_| draft.honor > 0) {
                        honor.0.push((player.character.id, draft.honor));
                    }
                }
                if let Some(client) = client {
                    // 1.696 B118 looks up the registered card before it clears
                    // the machine's close lock. Send the committed roll while
                    // the client still has the card. Gori's exchange stays last.
                    let after_inventory = match receipt {
                        Receipt::MagicPop(reply @ crate::game::magic_pop::Reply::Play { .. }) => {
                            reply.send(client, true);
                            None
                        }
                        other => Some(other),
                    };
                    for packet in draft.debits {
                        client.send(packet);
                    }
                    for amount in draft.amounts {
                        client.send(amount);
                    }
                    if let Some(receipt) = after_inventory {
                        receipt.send(client);
                    }
                }
            } else if let Some(client) = client {
                receipt.reject(client);
            }
        }
        write.release(&mut vitals);
    }
}
