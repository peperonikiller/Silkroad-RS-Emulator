use std::collections::HashSet;
use std::sync::OnceLock;

static EQUIPMENT_IDS: OnceLock<HashSet<u32>> = OnceLock::new();

pub fn initialize_equipment_ids<T: Into<HashSet<u32>>>(equipment_ids: T) {
    let _ = EQUIPMENT_IDS.set(equipment_ids.into());
}

pub fn is_equipment_id(id: u32) -> bool {
    EQUIPMENT_IDS.get().map(|set| set.contains(&id)).unwrap_or(false)
}

// Retain the original TypeID4. ObjectConsumable::AlchemyImprovement
// folds stones and ordinary materials into the same enum variant.
static STONE_IDS: OnceLock<HashSet<u32>> = OnceLock::new();

pub fn initialize_stone_ids(items: impl Iterator<Item = (u32, silkroad_definitions::type_id::TypeId)>) {
    use silkroad_definitions::type_id::TypeId;
    STONE_IDS.get_or_init(|| items.filter_map(|(id, kind)| {
        matches!(kind, TypeId(3, 3, 11, 1 | 2)).then_some(id)
    }).collect());
}

pub fn is_stone_id(id: u32) -> bool {
    STONE_IDS.get().is_some_and(|ids| ids.contains(&id))
}
