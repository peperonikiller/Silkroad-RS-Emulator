use crate::comp::pos::Position;
use crate::comp::{Despawn, EntityReference, GameEntity};
use bevy::prelude::*;
use silkroad_game_base::Item;

#[derive(Component)]
pub(crate) struct Drop {
    pub owner: Option<EntityReference>,
    /// Runtime IDs change when the owner reconnects. This one does not.
    pub owner_character: Option<u32>,
    pub shared_party: Option<u32>,
    pub item: Item,
    pub quest_id: Option<u32>,
    /// Who lost these trade goods. The client shows this name.
    pub trader: Option<String>,
    pub claimed: bool,
}

impl Drop {
    /// A released runtime ID can go to somebody else, so it only decides when
    /// the character is unknown.
    pub(crate) fn owned_by(&self, player: &GameEntity, character: u32) -> bool {
        match self.owner_character {
            Some(owner) => owner == character,
            None => self.owner.is_some_and(|owner| owner.1.unique_id == player.unique_id),
        }
    }
}

#[derive(Bundle)]
pub(crate) struct DropBundle {
    pub(crate) drop: Drop,
    pub(crate) position: Position,
    pub(crate) game_entity: GameEntity,
    pub(crate) despawn: Despawn,
}
