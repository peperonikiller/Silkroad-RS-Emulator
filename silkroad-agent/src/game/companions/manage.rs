//! Dismissing, naming and setting up a pet.
use super::commands::{Effect, Owner, Store};
use super::pet::Kind;
use super::world::Companions;
use super::*;

/// Local choice: the client shows longer names, but nothing needs them.
const LONGEST_NAME: usize = 12;

pub(super) fn valid_name(name: &str) -> bool {
    (1..=LONGEST_NAME).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub(super) fn pet_requests(
    mut dismissals: MessageReader<PlayerInputEvent<DismissPet>>,
    mut releases: MessageReader<PlayerInputEvent<PetReleaseRequest>>,
    #[cfg(feature = "riding-horses")] rides: Res<crate::game::mounts::Rides>,
    fights: crate::game::logout::Fights,
    mut names: MessageReader<PlayerInputEvent<PetRenameRequest>>,
    mut settings: MessageReader<PlayerInputEvent<PetSettingsRequest>>,
    mut owners: Query<Owner>,
    mut companions: ResMut<Companions>,
    mut store: Store,
) {
    // The client sends one request for transports and one for all other pets.
    let dismissals = dismissals.read().map(|event| (event.player, event.input.unique_id, false));
    let releases = releases.read().map(|event| (event.player, event.input.pet, true));
    for (player, uid, transport) in dismissals.chain(releases) {
        // The riding system answers for its horses.
        #[cfg(feature = "riding-horses")]
        if transport && rides.has_vehicle(player, uid) && !rides.on_transport(player) {
            continue;
        }
        let Ok(mut owner) = owners.get_mut(player) else { continue };
        let pet = companions
            .shown_to_owner(player, uid)
            .and_then(|id| owner.keeper.as_ref()?.get(id))
            .filter(|pet| (pet.kind == Kind::Transport) == transport);
        #[cfg(feature = "riding-horses")]
        let mounted = rides.mounted(player);
        #[cfg(not(feature = "riding-horses"))]
        let mounted = false;
        // A dismissed Bugle has no inventory. The registered pouch stays at risk on the owner.
        let leave_bugle = !mounted && owner.side() == Some(silkroad_protocol::world::JobType::Thief)
            && owner.keeper.as_ref().is_some_and(|k| k.has_bugle_cart() && !k.stores_cargo());
        let error = if pet.is_none() {
            Some(INVALID_ITEM)
        } else if owner.keeper.as_ref().is_none_or(|keeper| keeper.locked || (transport && keeper.target_trade && !leave_bugle))
            || (transport && owner.inventory.busy()) || companions.pinned(player, uid) {
            Some(BUSY)
        } else if owner.health.is_dead() {
            Some(DISMISS_WHILE_DEAD)
        } else if fights.recent(player) {
            Some(DISMISS_IN_FIGHT)
        } else {
            None
        };
        if let Some(reason) = error {
            if transport {
                owner.client.send(PetReleaseResponse::Failure { reason });
            } else {
                owner.client.send(DismissPetResult::Failure { reason });
            }
            continue;
        }
        if transport {
            if let Some(mut cart) = pet.filter(|p| p.bag.items().next().is_some()).cloned() {
                let place = companions.position(player, uid).expect("shown transport");
                let spoils = super::raid::unload(&mut cart, &place, &owner);
                store.submit(player, &mut owner, vec![], cart, Effect::Raid { spoils, rewards: vec![], manual: true });
                continue;
            }
            owner.client.send(PetReleaseResponse::Success);
        } else {
            owner.client.send(DismissPetResult::Success);
            let id = companions.shown_to_owner(player, uid);
            if let Some(pet) = id.and_then(|id| owner.keeper.as_deref_mut()?.get_mut(id)) {
                if let Some(fellow) = &mut pet.fellow {
                    fellow.rested_at = unix_now() + super::fellow::REST;
                    store.save_pet(owner.player, pet);
                }
            }
        }
        companions.dismiss(player, uid);
    }
    for event in names.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let shown = companions.shown_to_owner(event.player, event.input.pet);
        let pet = owner.keeper.as_deref_mut().filter(|keeper| !keeper.locked);
        let pet = pet.zip(shown).and_then(|(keeper, id)| keeper.get_mut(id));
        let Some(pet) = pet.filter(|pet| pet.kind != Kind::Transport).filter(|_| valid_name(&event.input.name)) else {
            let reason = if valid_name(&event.input.name) { INVALID_ITEM } else { NAME_NOT_ALLOWED };
            owner.client.send(PetRenameResponse::Failure { reason });
            continue;
        };
        if pet.name != event.input.name {
            pet.name = event.input.name.clone();
            store.save_pet(owner.player, pet);
        }
        owner.client.send(PetRenameResponse::Success);
        owner.client.send(CompanionUpdate {
            companion: event.input.pet,
            change: CompanionChange::Renamed(event.input.name.clone()),
        });
    }
    for event in settings.read() {
        let Ok(mut owner) = owners.get_mut(event.player) else { continue };
        let PetSettingsRequest { pet: uid, kind, settings } = event.input;
        let shown = companions.shown_to_owner(event.player, uid);
        let pet = owner.keeper.as_deref_mut().filter(|keeper| !keeper.locked);
        let pet = pet.zip(shown).and_then(|(keeper, id)| keeper.get_mut(id));
        let Some(pet) = pet.filter(|pet| matches!((pet.kind, kind), (Kind::Pickup, PICKUP_SETTINGS) | (Kind::Attack | Kind::Fellow, COMMAND_SETTINGS))) else {
            owner.client.send(PetSettingsResponse::Failure { reason: INVALID_ITEM });
            continue;
        };
        if pet.settings != settings {
            pet.settings = settings;
            store.save_pet(owner.player, pet);
        }
        owner.client.send(PetSettingsResponse::Success { pet: uid, kind, settings });
    }
}
