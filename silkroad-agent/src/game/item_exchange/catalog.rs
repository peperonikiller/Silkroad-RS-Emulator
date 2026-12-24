//! Coupons and what they bring, from the `refgift_exchange*` tables of Media 1.696.
use crate::game::alchemy::stones::catalog::table;
use pk2_sync::sync::Pk2;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::{DataMap, FileError};
use silkroad_definitions::TypeId;
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::sync::OnceLock;

/// The client takes only this type in its window (00EC4A30).
const COUPON: TypeId = TypeId(3, 3, 3, 16);

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Gift {
    pub item: u32,
    /// Its weight in a draw.
    pub weight: f64,
    pub upgrade: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Coupon {
    pub group: u32,
    /// The player picks the item (mode 3). Otherwise it is drawn (mode 2).
    pub choice: bool,
    pub gifts: Vec<Gift>,
}

/// Coupons by their item ID.
pub(super) type Catalog = HashMap<u32, Coupon>;

static CATALOG: OnceLock<Catalog> = OnceLock::new();

pub(super) fn catalog() -> Option<&'static Catalog> {
    CATALOG.get()
}

/// Without the tables no coupon is taken. Everything else on the server works.
pub(crate) fn load(media: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) {
    if CATALOG.get().is_none() {
        let read = || -> Result<Catalog, FileError> {
            Ok(parse(&table(media, "refgift_exchangecoupon.txt")?, &table(media, "refgift_exchangeitem.txt")?, items))
        };
        match read() {
            Ok(catalog) => {
                let _ = CATALOG.set(catalog);
            },
            Err(error) => tracing::warn!(%error, "No coupon tables. No coupon can be exchanged"),
        }
    }
}

fn rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines().map(|line| line.split('\t').map(str::trim).collect())
}

/// Coupons: 0 in use, 1 group, 2 item, 3 mode.
/// Gifts: 0 group, 1 item, 2 amount, 4 weight, 5 kind, 6 properties.
pub(super) fn parse(coupons: &str, gifts: &str, items: &DataMap<RefItemData>) -> Catalog {
    let mut groups = HashMap::<u32, Option<Vec<Gift>>>::new();
    for row in rows(gifts).filter(|row| row.len() >= 7) {
        let Ok(group) = row[0].parse() else { continue };
        // One unusable row makes the whole group unusable.
        let list = groups.entry(group).or_insert_with(|| Some(Vec::new()));
        match (list.as_mut(), gift(&row, items)) {
            (Some(list), Some(gift)) if list.iter().all(|known| known.item != gift.item) => list.push(gift),
            _ => *list = None,
        }
    }
    let mut catalog = Catalog::new();
    for row in rows(coupons).filter(|row| row.len() >= 4 && row[0] == "1") {
        let (Ok(group), Ok(item)) = (row[1].parse::<u32>(), row[2].parse::<u32>()) else { continue };
        let choice = match row[3] {
            "2" => false,
            "3" => true,
            _ => continue,
        };
        let Some(gifts) = groups.get(&group).cloned().flatten() else { continue };
        let usable = items.find_id(item).is_some_and(|item| item.common.service && item.common.type_id == COUPON);
        if usable {
            catalog.insert(item, Coupon { group, choice, gifts });
        }
    }
    catalog
}

fn gift(row: &[&str], items: &DataMap<RefItemData>) -> Option<Gift> {
    // The meaning of kind 1 is unknown. It is used for equipment of degree 12.
    let upgrade = match (row[5], row[6]) {
        ("0", "xxx") => 0,
        ("2", text) => text.strip_prefix("[BIIV]<O:")?.strip_suffix('>')?.parse().ok().filter(|&plus| plus <= 12)?,
        _ => return None,
    };
    let item = items.find_id(row[1].parse().ok()?).filter(|item| item.common.service && item.max_stack_size > 0)?;
    let equipment = match item.common.type_id {
        TypeId(3, 3, ..) => false,
        TypeId(3, 1, ..) => true,
        _ => return None,
    };
    // Every row of 1.696 brings one item.
    let weight = row[4].parse::<f64>().ok().filter(|weight| weight.is_finite() && *weight > 0.0)?;
    (row[2] == "1" && (equipment || upgrade == 0)).then_some(Gift { item: item.common.ref_id, weight, upgrade })
}
