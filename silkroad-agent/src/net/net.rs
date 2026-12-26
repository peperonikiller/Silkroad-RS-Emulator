use crate::comp::net::{Client, LastAction};
use crate::event::{ClientConnectedEvent, ClientDisconnectedEvent};
use crate::ext::ServerResource;
use bevy::prelude::*;
use std::time::Instant;
use tracing::debug;

pub(crate) fn accept(
    mut events: MessageWriter<ClientConnectedEvent>,
    network: Res<ServerResource>,
    time: Res<Time<Real>>,
    mut cmd: Commands,
) {
    for client in network.accepted_connections() {
        debug!(id = ?client.id(), "Accepted client");

        let entity = cmd
            .spawn((
                Client(client),
                LastAction(time.last_update().unwrap_or_else(Instant::now)),
            ))
            .id();

        events.write(ClientConnectedEvent(entity));
    }
}

pub(crate) fn disconnected(mut events: MessageReader<ClientDisconnectedEvent>, mut cmd: Commands) {
    for event in events.read() {
        debug!("Handling client disconnect.");
        if let Ok(mut cmd) = cmd.get_entity(event.0) {
            // One tick can hold several reasons to close the same session.
            cmd.try_despawn();
        }
    }
}

pub(crate) fn connected(mut events: MessageReader<ClientConnectedEvent>) {
    for _ in events.read() {
        // ..
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use std::cell::Cell;

    thread_local!(static WARNINGS: Cell<usize> = const { Cell::new(0) });

    /// Bevy only logs a failed despawn.
    struct Counter;

    impl log::Log for Counter {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.target().starts_with("bevy_ecs")
        }

        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) {
                WARNINGS.set(WARNINGS.get() + 1);
            }
        }

        fn flush(&self) {}
    }

    // A lost connection and a second sign-in often end a session in the same tick.
    #[test]
    fn a_session_can_be_closed_for_two_reasons_at_once() {
        log::set_logger(&Counter).expect("no other test sets a logger");
        log::set_max_level(log::LevelFilter::Warn);
        let mut world = World::new();
        world.init_resource::<Messages<ClientDisconnectedEvent>>();
        let session = world.spawn_empty().id();
        for _ in 0..2 {
            world.write_message(ClientDisconnectedEvent(session));
        }
        world.run_system_once(disconnected).unwrap();
        assert!(world.get_entity(session).is_err());
        assert_eq!(WARNINGS.get(), 0);
    }
}
