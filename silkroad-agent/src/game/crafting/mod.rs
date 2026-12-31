//! Learning recipes at an NPC (7534) or from a scroll (704C) and crafting with
//! them (7538).
//! One craft is one checkout transaction: the materials leave the bag together
//! with the result or the failure. See docs/systems/crafting.md.
use crate::agent::state::PerformingSkill;
use crate::comp::exp::Leveled;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::player::{PendingReturnScroll, Player};
use crate::comp::pos::Position;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::ext::DbPool;
use crate::game::alchemy::processing::{deposit, output, ProcessError};
use crate::game::chest::build_item_content_data;
use crate::game::companions::is_used_scroll;
use crate::game::inventory::checkout::{self, Draft, Progress, Receipt};
use crate::game::recovery::Recovery;
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use catalog::{catalog, Learned, Recipe, RECIPE_SCROLL};
use rand::{Rng, RngExt};
use silkroad_data::itemdata::RefItemData;
use silkroad_data::{DataEntry, DataMap};
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, ItemTypeData, MainInventorySlot, SpawningState};
use silkroad_protocol::character::FinishLoading;
use silkroad_protocol::crafting::{
    codes, CraftReply, CraftRequest, CraftResult, KnownRecipe, KnownRecipes as RecipeList, LearnRecipeReply,
    LearnRecipeRequest, SlotAmount, NPC_MENU_BIT_RECIPES,
};
use silkroad_protocol::inventory::{InventoryOperationResult, ItemUseRequest, ItemUseResponse};
use silkroad_protocol::world::NpcTalkRequest;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

pub(crate) mod catalog;
mod scroll;
pub(crate) use scroll::claims_item_use;
#[cfg(test)]
mod tests;

pub(super) fn install(app: &mut App) {
    let enabled = |settings: Res<GameConfig>| settings.systems.crafting;
    app.add_message::<PlayerInputEvent<LearnRecipeRequest>>()
        .add_message::<PlayerInputEvent<CraftRequest>>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_systems(
            Update,
            (advertise, load_recipes, learn, scroll::study, craft_requests, advance)
                .chain()
                .after(checkout::finish)
                .run_if(enabled),
        )
        .add_systems(PostUpdate, announce.after(super::join::load_finished).run_if(enabled));
}

/// Present once the stored recipes of the player are known.
#[derive(Component, Default)]
pub(crate) struct KnownRecipes {
    ids: BTreeSet<u32>,
    /// Unix seconds at which a recipe can be used again.
    ready_at: BTreeMap<u32, i64>,
    announced: bool,
    /// The job whose recipes were announced.
    job: i16,
}

impl KnownRecipes {
    pub(in crate::game) fn learn(&mut self, recipe: u32) {
        self.ids.insert(recipe);
    }

    /// The client starts its countdown when the list names the recipe again.
    pub(in crate::game) fn rest(&mut self, recipe: u32, ready_at: i64) {
        self.ready_at.insert(recipe, ready_at);
        self.announced = false;
    }

    fn knows(&self, recipe: &Recipe, job: i16) -> bool {
        match recipe.learned {
            Learned::Taught => self.ids.contains(&recipe.id),
            Learned::AnyJob => matches!(job, 1 | 2),
            Learned::Job(needed) => needed == job,
        }
    }

    fn seconds_left(&self, recipe: u32, now: i64) -> u32 {
        self.ready_at.get(&recipe).map_or(0, |&at| at.saturating_sub(now).clamp(0, u32::MAX.into()) as u32)
    }
}

fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Component)]
struct LoadingRecipes(Option<Receiver<Result<Vec<(i32, i64)>, sqlx::Error>>>);

/// A running series. Materials stay in the bag until the moment of the roll.
#[derive(Component)]
pub(in crate::game) struct Crafting {
    recipe: &'static Recipe,
    items: &'static DataMap<RefItemData>,
    slots: Vec<u8>,
    left: u8,
    next_at: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::game) enum Reply {
    Learned { recipe: u32, code: String },
    /// The item word of the request goes back with its flags.
    Studied { slot: u8, type_id: [u8; 4], recipe: u32, code: String },
    Crafted { success: bool, spent: Vec<SlotAmount> },
}

