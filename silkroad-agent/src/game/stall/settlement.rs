//! One purchase. Item and gold of both characters change in one transaction.
use super::state::Good;
use crate::game::exchange::{storage, CommitError, Error, OfferedItem, Outcome, Participant, Snapshot};
use silkroad_game_base::{ChangeTracked, MainInventorySlot};
use silkroad_protocol::stall::error;
use sqlx::{PgPool, Postgres, Transaction};

const SELLER: usize = 0;
const BUYER: usize = 1;

pub(super) struct Sale {
    before: [Snapshot; 2],
    after: [Outcome; 2],
    from: u8,
    to: MainInventorySlot,
    /// Set when a part of the stack stays with the owner.
    part: Option<u16>,
}

impl Sale {
    /// Checks everything again on copies. The live state changes after COMMIT.
    pub fn prepare(sides: [Participant<'_>; 2], good: &Good) -> Result<Self, u16> {
        let [seller, buyer] = &sides;
        if seller.entity == buyer.entity || seller.account == buyer.account || seller.character == buyer.character {
            return Err(error::BUSY);
        }
        // The bag has been locked since the offer, so a difference is a fault.
        if OfferedItem::from_bag(seller.inventory, good.offered.raw()) != Ok(good.offered) {
            return Err(error::ITEM_LOCKED);
        }
        if crate::game::companions::is_used_scroll(&good.item) {
            return Err(error::ITEM_LOCKED);
        }
        let paid = buyer.gold.checked_sub(good.price).ok_or(error::NOT_ENOUGH_GOLD)?;
        let earned = seller
            .gold
            .checked_add(good.price)
            .filter(|&gold| gold <= i64::MAX as u64)
            .ok_or(error::INVALID_PRICE)?;
        let snapshot = |side: &Participant<'_>| side.snapshot().map_err(|_: Error| error::BUSY);
        let before = [snapshot(seller)?, snapshot(buyer)?];
        let mut after = [
            Outcome { gold: earned, inventory: seller.inventory.preview() },
            Outcome { gold: paid, inventory: buyer.inventory.preview() },
        ];
        let from = MainInventorySlot::Bag(good.offered.slot);
        let whole = u32::from(good.amount) == good.offered.data.amount();
        let item = after[SELLER]
            .inventory
            .take_from_slot(from, good.amount)
            .map_err(|_| error::ITEM_LOCKED)?;
        // 00CA7F90 puts the good into the first free slot of the buyer. It does
        // not merge stacks.
        let to = after[BUYER].inventory.empty_slot().ok_or(error::INVENTORY_FULL)?;
        after[BUYER].inventory.set_item(to, item).map_err(|_| error::INVENTORY_FULL)?;
        for side in &mut after {
            side.inventory.changes();
        }
        Ok(Self { before, after, from: good.offered.raw(), to, part: (!whole).then_some(good.amount) })
    }

    pub fn target(&self) -> MainInventorySlot {
        self.to
    }

    #[cfg(test)]
    pub fn outcome(self) -> [Outcome; 2] {
        self.after
    }

    pub async fn commit(self, pool: &PgPool) -> Result<[Outcome; 2], CommitError> {
        // As in a trade, a save that ends at the same moment must not cancel the sale.
        let mut refusals = 0;
        loop {
            let mut tx = pool.begin().await?;
            let applied = self.apply(&mut tx).await;
            match storage::finish(tx, applied).await {
                Err(CommitError::Database(error)) if storage::refused(&error) && refusals < 2 => refusals += 1,
                result => return result.map(|()| self.after),
            }
        }
    }

    async fn apply(&self, tx: &mut Transaction<'_, Postgres>) -> Result<(), CommitError> {
        storage::serializable(tx).await?;
        let rows = storage::lock(tx, &self.before.each_ref()).await?;
        for (before, after) in self.before.iter().zip(&self.after) {
            storage::set_gold(tx, before, after.gold).await?;
        }
        let row = storage::row_at(&rows[SELLER], self.from)?;
        let [seller, buyer] = &self.before;
        match self.part {
            None => storage::move_row(tx, row, seller, buyer, self.to.as_raw()).await,
            Some(amount) => storage::split_row(tx, row, amount, buyer, self.to.as_raw()).await,
        }
    }
}
