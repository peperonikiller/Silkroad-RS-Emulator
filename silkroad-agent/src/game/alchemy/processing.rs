//! Server-side material processing. Only inventory slots cross the wire.
//! Each by-product and tablet pairs the amounts in Media columns 118/120/122/124
//! with item references in the following columns. Column 127 names the tablet
//! result. Reject unavailable results, even when a similar unbound stone exists.
//!
//! texthelp_100 and textuisystem_6400 describe the Rondo families and results.
//! The classic yields, costs, bonus roll and advanced result group contents are
//! local balance choices. Media does not define the server's salvage drop tables.
use crate::world::WorldData;
use rand::{Rng, RngExt};
use silkroad_data::itemdata::RefItemData;
use silkroad_data::{DataEntry, DataMap};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, ItemTypeData, MainInventorySlot};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum ProcessError {
    Invalid,
    Full,
}
use ProcessError::{Full, Invalid};

type Input = (MainInventorySlot, Item);
type Catalog = &'static DataMap<RefItemData>;
const CLASSIC_BONUS_STONE_PERCENT: u8 = 10;

/// Return every destination slot, including partially filled existing stacks.
/// The caller owns the transaction for this staged inventory.
pub(super) fn process(inventory: &mut Inventory, slots: &[u8]) -> Result<Vec<u8>, ProcessError> {
    process_with(inventory, slots, WorldData::items(), &mut rand::rng())
}

fn process_with(
    inventory: &mut Inventory,
    slots: &[u8],
    catalog: Catalog,
    rng: &mut impl Rng,
) -> Result<Vec<u8>, ProcessError> {
    // At most nine by-products and the Rondo. Never resolve invalid slots to
    // bag slot zero, or allow the same input to pay for two ingredients.
    if !(2..=10).contains(&slots.len()) {
        return Err(Invalid);
    }
    let mut inputs = Vec::with_capacity(slots.len());
    for (i, raw) in slots.iter().copied().enumerate() {
        let slot = inventory.slot_from_raw(raw).map_err(|_| Invalid)?;
        if !matches!(slot, MainInventorySlot::Bag(_)) || slots[..i].contains(&raw) {
            return Err(Invalid);
        }
        let item = *inventory.get_item_at(slot).ok_or(Invalid)?;
        if !item.reference.common.service || !(1..=item.reference.max_stack_size).contains(&item.stack_size()) {
            return Err(Invalid);
        }
        match (item.reference.common.type_id, item.type_data) {
            (TypeId(3, 3, 11, 3..=6), ItemTypeData::Consumable { .. })
            | (TypeId(3, 1, 1..=6 | 9..=12, _), ItemTypeData::Equipment { .. }) => {},
            _ => return Err(Invalid),
        }
        inputs.push((slot, item));
    }

    let main = inputs
        .iter()
        .position(|(_, item)| matches!(item.reference.common.type_id, TypeId(3, 3, 11, 3 | 6)))
        .ok_or(Invalid)?;
    let (slot, item) = inputs.remove(main);
    let mut staged = inventory.preview();
    let mut rewards = Vec::new();
    let cost = match item.reference.common.type_id {
        TypeId(3, 3, 11, 3) => {
            fuse(&mut staged, item, &inputs, catalog, &mut rewards, rng)?;
            1
        },
        TypeId(3, 3, 11, 6) => match item.reference.code() {
            "ITEM_ETC_ARCHEMY_RONDO_01" | "ITEM_ETC_ARCHEMY_LEVEL_RONDO_01" => {
                u16::try_from(dissolve(&mut staged, &inputs, catalog, &mut rewards)?).map_err(|_| Invalid)?
            },
            "ITEM_ETC_ARCHEMY_RONDO_02" | "ITEM_ETC_ARCHEMY_LEVEL_RONDO_02" | "ITEM_ETC_ARCHEMY_RONDO_04" => {
                let &[(gear_slot, gear)] = inputs.as_slice() else {
                    return Err(Invalid);
                };
                let high = item.reference.code() == "ITEM_ETC_ARCHEMY_RONDO_04";
                let cost = dismantle(gear, high, catalog, &mut rewards, rng)?;
                staged.remove_from_slot(gear_slot).ok_or(Invalid)?;
                cost
            },
            _ => return Err(Invalid),
        },
        _ => return Err(Invalid),
    };
    spend(&mut staged, (slot, item), cost)?;
    finish(inventory, staged, slots, rewards)
}