impl Reply {
    pub(in crate::game) fn send(self, client: &Client) {
        match self {
            Self::Learned { recipe, code } => client.send(LearnRecipeReply::Success { recipe, code }),
            // The client takes the scroll away, and learns the recipe only from the second reply.
            Self::Studied { slot, type_id, recipe, code } => {
                client.send(ItemUseResponse::Success {
                    slot,
                    remaining_amount: 0,
                    type_id,
                });
                client.send(LearnRecipeReply::Success { recipe, code });
            },
            // Results reach the bag through B034, because the client can only
            // raise the amount of an item that it already shows.
            Self::Crafted { success, spent } => client.send(CraftReply::Accepted(CraftResult::Finished {
                success: success.into(),
                gained: Vec::new(),
                spent,
            })),
        }
    }

    pub(in crate::game) fn reject(&self, client: &Client) {
        match self {
            Self::Learned { .. } => client.send(LearnRecipeReply::Failure { error: codes::FAILED }),
            Self::Studied { .. } => client.send(ItemUseResponse::Failure { error_code: scroll::BUSY }),
            Self::Crafted { .. } => client.send(CraftReply::Failure { error: codes::FAILED }),
        }
    }
}

/// Show "Learn recipe" in the menu of the NPCs that teach one.
fn advertise(mut npcs: Query<(&GameEntity, &mut NPC), Added<NPC>>) {
    let Some(catalog) = catalog() else { return };
    for (entity, mut npc) in &mut npcs {
        let teaches = WorldData::characters().find_id(entity.ref_id).is_some_and(|data| catalog.teaches(data.code()));
        if teaches {
            npc.option_mask |= 1 << NPC_MENU_BIT_RECIPES;
        }
    }
}

fn load_recipes(
    mut waiting: Query<(Entity, &Player, Option<&mut LoadingRecipes>), (With<Client>, Without<KnownRecipes>)>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    mut cmd: Commands,
) {
    for (entity, player, loading) in &mut waiting {
        let Some(mut loading) = loading else {
            let (pool, character) = ((**pool).clone(), player.character.id as i32);
            let result = writes.enqueue(&tasks, player.user.id, async move {
                sqlx::query_as("SELECT recipe_id, ready_at FROM character_recipes WHERE character_id = $1")
                    .bind(character)
                    .fetch_all(&pool)
                    .await
            });
            cmd.entity(entity).try_insert(LoadingRecipes(Some(result)));
            continue;
        };
        let Some(result) = loading.0.as_mut().map(Receiver::try_recv) else { continue };
        match result {
            Err(TryRecvError::Empty) => {},
            Ok(Ok(rows)) => {
                let known = KnownRecipes {
                    ids: rows.iter().map(|&(id, _)| id as u32).collect(),
                    ready_at: rows.into_iter().map(|(id, at)| (id as u32, at)).collect(),
                    ..default()
                };
                cmd.entity(entity).try_remove::<LoadingRecipes>().try_insert(known);
            },
            // Without the list every request is refused until the next login.
            failed => {
                tracing::warn!(character = player.character.id, ?failed, "Failed to load recipes");
                loading.0 = None;
            },
        }
    }
}

/// The client drops the list while it has no recipe window, so it is sent after
/// each loading screen and again when an NPC opens that window.
fn announce(
    loaded: MessageReader<PlayerInputEvent<FinishLoading>>,
    talks: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    players: Query<(&Client, &Player, &mut KnownRecipes)>,
) {
    announce_from(catalog(), loaded, talks, players);
}

fn announce_from(
    catalog: Option<&catalog::Catalog>,
    mut loaded: MessageReader<PlayerInputEvent<FinishLoading>>,
    mut talks: MessageReader<PlayerInputEvent<NpcTalkRequest>>,
    mut players: Query<(&Client, &Player, &mut KnownRecipes)>,
) {
    let again = loaded.read().map(|event| event.player).chain(
        talks.read().filter(|event| event.input.option == NPC_MENU_BIT_RECIPES).map(|event| event.player),
    );
    for entity in again {
        if let Ok((_, _, mut known)) = players.get_mut(entity) {
            known.announced = false;
        }
    }
    let Some(catalog) = catalog else { return };
    for (client, player, mut known) in &mut players {
        // A new job brings its recipes. The client cannot forget those of the old one.
        if known.announced && known.job == player.user.job || player.character.state != SpawningState::Finished {
            continue;
        }
        known.announced = true;
        known.job = player.user.job;
        // Saved IDs can outlive a catalog change. Apply the same eligibility
        // check as crafting, without removing saved lessons or cooldowns.
        let ids: BTreeSet<_> = catalog
            .recipes
            .values()
            .filter(|recipe| known.knows(recipe, known.job))
            .map(|recipe| recipe.id)
            .collect();
        let now = unix_now();
        // The count is one byte. All tables together have 172 recipes.
        let recipes: Vec<_> = ids
            .into_iter()
            .take(255)
            .map(|recipe| KnownRecipe { recipe, cooldown: known.seconds_left(recipe, now) })
            .collect();
        if !recipes.is_empty() {
            client.send(RecipeList { recipes });
        }
    }
}

