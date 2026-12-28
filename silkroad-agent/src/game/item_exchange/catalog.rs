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
    /// Packed magic options, as on an item.
    pub magic: Vec<u64>,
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
            let mut options = Options::new();
            for name in table(media, "magicoption.txt")?.lines().map(str::trim).filter(|name| !name.is_empty()) {
                add_options(&mut options, &table(media, name)?);
            }
            let gifts = table(media, "refgift_exchangeitem.txt")?;
            Ok(parse(&table(media, "refgift_exchangecoupon.txt")?, &gifts, &options, items))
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

/// Option ID, lowest and highest value by the short name and level of an option.
pub(super) type Options = HashMap<(String, u8), (u16, u32, u32)>;

/// Columns: 0 in use, 1 ID, 4 level, 7 short name as four characters in one
/// number, 9 and 10 the range of the value.
pub(super) fn add_options(options: &mut Options, text: &str) {
    for row in rows(text).filter(|row| row.len() >= 11 && row[0] == "1") {
        let (Ok(id), Ok(level), Ok(name), Ok(low), Ok(high)) =
            (row[1].parse(), row[4].parse(), row[7].parse::<u32>(), row[9].parse(), row[10].parse())
        else {
            continue;
        };
        if let Ok(name) = String::from_utf8(name.to_be_bytes().to_vec()) {
            options.entry((name, level)).or_insert((id, low, high));
        }
    }
}

/// Coupons: 0 in use, 1 group, 2 item, 3 mode.
/// Gifts: 0 group, 1 item, 2 amount, 4 weight, 5 kind, 6 properties.
pub(super) fn parse(coupons: &str, gifts: &str, options: &Options, items: &DataMap<RefItemData>) -> Catalog {
    let mut groups = HashMap::<u32, Option<Vec<Gift>>>::new();
    for row in rows(gifts).filter(|row| row.len() >= 7) {
        let Ok(group) = row[0].parse() else { continue };
        // One unusable row makes the whole group unusable.
        let list = groups.entry(group).or_insert_with(|| Some(Vec::new()));
        match (list.as_mut(), gift(&row, options, items)) {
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

/// `[BIIV]`, then `<M:name,level,value>` for each magic option and `<O:plus>`.
fn properties(text: &str, options: &Options) -> Option<(u8, Vec<u64>)> {
    let (mut upgrade, mut magic) = (None, Vec::new());
    for part in text.strip_prefix("[BIIV]<")?.strip_suffix('>')?.split("><") {
        match part.split_once(':')? {
            ("O", plus) if upgrade.is_none() => upgrade = Some(plus.parse().ok().filter(|&plus| plus <= 12)?),
            ("M", option) => {
                let [name, level, value] = option.split(',').collect::<Vec<_>>().try_into().ok()?;
                let value: u32 = value.parse().ok()?;
                let &(id, low, high) = options.get(&(name.to_owned(), level.parse().ok()?))?;
                if !(low..=high).contains(&value) {
                    return None;
                }
                magic.push(u64::from(value) << 32 | u64::from(id));
            },
            _ => return None,
        }
    }
    Some((upgrade?, magic))
}

fn gift(row: &[&str], options: &Options, items: &DataMap<RefItemData>) -> Option<Gift> {
    // Kind 1 only marks equipment without stated properties. It comes plain.
    let plain = row[5] == "1";
    let (upgrade, magic) = match (row[5], row[6]) {
        ("0" | "1", "xxx") => (0, Vec::new()),
        ("2", text) => properties(text, options)?,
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
    let fits = if equipment {
        // The limit in the item data is for what a player adds. It is 0 for the dragon flags.
        magic.len() <= 11
    } else {
        upgrade == 0 && magic.is_empty() && !plain
    };
    (row[2] == "1" && fits).then_some(Gift { item: item.common.ref_id, weight, upgrade, magic })
}
