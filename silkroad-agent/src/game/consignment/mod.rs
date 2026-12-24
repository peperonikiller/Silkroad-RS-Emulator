//! Consignment market. A listing leaves the bag and lives in the database
//! until the seller collects the item or the gold. See
//! docs/systems/consignment.md.
pub(crate) mod catalog;
mod store;
#[cfg(test)]
mod tests;
mod world;

use crate::config::GameConfig;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::consignment::*;
use skrillax_packet::Packet;
use skrillax_stream::stream::DynamicPacket;

/// The registration window has ten rows.
const LISTING_LIMIT: usize = 10;
/// Local choice.
const PRICE_LIMIT: u64 = 10_000_000_000;
/// Local choice. The client only knows that listings end.
const SELLING_SECONDS: i64 = 7 * 24 * 60 * 60;
/// The defaults that the cluster configuration names for its two fees.
const DEPOSIT_PERCENT: u64 = 1;
const FEE_PERCENT: u64 = 3;

/// One message type keeps the order in which a client sent its requests.
#[derive(Clone, Debug)]
pub(crate) enum Command {
    Details(ConsignmentDetails),
    Close,
    Register(ConsignmentRegister),
    Cancel(ConsignmentCancel),
    Buy(ConsignmentBuy),
    Settle(ConsignmentSettle),
    Search(ConsignmentSearch),
    SearchNames(ConsignmentNameSearch),
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<world::Pending>()
        .add_message::<PlayerInputEvent<Command>>()
        .add_systems(
            PreUpdate,
            (world::finish_reads, world::reconcile, world::serve)
                .chain()
                .after(super::prompts::route)
                .run_if(|config: Res<GameConfig>| config.systems.consignment),
        );
}

/// Returns the packet when it is not a consignment request.
pub(crate) fn classify(packet: DynamicPacket) -> Result<Command, DynamicPacket> {
    Ok(match packet.opcode() {
        ConsignmentDetails::ID => Command::Details(packet.into_packet()?),
        ConsignmentClose::ID => packet.into_packet::<ConsignmentClose>().map(|_| Command::Close)?,
        ConsignmentRegister::ID => Command::Register(packet.into_packet()?),
        ConsignmentCancel::ID => Command::Cancel(packet.into_packet()?),
        ConsignmentBuy::ID => Command::Buy(packet.into_packet()?),
        ConsignmentSettle::ID => Command::Settle(packet.into_packet()?),
        ConsignmentSearch::ID => Command::Search(packet.into_packet()?),
        ConsignmentNameSearch::ID => Command::SearchNames(packet.into_packet()?),
        _ => return Err(packet),
    })
}
