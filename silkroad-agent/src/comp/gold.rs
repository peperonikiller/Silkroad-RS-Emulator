use bevy::prelude::*;
use derive_more::Constructor;

#[derive(Component, Copy, Clone, Constructor)]
pub(crate) struct GoldPouch(u64);

impl GoldPouch {
    pub(crate) fn amount(&self) -> u64 {
        self.0
    }

    pub(crate) fn gain(&mut self, amount: u64) {
        self.0 = self.0.saturating_add(amount);
    }

    pub(crate) fn spend(&mut self, amount: u64) {
        self.0 = self.0.saturating_sub(amount)
    }
}
