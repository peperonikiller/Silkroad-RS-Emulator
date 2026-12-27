use bevy::prelude::*;
use std::collections::hash_map::Entry;
use std::collections::HashMap;

#[derive(Component, Default)]
pub(crate) struct DamageReceiver {
    damage_counts: HashMap<u32, u64>,
    threat_scores: HashMap<u32, u64>,
    /// The skill of the blow that killed. None after a state such as poison.
    pub(crate) finisher: Option<&'static silkroad_data::skilldata::RefSkillData>,
}

impl DamageReceiver {
    pub(crate) fn record_damage(&mut self, source: u32, amount: u64) {
        self.record_damage_with_threat(source, amount, 100);
    }

    /// Records damage and threat contribution (`threat_pct = 100` normal, `>100` for taunt skills).
    pub(crate) fn record_damage_with_threat(&mut self, source: u32, amount: u64, threat_pct: u64) {
        match self.damage_counts.entry(source) {
            Entry::Occupied(mut previous) => {
                previous.insert(*previous.get() + amount);
            },
            Entry::Vacant(empty) => {
                empty.insert(amount);
            },
        }
        let threat_gain = amount.saturating_mul(threat_pct.max(100)) / 100;
        let threat_gain = threat_gain.max(1);
        match self.threat_scores.entry(source) {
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

    /// Mirrors SR_GameServer.exe `0x0066C790` aggro selection with 1.15x threat hysteresis:
    /// switches away from `current_target` only when a challenger strictly exceeds `1.15 * current_threat`.
    pub(crate) fn highest_threat_attacker(&self, current_target: Option<u32>) -> Option<u32> {
        let best = self
            .threat_scores
            .iter()
            .max_by_key(|&(&uid, &score)| (score, uid))
            .map(|(&uid, &score)| (uid, score))?;

        if let Some(current_uid) = current_target {
            if let Some(&current_score) = self.threat_scores.get(&current_uid) {
                if best.0 == current_uid {
                    return Some(current_uid);
                }
                let threshold = current_score.saturating_mul(115) / 100;
                if best.1 <= threshold {
                    return Some(current_uid);
                }
            }
        }
        Some(best.0)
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
