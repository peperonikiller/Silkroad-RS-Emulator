//! Records the messages of local test clients, to compare what two clients ask for.
//!
//! Off unless `SILKROAD_PACKET_RECORD` names a folder. Only connections from this
//! machine are recorded, one file each. See docs/request-comparison.md.
use skrillax_packet::OutgoingPacket;
use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tracing::warn;

pub const FOLDER: &str = "SILKROAD_PACKET_RECORD";

/// Longer contents are cut, the length stays. World entry is far below this.
const MOST_BYTES: usize = 16 * 1024;

/// Sign-in and account messages have IDs outside these three groups. Only their
/// length is kept, except for the requests here, which carry no account data.
const OPEN_SIGN_IN: [u16; 5] = [0x2001, 0x6100, 0x6101, 0x6106, 0x6107];

/// World messages with something a player typed for others, a code or a token:
/// chat, guild and academy notices, letters, item locks and the web mall.
const PRIVATE: [u16; 17] = [
    0x3026, 0x7025, 0xB025, 0x70F9, 0xB0F9, 0x7309, 0xB309, 0x7477, 0xB477, 0x7580, 0xB580, 0x7581, 0xB581, 0x7583,
    0xB583, 0xB55D, 0xB5FD,
];

pub(crate) fn readable(opcode: u16) -> bool {
    match opcode >> 12 {
        0x3 | 0x7 | 0xB => !PRIVATE.contains(&opcode),
        _ => OPEN_SIGN_IN.contains(&opcode),
    }
}

#[derive(Clone)]
pub(crate) struct Recorder(Arc<Mutex<File>>, Instant);

impl Recorder {
    /// The recorder of this connection, if recording is on and the peer is local.
    pub(crate) fn from_environment(peer: SocketAddr, identifier: u64) -> Option<Self> {
        let folder = std::env::var_os(FOLDER).filter(|folder| !folder.is_empty())?;
        Self::create(Path::new(&folder), peer, identifier)
    }

    pub(crate) fn create(folder: &Path, peer: SocketAddr, identifier: u64) -> Option<Self> {
        if !peer.ip().is_loopback() {
            return None;
        }
        let program = std::env::current_exe().ok();
        let program = program.as_deref().and_then(Path::file_stem).unwrap_or_default();
        let start = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        let name = format!("{start}-{}-{identifier}.jsonl", program.to_string_lossy());
        match std::fs::create_dir_all(folder).and_then(|()| File::create_new(folder.join(name))) {
            Ok(file) => Some(Self(Arc::new(Mutex::new(file)), Instant::now())),
            Err(error) => {
                warn!(%error, "Cannot record this connection.");
                None
            },
        }
    }

    pub(crate) fn received(&self, opcode: u16, data: &[u8]) {
        self.line("in", opcode, &[data]);
    }

    pub(crate) fn sent(&self, packet: &OutgoingPacket) {
        match packet {
            OutgoingPacket::Encrypted { opcode, data } | OutgoingPacket::Simple { opcode, data } => {
                self.line("out", *opcode, &[data])
            },
            OutgoingPacket::Massive { opcode, packets } => {
                let parts: Vec<&[u8]> = packets.iter().map(AsRef::as_ref).collect();
                self.line("out", *opcode, &parts)
            },
        }
    }

    fn line(&self, direction: &str, opcode: u16, parts: &[&[u8]]) {
        let length: usize = parts.iter().map(|part| part.len()).sum();
        let mut line = format!(
            r#"{{"ms":{},"dir":"{direction}","op":"{opcode:04X}","len":{length}"#,
            self.1.elapsed().as_millis()
        );
        if readable(opcode) {
            line.push_str(r#","hex":""#);
            for byte in parts.iter().copied().flatten().take(MOST_BYTES) {
                let _ = write!(line, "{byte:02x}");
            }
            line.push('"');
        }
        line.push_str("}\n");
        // A full disk costs the recording, never the connection.
        let _ = self.0.lock().unwrap_or_else(|e| e.into_inner()).write_all(line.as_bytes());
    }
}
