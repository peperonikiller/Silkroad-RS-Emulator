//! Global 1.696. Change the two shop URL constructors to reference
//! the client's existing HTTPS literal. Keep the local action guard 755D
//! and the B55D reply. Only the outgoing request uses the HTTPS variant.
use anyhow::{ensure, Result};

const SITES: [usize; 3] = [0x93dc42, 0x9e0ad1, 0xc0b94c];
const HTTP: [u32; 3] = [0x755d, 0x014abb44, 0x014abb44];
const HTTPS: [u32; 3] = [0x75fd, 0x014af208, 0x014af208];

pub fn configure(bytes: &mut [u8], enabled: bool) -> Result<bool> {
    let matches = |values: [u32; 3]| {
        SITES.into_iter().zip(values).all(|(at, value)| {
            bytes.get(at - 1) == Some(&0x68)
                && bytes.get(at..at + 4) == Some(value.to_le_bytes().as_slice())
        })
    };
    let secure = matches(HTTPS);
    ensure!(secure || matches(HTTP), "Unknown or partial Item Mall update.");
    for (at, value) in SITES.into_iter().zip(if enabled { HTTPS } else { HTTP }) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    Ok(secure)
}