// The official window counts Rondos across the bag but sends only targets.
// Record every charged stack for show_changes, including slots reused by rewards.
pub(super) fn automatic_rondo(
    inventory: &mut Inventory,
    inputs: &mut Vec<Input>,
    catalog: Catalog,
) -> Result<Vec<u8>, ProcessError> {
    let mut staged = inventory.preview();
    let mut rewards = Vec::new();
    let (mut cost, codes) = match inputs.as_slice() {
        &[(slot, gear)] if matches!(gear.type_data, ItemTypeData::Equipment { .. }) => {
            let cost = dismantle(gear, false, catalog, &mut rewards, &mut rand::rng())?;
            staged.remove_from_slot(slot).ok_or(Invalid)?;
            (u32::from(cost), ["ITEM_ETC_ARCHEMY_RONDO_02", "ITEM_ETC_ARCHEMY_LEVEL_RONDO_02"])
        },
        materials if (1..=8).contains(&materials.len()) => (
            dissolve(&mut staged, materials, catalog, &mut rewards)?,
            ["ITEM_ETC_ARCHEMY_RONDO_01", "ITEM_ETC_ARCHEMY_LEVEL_RONDO_01"],
        ),
        _ => return Err(Invalid),
    };
    for raw in 0..inventory.size() as u8 {
        let Ok(slot @ MainInventorySlot::Bag(_)) = inventory.slot_from_raw(raw) else { continue };
        let Some(&item) = inventory.get_item_at(slot) else { continue };
        if item.reference.common.type_id != TypeId(3, 3, 11, 6)
            || !codes.contains(&item.reference.code())
            || !item.reference.common.service
            || !matches!(item.type_data, ItemTypeData::Consumable { .. })
            || !(1..=item.reference.max_stack_size).contains(&item.stack_size())
        {
            continue;
        }
        let charge = cost.min(u32::from(item.stack_size())) as u16;
        spend(&mut staged, (slot, item), charge)?;
        inputs.push((slot, item));
        cost -= u32::from(charge);
        if cost == 0 {
            let slots: Vec<u8> = inputs.iter().map(|(slot, _)| (*slot).into()).collect();
            return finish(inventory, staged, &slots, rewards);
        }
    }
    Err(Invalid)
}

fn finish(
    inventory: &mut Inventory,
    mut staged: Inventory,
    slots: &[u8],
    rewards: Vec<(Item, u32)>,
) -> Result<Vec<u8>, ProcessError> {
    // Disjoint keeps a reference to each selected bag slot until the result
    // animation ends. Reusing it immediately shows the element quantity on
    // the old material icon and counts it towards another Void Rondo charge.
    let materials = slots
        .iter()
        .filter_map(|&raw| inventory.slot_from_raw(raw).ok())
        .filter(|&slot| inventory.get_item_at(slot).is_some_and(|i| i.reference.common.type_id == TypeId(3, 3, 11, 4)))
        .collect::<Vec<_>>();
    let mut outputs = Vec::new();
    for (item, quantity) in rewards {
        deposit_avoiding(&mut staged, item, quantity, &mut outputs, &materials)?;
    }
    if outputs.is_empty() {
        return Err(Invalid);
    }

    // Copy only final slot states. A full bag or a missing result reference
    // must not consume a Rondo, a tablet, or even part of a material stack.
    for raw in slots.iter().chain(outputs.iter().filter(|raw| !slots.contains(raw))) {
        let slot = staged.slot_from_raw(*raw).map_err(|_| Invalid)?;
        match staged.get_item_at(slot) {
            Some(item) => inventory.put_item_at(slot, *item).map_err(|_| Invalid)?,
            None => {
                inventory.remove_from_slot(slot);
            },
        }
    }
    Ok(outputs)
}

fn spend(inventory: &mut Inventory, (slot, item): Input, count: u16) -> Result<(), ProcessError> {
    // Inventory::take_from_slot removes a whole stack for an excessive request.
    if count == 0 || count > item.stack_size() || count > i16::MAX as u16 {
        return Err(Invalid);
    }
    inventory.take_from_slot(slot, count).map_err(|_| Invalid)?;
    Ok(())
}

pub(in crate::game) fn output(catalog: Catalog, code: &str) -> Result<Item, ProcessError> {
    let reference = catalog
        .find_code(code)
        .filter(|r| r.common.service && r.max_stack_size > 0)
        .ok_or(Invalid)?;
    Ok(Item {
        reference,
        type_data: ItemTypeData::Consumable { amount: 1 },
        variance: None,
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    })
}

fn ingredient_count(value: isize) -> Result<u16, ProcessError> {
    u16::try_from(value).ok().filter(|&n| n > 0).ok_or(Invalid)
}

