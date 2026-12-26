use chrono::{Days, NaiveDate};
use pk2_sync::sync::Pk2;
use silkroad_data::{datamap::DataMap, itemdata::RefItemData, FileError};
use silkroad_definitions::TypeId;
use std::{
    collections::BTreeMap,
    io::{Read, Seek},
    sync::OnceLock,
};

pub(super) const DAYS: [u32; 5] = [1, 3, 5, 7, 14];

#[derive(Debug)]
pub(super) struct Reward {
    pub ref_id: u32,
    pub code: String,
    pub amount: u16,
    pub silk: u32,
    pub name: String,
    pub icon: String,
}

type Pool = [Vec<Reward>; 5];
static POOL: OnceLock<Pool> = OnceLock::new();

pub(super) struct Rotation {
    pub start: NaiveDate,
    number: u32,
}

impl Rotation {
    pub fn on(today: NaiveDate) -> Self {
        let anchor = NaiveDate::from_ymd_opt(1970, 1, 5).unwrap(); // Monday UTC
        let offset = (today - anchor).num_days();
        Self {
            start: today - Days::new(offset.rem_euclid(14) as u64),
            number: offset.div_euclid(14) as u32,
        }
    }

    // A stale calendar from the previous fortnight cannot redeem the new event.
    pub fn id(&self, index: usize) -> u32 {
        self.number * 10 + index as u32 + 1
    }

    pub fn reward(&self, index: usize) -> Option<&'static Reward> {
        let choices = POOL.get()?.get(index)?;
        choices.get((self.number as usize + index) % choices.len())
    }
}

pub(crate) fn text(pk2: &Pk2<impl Read + Seek>, name: &str) -> Result<String, FileError> {
    let mut bytes = Vec::new();
    pk2.open_file(&format!("/server_dep/silkroad/textdata/{name}"))?
        .read_to_end(&mut bytes)?;
    Ok(if let Some(data) = bytes.strip_prefix(&[0xff, 0xfe]) {
        String::from_utf16_lossy(
            &data
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .collect::<Vec<_>>(),
        )
    } else {
        String::from_utf8_lossy(&bytes)
            .trim_start_matches('\u{feff}')
            .to_owned()
    })
}

pub(crate) fn rows(pk2: &Pk2<impl Read + Seek>, table: &str, mut visit: impl FnMut(&[&str])) -> Result<(), FileError> {
    let index = text(pk2, table)?;
    if index.contains('\t') {
        for row in index.lines().filter(|s| s.starts_with("1\t")) {
            visit(&row.split('\t').collect::<Vec<_>>());
        }
        return Ok(());
    }
    for name in index.lines().map(str::trim).filter(|s| !s.is_empty()) {
        for row in text(pk2, name)?.lines() {
            let fields: Vec<_> = row.split('\t').collect();
            if fields.first() == Some(&"1") {
                visit(&fields);
            }
        }
    }
    Ok(())
}

fn catalog(pk2: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) -> Result<Pool, FileError> {
    // Join by package, never infer a price from a similar item code or its gold value.
    let mut prices = BTreeMap::new();
    rows(pk2, "refpricepolicyofitem.txt", |r| {
        if let [_, _, package, "2", _, cost, ..] = r {
            if let Ok(silk @ 1..) = cost.parse::<u32>() {
                prices.insert(package.to_string(), silk);
            }
        }
    })?;
    let mut contents = BTreeMap::new();
    rows(pk2, "refscrapofpackageitem.txt", |r| {
        if let [_, _, package, code, _, _, units, ..] = r {
            // The full price of a mixed package cannot be attributed to one component.
            let single = units.parse::<u16>().ok().map(|q| (code.to_string(), q.max(1)));
            contents
                .entry(package.to_string())
                .and_modify(|v| *v = None)
                .or_insert(single);
        }
    })?;
    let mut offers = BTreeMap::new();
    rows(pk2, "refpackageitem.txt", |r| {
        let [_, _, _, package, _, _, name, _, icon, ..] = r else {
            return;
        };
        let Some(&silk) = prices.get(*package) else { return };
        let Some(Some((code, amount))) = contents.get(*package) else {
            return;
        };
        if !code.starts_with("ITEM_MALL_") || !name.starts_with("SN_") || !icon.ends_with(".ddj") {
            return;
        }
        let Some(item) = items.find_code(code) else { return };
        // Only stack-safe inventory items with server handlers. Equipment, timed
        // subscriptions, premium services and pet contracts need other grant paths.
        if !item.common.service
            || *amount > item.max_stack_size
            || *amount > i16::MAX as u16
            || !matches!(
                item.common.type_id,
                TypeId(3, 3, 1, 1 | 2) | TypeId(3, 3, 3, 1 | 3) | TypeId(3, 3, 4, 1 | 2) | TypeId(3, 3, 13, 7 | 16)
            )
            || pk2.open_file(&format!("/icon/{}", icon.replace('\\', "/"))).is_err()
        {
            return;
        }
        let reward = Reward {
            ref_id: item.common.ref_id,
            code: code.clone(),
            amount: *amount,
            silk,
            name: name.to_string(),
            icon: icon.to_string(),
        };
        // Prefer the cheapest valid bundle if several sizes share an item.
        let slot = offers.entry(code.clone()).or_insert(reward);
        if silk < slot.silk {
            slot.silk = silk;
            slot.amount = *amount;
            slot.name = name.to_string();
            slot.icon = icon.to_string();
        }
    })?;
    let mut tiers: Pool = Default::default();
    for item in offers.into_values() {
        let tier = match item.silk {
            0..=11 => 0,
            12..=19 => 1,
            20..=39 => 2,
            40..=69 => 3,
            _ => 4,
        };
        tiers[tier].push(item);
    }
    Ok(tiers)
}

pub(crate) fn load(pk2: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) {
    match catalog(pk2, items) {
        Ok(pool) if pool.iter().all(|tier| !tier.is_empty()) => {
            tracing::info!(sizes = ?pool.each_ref().map(Vec::len), "Loaded attendance Silk price tiers");
            let _ = POOL.set(pool);
        },
        Ok(pool) => {
            tracing::error!(sizes = ?pool.each_ref().map(Vec::len), "Attendance unavailable, missing Silk price tiers")
        },
        Err(error) => tracing::error!(%error, "Missing attendance package tables"),
    }
}
