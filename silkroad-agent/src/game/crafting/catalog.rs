//! Recipes from the `refalchemy_mk_*` tables of Media 1.696.
//! Kept are the recipes that an NPC or a recipe scroll teaches, and those of the
//! trade jobs, which nobody teaches.
use crate::game::alchemy::stones::catalog::table;
use pk2_sync::sync::Pk2;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::{DataMap, FileError};
use silkroad_definitions::TypeId;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek};
use std::sync::OnceLock;
use std::time::Duration;

/// The client has six material slots (00EE1460).
pub(super) const MAX_SLOTS: usize = 6;

/// The scroll that teaches a recipe. Its first parameter names the recipe.
pub(super) const RECIPE_SCROLL: TypeId = TypeId(3, 3, 11, 11);
const ELEMENT: TypeId = TypeId(3, 3, 11, 5);

/// Who knows a recipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Learned {
    /// From an NPC or a scroll.
    Taught,
    /// With any trade job.
    AnyJob,
    /// With this job, as in `Player::user.job`.
    Job(i16),
}

/// Items that fit in one slot, and the amount of each that one craft uses.
pub(super) type Choice = Vec<(u32, u16)>;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Recipe {
    pub id: u32,
    pub code: String,
    /// Character level needed to learn it.
    pub level: u8,
    pub duration: Duration,
    /// Time until the same character can use the recipe again.
    pub cooldown: Duration,
    pub learned: Learned,
    /// One craft fills every slot with one of its items.
    pub slots: Vec<Choice>,
    /// The craft brings exactly one of the results, and the chances are weights.
    /// Otherwise each row is rolled on its own.
    pub one_of: bool,
    /// Item code, amount and chance.
    pub results: Vec<(String, u16, f64)>,
}

#[derive(Default, Debug)]
pub(super) struct Catalog {
    pub recipes: HashMap<u32, Recipe>,
    /// Gold fee by NPC code and recipe.
    pub sellers: HashMap<(String, u32), u64>,
    /// Recipe by the item ID of its scroll.
    pub scrolls: HashMap<u32, u32>,
}

/// A row of a material group: the item, its amount, and the degree of an element.
type Material = (u32, u16, Option<u8>);

static CATALOG: OnceLock<Catalog> = OnceLock::new();

pub(super) fn catalog() -> Option<&'static Catalog> {
    CATALOG.get()
}

/// Without the tables there are no recipes. Everything else on the server works.
pub(crate) fn load(media: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) {
    if CATALOG.get().is_none() {
        match read(media, items) {
            Ok(catalog) => {
                let _ = CATALOG.set(catalog);
            },
            Err(error) => tracing::warn!(%error, "No crafting tables. No recipe can be learned or used"),
        }
    }
}

