use crate::comp::{net::Client, npc::NPC, player::Player, pos::Position, Health};
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::input::PlayerInputEvent;
use crate::world::EntityLookup;
use bevy::prelude::*;
use silkroad_protocol::magic_pop::{
    MagicPopOpenRequest, MagicPopOpenResponse, MagicPopPlayRequest, MagicPopPlayResponse,
};
use silkroad_protocol::world::{NPC_MENU_BIT_GACHA, NPC_MENU_BIT_GACHA_PRE};

const PLAY_REFUSED: MagicPopPlayResponse = MagicPopPlayResponse::Failure { error_code: 0x1803 };

pub(crate) fn handle_magic_pop_open(
    mut reader: MessageReader<PlayerInputEvent<MagicPopOpenRequest>>,
    players: Query<(&Client, &Player, &Health, &Position)>,
    machines: Query<(&NPC, &Position)>,
    lookup: Res<EntityLookup>,
) {
    for event in reader.read() {
        let Ok((client, player, health, here)) = players.get(event.player) else {
            continue;
        };

        // 7119 carries a world ID, not a template ID. A valid world ID alone
        // must not turn Gori, a player or a machine in another town into a counter.
        let machine = lookup
            .get_entity_for_id(event.input.npc_unique_id)
            .and_then(|entity| machines.get(entity).ok());
        if player.character.state != silkroad_game_base::SpawningState::Finished
            || health.is_dead()
            || !machine.is_some_and(|(npc, position)| {
                npc.option_mask & ((1 << NPC_MENU_BIT_GACHA) | (1 << NPC_MENU_BIT_GACHA_PRE)) != 0
                    && here.gap_to(position) < MAX_TARGET_DISTANCE
            })
        {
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