pub(in crate::game) type Occupied = (Has<PendingReturnScroll>, Has<PerformingSkill>, Has<Recovery>);

pub(in crate::game) fn free(player: &Player, health: &Health, (returning, casting, travelling): (bool, bool, bool)) -> bool {
    player.character.state == SpawningState::Finished && !health.is_dead() && !returning && !casting && !travelling
}

type Npcs<'w, 's> = Query<'w, 's, (&'static GameEntity, &'static Position, &'static NPC)>;

/// The NPC of a lesson when it teaches at all and is close enough. It is not the
/// target any more: the recipe window hides the dialogue (008913B0), and the
/// client then sends 704B.
fn teacher<'a>(
    id: u32,
    position: &Position,
    lookup: &EntityLookup,
    npcs: &'a Npcs,
) -> Option<&'a GameEntity> {
    lookup
        .get_entity_for_id(id)
        .and_then(|npc| npcs.get(npc).ok())
        .filter(|(_, place, npc)| {
            npc.option_mask & (1 << NPC_MENU_BIT_RECIPES) != 0 && place.gap_to(position) < MAX_TARGET_DISTANCE
        })
        .map(|(entity, ..)| entity)
}

fn learn(
    mut requests: MessageReader<PlayerInputEvent<LearnRecipeRequest>>,
    mut players: Query<(
        &Client,
        &Player,
        &Position,
        &mut PlayerInventory,
        &GoldPouch,
        &Leveled,
        &Health,
        Option<&KnownRecipes>,
        Occupied,
    )>,
    npcs: Npcs,
    lookup: Res<EntityLookup>,
    mut store: checkout::Store,
) {
    for event in requests.read() {
        let Ok((client, player, position, mut bag, gold, level, health, known, occupied)) =
            players.get_mut(event.player)
        else {
            continue;
        };
        let request = &event.input;
        let npc = teacher(request.npc, position, &lookup, &npcs)
            .and_then(|entity| WorldData::characters().find_id(entity.ref_id));
        let planned = match (npc, known, catalog()) {
            (Some(npc), Some(known), Some(catalog)) if free(player, health, occupied) && !bag.busy() => {
                plan_lesson(catalog, npc.code(), request, known, level.current_level(), gold.amount())
            },
            _ => Err(codes::CONDITION_NOT_MET),
        };
        match planned {
            Ok(fee) => {
                let mut draft = Draft::new(&bag, *gold);
                draft.gold.spend(fee);
                draft.progress = Some(Progress::Recipe { recipe: request.recipe });
                let reply = Reply::Learned { recipe: request.recipe, code: request.code.clone() };
                store.submit(event.player, player, &mut bag, draft, Receipt::Crafting(reply), client);
            },
            Err(error) => client.send(LearnRecipeReply::Failure { error }),
        }
    }
}

/// The fee for this lesson, or why it is refused.
fn plan_lesson(
    catalog: &catalog::Catalog,
    npc: &str,
    request: &LearnRecipeRequest,
    known: &KnownRecipes,
    level: u8,
    gold: u64,
) -> Result<u64, u16> {
    let recipe =
        catalog.recipes.get(&request.recipe).filter(|r| r.code == request.code).ok_or(codes::NO_SUCH_RECIPE)?;
    let &fee = catalog.sellers.get(&(npc.to_owned(), recipe.id)).ok_or(codes::NO_SUCH_RECIPE)?;
    if known.ids.contains(&recipe.id) {
        return Err(codes::ALREADY_LEARNED);
    }
    if level < recipe.level {
        return Err(codes::LEVEL_TOO_LOW);
    }
    if gold < fee {
        return Err(codes::NOT_ENOUGH_GOLD);
    }
    Ok(fee)
}

