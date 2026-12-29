//! The only answer to a page without choices (30D3 kind 1). The client puts "Confirm" under it
//! (00D309C0) and sends 30D4 with 1 for that (00D2B060). It then takes no other click on the page,
//! so without an answer only the X closes the window.
use crate::comp::net::Client;
use crate::game::events::Talk;
use crate::game::quest::QuestSession;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::quest::QuestDialogueSelection;
use silkroad_protocol::world::UnTargetEntityResponse;

/// The answers to a list begin with 5, so this belongs to no other page.
pub(in crate::game) const CONFIRM: u8 = 1;

/// Closes the window if nobody else waits for the answer. Quests and events close their own.
pub(in crate::game) fn dismiss(
    mut requests: MessageReader<PlayerInputEvent<QuestDialogueSelection>>,
    players: Query<(&Client, Option<&QuestSession>), (Without<Talk>, Without<Recovery>)>,
) {
    for event in requests.read().filter(|event| event.input.selection == CONFIRM) {
        let Ok((client, session)) = players.get(event.player) else { continue };
        if !session.is_some_and(QuestSession::in_conversation) {
            client.send(UnTargetEntityResponse::new(true));
        }
    }
}
