//! 7427: an attack pet becomes a fellow pet, or one fellow pet gives its level
//! to another. Local choice: both always succeed and cost only the item. Also
//! the skill points that a pet kept for its master.
use super::super::commands::{Effect, Owner, OwnerItem, Store};
use super::super::pet::Pet;
use super::super::world::Companions;
use super::super::item_in_bag;
use super::*;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::player::Player;
use crate::game::exchange::Exchanges;
use crate::persistence::Progress;
use crate::world::WorldData;
use silkroad_game_base::{InventoryChange, Item};
use silkroad_protocol::fellow::FellowGrowthAction;
use silkroad_protocol::mounts::CompanionRequest;

pub(super) fn no_evolution(reason: u16) -> FellowGrowthResponse {
    FellowGrowthResponse::Evolution { result: EvolutionResult::Failed { reason } }
}

pub(super) fn no_transfer(reason: u16) -> FellowGrowthResponse {
    FellowGrowthResponse::Transfer { result: TransferResult::Failed { reason } }
}

type Plan = (Vec<InventoryChange>, Pet, Act);

/// A pet that rests in its scroll, alive.
fn resting<'a>(
    owner: &'a OwnerItem, player: Entity, raw: u8, companions: &Companions,
) -> Result<(MainInventorySlot, Item, &'a Pet), u16> {
    let (slot, scroll) = item_in_bag(&owner.inventory, raw).ok_or(WRONG_STATE)?;
    let keeper = owner.keeper.as_deref().ok_or(WRONG_STATE)?;
    let pet = keeper.of_scroll(&scroll).ok().flatten().ok_or(WRONG_STATE)?;
    let out = companions.active(player, pet.kind) == Some(pet.id) || keeper.resume.contains(&pet.id);
    if out || pet.is_dead() { Err(WRONG_STATE) } else { Ok((slot, scroll, pet)) }
}

fn without_one(owner: &OwnerItem, raw: u8, kind: TypeId) -> Result<(Item, crate::comp::inventory::PlayerInventory), u16> {
    let (slot, item) = item_in_bag(&owner.inventory, raw).ok_or(WRONG_STATE)?;
    if item.reference.common.type_id != kind || !item.reference.common.service {
        return Err(WRONG_STATE);
    }
    let mut bag = owner.inventory.merchant_preview();
    bag.take_from_slot(slot, 1).map_err(|_| WRONG_STATE)?;
    Ok((item, bag))
}

fn evolve(owner: &OwnerItem, player: Entity, companions: &Companions, slots: (u8, u8), choice: u8) -> Result<Plan, u16> {
    let (item_slot, scroll_slot) = slots;
    let (potion, mut bag) = without_one(owner, item_slot, TypeId(3, 3, 16, 5))?;
    let (cell, scroll, old) = resting(owner, player, scroll_slot, companions)?;
    if old.kind != Kind::Attack {
        return Err(NO_GROWTH_PET);
    }
    let name = potion.reference.processing.as_deref().filter(|_| choice < 3).map(|names| &names[usize::from(choice)]);
    // Item 41199 writes one of its names with two underscores.
    let reference = name.and_then(|name| WorldData::items().find_code(&name.replace("__", "_"))).ok_or(WRONG_STATE)?;
    let model = reference.linked_skill.as_deref().and_then(|code| WorldData::characters().find_code(code));
    let model = model.filter(|model| Kind::of_scroll(reference) == Some(Kind::Fellow)
        && Kind::of_model(model) == Some(Kind::Fellow) && model.common.service && reference.common.service);
    let model = model.ok_or(WRONG_STATE)?;
    if old.bag.items().next().is_some() || old.level() > owner.level.current_level() {
        return Err(WRONG_STATE);
    }
    let keeper = owner.keeper.as_deref().ok_or(WRONG_STATE)?;
    let mut pet = Pet::new(keeper.fresh_id(), reference.common.ref_id, Kind::Fellow, model, i64::MAX);
    pet.name.clone_from(&old.name);
    if let Some(fellow) = &mut pet.fellow {
        fellow.level = old.level();
    }
    pet.hp = pet.full_hp();
    gear::outfit(&mut pet, reference);
    if pet.bag.size() == 0 {
        return Err(WRONG_STATE);
    }
    let new = Item { reference, variance: Some(pet.id), magic: [0; 11], ..scroll };
    bag.put_item_at(cell, new).map_err(|_| WRONG_STATE)?;
    Ok((bag.take_final_slots(), pet, Act::Evolve { retired: old.id, item_slot, scroll_slot: cell }))
}

