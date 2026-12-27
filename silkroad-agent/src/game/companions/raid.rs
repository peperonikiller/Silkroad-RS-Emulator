//! Transports in the job robbery. A shown transport gets an entity that can be
//! hit. When it is destroyed, its goods fall to the ground, and only the original
//! purchaser or a Thief can recover them. Goods are always in exactly one stored
//! bag or in one drop, and a drop appears only after its bag was stored empty.
//! See docs/systems/jobs.md.
use super::cargo::TRADE_RANGE;
use super::commands::{Effect, Owner, OwnerItem, Store};
use super::pet::{Kind, Pet};
use super::world::{apart, Companions};
use super::*;
use crate::agent::state::AgentStateQueue;
use crate::comp::damage::DamageReceiver;
use crate::comp::drop::Drop;
use crate::comp::exp::Leveled;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{GameEntity, Health};
use crate::game::drop::SpawnDrop;
use crate::game::exchange::Exchanges;
use crate::world::monster_data::is_town;
use silkroad_game_base::{GlobalPosition, Vector2Ext};
use silkroad_protocol::inventory::{InventoryOperationError as Error, InventoryOperationResult};
use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarsUpdate};
use std::collections::HashSet;
use std::time::Duration;

/// Local choice: nobody can save the goods by sending the transport away in a
/// fight.
const PINNED: Duration = Duration::from_secs(20);
/// After a write that was rolled back.
const RETRY: Duration = Duration::from_secs(2);
/// Local choice: how far the goods scatter.
const SCATTER: f32 = 40.0;

pub(super) struct Raid {
    /// Only transports use these three. An attack pet has its health in `Pet`.
    pub hp: u32,
    full_hp: u32,
    level: u8,
    /// Until this time the transport cannot be sent away.
    pub pinned: Option<Duration>,
    retry: Option<Duration>,
    /// The health that its body had last.
    seen: u32,
    killer: Option<Entity>,
}

impl Raid {
    pub fn new(pet: &Pet) -> Self {
        let full_hp = pet.full_hp();
        Self { hp: full_hp, full_hp, level: pet.model.level, pinned: None, retry: None, seen: 0, killer: None }
    }

    /// The kit is paid. The transport was hurt meanwhile, so the gain counts
    /// from its present health. A wreck stays one.
    pub fn mend(&mut self, gain: u32) {
        if self.hp > 0 {
            self.hp = self.hp.saturating_add(gain).min(self.full_hp);
        }
    }
}

/// The body of a transport. It only takes hits: `Active` stays the owner of
/// everything else, and `show::replicate` alone tells clients about it.
#[derive(Component)]
pub(crate) struct Cart {
    pub owner: Entity,
    /// The transport or its owner is in a town or in a copy of a map, where
    /// nobody robs.
    pub in_town: bool,
}

/// A player who picked up trade goods, until the next frame.
#[derive(Component)]
pub(crate) struct GoodsWanted(pub Entity);

type Body<'a> = (Entity, &'a GameEntity, &'a mut Cart, &'a mut Position, &'a mut Health, &'a mut ActiveStatusEffects);

