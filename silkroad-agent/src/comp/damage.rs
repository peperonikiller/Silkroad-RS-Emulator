use bevy::prelude::*;
use std::collections::hash_map::Entry;
use std::collections::HashMap;

#[derive(Component, Default)]
pub(crate) struct DamageReceiver {
    damage_counts: HashMap<u32, u64>,
    threat_scores: HashMap<u32, u64>,
    // Only threat is split. XP and kills use the owner's actual HP contribution.
    pet_owners: HashMap<u32, u32>,
}

impl DamageReceiver {
    pub(crate) fn record_damage(&mut self, source: u32, amount: u64) {
        self.record_damage_with_threat(source, amount, 100);
    }

    /// Records damage and threat contribution (`threat_pct = 100` normal, `>100` for taunt skills).
    pub(crate) fn record_damage_with_threat(&mut self, source: u32, amount: u64, threat_pct: u64) {
        self.record_attacker(source, source, amount, threat_pct);
    }

    pub(crate) fn record_attacker(&mut self, source: u32, actor: u32, amount: u64, threat_pct: u64) {
        if source != actor {
            self.pet_owners.insert(actor, source);
        }
        match self.damage_counts.entry(source) {
            Entry::Occupied(mut previous) => {
                previous.insert(previous.get().saturating_add(amount));
            },
            Entry::Vacant(empty) => {
                empty.insert(amount);
            },
        }
        let threat_gain = amount.saturating_mul(threat_pct.max(100)) / 100;
        if threat_gain == 0 {
            return;
        }
        match self.threat_scores.entry(actor) {
            Entry::Occupied(mut previous) => {
                previous.insert(previous.get().saturating_add(threat_gain));
            },
            Entry::Vacant(empty) => {
                empty.insert(threat_gain);
            },
        }
    }

    /// A taunt makes `source` more hated without any damage.
    pub(crate) fn provoke(&mut self, source: u32, amount: u64) {
        if amount > 0 {
            let score = self.threat_scores.entry(source).or_default();
            *score = score.saturating_add(amount);
        }
    }

    /// Whoever is no longer hated at all is forgotten. The share of the kill stays.
    pub(crate) fn calm(&mut self, source: u32, amount: u64) {
        if let Some(score) = self.threat_scores.get_mut(&source) {
            *score = score.saturating_sub(amount);
            if *score == 0 {
                self.threat_scores.remove(&source);
            }
        }
    }

    /// Moves threat to somebody who did no damage. The share of the kill stays.
    pub(crate) fn move_threat(&mut self, from: u32, to: u32, amount: u64) {
        let Some(score) = self.threat_scores.get_mut(&from) else { return };
        let moved = amount.min(*score);
        *score -= moved;
        if moved > 0 {
            *self.threat_scores.entry(to).or_default() += moved;
        }
    }

    pub(crate) fn total_damage_of(&self, source: u32) -> u64 {
        self.damage_counts.get(&source).copied().unwrap_or(0)
    }

    pub(crate) fn total_damage(&self) -> u64 {
        self.damage_counts.values().copied().sum()
    }

    pub(crate) fn all_attackers(&self) -> impl Iterator<Item = u32> + '_ {
        self.damage_counts.keys().copied()
    }

    pub(crate) fn forget(&mut self, uid: u32) {
        self.damage_counts.remove(&uid);
        self.threat_scores.remove(&uid);
        self.pet_owners.retain(|pet, owner| {
            if *owner == uid {
                self.threat_scores.remove(pet);
                return false;
            }
            true
        });
    }

    /// Nobody is hated any more. The shares of the kill stay.
    pub(crate) fn calm_down(&mut self) {
        self.threat_scores.clear();
        self.pet_owners.clear();
    }

    pub(crate) fn has_threat(&self) -> bool {
        self.threat_scores.values().any(|&score| score > 0)
    }

    pub(crate) fn preferred<T: Copy + Eq>(&self, current: Option<T>, mut eligible: impl FnMut(u32) -> Option<T>) -> Option<T> {
        self.threat_scores.iter().filter_map(|(&uid, &score)| {
            if score == 0 { return None; }
            let target = eligible(uid)?;
            Some(((score, Some(target) == current, std::cmp::Reverse(uid)), target))
        }).max_by_key(|(rank, _)| *rank).map(|(_, target)| target)
    }

    #[cfg(test)]
    pub(crate) fn highest_threat_attacker(&self, current: Option<u32>) -> Option<u32> {
        self.preferred(current, Some)
    }
}

#[derive(Component, Default)]
pub(crate) struct Invincible {
    by_command: bool,
}

impl Invincible {
    pub(crate) fn from_command() -> Self {
        Invincible { by_command: true }
    }

    pub(crate) fn gm_invincible(&self) -> bool {
        self.by_command
    }
}
