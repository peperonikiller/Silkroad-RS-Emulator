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
                    crate::world::WorldData::teleports().values()
                        .find(|gate| gate.travel_npc() == Some(ref_id))
                        .map(|gate| gate.ref_id)
                }).flatten(),
            },
            agent,
            position,
        }
    }
}
