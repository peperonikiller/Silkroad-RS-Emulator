use crate::comp::net::Client;
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use bevy::prelude::*;
use silkroad_protocol::magic_pop::{
    MagicPopOpenRequest, MagicPopOpenResponse, MagicPopPlayRequest, MagicPopPlayResponse,
};

const PLAY_REFUSED: MagicPopPlayResponse = MagicPopPlayResponse::Failure { error_code: 0x1803 };

pub(crate) fn handle_magic_pop_open(
    mut reader: MessageReader<PlayerInputEvent<MagicPopOpenRequest>>,
    players: Query<&Client>,
    lookup: Res<EntityLookup>,
) {
    for event in reader.read() {
        let Ok(client) = players.get(event.player) else {
            continue;
        };

        if lookup.get_entity_for_id(event.input.npc_unique_id).is_none() {
            client.send(MagicPopOpenResponse::failure(0x1803));
            continue;
        }

        tracing::info!(
            player = ?event.player,
            npc_unique_id = event.input.npc_unique_id,
            "Player opened Magic Pop / Gacha window"
        );
        client.send(MagicPopOpenResponse::success());
    }
}

/// Refuse every play and keep the card. The request names the prize the client
/// wants, and the game data loaded here has no list of valid prizes to check it
/// against. With such a list, check the bag space first and store the card and
/// the prize in one transaction.
pub(crate) fn handle_magic_pop_play(
    mut reader: MessageReader<PlayerInputEvent<MagicPopPlayRequest>>,
    players: Query<&Client>,
) {
    for event in reader.read() {
        let Ok(client) = players.get(event.player) else {
            continue;
        };
        tracing::warn!(
            player = ?event.player,
            item_set = event.input.item_set_id,
            target_item = event.input.target_item_ref_id,
            "Magic Pop play refused: no server prize list"
        );
        client.send(PLAY_REFUSED);
    }
}
