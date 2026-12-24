//! Recipes from the `refalchemy_mk_*` tables of Media 1.696.
//! Only recipes that an NPC teaches are kept. The others belong to recipe
//! scrolls and the fortress, which this system does not handle.
use crate::game::alchemy::stones::catalog::table;
use pk2_sync::sync::Pk2;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::{DataMap, FileError};
use silkroad_definitions::TypeId;
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::sync::OnceLock;
use std::time::Duration;

/// The client has six material slots (00EE1460).
pub(super) const MAX_SLOTS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Group {
    /// Item and the amount of it that one craft uses.
    pub items: Vec<(u32, u16)>,
    /// How many different items of this group one craft needs.
    pub needed: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Recipe {
    pub id: u32,
    pub code: String,
    /// Character level needed to learn it.
    pub level: u8,
    pub duration: Duration,
    pub groups: Vec<Group>,
    /// Item code, amount and chance. Each row is rolled on its own.
    pub results: Vec<(String, u16, f64)>,
}

impl Recipe {
    pub(super) fn slots(&self) -> usize {
        self.groups.iter().map(|group| group.needed).sum()
    }
}

#[derive(Default, Debug)]
pub(super) struct Catalog {
    pub recipes: HashMap<u32, Recipe>,
    /// Gold fee by NPC code and recipe.
    pub sellers: HashMap<(String, u32), u64>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

pub(super) fn catalog() -> Option<&'static Catalog> {
    CATALOG.get()
}

pub(crate) fn load(media: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) -> Result<(), FileError> {
    if CATALOG.get().is_none() {
        let read = |name: &str| table(media, name);
        let _ = CATALOG.set(Catalog::parse(
            &read("refalchemy_mk_recipedata.txt")?,
            &read("refalchemy_mk_materialgroup.txt")?,
            &read("refalchemy_mk_resultgroup.txt")?,
            &read("refalchemy_mk_recipeshopdata.txt")?,
            items,
        ));
    }
    Ok(())
}

fn rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines().map(|line| line.split('\t').map(str::trim).collect::<Vec<_>>())
}

impl Catalog {
    pub(super) fn parse(
        recipes: &str,
        materials: &str,
        results: &str,
        shop: &str,
        items: &DataMap<RefItemData>,
    ) -> Self {
        // Every item here stacks or is a stone. Equipment would need more than an amount.
        let usable = |code: &str| {
            items.find_code(code).filter(|item| {
                item.common.service && item.max_stack_size > 0 && matches!(item.common.type_id, TypeId(3, 3, _, _))
            })
        };
        let mut material_groups = HashMap::<&str, Option<Vec<(u32, u16)>>>::new();
        for row in rows(materials).filter(|row| row.len() >= 4 && row[0] == "1") {
            // One unusable row makes the whole group unusable.
            let entry = usable(row[2])
                .zip(row[3].parse::<u16>().ok().filter(|&n| n > 0))
                .filter(|(item, amount)| *amount <= item.max_stack_size)
                .map(|(item, amount)| (item.common.ref_id, amount));
            let group = material_groups.entry(row[1]).or_insert_with(|| Some(Vec::new()));
            match (group.as_mut(), entry) {
                (Some(list), Some(entry)) => list.push(entry),
                _ => *group = None,
            }
        }
        let mut result_groups = HashMap::<&str, Option<Vec<(String, u16, f64)>>>::new();
        for row in rows(results).filter(|row| row.len() >= 5 && row[0] == "1") {
            let entry = usable(row[2])
                .and(row[3].parse::<u16>().ok().filter(|&n| n > 0))
                .zip(row[4].parse::<f64>().ok().filter(|chance| (0.0..=1.0).contains(chance)))
                .map(|(amount, chance)| (row[2].to_owned(), amount, chance));
            let group = result_groups.entry(row[1]).or_insert_with(|| Some(Vec::new()));
            match (group.as_mut(), entry) {
                (Some(list), Some(entry)) => list.push(entry),
                _ => *group = None,
            }
        }
        let mut sellers = HashMap::new();
        for row in rows(shop).filter(|row| row.len() >= 6) {
            if let (Ok(recipe), Ok(fee)) = (row[1].parse::<u32>(), row[5].parse::<u64>()) {
                sellers.insert((row[0].to_owned(), recipe), fee);
            }
        }
        let mut catalog = Self::default();
        for row in rows(recipes).filter(|row| row.len() >= 23 && row[0] == "1") {
            let Some(recipe) = parse_recipe(&row, &material_groups, &result_groups) else { continue };
            if sellers.keys().any(|(_, sold)| *sold == recipe.id) {
                catalog.recipes.insert(recipe.id, recipe);
            }
        }
        sellers.retain(|(_, recipe), _| catalog.recipes.contains_key(recipe));
        catalog.sellers = sellers;
        catalog
    }

    pub(super) fn teaches(&self, npc: &str) -> bool {
        self.sellers.keys().any(|(code, _)| code == npc)
    }
}

/// Columns: 1 ID, 2 code, 9 level, 12 way to learn (1 is by NPC), 13 cooldown,
/// 14 seconds, 15 to 20 three pairs of group and number, 21 results, 22 kind.
fn parse_recipe(
    row: &[&str],
    materials: &HashMap<&str, Option<Vec<(u32, u16)>>>,
    results: &HashMap<&str, Option<Vec<(String, u16, f64)>>>,
) -> Option<Recipe> {
    // Kind 2 picks one row of its group. No NPC teaches such a recipe.
    if row[12] != "1" || row[13] != "0" || !matches!(row[22], "1" | "3") {
        return None;
    }
    let mut groups = Vec::new();
    for pair in [15, 17, 19] {
        if row[pair] == "xxx" {
            continue;
        }
        let items = materials.get(row[pair])?.clone()?;
        let needed = row[pair + 1].parse::<usize>().ok().filter(|&n| n > 0 && n <= items.len())?;
        // An item in two groups could count for either of them.
        if groups.iter().flat_map(|group: &Group| &group.items).any(|(id, _)| items.iter().any(|(other, _)| id == other)) {
            return None;
        }
        groups.push(Group { items, needed });
    }
    let recipe = Recipe {
        id: row[1].parse().ok().filter(|&id| id > 0 && id <= i32::MAX as u32)?,
        code: row[2].to_owned(),
        level: row[9].parse().ok()?,
        duration: Duration::from_secs(row[14].parse().ok()?),
        groups,
        results: results.get(row[21])?.clone().filter(|list| !list.is_empty())?,
    };
    (1..=MAX_SLOTS).contains(&recipe.slots()).then_some(recipe)
}
