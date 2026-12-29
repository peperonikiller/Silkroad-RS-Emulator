//! Job runes and the three integrated magic stones (wheel, count-hold
//! wheel and feather pen). Their item parameters differ from ordinary stones.
use super::*;
use silkroad_data::itemdata::RefItemRarity;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Special {
    trade: HashMap<(u8, u8, u8), HashSet<String>>,
    options: HashMap<(u8, u8), Vec<(String, u32)>>,
    counts: HashMap<String, Vec<u32>>,
}

impl Special {
    pub(super) fn parse(trade: &str, options: &str, counts: &str) -> Self {
        let mut result = Self::default();
        for line in trade.lines() {
            let mut row = line.split('\t');
            if row.next() != Some("1") {
                continue;
            }
            let mut next = || row.next().and_then(|v| v.parse::<u8>().ok());
            let (Some(origin), Some(class), Some(part)) = (next(), next(), next()) else {
                continue;
            };
            result.trade.insert(
                (origin, class, part),
                row.filter(|s| s.starts_with("MATTR_TRADE_"))
                    .map(str::to_owned)
                    .collect(),
            );
        }
        for line in options.lines() {
            let row = line.split('\t').collect::<Vec<_>>();
            if row.len() < 6 || row[0] != "1" {
                continue;
            }
            let (Ok(class), Ok(part), Ok(count)) = (row[1].parse(), row[2].parse(), row[3].parse::<usize>()) else {
                continue;
            };
            let weights = row[4..]
                .chunks_exact(2)
                .take(count)
                .filter_map(|p| Some((p[0].to_owned(), p[1].parse::<u32>().ok()?)))
                .collect::<Vec<_>>();
            if weights.len() == count {
                result.options.insert((class, part), weights);
            }
        }
        for line in counts.lines() {
            let row = line.split('\t').collect::<Vec<_>>();
            if row.len() < 4 || row[0] != "1" {
                continue;
            }
            if let Ok(weights) = row[3..].iter().map(|v| v.parse::<u32>()).collect::<Result<Vec<_>, _>>() {
                result.counts.insert(row[1].to_owned(), weights);
            }
        }
        result
    }
}

fn weighted(weights: impl Iterator<Item = u32> + Clone, rng: &mut impl rand::Rng) -> Option<usize> {
    let total = weights.clone().try_fold(0u32, u32::checked_add)?;
    if total == 0 {
        return None;
    }
    let mut roll = rng.random_range(0..total);
    for (i, weight) in weights.enumerate() {
        if roll < weight {
            return Some(i);
        }
        roll -= weight;
    }
    None
}

impl Catalog {
    pub(super) fn special(
        &self,
        target: &RefItemData,
        variance: u64,
        magic: &[u64],
        stone: &RefItemData,
        rng: &mut impl rand::Rng,
    ) -> Option<Outcome> {
        let mut result = Outcome {
            success: true,
            variance,
            magic: magic.to_vec(),
            changed: None,
        };
        let TypeId(3, category, class, part) = target.common.type_id else {
            return None;
        };
        if stone.common.type_id.3 == 13 {
            if category != 4
                || stone.combat.item_class != target.combat.item_class
                || magic.len() >= 4
                || stone.params[3] != 100
            {
                return None;
            }
            let name = stone.stone_option.as_deref()?;
            let allowed = self.special.trade.get(&(target.common.country as u8, class, part))?;
            if !allowed.contains(name) {
                return None;
            }
            // A stronger tier of a rune is still the same family.
            let family = name
                .strip_suffix("_2")
                .or_else(|| name.strip_suffix("_3"))
                .unwrap_or(name);
            for &entry in magic {
                if self.resolve(entry)?.code.starts_with(family) {
                    return None;
                }
            }
            let option = self.option(name, u8::try_from(stone.params[0]).ok()?)?;
            let value = option.values.last().copied()?;
            result.magic.push(pack(option.id, u32::from(value)));
            return Some(result);
        }

        let degree = target.combat.degree();
        if category != 1 || stone.params[0] > isize::from(degree) || stone.params[1] != 100 {
            return None;
        }
        let choices = self.special.options.get(&(class, part))?;
        let pool = choices
            .iter()
            .map(|(name, w)| {
                let option = self.option(name, degree)?;
                self.allowed(target, option).then_some((option, *w))
            })
            .collect::<Option<Vec<_>>>()?;
        let mut mutable = Vec::new();
        for (i, &entry) in magic.iter().enumerate() {
            if pool.iter().any(|(opt, _)| opt.id == entry as u32) {
                mutable.push(i);
            }
        }
        match stone.params[2] {
            // Preserve unrelated charges and durability penalties in every mode.
            1 => {
                let tier = match target.rarity {
                    RefItemRarity::General => "normal",
                    RefItemRarity::Blue => "magic",
                    RefItemRarity::Seal | RefItemRarity::Set | RefItemRarity::Roc => "rare",
                    RefItemRarity::Legend => "legend",
                };
                let weights = self.special.counts.get(tier)?;
                let count = weighted(weights.iter().copied(), rng)? + 1;
                for i in mutable.into_iter().rev() {
                    result.magic.remove(i);
                }
                let room = MAX_MAGIC.checked_sub(result.magic.len())?;
                if room == 0 {
                    return None;
                }
                for _ in 0..count.min(room) {
                    let i = weighted(pool.iter().map(|p| p.1), rng)?;
                    let option = pool[i].0;
                    result.magic.push(pack(option.id, option.roll(rng)));
                }
            },
            2 if !mutable.is_empty() => {
                for index in mutable {
                    let i = weighted(pool.iter().map(|p| p.1), rng)?;
                    let option = pool[i].0;
                    result.magic[index] = pack(option.id, option.roll(rng));
                }
            },
            3 if !mutable.is_empty() => {
                let i = mutable[rng.random_range(0..mutable.len())];
                let option = self.resolve(magic[i])?;
                let before = (magic[i] >> 32) as u32;
                let after = option.roll(rng);
                if before != after {
                    // The native reader accepts at most 127 bytes for this code.
                    if !option.code.is_ascii() || option.code.len() > 127 {
                        return None;
                    }
                    result.changed = Some(silkroad_protocol::alchemy::StoneChange {
                        option_code: option.code.clone(),
                        before,
                        after,
                    });
                    result.magic[i] = pack(option.id, after);
                }
            },
            _ => return None,
        }
        Some(result)
    }
}
