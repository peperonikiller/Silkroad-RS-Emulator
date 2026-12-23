//! Player stalls. The goods stay in the owner's bag, which is locked for as
//! long as the stall stands. See docs/systems/stalls.md.
mod settlement;
mod state;
#[cfg(test)]
pub(super) mod tests;
mod world;

use crate::config::GameConfig;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::stall::*;
use silkroad_protocol::{
    combat::PerformAction,
    inventory::StorageOpenRequest,
    movement::{PlayerMovementRequest, StanceRequest, StopMovement},
    world::{BerserkRequest, GateTravel, NpcTalkRequest},
};
use skrillax_packet::Packet;
use skrillax_stream::stream::DynamicPacket;
use state::Stall;
use std::collections::HashMap;

/// One message type keeps the order in which a client sent its requests.
#[derive(Clone, Debug)]
pub(crate) enum Command {
    Create(StallCreate),
    Close,
    Enter(StallEnter),
    Buy(StallBuy),
    Leave,
    Update(StallUpdate),
}

/// What everybody nearby sees above the owner.
#[derive(Component, Clone)]
pub(crate) struct StallBanner(pub StallSign);

#[derive(Resource, Default)]
pub(crate) struct Stalls {
    owners: HashMap<Entity, Stall>,
    /// Visitor to owner.
    visits: HashMap<Entity, Entity>,
}

impl Stalls {
    /// Everybody else in the stall that this player owns or visits.
    pub(crate) fn others_inside(&self, player: Entity) -> Option<Vec<Entity>> {
        let owner = self.visits.get(&player).copied().unwrap_or(player);
        let stall = self.owners.get(&owner)?;
        Some(stall.audience(owner).filter(|&other| other != player).collect())
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Stalls>()
        .init_resource::<world::Pending>()
        .add_message::<PlayerInputEvent<Command>>()
        .add_systems(
            PreUpdate,
            (world::reconcile, world::serve)
                .chain()
                .after(super::prompts::route)
                .run_if(|config: Res<GameConfig>| config.systems.stalls),
        );
}

/// Returns the packet when it is not a stall request.
pub(crate) fn classify(packet: DynamicPacket) -> Result<Command, DynamicPacket> {
    Ok(match packet.opcode() {
        StallCreate::ID => Command::Create(packet.into_packet()?),
        StallClose::ID => packet.into_packet::<StallClose>().map(|_| Command::Close)?,
        StallEnter::ID => Command::Enter(packet.into_packet()?),
        StallBuy::ID => Command::Buy(packet.into_packet()?),
        StallLeave::ID => packet.into_packet::<StallLeave>().map(|_| Command::Leave)?,
        StallUpdate::ID => Command::Update(packet.into_packet()?),
        _ => return Err(packet),
    })
}

/// The owner stands still behind the goods. Requests that move, fight or open
/// another window are dropped. Item requests fail on the locked bag.
pub(crate) fn blocked_for_owner(opcode: u16) -> bool {
    #[cfg(feature = "riding-horses")]
    if matches!(
        opcode,
        silkroad_protocol::mounts::RideRequest::ID | silkroad_protocol::mounts::CompanionRequest::ID
    ) {
        return true;
    }
    matches!(
        opcode,
        PlayerMovementRequest::ID
            | StopMovement::ID
            | StanceRequest::ID
            | PerformAction::ID
            | BerserkRequest::ID
            | GateTravel::ID
            | NpcTalkRequest::ID
            | StorageOpenRequest::ID
    )
}
