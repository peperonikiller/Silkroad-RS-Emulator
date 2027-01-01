use bevy::prelude::*;
use derive_more::Deref;
use skrillax_server::Connection;
use skrillax_stream::stream::DynamicPacket;
use std::fmt::Debug;
use std::time::Instant;

#[derive(Component)]
pub(crate) struct LastAction(pub(crate) Instant);

/// Monotonic gameplay time, independent of the socket keepalive clock.
#[derive(Component)]
pub(crate) struct LastGameplayInput(pub(crate) std::time::Duration);

#[derive(Component, Deref)]
pub(crate) struct Client(pub(crate) Connection);

#[derive(Component)]
pub(crate) struct CombatFeed;

impl Client {
    /// 3026 source 7 uses the chat window even during map load (00DB3827).
    /// Skip time-sensitive broadcasts until the client has rebuilt its UI.
    pub(crate) fn broadcast_notice(&self, player: &super::player::Player, text: &str) {
        use silkroad_protocol::chat::{ChatSource, ChatUpdate};
        if player.character.state == silkroad_game_base::SpawningState::Finished {
            self.send(ChatUpdate::new(ChatSource::Notice, text.to_owned()));
        }
    }

    pub fn reject_action(&self, reason: silkroad_protocol::combat::PerformActionError) {
        let (error, release) = silkroad_protocol::combat::rejected_action(reason);
        self.send(error);
        self.send(release);
        tracing::info!(?reason, "B070 rejected action, B074 released input");
    }

    pub fn send<T: Into<DynamicPacket> + Debug>(&self, packet: T) {
        // We specifically ignore the error here because we'll handle the client being disconnected
        // at the end of the game tick. This means we might do some unnecessary things, but that's ok
        // for now. The upside is that this means there's a single point where we handle such errors.
        let _ = self.0.send(packet);
    }
}

#[test]
fn timed_notices_wait_for_a_ready_screen_and_never_replay_old_phases() {
    use silkroad_game_base::SpawningState;
    use silkroad_protocol::chat::{ChatSource, ChatUpdate};
    let (connection, peer) = Connection::detached();
    let client = Client(connection);
    let mut player = super::player::Player::for_test("Traveler");
    for _ in 0..2 {
        player.character.state = SpawningState::Loading;
        client.broadcast_notice(&player, "Shielded");
        assert!(peer.sent().is_none());
        player.character.state = SpawningState::Finished;
        client.broadcast_notice(&player, "Vulnerable");
        let packet = peer.sent().unwrap();
        let chat = packet.as_packet::<ChatUpdate>().unwrap();
        assert!(matches!(chat.source, ChatSource::Notice));
        assert_eq!(chat.message, "Vulnerable");
        assert!(peer.sent().is_none());
    }
}