/// Give every shown transport a body and read what hit it.
pub(super) fn carts(
    mut companions: ResMut<Companions>,
    mut bodies: Query<Body>,
    mut deaths: MessageReader<crate::event::EntityDeath>,
    owners: Query<&Position, (With<Player>, Without<Cart>)>,
    clients: Query<&Client>,
    time: Res<Time>,
    mut commands: Commands,
) {
    // Read the lethal hit before the cart body despawns. Keep it across storage retries.
    for death in deaths.read() {
        let Ok((_, object, cart, _, hp, _)) = bodies.get(death.died.0) else { continue };
        if *object != death.died.1 || cart.in_town || !hp.is_dead() { continue; }
        if let Some(active) = companions.get_mut(cart.owner, Kind::Transport) {
            if active.object == *object && active.raid.hp > 0 {
                active.raid.killer = death.killer.map(|source| source.0);
            }
        }
    }
    let mut alive = HashSet::new();
    for (entity, object, mut cart, mut position, mut health, mut status) in &mut bodies {
        let active = companions.get_mut(cart.owner, Kind::Transport);
        let active = active.filter(|active| active.object == *object && !active.hidden && !active.ending && active.raid.hp > 0);
        let Some(active) = active else {
            commands.entity(entity).despawn();
            continue;
        };
        // Hits arrive in `Health`, kits in `Raid`. A hit that brings it down wins.
        let hit = active.raid.seen.saturating_sub(health.current_health);
        if hit > 0 {
            active.raid.hp = if health.current_health == 0 { 0 } else { active.raid.hp.saturating_sub(hit) };
            active.raid.pinned = Some(time.elapsed() + PINNED);
        }
        if active.raid.hp != active.raid.seen {
            let source = if hit > 0 { EntityBarUpdateSource::Damage } else { EntityBarUpdateSource::Potion };
            (active.raid.seen, health.current_health) = (active.raid.hp, active.raid.hp);
            let bar = EntityBarsUpdate::hp(object.unique_id, source, active.raid.hp);
            for client in active.viewers.iter().filter_map(|&viewer| clients.get(viewer).ok()) {
                client.send(bar.clone());
            }
        }
        if active.raid.hp == 0 {
            if active.pet == super::summons::CALLED && matches!(object.ref_id, 35752..=35754) {
                commands.entity(cart.owner).try_insert(crate::game::jobs::sack::Wreck(*position));
            }
            commands.entity(entity).despawn();
            continue;
        }
        *position = active.position;
        cart.in_town = in_town(&active.position, owners.get(cart.owner).ok());
        // No poison, stun or fear: nobody could see it on a transport.
        *status.bypass_change_detection() = ActiveStatusEffects::default();
        alive.insert(cart.owner);
    }
    for (&(owner, _), active) in companions.of_kind(Kind::Transport) {
        active.raid.pinned = active.raid.pinned.filter(|&until| time.elapsed() < until);
        if alive.contains(&owner) || active.hidden || active.ending || active.raid.hp == 0 || active.viewers.is_empty() {
            continue;
        }
        active.raid.seen = active.raid.hp;
        let health = Health { current_health: active.raid.hp, max_health: active.raid.full_hp, change: None };
        commands.spawn((
            Cart { owner, in_town: in_town(&active.position, owners.get(owner).ok()) },
            active.object,
            active.position,
            health,
            Leveled::new(active.raid.level, active.raid.level),
            AgentStateQueue::default(),
            DamageReceiver::default(),
            ActiveStatusEffects::default(),
        ));
    }
}

pub(crate) fn scattered(place: &Position) -> Position {
    let spot = place.location().0.random_in_radius(SCATTER).with_height(place.position().y);
    place.beside(GlobalPosition(spot), place.rotation())
}

pub(crate) fn in_town(cart: &Position, owner: Option<&Position>) -> bool {
    let town = |position: &Position| position.copy_number() != 0 || is_town(position.location().region());
    town(cart) || owner.is_none_or(town)
}

pub(super) fn cargo_drop(mut item: Item, place: &Position, trader: &str, carrier: u32) -> SpawnDrop {
    // Pre-tracking stacks have no purchaser. Attribute these once, at first loss.
    if item.variance.unwrap_or_default() == 0 {
        item.variance = Some(u64::from(carrier));
    }
    SpawnDrop {
        fallback_y: place.position().y,
        trader: Some(trader.to_owned()),
        ..SpawnDrop::new(item, &scattered(place), None)
    }
}

/// Stage the empty bag and the corresponding drops together. Only settlement
/// publishes them, so neither a failed write nor a repeated request pays twice.
pub(super) fn unload(pet: &mut Pet, place: &Position, owner: &OwnerItem) -> Vec<SpawnDrop> {
    let goods: Vec<_> = pet.bag.items().map(|(slot, item)| (slot, *item)).collect();
    goods.into_iter().map(|(slot, item)| {
        pet.bag.set(slot, None);
        cargo_drop(item, place, owner.shown_name(), owner.player.character.id)
    }).collect()
}

