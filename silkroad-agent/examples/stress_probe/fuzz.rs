//! Hostile input. The agent's own decoders tell which random bytes form a valid
//! request, so this needs no list of layouts.
use crate::peer::View;
use rand::rngs::StdRng;
use rand::{Rng, RngExt};
use skrillax_stream::packet::SerdeContext;
use skrillax_stream::registry::PacketRegistry;
use skrillax_stream::stream::InStreamError;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Values that sit on a boundary of some check.
const EDGES: [u64; 16] = [
    0, 1, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, 0xffff, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff, 0x1_0000_0000,
    0x7fff_ffff_ffff_ffff, 0x8000_0000_0000_0000, u64::MAX, u64::MAX - 1,
];

/// The decoders look up world IDs and references here, as in the agent.
pub fn context() -> SerdeContext {
    let context = SerdeContext::default();
    silkroad_protocol::wire_entity::WireEntityCatalog::install(&context);
    context
}

/// Every opcode that the agent reads.
pub fn opcodes(registry: &PacketRegistry, context: &SerdeContext) -> Vec<u16> {
    (0..=u16::MAX)
        .filter(|&opcode| {
            // A decoder that panics is registered too. The fuzzing reports it.
            !matches!(
                catch_unwind(AssertUnwindSafe(|| registry.decode(opcode, &[], context))),
                Ok(Err(InStreamError::UnmatchedOpcode(_)))
            )
        })
        .collect()
}

/// World IDs and reference IDs worth naming in a request.
pub fn pool(view: &View, references: &[u32], rng: &mut StdRng) -> Vec<u32> {
    let mut pool = vec![view.uid, 0, u32::MAX, i32::MAX as u32];
    pool.extend(view.players.iter().take(4));
    pool.extend(view.monsters.iter().take(4));
    pool.extend(view.items.iter().take(4));
    pool.extend(view.npcs.values().take(12));
    pool.extend(view.gates.values().take(2));
    pool.extend((0..6).map(|_| references[rng.random_range(0..references.len())]));
    pool
}

fn fill(length: usize, pool: &[u32], rng: &mut StdRng) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(length + 8);
    while bytes.len() < length {
        match rng.random_range(0..20) {
            // Slots, small counts, flags and the tags of most enums.
            0..=9 => bytes.push(rng.random_range(0..8)),
            10..=11 => bytes.push(rng.random_range(0..64)),
            12..=14 => bytes.extend(pool[rng.random_range(0..pool.len())].to_le_bytes()),
            15 => bytes.extend(&EDGES[rng.random_range(0..EDGES.len())].to_le_bytes()[..1 << rng.random_range(0..4)]),
            16 => bytes.extend([1, 0, b'a' + rng.random_range(0..26)]),
            17 => bytes.extend(rng.random::<f32>().to_le_bytes()),
            _ => bytes.push(rng.random()),
        }
    }
    bytes.truncate(length);
    bytes
}

/// A body that the agent can read, or `None` if none was found. `Err` holds a
/// body on which the decoder itself panics.
pub fn valid(
    registry: &PacketRegistry, context: &SerdeContext, opcode: u16, pool: &[u32], rng: &mut StdRng,
) -> Result<Option<Vec<u8>>, Vec<u8>> {
    if matches!(registry.decode_safely(opcode, &[], context)?, Some(0)) {
        return Ok(Some(Vec::new()));
    }
    for _ in 0..60 {
        let length = if rng.random_range(0..10) == 0 { 600 } else { rng.random_range(1..48) };
        let mut body = fill(length, pool, rng);
        // An operation or a mode comes first in most requests.
        if rng.random_range(0..3) == 0 {
            body[0] = rng.random_range(0..0x26);
        }
        if let Some(read) = registry.decode_safely(opcode, &body, context)? {
            body.truncate(read);
            return Ok(Some(body));
        }
    }
    Ok(None)
}

trait DecodeSafely {
    fn decode_safely(&self, opcode: u16, body: &[u8], context: &SerdeContext) -> Result<Option<usize>, Vec<u8>>;
}

impl DecodeSafely for PacketRegistry {
    fn decode_safely(&self, opcode: u16, body: &[u8], context: &SerdeContext) -> Result<Option<usize>, Vec<u8>> {
        match catch_unwind(AssertUnwindSafe(|| self.decode(opcode, body, context).map(|(read, _)| read))) {
            Ok(read) => Ok(read.ok()),
            Err(_) => Err(body.to_vec()),
        }
    }
}

/// Changes a body so that it may no longer be valid.
pub fn damage(mut body: Vec<u8>, pool: &[u32], rng: &mut StdRng) -> Vec<u8> {
    match rng.random_range(0..6) {
        0 => body.truncate(rng.random_range(0..=body.len())),
        1 => body.extend(fill(rng.random_range(1..32), pool, rng)),
        2 => body.extend(fill(rng.random_range(1000..4000), pool, rng)),
        3 => body.fill(0xff),
        4 => body = fill(rng.random_range(0..64), pool, rng),
        _ => {
            for byte in &mut body {
                if rng.random_range(0..4) == 0 {
                    *byte = rng.next_u32() as u8;
                }
            }
        },
    }
    body
}
