use crate::agent::component::Agent;
use crate::comp::pos::Position;
use crate::comp::GameEntity;
use bevy::prelude::*;
use silkroad_game_base::{Heading, LocalPosition};

#[allow(clippy::upper_case_acronyms)]
#[derive(Component)]
pub(crate) struct NPC {
    pub raw_heading: u16,
    pub menu: NpcMenu,
    pub option_mask: u64,
    pub travel: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NpcMenu {
    Special,
    Standard,
    Shop,
}

#[derive(Bundle)]
pub(crate) struct NpcBundle {
    game_entity: GameEntity,
    npc: NPC,
    agent: Agent,
    position: Position,
}

impl NpcBundle {
    pub fn new(
        unique_id: u32,
        ref_id: u32,
        position: LocalPosition,
        raw_heading: u16,
        menu: NpcMenu,
        option_mask: u64,
        agent: Agent,
    ) -> Self {
        let position = Position::new(position.to_global(), Heading::from(raw_heading));
        Self {
            game_entity: GameEntity { unique_id, ref_id },
            npc: NPC {
                raw_heading,
                menu,
                option_mask,
                travel: (menu != NpcMenu::Special).then(|| {
                    // 1.696 places Yumi in Jangan but only Kartino has a route.
                    // Share his free route. The selected NPC and range still apply.
                    if ref_id == 2046 && position.location().region().id() == 24999 {
                        return Some(34);
                    }
                    crate::world::WorldData::teleports().values()
                        .find(|gate| gate.travel_npc() == Some(ref_id))
                        .map(|gate| gate.ref_id)
                }).flatten(),
            },
            agent,
            position,
        }
    }

    /// An NPC in a copy of a map. It offers no travel into the open world.
    pub(crate) fn in_copy(
        unique_id: u32, ref_id: u32, raw_heading: u16, option_mask: u64, agent: Agent, position: Position,
    ) -> Self {
        Self {
            game_entity: GameEntity { unique_id, ref_id },
            npc: NPC { raw_heading, menu: NpcMenu::Standard, option_mask, travel: None },
            agent,
            position,
        }
    }
}