fn read(media: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) -> Result<Catalog, FileError> {
    Ok(Catalog::parse(
        &table(media, "refalchemy_mk_recipedata.txt")?,
        &table(media, "refalchemy_mk_materialgroup.txt")?,
        &table(media, "refalchemy_mk_resultgroup.txt")?,
        &table(media, "refalchemy_mk_recipeshopdata.txt")?,
        items,
    ))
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
        let known = |code: &str| items.find_code(code).filter(|item| item.common.service && item.max_stack_size > 0);
        let mut material_groups = HashMap::<&str, Option<Vec<Material>>>::new();
        for row in rows(materials).filter(|row| row.len() >= 4 && row[0] == "1") {
            // One unusable row makes the whole group unusable.
            let entry = known(row[2])
                .filter(|item| matches!(item.common.type_id, TypeId(3, 3 | 4, _, _)))
                .zip(row[3].parse::<u16>().ok().filter(|&n| n > 0))
                .filter(|(item, amount)| *amount <= item.max_stack_size)
                .map(|(item, amount)| {
                    let degree = (item.common.type_id == ELEMENT).then_some(item.combat.item_class);
                    (item.common.ref_id, amount, degree)
                });
            let group = material_groups.entry(row[1]).or_insert_with(|| Some(Vec::new()));
            match (group.as_mut(), entry) {
                (Some(list), Some(entry)) => list.push(entry),
                _ => *group = None,
            }
        }
        let mut result_groups = HashMap::<&str, Option<Vec<(String, u16, f64)>>>::new();
        for row in rows(results).filter(|row| row.len() >= 5 && row[0] == "1") {
            let entry = known(row[2])
                .zip(row[3].parse::<u16>().ok().filter(|&n| n > 0))
                // Equipment does not stack.
                .filter(|(item, amount)| match item.common.type_id {
                    TypeId(3, 3, ..) => true,
                    TypeId(3, 1 | 4, ..) => *amount == 1,
                    _ => false,
                })
                .map(|(_, amount)| amount)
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
        let taught: HashMap<&str, u32> = items
            .iter()
            .filter(|item| item.common.service && item.common.type_id == RECIPE_SCROLL)
            .filter_map(|item| Some((item.linked_skill.as_deref()?, item.common.ref_id)))
            .collect();
        for row in rows(recipes).filter(|row| row.len() >= 23 && row[0] == "1") {
            let Some(recipe) = parse_recipe(&row, &material_groups, &result_groups) else { continue };
            let scroll = taught.get(recipe.code.as_str());
            if let Some(&scroll) = scroll {
                catalog.scrolls.insert(scroll, recipe.id);
            }
            if recipe.learned != Learned::Taught || scroll.is_some() || sellers.keys().any(|(_, sold)| *sold == recipe.id) {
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

/// Columns: 1 ID, 2 code, 7 category, 9 level, 12 way to learn (1 is by NPC, 3 by
/// job, 5 for the fortress), 13 cooldown and 14 duration in seconds, 15 to 20 three pairs of group and kind, 21 results, 22 kind.
fn parse_recipe(
    row: &[&str],
    materials: &HashMap<&str, Option<Vec<Material>>>,
    results: &HashMap<&str, Option<Vec<(String, u16, f64)>>>,
) -> Option<Recipe> {
    let learned = match (row[12], row[7]) {
        ("1" | "5", _) => Learned::Taught,
        // "Middle" and "Highest" cost the same as the plain recipe and bring up to
        // five times as much. When a character may use them is not in the data.
        ("3", "2") if row[2].ends_with("_2") || row[2].ends_with("_3") => return None,
        ("3", "2") => Learned::AnyJob,
        ("3", "3" | "4" | "5") => Learned::Job(1),
        ("3", "6" | "7" | "8") => Learned::Job(2),
        _ => return None,
    };
    if !matches!(row[22], "1" | "2" | "3") {
        return None;
    }
    let mut slots: Vec<Choice> = Vec::new();
    for pair in [15, 17, 19] {
        if row[pair] == "xxx" {
            continue;
        }
        let items = materials.get(row[pair])?.clone()?;
        slots.extend(slots_of(row[pair + 1], items)?);
    }
    // An item in two slots could count for either of them.
    let mut seen = HashSet::new();
    if !slots.iter().flatten().all(|(id, _)| seen.insert(*id)) {
        return None;
    }
    let recipe = Recipe {
        id: row[1].parse().ok().filter(|&id| id > 0 && id <= i32::MAX as u32)?,
        code: row[2].to_owned(),
        level: row[9].parse().ok()?,
        duration: Duration::from_secs(row[14].parse().ok()?),
        cooldown: Duration::from_secs(row[13].parse().ok()?),
        learned,
        slots,
        one_of: row[22] == "2",
        results: results.get(row[21])?.clone().filter(|list| list.iter().any(|row| row.2 > 0.0))?,
    };
    (1..=MAX_SLOTS).contains(&recipe.slots.len()).then_some(recipe)
}

/// How the client splits a group into slots (00EE3700). In kind 1 every item
/// has its own slot. In kind 2 any element of one degree fills the slot of that
/// degree, and all other items share one slot.
fn slots_of(kind: &str, items: Vec<Material>) -> Option<Vec<Choice>> {
    match kind {
        "1" => Some(items.into_iter().map(|(id, amount, _)| vec![(id, amount)]).collect()),
        "2" => {
            let mut slots = BTreeMap::<Option<u8>, Choice>::new();
            for (id, amount, degree) in items {
                slots.entry(degree).or_default().push((id, amount));
            }
            Some(slots.into_values().collect())
        },
        _ => None,
    }
}
