//! Search category of an item. The client looks it up in the same table
//! (00908BC0).
use pk2_sync::sync::Pk2;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::FileError;
use silkroad_definitions::TypeId;
use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

static CATEGORIES: OnceLock<HashMap<TypeId, u32>> = OnceLock::new();
/// Highest degree that the search window offers.
pub(in crate::game) const DEGREES: u8 = 17;

/// Without the table no item has a category and none can be put up for sale.
/// Everything else on the server works.
pub(crate) fn load(media: &Pk2<impl Read + std::io::Seek>) {
    match read(media) {
        Ok(categories) => {
            let _ = CATEGORIES.set(categories);
        },
        Err(error) => tracing::warn!(%error, "No consignment categories. No item can be put up for consignment"),
    }
}

pub(super) fn read(media: &Pk2<impl Read + std::io::Seek>) -> Result<HashMap<TypeId, u32>, FileError> {
    let mut data = Vec::new();
    media
        .open_file("/server_dep/silkroad/textdata/fmntidgroupmapdata.txt")
        .map_err(FileError::from)?
        .read_to_end(&mut data)?;
    let units: Vec<_> = data.chunks_exact(2).map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]])).collect();
    Ok(parse(&String::from_utf16_lossy(&units)))
}

/// Rows of service, category and the four type numbers.
pub(super) fn parse(text: &str) -> HashMap<TypeId, u32> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let mut fields = line.trim_end().split('\t');
            if fields.next()? != "1" {
                return None;
            }
            let category = fields.next()?.parse().ok()?;
            let mut part = || fields.next()?.parse::<u8>().ok();
            Some((TypeId(part()?, part()?, part()?, part()?), category))
        })
        .collect()
}

#[cfg(test)]
pub(in crate::game) fn load_for_test() {
    CATEGORIES.get_or_init(|| parse("1\t42\t3\t3\t1\t1"));
}

pub(in crate::game) fn category(item: &RefItemData) -> Option<u32> {
    CATEGORIES.get()?.get(&item.common.type_id).copied()
}

/// Zero for items without a degree. A search by degree still shows those.
pub(in crate::game) fn degree(item: &RefItemData) -> u8 {
    if item.combat.item_class == 0 { 0 } else { item.combat.degree() }
}