// Local policy for generated stones. Packed Param2 and Param3 supply the
// possible percentages. The selection weights are not published by Media.
pub(in crate::game) fn set_assimilation(item: &mut Item, rng: &mut impl Rng) {
    if !matches!(item.reference.common.type_id, TypeId(3, 3, 11, 1 | 2)) {
        return;
    }
    let candidates = item.reference.params[1..=2]
        .iter()
        .flat_map(|&p| (p as u32).to_be_bytes())
        .filter(|v| (1..=100).contains(v))
        .collect::<Vec<_>>();
    if !candidates.is_empty() {
        item.variance = Some(u64::from(candidates[rng.random_range(0..candidates.len())]));
    }
}

fn fuse(
    staged: &mut Inventory,
    tablet: Item,
    ingredients: &[Input],
    catalog: Catalog,
    rewards: &mut Vec<(Item, u32)>,
    rng: &mut impl Rng,
) -> Result<(), ProcessError> {
    if ingredients.len() != 4 {
        return Err(Invalid);
    }
    let formula = tablet.reference.processing.as_ref().ok_or(Invalid)?;
    let mut used = [false; 4];
    for &(slot, element) in ingredients {
        if element.reference.common.type_id != TypeId(3, 3, 11, 5) {
            return Err(Invalid);
        }
        let index = formula[..4]
            .iter()
            .position(|s| s == element.reference.code())
            .ok_or(Invalid)?;
        if std::mem::replace(&mut used[index], true) {
            return Err(Invalid);
        }
        spend(
            staged,
            (slot, element),
            ingredient_count(tablet.reference.params[index])?,
        )?;
    }
    let mut product = output(catalog, &formula[4])?;
    // Normal and token magic/attribute/protection stones, speed potions and
    // the Nasrun upgrade recipe all have the same 4-ingredient layout.
    if !matches!(
        product.reference.common.type_id,
        TypeId(3, 3, 11, 1 | 2 | 7) | TypeId(3, 3, 13 | 10, 1)
    ) {
        return Err(Invalid);
    }
    set_assimilation(&mut product, rng);
    rewards.push((product, 1));
    Ok(())
}

// Disjoint quotes the price tier per unit, then multiplies by the stack
// quantity. Several high-level stacks can require more than 65,535 Rondos.
fn void_rondos(price: u64, units: u16) -> Result<u32, ProcessError> {
    let per_unit = u32::try_from(1 + price / 1_000).map_err(|_| Invalid)?;
    per_unit.checked_mul(u32::from(units)).ok_or(Invalid)
}

fn dissolve(
    staged: &mut Inventory,
    materials: &[Input],
    catalog: Catalog,
    rewards: &mut Vec<(Item, u32)>,
) -> Result<u32, ProcessError> {
    let mut total = 0u32;
    for &(slot, material) in materials {
        if material.reference.common.type_id != TypeId(3, 3, 11, 4) {
            return Err(Invalid);
        }
        let formula = material.reference.processing.as_ref().ok_or(Invalid)?;
        let units = material.stack_size();
        total = total.checked_add(void_rondos(material.reference.price, units)?).ok_or(Invalid)?;
        for (code, amount) in formula.iter().zip(material.reference.params) {
            let element = output(catalog, code)?;
            if element.reference.common.type_id != TypeId(3, 3, 11, 5) {
                return Err(Invalid);
            }
            rewards.push((element, u32::from(units) * u32::from(ingredient_count(amount)?)));
        }
        staged.remove_from_slot(slot).ok_or(Invalid)?;
    }
    Ok(total)
}

// Classic Dismantle quotes one Destroyer Rondo plus one per full 20,000 gold
// of base price, independent of degree and the NPC resale value.
fn destroyer_rondos(price: u64) -> Result<u16, ProcessError> {
    u16::try_from(1 + price / 20_000).map_err(|_| Invalid)
}