fn craft_requests(
    mut requests: MessageReader<PlayerInputEvent<CraftRequest>>,
    players: Query<(&Client, &Player, &PlayerInventory, &Health, Option<&KnownRecipes>, Has<Crafting>, Occupied)>,
    time: Res<Time>,
    mut cmd: Commands,
) {
    let mut started = Vec::new();
    for event in requests.read() {
        let entity = event.player;
        let Ok((client, player, bag, health, known, running, occupied)) = players.get(entity) else { continue };
        match &event.input {
            // This cannot take back a craft that is already being stored.
            CraftRequest::Cancel => {
                cmd.entity(entity).try_remove::<Crafting>();
                client.send(CraftReply::Accepted(CraftResult::Cancelled));
            },
            // The client allows one series at a time.
            CraftRequest::Make { .. } if running || started.contains(&entity) => {},
            CraftRequest::Make { recipe, code, slots, count } => {
                let recipe = catalog().and_then(|c| c.recipes.get(recipe)).filter(|r| r.code == *code);
                let checked = match (recipe, known) {
                    (None, _) => Err(codes::NO_SUCH_RECIPE),
                    (Some(recipe), Some(known)) if known.knows(recipe, player.user.job) => {
                        if *count == 0 || known.seconds_left(recipe.id, unix_now()) > 0 || bag.promised() || !free(player, health, occupied) {
                            Err(codes::CONDITION_NOT_MET)
                        } else {
                            materials(bag, recipe, slots).map(|_| recipe)
                        }
                    },
                    _ => Err(codes::CONDITION_NOT_MET),
                };
                match checked {
                    Ok(recipe) => {
                        started.push(entity);
                        cmd.entity(entity).try_insert(Crafting {
                            recipe,
                            items: WorldData::items(),
                            slots: slots.clone(),
                            // The first craft of a series would block the second one.
                            left: if recipe.cooldown.is_zero() { *count } else { 1 },
                            next_at: time.elapsed() + recipe.duration,
                        });
                    },
                    Err(error) => client.send(CraftReply::Failure { error }),
                }
            },
        }
    }
}

fn advance(
    mut players: Query<(
        Entity,
        &Client,
        &Player,
        &mut PlayerInventory,
        &GoldPouch,
        &Health,
        &mut Crafting,
        Occupied,
    )>,
    time: Res<Time>,
    mut store: checkout::Store,
    mut cmd: Commands,
) {
    for (entity, client, player, mut bag, gold, health, mut work, occupied) in &mut players {
        if bag.promised() || !free(player, health, occupied) {
            cmd.entity(entity).try_remove::<Crafting>();
            client.send(CraftReply::Accepted(CraftResult::Cancelled));
            continue;
        }
        // The previous craft or another bag change is still being stored.
        if time.elapsed() < work.next_at || bag.busy() {
            continue;
        }
        let mut draft = Draft::new(&bag, *gold);
        match craft(&mut draft, work.recipe, &work.slots, work.items, &mut rand::rng()) {
            Ok(reply) => {
                work.left -= 1;
                work.next_at = time.elapsed() + work.recipe.duration;
                store.submit(entity, player, &mut bag, draft, Receipt::Crafting(reply), client);
                if work.left == 0 || !bag.busy() {
                    cmd.entity(entity).try_remove::<Crafting>();
                }
            },
            Err(error) => {
                cmd.entity(entity).try_remove::<Crafting>();
                client.send(CraftReply::Failure { error });
            },
        }
    }
}

/// The slots and the amount that one craft takes from each. Every slot of the
/// recipe is filled once (00EE07E0, 00EE1020).
fn materials(bag: &Inventory, recipe: &Recipe, slots: &[u8]) -> Result<Vec<(MainInventorySlot, u16)>, u16> {
    const WRONG: u16 = codes::CONDITION_NOT_MET;
    if slots.len() != recipe.slots.len() {
        return Err(WRONG);
    }
    let mut filled = vec![false; recipe.slots.len()];
    let mut costs = Vec::with_capacity(slots.len());
    for &raw in slots {
        let slot = bag.slot_from_raw(raw).map_err(|_| WRONG)?;
        if !matches!(slot, MainInventorySlot::Bag(_)) {
            return Err(WRONG);
        }
        let item = bag.get_item_at(slot).filter(|item| !is_used_scroll(item)).ok_or(WRONG)?;
        let id = item.reference.common.ref_id;
        let (index, amount) = recipe
            .slots
            .iter()
            .enumerate()
            .find_map(|(index, choice)| Some((index, choice.iter().find(|(wanted, _)| *wanted == id)?.1)))
            .ok_or(WRONG)?;
        if std::mem::replace(&mut filled[index], true) || item.stack_size() < amount {
            return Err(WRONG);
        }
        costs.push((slot, amount));
    }
    Ok(costs)
}

