//! The server side of the connection handshake.
//!
//! `skrillax-stream` has the same exchange, but it picks the two check seeds at
//! random from 0 to 255 and sends them as they are. The 1.696 client does not use
//! a zero: it puts [`CLIENT_COUNT_FOR_ZERO`] or [`CLIENT_CHECKSUM_FOR_ZERO`] in
//! its place. The server kept the zero, refused the first packet of that client
//! and closed the connection, about once in 128 connections. Here a zero is never
//! sent.

use skrillax_packet::{OutgoingPacket, ReframingError, SecurityBytes};
use skrillax_security::handshake::PassiveInitializationData;
use skrillax_security::{ActiveHandshake, SecurityFeature};
use skrillax_stream::handshake::{HandshakeAccepted, HandshakeChallenge, HandshakeError};
use skrillax_stream::stream::{InStreamError, OutStreamError, SilkroadStreamRead, SilkroadStreamWrite};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};

/// Used by the client instead of a zero count seed (sro_client.exe 1.696, 005F69F5).
#[cfg(test)]
pub(crate) const CLIENT_COUNT_FOR_ZERO: u32 = 0x9ABF_B3B6;
/// Used by the client instead of a zero checksum seed (sro_client.exe 1.696, 0060D3C5).
#[cfg(test)]
pub(crate) const CLIENT_CHECKSUM_FOR_ZERO: u32 = 1;

pub(crate) const HANDSHAKE_OPCODE: u16 = 0x5000;
/// Encryption seed, check seeds and key exchange, all in the first packet.
const START: u8 = 2 | 4 | 8;
const FINISH: u8 = 16;

pub(crate) async fn accept<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut SilkroadStreamRead<R>,
    writer: &mut SilkroadStreamWrite<W>,
) -> Result<(), HandshakeError> {
    let mut setup = ActiveHandshake::default();
    let init = setup.initialize(SecurityFeature::all())?;
    run(reader, writer, setup, init).await
}

pub(crate) async fn run<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut SilkroadStreamRead<R>,
    writer: &mut SilkroadStreamWrite<W>,
    mut setup: ActiveHandshake,
    init: PassiveInitializationData,
) -> Result<(), HandshakeError> {
    let (hello, checks) = start(init)?;
    reader.enable_security_checks(Arc::new(checks));
    send(writer, hello).await?;

    let Ok(challenge) = reader.next_packet().await?.into_packet::<HandshakeChallenge>() else {
        return Err(HandshakeError::NoChallengeReceived);
    };
    let answer = setup.start_challenge(challenge.b, challenge.key)?;
    let mut finish = vec![FINISH];
    finish.extend(answer.to_le_bytes());
    send(writer, finish).await?;

    if reader.next_packet().await?.into_packet::<HandshakeAccepted>().is_err() {
        return Err(HandshakeError::FinalizationNotAccepted);
    }
    if let Some(encryption) = setup.finish()? {
        let encryption = Arc::new(encryption);
        reader.enable_encryption(encryption.clone());
        writer.enable_encryption(encryption);
    }
    Ok(())
}

/// The first packet, and the checks for what the client sends after it.
pub(crate) fn start(init: PassiveInitializationData) -> Result<(Vec<u8>, SecurityBytes), HandshakeError> {
    let (Some(checks), Some(keys)) = (init.checks, init.encryption_seed) else {
        return Err(HandshakeError::InvalidContentFlag);
    };
    let count = checks.count_seed.max(1);
    let checksum = checks.crc_seed.max(1);

    let mut hello = vec![START];
    hello.extend(keys.seed.to_le_bytes());
    hello.extend(count.to_le_bytes());
    hello.extend(checksum.to_le_bytes());
    hello.extend(keys.handshake_seed.to_le_bytes());
    for value in keys.additional_seeds {
        hello.extend(value.to_le_bytes());
    }
    Ok((hello, SecurityBytes::from_seeds(checksum, count)))
}

async fn send<W: AsyncWrite + Unpin>(
    writer: &mut SilkroadStreamWrite<W>,
    data: Vec<u8>,
) -> Result<(), OutStreamError> {
    let packet = OutgoingPacket::Simple {
        opcode: HANDSHAKE_OPCODE,
        data: data.into(),
    };
    writer.write(packet).await
}

/// Why a handshake failed. The errors themselves can hold key values, so only
/// their kind is named.
pub(crate) fn failure(error: &HandshakeError) -> String {
    let reason = match error {
        HandshakeError::InputError(InStreamError::IoError(error)) => return format!("read failed, {:?}", error.kind()),
        HandshakeError::InputError(InStreamError::EndOfStream) => "closed by the client",
        HandshakeError::InputError(InStreamError::ReframingError(ReframingError::CounterCheckFailed { .. })) => {
            "wrong count byte"
        },
        HandshakeError::InputError(InStreamError::ReframingError(ReframingError::CrcCheckFailed { .. })) => {
            "wrong checksum byte"
        },
        HandshakeError::InputError(InStreamError::PacketError(_)) => "unknown or unreadable packet",
        HandshakeError::InputError(_) => "unreadable data",
        HandshakeError::OutputError(OutStreamError::IoError(error)) => {
            return format!("write failed, {:?}", error.kind())
        },
        HandshakeError::OutputError(_) => "could not write",
        HandshakeError::SecurityError(_) => "key exchange failed",
        HandshakeError::PacketError(_) => "packet error",
        HandshakeError::NoChallengeReceived => "no challenge received",
        HandshakeError::FinalizationNotAccepted => "end not confirmed",
        HandshakeError::InvalidContentFlag => "invalid setup",
    };
    reason.to_string()
}