fn dismantle(
    gear: Item,
    high: bool,
    catalog: Catalog,
    rewards: &mut Vec<(Item, u32)>,
    rng: &mut impl Rng,
) -> Result<u16, ProcessError> {
    let reference = gear.reference;
    let degree = reference.combat.degree();
    let accessory = matches!(reference.common.type_id, TypeId(3, 1, 5 | 12, _));
    if !matches!(gear.type_data, ItemTypeData::Equipment { .. })
        || !reference.standard_exchange_flags
        || reference.combat.item_class == 0
        || !(reference.code().starts_with("ITEM_CH_") || reference.code().starts_with("ITEM_EU_"))
        || reference.code().contains("_HONOR")
        || (!accessory && !gear.repairable())
        || (degree >= 12) != high
    {
        return Err(Invalid);
    }
    if high {
        // The 18 enabled refequip_resolve rows cover degrees 12..=17 and
        // grades 1..=3. Their fourth column follows degree - 12 + tier.
        // Interpret it as the Rondo cost. The referenced group contents are
        // absent, so grant one piece of that tier and one element per Rondo.
        if degree > 17 || !reference.code().ends_with("_RARE") {
            return Err(Invalid);
        }
        let grade = (reference.combat.item_class - 1) % 3;
        let quality = ["MAGIC", "RARE", "LEGEND"][usize::from(grade)];
        let cost = u16::from(degree - 11 + grade);
        for (code, amount) in [
            (format!("ITEM_MK_HIGH_ACM_PIECE_{quality}"), 1),
            ("ITEM_MK_HIGH_ACM_RUIN_ELEMENT".into(), u32::from(cost)),
        ] {
            let material = output(catalog, &code)?;
            if material.reference.common.type_id != TypeId(3, 3, 11, 12) {
                return Err(Invalid);
            }
            rewards.push((material, amount));
        }
        return Ok(cost);
    }

    let cost = destroyer_rondos(reference.price)?;
    // Degree still controls element yields and the bonus stone pool.
    // Exclude event, token, and protection stone families.
    for kind in ["EARTH", "WATER", "FIRE", "WIND"] {
        let code = format!("ITEM_ETC_ARCHEMY_ELEMENT_{kind}_{degree:02}");
        let element = output(catalog, &code)?;
        if element.reference.common.type_id != TypeId(3, 3, 11, 5) {
            return Err(Invalid);
        }
        rewards.push((element, u32::from(degree)));
    }
    if rng.random_range(0..100) < CLASSIC_BONUS_STONE_PERCENT {
        let candidates = catalog
            .iter()
            .filter(|r| {
                r.common.service
                    && r.params[0] == isize::from(degree)
                    && matches!(r.common.type_id, TypeId(3, 3, 11, 1 | 2))
                    && (r.code().starts_with("ITEM_ETC_ARCHEMY_MAGICSTONE_")
                        || r.code().starts_with("ITEM_ETC_ARCHEMY_ATTRSTONE_"))
            })
            .collect::<Vec<_>>();
        if !candidates.is_empty() {
            let mut stone = output(catalog, candidates[rng.random_range(0..candidates.len())].code())?;
            set_assimilation(&mut stone, rng);
            rewards.push((stone, 1));
        }
    }
    Ok(cost)
}

pub(in crate::game) fn deposit(staged: &mut Inventory, product: Item, amount: u32, slots: &mut Vec<u8>) -> Result<(), ProcessError> {
    deposit_avoiding(staged, product, amount, slots, &[])
}

fn output_slot(bag: &Inventory, materials: &[MainInventorySlot]) -> Option<MainInventorySlot> {
    let first = bag.empty_slot()?;
    if !materials.contains(&first) {
        return Some(first);
    }
    // A tight bag can still use the cells freed by this recipe.
    (first.as_raw() + 1..bag.size() as u8)
        .filter_map(|raw| bag.slot_from_raw(raw).ok())
        .find(|slot| !materials.contains(slot) && bag.get_item_at(*slot).is_none())
        .or(Some(first))
}

fn deposit_avoiding(
    staged: &mut Inventory,
    product: Item,
    mut amount: u32,
    slots: &mut Vec<u8>,
    materials: &[MainInventorySlot],
) -> Result<(), ProcessError> {
    // A stack of by-products can yield more than a single max-sized stack.
    // Fill every matching bag stack before using an empty slot.
    let max = product.reference.max_stack_size;
    let mut partials = staged
        .items()
        .filter_map(|(slot, item)| {
            (matches!(slot, MainInventorySlot::Bag(_))
                && item.same_stack_kind(&product)
                && item.stack_size() < max
                && matches!(item.type_data, ItemTypeData::Consumable { .. }))
            .then_some((slot, item.stack_size()))
        })
        .collect::<Vec<_>>();
    partials.sort_by_key(|(slot, _)| slot.as_raw());
    let mut partials = partials.into_iter();
    while amount > 0 {
        let (slot, count) = match partials.next() {
            Some(pair) => pair,
            None => (output_slot(staged, materials).ok_or(Full)?, 0),
        };
        let added = amount.min(u32::from(max - count)) as u16;
        let item = Item {
            type_data: ItemTypeData::Consumable { amount: count + added },
            ..product
        };
        staged.set_item(slot, item).map_err(|_| Invalid)?;
        if !slots.contains(&slot.as_raw()) {
            slots.push(slot.as_raw());
        }
        amount -= u32::from(added);
    }
    Ok(())
}

#[cfg(test)]
#[path = "processing/tests.rs"]
mod tests;
