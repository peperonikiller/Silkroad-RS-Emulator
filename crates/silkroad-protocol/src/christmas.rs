//! Giving the red socks to So-Ok in iSRO 1.696.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// NPC menu bit "Give the socks and receive a gift" (00D1F5B0). A click on it
/// sends 70ED (00D2B060, case 0x15).
pub const NPC_MENU_BIT_SOCKS: u8 = 0x15;

/// Writer 00D47DA0. It has no fields, so the server uses the selected NPC.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x70ed)]
pub struct GiveSocks;

/// Reader 00DC6290.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb0ed)]
pub enum GiveSocksReply {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure(SocksError),
}

/// The client meets an assertion for any other code.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[silkroad(size = 2)]
pub enum SocksError {
    #[silkroad(value = 3)]
    NoSocks,
    #[silkroad(value = 4)]
    BagFull,
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<GiveSocks>()
        .register_outgoing::<GiveSocksReply>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;
    use skrillax_packet::SerdeContext;
    use skrillax_serde::{Deserialize, Serialize};

    #[test]
    fn messages_match_the_client() {
        // 00D47DA0 writes no field, 00DC6290 reads a u8 and on failure a u16.
        assert!(GiveSocks::read_from(&mut &[][..], &SerdeContext::default()).is_ok());
        for (reply, bytes) in [
            (GiveSocksReply::Success, &[1][..]),
            (GiveSocksReply::Failure(SocksError::NoSocks), &[2, 3, 0]),
            (GiveSocksReply::Failure(SocksError::BagFull), &[2, 4, 0]),
        ] {
            let mut out = BytesMut::new();
            reply.write_to(&mut out, &SerdeContext::default());
            assert_eq!(&out[..], bytes);
        }
    }
}
