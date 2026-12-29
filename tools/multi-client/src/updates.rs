//! A native updater invocation handles one gateway response. Only a new
//! installed SV.T record warrants another invocation in the same session.
use pk2_sync::sync::Pk2;
use std::{fs::File, io::Read, path::Path};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::*,
};

/// The updater may exit while its replacer is still committing SV.T.
/// Even an exclusive busy probe against the archive can block that write.
pub(crate) fn helper_finished(updater: u32) -> bool {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snapshot, &mut entry);
        let done = loop {
            if ok == 0 {
                break GetLastError() == ERROR_NO_MORE_FILES;
            }
            if entry.th32ParentProcessID == updater {
                let name = &entry.szExeFile;
                let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                if String::from_utf16_lossy(&name[..len]).eq_ignore_ascii_case("replacer.exe") {
                    break false;
                }
            }
            ok = Process32NextW(snapshot, &mut entry);
        };
        CloseHandle(snapshot);
        done
    }
}

type Stamp = [u8; 8];
const MAX_STEPS: usize = 16;

pub(crate) fn installed(root: &Path) -> Option<Stamp> {
    let file = File::open(root.join("Media.pk2")).ok()?;
    let pk = Pk2::open_in(file, env!("SILKROAD_PK2_KEY")).ok()?;
    let mut entry = pk.open_file("/SV.T").ok()?;
    let mut record = [0; 1024];
    entry.read_exact(&mut record).ok()?;
    stamp(&record)
}

fn stamp(record: &[u8; 1024]) -> Option<Stamp> {
    // Compare the opaque version field only. Profile writes and padding
    // changes in Media.pk2 do not indicate a completed update.
    let version: Stamp = record[4..12].try_into().ok()?;
    (record[..4] == 8u32.to_le_bytes() && version != [0; 8]).then_some(version)
}

#[derive(Default)]
pub(crate) struct Chain {
    seen: Vec<Stamp>,
}

impl Chain {
    pub(crate) fn advance(&mut self, before: Option<Stamp>, after: Option<Stamp>) -> bool {
        let (Some(old), Some(new)) = (before, after) else {
            return false;
        };
        if self.seen.is_empty() {
            self.seen.push(old);
        }
        if self.seen.last() != Some(&old) || self.seen.len() > MAX_STEPS || self.seen.contains(&new) {
            return false;
        }
        self.seen.push(new);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_installation_cannot_trigger_an_update() {
        assert!(installed(Path::new("Cargo.toml")).is_none());
        assert!(helper_finished(std::process::id()));
    }

    #[test]
    #[ignore = "requires two closed test installations before and after patching"]
    fn detects_installed_patch() {
        let read = |var| {
            let path = std::env::var_os(var).expect("set both installation paths");
            installed(Path::new(&path)).expect("read the installed SV.T")
        };
        let before = read("RR_BEFORE_PATCH");
        let after = read("RR_AFTER_PATCH");
        let mut chain = Chain::default();
        assert!(chain.advance(Some(before), Some(after)));
        assert!(!chain.advance(Some(after), Some(after)));
    }

    #[test]
    fn ignores_padding_and_rejects_invalid_records() {
        let mut data = [0; 1024];
        data[0] = 8;
        assert_eq!(stamp(&data), None);
        data[5] = 1;
        let first = stamp(&data).unwrap();
        data[12] = 1;
        assert_eq!(stamp(&data), Some(first));
        data[0] = 7;
        assert_eq!(stamp(&data), None);
    }

    fn v(n: u8) -> Option<Stamp> {
        Some([n; 8])
    }

    #[test]
    fn walks_skipped_versions_then_stops_on_no_change_or_cycle() {
        let mut chain = Chain::default();
        for pair in [96, 102, 103, 104, 105, 106, 108, 109, 111].windows(2) {
            assert!(chain.advance(v(pair[0]), v(pair[1])));
        }
        assert!(!chain.advance(v(111), v(111)));
        assert!(!chain.advance(v(111), v(96)));
        assert!(!chain.advance(v(109), v(112)));
        assert!(!chain.advance(v(111), None));
        assert!(!Chain::default().advance(None, v(111)));
    }

    #[test]
    fn bounds_relaunches_until_manual_open() {
        let mut chain = Chain::default();
        for i in 1..=MAX_STEPS as u8 {
            assert!(chain.advance(v(i), v(i + 1)));
        }
        assert!(!chain.advance(v(17), v(18)));
        assert!(Chain::default().advance(v(17), v(18)));
    }
}