/// A destroyed transport loses everything it carries, and leaves. Its scroll stays.
pub(super) fn fall(mut companions: ResMut<Companions>, mut owners: Query<Owner>, mut store: Store, time: Res<Time>, settings: Res<GameConfig>) {
    for (&(entity, _), active) in companions.of_kind(Kind::Transport) {
        if active.raid.hp > 0 || active.ending || active.raid.retry.is_some_and(|retry| time.elapsed() < retry) {
            continue;
        }
        let Ok(owner) = owners.get_mut(entity) else { continue };
        // Another change of these goods is on its way, such as a sale.
        if owner.inventory.busy() {
            continue;
        }
        let Some(keeper) = owner.keeper.as_ref().filter(|keeper| !keeper.locked) else { continue };
        let Some(mut pet) = keeper.get(active.pet).cloned() else { continue };
        let spoils = unload(&mut pet, &active.position, &owner);
        if spoils.is_empty() {
            active.ending = true;
            continue;
        }
        active.raid.retry = Some(time.elapsed() + RETRY);
        let killer = active.raid.killer.filter(|_| settings.systems.jobs && settings.systems.job_progress);
        store.submit_raid(&mut owners, entity, killer, pet, spoils);
    }
}

/// Load goods from the ground into the transport of whoever picked them up.
pub(super) fn haul(
    wanted: Query<(Entity, &GoodsWanted)>,
    companions: Res<Companions>,
    exchanges: Res<Exchanges>,
    mut owners: Query<Owner>,
    mut ground: Query<(&mut Drop, &Position)>,
    mut store: Store,
    mut commands: Commands,
) {
    for (player, &GoodsWanted(target)) in &wanted {
        commands.entity(player).remove::<GoodsWanted>();
        let Ok(mut owner) = owners.get_mut(player) else { continue };
        let result = load(player, target, &owner, &companions, &exchanges, &mut ground);
        match result {
            Ok((pet, stacks)) => {
                store.submit(player, &mut owner, vec![], pet, Effect::Haul { drop: Some(target), stacks });
            },
            Err(error) => owner.client.send(InventoryOperationResult::Failure(error)),
        }
    }
}

/// Claims the drop if everything fits.
fn load(
    player: Entity,
    target: Entity,
    owner: &OwnerItem,
    companions: &Companions,
    exchanges: &Exchanges,
    ground: &mut Query<(&mut Drop, &Position)>,
) -> Result<(Pet, Vec<(u8, Item)>), Error> {
    if !owner.may_change(exchanges.busy(player)) {
        return Err(Error::Busy);
    }
    let side = owner.side().ok_or(Error::NoTransport)?;
    let (id, place) = companions.usable_transport(player).ok_or(Error::NoTransport)?;
    if owner.keeper.as_ref().is_some_and(|keeper| keeper.target_trade) {
        return Err(Error::Busy);
    }
    let (mut drop, position) = ground.get_mut(target).map_err(|_| Error::CannotBePicked)?;
    if drop.claimed || !is_trade_goods(drop.item.reference) {
        return Err(Error::CannotBePicked);
    }
    use silkroad_protocol::world::JobType;
    if !(side == JobType::Thief
        || (side == JobType::Hunter && drop.item.variance == Some(u64::from(owner.player.character.id))))
    {
        return Err(Error::CannotBePicked);
    }
    if apart(&place, position) > TRADE_RANGE {
        return Err(Error::TransportTooFar);
    }
    let mut pet = owner.keeper.as_ref().and_then(|keeper| keeper.get(id)).cloned().ok_or(Error::NoTransport)?;
    let stacks = pet.bag.add(drop.item).ok_or(Error::CompanionBagFull)?;
    drop.claimed = true;
    Ok((pet, stacks))
}

/// The answer to a claimed drop is known. It goes back to the ground only if
/// the database certainly did not store it.
pub(super) fn release(drop: Option<Entity>, keep: bool, ground: &mut Query<&mut Drop>, commands: &mut Commands) {
    let Some(entity) = drop else { return };
    let Ok(mut drop) = ground.get_mut(entity) else { return };
    if keep {
        drop.claimed = false;
    } else {
        commands.entity(entity).despawn();
    }
}
