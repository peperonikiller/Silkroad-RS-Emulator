//! The sides of the job robbery. Everyone in an outfit takes part all the time:
//! hunters, who also carry the trade since both jobs are one, against thieves.
//! `hostile_action_allowed` decides about each attack. Transports are in
//! companions/raid.rs.
use super::Dress;
use crate::comp::player::Player;
use crate::game::companions::PetKeeper;
use crate::game::contest::{ContestKind, Contests, Side};
use crate::game::quest::QuestJournal;
use bevy::prelude::*;
use silkroad_protocol::world::JobType;

/// NPC_TRADE_SHOP_STOLEN.
pub(crate) const BUYER_OF_STOLEN_GOODS: u32 = 42_914;

/// There is one robbery for the whole world, and it never ends.
const EVERYWHERE: u64 = 0;

/// An outfit that is taken off ends the fight in the same frame.
///
/// The client says of the Safe Mode of a job quest: "cannot be attacked". Goods
/// on the way stay worth a robbery. That exception is a local choice, so that
/// no quest protects a transport for free.
pub(crate) fn take_sides(
    mut players: Query<(Dress, &mut Contests, Option<&QuestJournal>, Option<&PetKeeper>), With<Player>>,
) {
    for (dress, mut contests, quests, pets) in &mut players {
        let safe = quests.is_some_and(QuestJournal::safe_mode) && !pets.is_some_and(PetKeeper::has_goods);
        let side = dress.side().filter(|side| *side != JobType::None && !safe).map(|side| side as u64);
        if contests.side(ContestKind::Job, EVERYWHERE) == side {
            continue;
        }
        match side {
            Some(side) => contests.join(Side { kind: ContestKind::Job, id: EVERYWHERE, side }),
            None => contests.leave(ContestKind::Job, EVERYWHERE),
        }
    }
}