/// Put a result in the bag. Equipment is new and has the lowest stats, like
/// equipment from a merchant.
pub(in crate::game) fn place(
    bag: &mut Inventory,
    items: &'static DataMap<RefItemData>,
    code: &str,
    amount: u16,
    touched: &mut Vec<u8>,
) -> Result<(), ProcessError> {
    let mut item = output(items, code)?;
    if !matches!(item.reference.common.type_id, TypeId(3, 1 | 4, ..)) {
        return deposit(bag, item, amount.into(), touched);
    }
    item.type_data = ItemTypeData::Equipment { upgrade_level: 0, durability: None };
    item.variance = Some(0);
    let slot = bag.empty_slot().ok_or(ProcessError::Full)?;
    bag.set_item(slot, item).map_err(|_| ProcessError::Invalid)?;
    touched.push(slot.as_raw());
    Ok(())
}

/// One result by weight. A row without weight never comes.
fn pick<'a>(results: &'a [(String, u16, f64)], rng: &mut impl Rng) -> Option<&'a (String, u16, f64)> {
    let mut left = rng.random::<f64>() * results.iter().map(|row| row.2).sum::<f64>();
    let hit = results.iter().find(|row| {
        left -= row.2;
        left < 0.0
    });
    // Rounding can leave a rest behind the last one.
    hit.or_else(|| results.iter().rfind(|row| row.2 > 0.0))
}

/// Placement stages an item without recording a write. Persist it after any
/// debit, including when it replaces the last material, and show it.
pub(in crate::game) fn show_gain(draft: &mut Draft, raw: u8) -> Option<()> {
    let slot = draft.inventory.slot_from_raw(raw).ok()?;
    let item = *draft.inventory.get_item_at(slot)?;
    draft.inventory.put_item_at(slot, item).ok()?;
    draft.debits.push(InventoryOperationResult::success_gain_item(raw, build_item_content_data(&item)));
    Some(())
}

fn craft(
    draft: &mut Draft,
    recipe: &Recipe,
    slots: &[u8],
    items: &'static DataMap<RefItemData>,
    rng: &mut impl Rng,
) -> Result<Reply, u16> {
    let costs = materials(&draft.inventory, recipe, slots)?;
    for &(slot, amount) in &costs {
        draft.inventory.take_from_slot(slot, amount).map_err(|_| codes::FAILED)?;
    }
    let refuse = |error| if error == ProcessError::Full { codes::BAG_FULL } else { codes::FAILED };
    let put = |bag: &mut Inventory, code: &str, amount: u16, touched: &mut Vec<u8>| {
        place(bag, items, code, amount, touched).map_err(refuse)
    };
    // Check the space for the best outcome first, so that a full bag stops the
    // craft before the roll and never says anything about its result.
    let mut best = draft.inventory.preview();
    for (code, amount, _) in recipe.results.iter().filter(|row| !recipe.one_of || row.2 > 0.0) {
        put(&mut best, code, *amount, &mut Vec::new())?;
        if recipe.one_of {
            best = draft.inventory.preview();
        }
    }
    let mut touched = Vec::new();
    if recipe.one_of {
        let (code, amount, _) = pick(&recipe.results, rng).ok_or(codes::FAILED)?;
        put(&mut draft.inventory, code, *amount, &mut touched)?;
    } else {
        for (code, amount, chance) in &recipe.results {
            if rng.random::<f64>() < *chance {
                put(&mut draft.inventory, code, *amount, &mut touched)?;
            }
        }
    }
    if !recipe.cooldown.is_zero() {
        let ready_at = unix_now() + recipe.cooldown.as_secs() as i64;
        draft.progress = Some(Progress::RecipeUsed { recipe: recipe.id, ready_at });
    }
    for &raw in &touched {
        // The result can take the slot of a material that was used up.
        if slots.contains(&raw) {
            draft.debits.push(InventoryOperationResult::success_remove_item(raw));
        }
        show_gain(draft, raw).ok_or(codes::FAILED)?;
    }
    let spent = costs
        .iter()
        .map(|&(slot, _)| (slot.as_raw(), draft.inventory.get_item_at(slot).map_or(0, Item::stack_size)))
        .filter(|(raw, _)| !touched.contains(raw))
        .map(|(slot, amount)| SlotAmount { slot, amount })
        .collect();
    Ok(Reply::Crafted { success: !touched.is_empty(), spent })
}
