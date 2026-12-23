//! Pack distribution shared by the launcher and the optional HTTP service.
//! The game gateway and the official client's protocol do not use these routes.
use anyhow::{ensure, Context, Result};
use pk2::chain_index::ChainIndex;
use pk2_sync::sync::readonly::Pk2;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

pub const NAMES: [&str; 5] = ["Media", "Data", "Map", "Particles", "Music"];
pub const MAX_BLOCK: u64 = 4 * 1024 * 1024;
pub const MAX_BATCH: u64 = 8 * 1024 * 1024;
pub const MAX_PARTS: usize = 1024;
pub const MAX_INDEX: usize = 36 * 1_000_000;
pub const MAX_PACK: u64 = 12 * 1024 * 1024 * 1024;

// Intentionally no Debug. Never put credentials or a reservation in a URL.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignIn {
    pub username: String,
    pub password: String,
    pub shard_id: u16,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reservation {
    pub session_id: u32,
}

#[derive(Serialize, Deserialize)]
pub struct Registration {
    pub username: String,
    pub password: String,
    pub email: String,
}
impl Registration {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (3..=16).contains(&self.username.len())
                && self.username.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "Use 3-16 letters, digits or underscores."
        );
        ensure!(
            (8..=32).contains(&self.password.len()) && self.password.bytes().all(|b| b.is_ascii_graphic()),
            "Use 8-32 visible ASCII characters."
        );
        let (user, domain) = self.email.split_once('@').context("Enter a valid email address.")?;
        ensure!(
            self.email.len() <= 254
                && (1..=64).contains(&user.len())
                && !user.starts_with('.')
                && !user.ends_with('.')
                && !user.contains("..")
                && user
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_{}|~".contains(&b))
                && domain.contains('.')
                && domain.split('.').all(|part| (1..=63).contains(&part.len())
                    && !part.starts_with('-')
                    && !part.ends_with('-')
                    && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')),
            "Enter a valid email address."
        );
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Pack {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}
pub fn validate(packs: &[Pack]) -> Result<()> {
    ensure!(packs.len() == NAMES.len(), "Incomplete pack list");
    for (p, name) in packs.iter().zip(NAMES) {
        ensure!(
            p.name == name
                && (1..=MAX_PACK).contains(&p.size)
                && p.sha256.len() == 64
                && p.sha256
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
            "Invalid pack list"
        );
    }
    Ok(())
}
pub fn open(path: &Path) -> Result<Pk2> {
    Pk2::open_readonly(path, "159092")
        .or_else(|_| Pk2::open_readonly(path, "169841"))
        .context("Unreadable PK2")
}
pub fn checksum(path: &Path) -> Result<String> {
    let mut digest = Sha256::new();
    let mut input = File::open(path)?;
    let mut block = vec![0; 1024 * 1024];
    loop {
        let n = input.read(&mut block)?;
        if n == 0 {
            break;
        }
        digest.update(&block[..n]);
    }
    Ok(format!("{:x}", digest.finalize()))
}
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub start: u64,
    pub len: u32,
    pub hash: [u8; 32],
}
pub fn encode(parts: &[Part]) -> Vec<u8> {
    let mut out = Vec::with_capacity(parts.len() * 36);
    for part in parts {
        out.extend(part.len.to_le_bytes());
        out.extend(part.hash);
    }
    out
}
pub fn decode(bytes: &[u8], size: u64) -> Result<Vec<Part>> {
    ensure!(
        bytes.len() <= MAX_INDEX && bytes.len() % 36 == 0,
        "Invalid update index"
    );
    let mut out = Vec::with_capacity(bytes.len() / 36);
    let mut start = 0;
    for raw in bytes.chunks_exact(36) {
        let len = u32::from_le_bytes(raw[..4].try_into()?);
        ensure!(
            (1..=MAX_BLOCK).contains(&(len as u64)) && start + len as u64 <= size,
            "Invalid update length"
        );
        out.push(Part {
            start,
            len,
            hash: raw[4..].try_into()?,
        });
        start += len as u64;
    }
    ensure!(start == size, "Incomplete update index");
    Ok(out)
}

// Split at actual file boundaries, including the directory blocks and padding
// between entries, so repacking does not invalidate every file after a change.
pub fn index(path: &Path, name: &str) -> Result<(Pack, Vec<Part>)> {
    let size = path.metadata()?.len();
    ensure!((1..=MAX_PACK).contains(&size), "Invalid pack size");
    let pk = open(path)?;
    let mut stack = vec![ChainIndex::PK2_ROOT_CHAIN_OFFSET];
    let mut seen = HashSet::new();
    let mut edges = vec![0, size];
    while let Some(chain) = stack.pop() {
        if !seen.insert(chain) {
            continue;
        }
        for entry in pk
            .chain_index()
            .get(chain)
            .context("Missing directory")?
            .entries()
            .filter_map(|e| e.as_non_empty())
        {
            if let Some((offset, len)) = entry.file_data() {
                if len == 0 {
                    continue;
                }
                let start = offset.0.get();
                let end = start.checked_add(len as u64).context("Invalid entry size")?;
                ensure!(end <= size, "Truncated PK2 entry");
                edges.extend([start, end]);
            } else if let Some(child) = entry.directory_children_offset() {
                if !matches!(entry.name(), "." | "..") {
                    stack.push(child)
                }
            }
        }
    }
    drop(pk);
    ensure!(edges.len() > 2, "No files in archive");
    edges.sort_unstable();
    edges.dedup();
    let mut reader = BufReader::with_capacity(1024 * 1024, File::open(path)?);
    let mut buf = vec![0; MAX_BLOCK as usize];
    let mut start = 0;
    let mut digest = Sha256::new();
    let mut parts = Vec::new();
    for end in edges {
        while end > start {
            let len = (end - start).min(MAX_BLOCK) as usize;
            let data = &mut buf[..len];
            reader.read_exact(data)?;
            digest.update(&*data);
            parts.push(Part {
                start,
                len: len as u32,
                hash: Sha256::digest(data).into(),
            });
            start += len as u64;
        }
    }
    ensure!(parts.len() * 36 <= MAX_INDEX, "Too many entries");
    Ok((
        Pack {
            name: name.into(),
            size,
            sha256: format!("{:x}", digest.finalize()),
        },
        parts,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_email_and_index() {
        let mut user = Registration {
            username: "Player".into(),
            password: "test-only".into(),
            email: "a+b@example.org".into(),
        };
        user.validate().unwrap();
        for email in ["", "x@", "a@b@c.io", "x..y@host.org", "x@-bad.com", "x@b.io\n"] {
            user.email = email.into();
            assert!(user.validate().is_err());
        }
        assert!(decode(&[0; 36], 0).is_err());
        assert!(decode(&[1; 35], 1).is_err());
        assert!(decode(&[255; 36], 1).is_err());
    }
}

/// Identifies a complete generation in the canonical pack order.
pub fn generation(packs: &[Pack]) -> String {
    let mut hash = Sha256::new();
    for pack in packs {
        hash.update(pack.sha256.as_bytes());
    }
    format!("{:x}", hash.finalize())
}