fn transfer(owner: &OwnerItem, player: Entity, companions: &Companions, slots: [u8; 3]) -> Result<Plan, u16> {
    let [item_slot, from, to] = slots;
    let (_, mut bag) = without_one(owner, item_slot, TypeId(3, 3, 16, 4))?;
    let (source_slot, _, source) = resting(owner, player, from, companions)?;
    let (target_slot, _, target) = resting(owner, player, to, companions)?;
    let (mut source, mut target) = (source.clone(), target.clone());
    let (Some(giver), Some(taker)) = (&mut source.fellow, &mut target.fellow) else { return Err(NO_FELLOW) };
    if source.id == target.id || giver.level <= taker.level {
        return Err(LEVEL_NOT_HIGHER);
    }
    taker.level = std::mem::replace(&mut giver.level, 1);
    for pet in [&mut source, &mut target] {
        pet.experience = 0;
        pet.hp = pet.full_hp();
    }
    let act = Act::Transfer { source: Box::new(source), item_slot, source_slot, target_slot };
    Ok((bag.take_final_slots(), target, act))
}

pub(super) fn grow_or_move(
    settings: Res<GameConfig>,
    mut requests: MessageReader<PlayerInputEvent<FellowGrowthRequest>>,
    mut owners: Query<Owner>,
    exchanges: Res<Exchanges>,
    companions: Res<Companions>,
    mut store: Store,
) {
    for event in requests.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        if !settings.systems.fellow_local_rates {
            owner.client.send(match event.input.action {
                FellowGrowthAction::Evolve { .. } => no_evolution(WRONG_STATE),
                FellowGrowthAction::TransferLevel { .. } => no_transfer(WRONG_STATE),
            });
            continue;
        }
        let ready = owner.may_change(exchanges.busy(event.player));
        let (result, refused): (_, fn(u16) -> FellowGrowthResponse) = match event.input.action {
            FellowGrowthAction::Evolve { item_slot, scroll_slot, choice } => {
                (evolve(&owner, event.player, &companions, (item_slot, scroll_slot), choice), no_evolution)
            },
            FellowGrowthAction::TransferLevel { item_slot, source_slot, target_slot } => {
                (transfer(&owner, event.player, &companions, [item_slot, source_slot, target_slot]), no_transfer)
            },
        };
        match result.and_then(|plan| if ready { Ok(plan) } else { Err(WRONG_STATE) }) {
            Ok((bag, pet, act)) => store.submit(event.player, &mut owner, bag, pet, Effect::Fellow(act)),
            Err(reason) => owner.client.send(refused(reason)),
        }
    }
}

/// Whether a request is about the stored skill points and not about a fight.
pub(super) fn is_recall(skill: &RefSkillData) -> bool {
    skills::condition(skill).is_some_and(|rule| rule.attribute == "spgt")
}

/// While the points are on their way, saves only add what the master gains, and
/// nothing else may spend them. `commands::settle` ends that.
pub(super) fn recall(
    mut requests: MessageReader<PlayerInputEvent<CompanionRequest>>,
    mut players: ParamSet<(Query<Owner>, Query<(&Player, Option<Progress>, Option<&MasteryKnowledge>)>)>,
    exchanges: Res<Exchanges>,
    companions: Res<Companions>,
    mut store: Store,
    mut commands: Commands,
) {
    for event in requests.read() {
        let Some((skill, _)) = event.input.skill() else { continue };
        let Some(active) = skills::shown_fellow(&companions, event.player, event.input.vehicle) else { continue };
        let mut owners = players.p0();
        let Ok(owner) = owners.get_mut(event.player) else { continue };
        let pet = owner.keeper.as_deref().and_then(|keeper| keeper.get(active.pet));
        let Some(pet) = pet.filter(|pet| skills::known(pet, skill).is_some_and(|(_, skill)| is_recall(skill))) else { continue };
        let mut pet = pet.clone();
        let gained = pet.fellow.as_mut().map_or(0, |fellow| std::mem::take(&mut fellow.stored_sp));
        let points = owner.points.as_ref().and_then(|points| points.current().checked_add(gained));
        let points = points.filter(|&points| gained > 0 && points <= i32::MAX as u32 && !owner.points_held);
        let points = points.filter(|_| owner.may_change(exchanges.busy(event.player))).ok_or(CANNOT_CONTROL);
        // The pet leaves and comes back for the new number, so nobody may sit on it.
        let points = match points.and_then(|points| if active.fellow.ridden { Err(RIDDEN) } else { Ok(points) }) {
            Ok(points) => points,
            Err(reason) => {
                owner.client.send(battle::refusal(COMPANION_SKILL, event.input.vehicle, reason));
                continue;
            },
        };
        if let Ok((player, progress, masteries)) = players.p1().get(event.player) {
            store.flush_progress(player, progress, masteries);
        }
        let mut owners = players.p0();
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        if let Some(held) = owner.points.as_deref().map(ProgressHold::new) {
            commands.entity(event.player).try_insert(held);
        }
        store.submit(event.player, &mut owner, vec![], pet, Effect::Fellow(Act::Recall { gained, points }));
    }
}
