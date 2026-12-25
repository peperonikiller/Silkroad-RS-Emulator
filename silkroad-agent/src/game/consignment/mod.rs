//! Consignment market. A listing leaves the bag and lives in the database
//! until the seller collects the item or the gold. See
//! docs/systems/consignment.md.
pub(crate) mod catalog;
mod store;
#[cfg(test)]
mod tests;
mod world;

use crate::comp::{npc::NPC, GameEntity};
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
/// What the client shows before a sale. The same at every price.
const RATES: ConsignmentRates = ConsignmentRates { deposit: [DEPOSIT_PERCENT as u32; 6], fee: [FEE_PERCENT as u32; 6] };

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

fn enabled(config: Res<GameConfig>) -> bool {
    config.systems.consignment
}

/// The menu entry that opens the market window. While the market is off, the
/// NPC does not get the bit, so the entry is hidden and its option is refused.
fn advertise(mut npcs: Query<(&GameEntity, &mut NPC), Added<NPC>>) {
    for (entity, mut npc) in &mut npcs {
        if entity.ref_id == world::MARKET_NPC {
            npc.option_mask |= 1 << NPC_MENU_BIT_MARKET;
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(PreUpdate, advertise.run_if(enabled));
    app.init_resource::<world::Pending>()
        .add_message::<PlayerInputEvent<Command>>()
        .add_systems(
            PreUpdate,
            (world::finish_reads, world::reconcile, world::serve)
                .chain()
                .after(super::prompts::route)
                .run_if(enabled),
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
