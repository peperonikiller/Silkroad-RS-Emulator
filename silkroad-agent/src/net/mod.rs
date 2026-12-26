use crate::event::{ClientConnectedEvent, ClientDisconnectedEvent};
use crate::ext::ServerResource;
use crate::net::net::{accept, connected, disconnected};
use bevy::prelude::*;
use silkroad_protocol::wire_entity::WireEntityCatalog;
use skrillax_server::Server;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::runtime::Runtime;

mod net;
mod registry;
pub(crate) use net::disconnected as despawn_disconnected;
pub(crate) use registry::agent_packet_registry;

pub struct NetworkPlugin {
    server: SocketAddr,
    runtime: Arc<Runtime>,
}

#[test]
fn agent_packet_registry_has_unique_opcodes() {
    let _ = agent_packet_registry();
}

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        // Need to run this inside a `block_on` to ensure we're inside tokio and can
        // `spawn()` more tasks.
        let server = self.runtime.block_on(async {
            Server::new_with_context_initializer(
                self.server,
                agent_packet_registry(),
                |context| {
                    WireEntityCatalog::install(context);
                },
            )
            .expect("Should be able to create the server")
            .into()
        });

        app.insert_resource::<ServerResource>(server)
            .add_systems(First, (accept, connected))
            .add_systems(Last, disconnected)
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<ClientConnectedEvent>();
    }
}

impl NetworkPlugin {
    pub fn new(server: SocketAddr, runtime: Arc<Runtime>) -> Self {
        Self { server, runtime }
    }
}
