use chrono::{Datelike, Months, NaiveDate};
use pk2_sync::sync::Pk2;
use silkroad_data::{datamap::DataMap, itemdata::RefItemData, FileError};
use silkroad_definitions::TypeId;
use std::{
    collections::BTreeMap,
    io::{Read, Seek},
    sync::OnceLock,
};

pub(super) const DAYS: [u32; 7] = [1, 3, 5, 7, 14, 21, 28];

#[derive(Debug)]
pub(super) struct Reward {
    pub ref_id: u32,
    pub code: String,
    pub amount: u16,
    pub name: String,
    pub icon: String,
}

// Each milestone rotates through groups. Players may choose ONE item in a group.
type Pool = [Vec<Vec<Reward>>; DAYS.len()];
static POOL: OnceLock<Pool> = OnceLock::new();

pub(super) struct Rotation {
    pub start: NaiveDate,
    pub end: NaiveDate,
    number: u32,
}

impl Rotation {
    pub fn on(today: NaiveDate) -> Self {
        let start = today.with_day(1).unwrap();
        Self {
            start,
            end: start.checked_add_months(Months::new(1)).unwrap().pred_opt().unwrap(),
            number: today.year() as u32 * 12 + today.month0(),
        }
    }

    // Separate namespace from the old fortnight IDs and the original 1..7.
    pub fn id(&self, index: usize) -> u32 {
        self.number * 10 + index as u32 + 1
    }

    pub fn choices(&self, index: usize) -> Option<&'static [Reward]> {
        let groups = POOL.get()?.get(index)?;
        Some(&groups[self.number as usize % groups.len()])
    }

    pub fn reward(&self, index: usize) -> Option<&'static Reward> {
        self.choices(index)?.first()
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
    // Use the actual item name and icon. A shop package is not the item a
    // player receives, and several valid companion contracts lack a mall prefix.
    let mut labels = BTreeMap::new();
    rows(pk2, "itemdata.txt", |r| {
        if r.len() > 54 && r[5].starts_with("SN_") && r[54].ends_with(".ddj") {
            labels.insert(r[2].to_owned(), (r[5].to_owned(), r[54].to_owned()));
        }
    })?;
    let make = |code: &str, kind: TypeId, amount: u16| -> Option<Reward> {
        let item = items.find_code(code)?;
        let (name, icon) = labels.get(code)?;
        if !item.common.service
            || item.common.type_id != kind
            || amount > item.max_stack_size.max(1)
            || pk2.open_file(&format!("/icon/{}", icon.replace('\\', "/"))).is_err()
        {
            return None;
        }
        Some(Reward {
            ref_id: item.common.ref_id,
            code: code.to_owned(),
            amount,
            name: name.clone(),
            icon: icon.clone(),
        })
    };
    let mut pool: Pool = Default::default();
    for (index, code, kind, count) in [
        (0, "ITEM_MALL_MOVE_SPEED_UP_100", TypeId(3, 3, 13, 1), 5),
        (1, "ITEM_MALL_REVERSE_RETURN_SCROLL", TypeId(3, 3, 3, 3), 5),
        (2, "ITEM_MALL_MOVE_SPEED_UP_100", TypeId(3, 3, 13, 1), 10),
        (4, "ITEM_COS_P_EXTENSION", TypeId(3, 3, 13, 12), 1),
    ] {
        if let Some(item) = make(code, kind, count) {
            pool[index].push(vec![item]);
        }
    }
    for (index, kind, pets) in [
        (
            3,
            2,
            &[
                "MYOWON_SCROLL",
                "SPOT_RABBIT_SCROLL",
                "CAT_SCROLL",
                "PINKPIG_SCROLL",
                "BROWNIE_SCROLL",
                "GGLIDER_SCROLL",
            ][..],
        ),
        (
            5,
            1,
            &[
                "FLUTE_WHITE",
                "RAVEN_SCROLL",
                "PENGUIN_SCROLL",
                "KANGAROO_SCROLL",
                "BEAR_SCROLL",
            ][..],
        ),
    ] {
        for pet in pets {
            if let Some(item) = make(&format!("ITEM_COS_P_{pet}"), TypeId(3, 2, 1, kind), 1) {
                pool[index].push(vec![item]);
            }
        }
    }
    for style in [
        "PIRATE",
        "SHOGUN",
        "SPARTA",
        "HALLOWEEN",
        "ARABIA",
        "SAINTWARRIOR",
        "CARNIVAL",
        "DARKLKNIGHT",
        "CHINGCHU",
        "GHOST_CAPTAIN",
        "SAMURAI",
        "FOX",
    ] {
        let variant = |sex| {
            make(
                &format!("ITEM_MALL_AVATAR_{sex}_{style}_ATTACH"),
                TypeId(3, 1, 13, 3),
                1,
            )
        };
        if let (Some(m), Some(w)) = (variant("M"), variant("W")) {
            pool[6].push(vec![m, w]);
        }
    }
    Ok(pool)
}

pub(crate) fn load(pk2: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) {
    match catalog(pk2, items) {
        Ok(pool) if pool.iter().all(|tier| !tier.is_empty()) => {
            tracing::info!(sizes = ?pool.each_ref().map(Vec::len), "Loaded monthly attendance groups");
            let _ = POOL.set(pool);
        },
        Ok(pool) => {
            tracing::error!(sizes = ?pool.each_ref().map(Vec::len), "Attendance unavailable, missing monthly rewards")
        },
        Err(error) => tracing::error!(%error, "Missing attendance item data"),
    }
}
