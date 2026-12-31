use super::{Companions, Kind, PetKeeper};
use crate::comp::{Health, net::Client};
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::mounts::{COMPANION_CHARM, CompanionRequest, CompanionResponse};
use silkroad_protocol::world::Emote;

/// 0087B802 checks pet kinds 3, 4 and 9. The 3091 reader at 00DD9CFF
/// singles out action 1 for those same three kinds (00754C80) and plays
/// animation D/0. Mapping the button to this animation is inferred.
pub(super) fn requests(
    mut orders: MessageReader<PlayerInputEvent<CompanionRequest>>,
    companions: Res<Companions>,
    owners: Query<(&Health, &PetKeeper)>,
    viewers: Query<&Client, Without<Recovery>>,
    #[cfg(feature = "riding-horses")] rides: Option<Res<crate::game::mounts::Rides>>,
) {
    for order in orders.read() {
        let CompanionRequest { operation, vehicle, ref payload } = order.input;
        if operation != COMPANION_CHARM {
            continue;
        }
        let owner = order.player;
        let Ok(client) = viewers.get(owner) else { continue };
        let active = companions.shown_active(owner, vehicle).filter(|active| {
            if !payload.is_empty() || active.hidden || active.farewell || active.lost
                || !matches!(active.kind, Kind::Attack | Kind::Pickup | Kind::Fellow)
            {
                return false;
            }
            #[cfg(feature = "riding-horses")]
            if rides.as_deref().is_some_and(|r| r.has_vehicle(owner, vehicle)) {
                return false;
            }
            owners.get(owner).is_ok_and(|(hp, keeper)| {
                !hp.is_dead() && keeper.get(active.pet).is_some_and(|pet| !pet.is_dead() && !pet.expired())
            })
        });
        let Some(pet) = active else {
            client.send(CompanionResponse::Failure { operation, reason: 0, vehicle, item: None });
            continue;
        };
        client.send(CompanionResponse::Success { operation, vehicle, item: None });
        for viewer in pet.viewers.iter().filter_map(|&id| viewers.get(id).ok()) {
            viewer.send(Emote { uid: vehicle, action: 1 });
        }
    }
}
