use bevy::prelude::*;

/// Session totals stay with a wallet through checkout drafts. Only replacing
/// the live wallet after a successful checkout makes the change count.
#[derive(Component, Copy, Clone)]
#[require(Tallied, crate::game::community::Cursor)]
pub(crate) struct GoldPouch {
    balance: u64,
    totals: Tallied,
}

#[derive(Component, Copy, Clone, Default)]
pub(crate) struct Tallied {
    earned: u64,
    spent: u64,
}

impl GoldPouch {
    pub(crate) fn new(balance: u64) -> Self {
        Self {
            balance,
            totals: default(),
        }
    }
    pub(crate) fn amount(&self) -> u64 {
        self.balance
    }

    pub(crate) fn gain(&mut self, amount: u64) {
        let after = self.balance.saturating_add(amount);
        self.totals.earned = self.totals.earned.saturating_add(after - self.balance);
        self.balance = after;
    }
    pub(crate) fn spend(&mut self, amount: u64) {
        self.totals.spent = self.totals.spent.saturating_add(amount.min(self.balance));
        self.balance = self.balance.saturating_sub(amount);
    }
    /// Exchanges, bank transfers and dropped gold have no gameplay credit.
    pub(crate) fn transfer(&mut self, balance: u64) {
        self.balance = balance;
    }
    pub(crate) fn payment(&mut self, balance: u64) {
        if balance <= self.balance {
            self.spend(self.balance - balance)
        } else {
            self.gain(balance - self.balance)
        }
    }
    pub(crate) fn changes(&self, previous: &mut Tallied) -> (u64, u64) {
        let result = (
            self.totals.earned.saturating_sub(previous.earned),
            self.totals.spent.saturating_sub(previous.spent),
        );
        *previous = self.totals;
        result
    }
}

#[test]
fn only_committed_gameplay_moves_count_in_both_directions() {
    let mut last = Tallied::default();
    let mut gold = GoldPouch::new(100);
    gold.transfer(4000);
    let mut rejected = gold;
    rejected.spend(500);
    assert_eq!(gold.changes(&mut last), (0, 0));
    gold.spend(1000);
    gold.gain(1000);
    gold.transfer(1);
    assert_eq!(gold.changes(&mut last), (1000, 1000));
    assert_eq!(gold.changes(&mut last), (0, 0));
}
