use anyhow::{ensure, Context, Result};
use pk2_sync::sync::Pk2;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    net::{Ipv4Addr, ToSocketAddrs},
    os::windows::fs::OpenOptionsExt,
    path::Path,
};

pub const PUBLIC: &str = "pepmedia.duckdns.org";
pub const LOCAL: &str = "127.0.0.1";
pub const GATEWAY: u16 = 15779;
const KEY: &str = env!("SILKROAD_PK2_KEY");
const DIV: &str = "/DIVISIONINFO.TXT";
const PORT: &str = "/GATEPORT.TXT";
const SERVER: &str = "RustyRoad-Direct.txt";

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub host: String,
    pub port: u16,
}

impl Target {
    pub fn parse(host: &str, port: &str) -> Result<Self> {
        let host = host.trim().to_ascii_lowercase();
        ensure!(
            host.len() <= 253
                && host.split('.').all(|label| (1..=63).contains(&label.len())
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')),
            "Enter an IPv4 address or host name without a port, URL or path."
        );
        if host.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
            host.parse::<Ipv4Addr>().context("Invalid IPv4 address")?;
        }
        let port: u16 = port
            .trim()
            .parse()
            .context("Enter a port between 1 and 65535")?;
        ensure!(port > 0, "The gateway port must be between 1 and 65535.");
        Ok(Self { host, port })
    }
    fn ip(&self) -> Result<Ipv4Addr> {
        (self.host.as_str(), self.port)
            .to_socket_addrs()
            .context("Could not resolve this server name")?
            .find_map(|a| match a.ip() {
                std::net::IpAddr::V4(ip)
                    if !ip.is_unspecified() && !ip.is_broadcast() && !ip.is_multicast() =>
                {
                    Some(ip)
                }
                _ => None,
            })
            .context("This client needs an IPv4 server address.")
    }
    pub fn saved(root: &Path) -> Self {
        fs::read_to_string(root.join(SERVER))
            .ok()
            .and_then(|v| {
                let (host, port) = v.trim().split_once(':')?;
                Self::parse(host, port).ok()
            })
            .unwrap_or_else(|| Self {
                host: PUBLIC.into(),
                port: GATEWAY,
            })
    }
}

fn field<'a>(src: &mut &'a [u8]) -> Result<&'a [u8]> {
    let mut n = [0u8; 4];
    src.read_exact(&mut n)?;
    let len = u32::from_le_bytes(n) as usize;
    ensure!(
        len > 0 && src.get(len) == Some(&0),
        "Invalid server record."
    );
    let value = &src[..len];
    *src = &src[len + 1..];
    Ok(value)
}

fn mapped(mut src: &[u8], ip: Ipv4Addr) -> Result<Vec<u8>> {
    ensure!(
        src.len() > 2 && src[0] == 18 && src[1] == 1,
        "Expected the local iSRO 1.696 single-division Media.pk2."
    );
    let original = src;
    src = &src[2..];
    field(&mut src)?;
    let (&count, rest) = src.split_first().context("No gateway list")?;
    ensure!(count > 0, "Empty gateway list");
    src = rest;
    let mut out = original[..original.len() - src.len()].to_vec();
    let address = ip.to_string();
    for _ in 0..count {
        field(&mut src)?;
        out.extend_from_slice(&(address.len() as u32).to_le_bytes());
        out.extend_from_slice(address.as_bytes());
        out.push(0);
    }
    ensure!(src.is_empty(), "Unrecognized division record format.");
    Ok(out)
}

use crate::journal::{self, Journal};
type Records = (Vec<u8>, Vec<u8>);
const ORIGINAL: &str = "RustyRoad-Original.json";

fn settings(file: &mut File) -> Result<Records> {
    let archive = Pk2::open_in(file, KEY)?;
    Ok((archive.read(DIV)?, archive.read(PORT)?))
}

// The official reader fetches a complete 4 KiB block even for a short final
// entry. pk2-sync appends growing entries without filling that last block.
// Pad the container only. The entry length must remain the actual byte count.
fn finish_blocks(file: &File) -> Result<()> {
    let length = file.metadata()?.len();
    let full = length
        .checked_next_multiple_of(4096)
        .context("Invalid archive length")?;
    if full != length {
        file.set_len(full)?;
        file.sync_all()?;
    }
    Ok(())
}

fn commit(file: &mut File, pending: &Path, before: &Records, after: &Records) -> Result<()> {
    // Also repair an previous installation when the target hasn't changed.
    finish_blocks(file)?;
    if before == after {
        return Ok(());
    }
    let changed = (|| -> Result<()> {
        {
            let mut archive = Pk2::open_in(Journal::new(file, pending)?, KEY)?;
            for (name, old, data) in [(DIV, &before.0, &after.0), (PORT, &before.1, &after.1)] {
                if old != data {
                    let mut entry = archive.create_file_truncate(name)?;
                    entry.write_all(data)?;
                    entry.flush()?;
                }
            }
        }
        finish_blocks(file)?;
        file.sync_all()?;
        ensure!(
            settings(file)? == *after,
            "Could not verify the server settings."
        );
        fs::remove_file(pending)?;
        Ok(())
    })();
    if changed.is_err() {
        journal::recover(file, pending)?;
        ensure!(
            settings(file)? == *before,
            "Check Media.pk2 before continuing."
        );
    }
    changed
}

// Never rewrite the shared pack while another profile may have it open.
pub fn matches_target(root: &Path, target: &Target) -> Result<bool> {
    ensure!(
        !root.join("RustyRoad-Direct.pending").try_exists()?,
        "Close all games before recovering the previous server change."
    );
    let mut file = File::open(root.join("Media.pk2"))
        .context("The running game has locked Media.pk2. This folder cannot be shared.")?;
    let (division, port) = settings(&mut file)?;
    Ok(mapped(&division, target.ip()?)? == division
        && std::str::from_utf8(&port)?
            .trim_end_matches('\0')
            .parse::<u16>()?
            == target.port)
}

pub fn prepare(root: &Path, target: Option<&Target>) -> Result<()> {
    ensure!(
        root.join("sro_client.exe").is_file() && root.join("Media.pk2").is_file(),
        "Place Rusty Multi-client beside sro_client.exe and Media.pk2."
    );
    let resolved = target.map(Target::ip).transpose()?;
    let pending = root.join("RustyRoad-Direct.pending");
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(root.join("Media.pk2"))
        .context("Close this game and launcher first, and make sure Media.pk2 is writable")?;
    journal::recover(&mut file, &pending)?;
    let before = settings(&mut file).context("Cannot read this edition of Media.pk2")?;
    ensure!(
        before.0.len() < 4096 && before.1.len() <= 32,
        "Unrecognized gateway settings."
    );
    let original = root.join(ORIGINAL);
    let after = if let (Some(t), Some(ip)) = (target, resolved) {
        let mut port = t.port.to_string().into_bytes();
        port.resize(8, 0);
        let changed = (mapped(&before.0, ip)?, port);
        if !original.try_exists()? {
            journal::save(&original, &serde_json::to_vec(&before)?)?;
        }
        changed
    } else {
        ensure!(
            original.is_file(),
            "No saved original settings. Choose a server and play first."
        );
        ensure!(
            original.metadata()?.len() < 32768,
            "Invalid saved settings."
        );
        let saved: Records = serde_json::from_slice(&fs::read(original)?)?;
        mapped(&saved.0, Ipv4Addr::LOCALHOST)?;
        ensure!(
            saved.0.len() < 4096
                && saved.1.len() <= 32
                && std::str::from_utf8(&saved.1)?
                    .trim_end_matches('\0')
                    .parse::<u16>()?
                    > 0,
            "Invalid original gateway settings."
        );
        saved
    };
    commit(&mut file, &pending, &before, &after)
        .context("Could not update the two gateway records")?;
    let preference = root.join(SERVER);
    if let Some(t) = target {
        journal::save(&preference, format!("{}:{}", t.host, t.port).as_bytes())?;
    } else if preference.try_exists()? {
        fs::remove_file(preference)?;
    }
    Ok(())
}

// Only extra localhost clients select these entries. The updater uses the stock keys.
pub(crate) const LOCAL_DIV: &str = "rrdivision00.txt";
pub(crate) const LOCAL_PORT: &str = "rrport00.txt";
pub(crate) const TEST_PORT: &str = "rrport01.txt";

fn local_records(file: &mut File) -> Result<[(String, Vec<u8>); 3]> {
    let division = settings(file)?.0;
    ensure!(division.len() < 4096, "Unexpected gateway size.");
    Ok([
        (format!("/{LOCAL_DIV}"), mapped(&division, Ipv4Addr::LOCALHOST)?),
        (format!("/{LOCAL_PORT}"), b"15779\0\0\0".to_vec()),
        (format!("/{TEST_PORT}"), b"15778\0\0\0".to_vec()),
    ])
}

fn ready(file: &mut File, records: &[(String, Vec<u8>)]) -> Result<bool> {
    let archive = Pk2::open_in(file, KEY)?;
    Ok(records.iter().all(|(path, data)| archive.read(path).ok().as_ref() == Some(data)))
}

pub(crate) fn check_local(root: &Path) -> Result<()> {
    let mut file = File::open(root.join("Media.pk2"))?;
    let records = local_records(&mut file)?;
    ensure!(ready(&mut file, &records)?, "Close all games and restart Silkroad.exe to refresh localhost.");
    Ok(())
}

pub(crate) fn setup_local(root: &Path) -> Result<()> {
    let pending = root.join("RustyRoad-Direct.pending");
    let mut file = OpenOptions::new().read(true).write(true).share_mode(0).open(root.join("Media.pk2"))?;
    journal::recover(&mut file, &pending)?;
    let records = local_records(&mut file)?;
    if ready(&mut file, &records)? { return Ok(()); }
    let result = (|| -> Result<()> {
        {
            let mut archive = Pk2::open_in(Journal::new(&mut file, &pending)?, KEY)?;
            for (path, data) in &records {
                let mut entry = archive.create_file_truncate(path)?;
                entry.write_all(data)?;
                entry.flush()?;
            }
        }
        finish_blocks(&file)?;
        file.sync_all()?;
        ensure!(ready(&mut file, &records)?, "Local gateway records did not verify.");
        fs::remove_file(&pending)?;
        Ok(())
    })();
    if result.is_err() {
        journal::recover(&mut file, &pending)?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_non_servers() {
        for input in [
            "",
            "https://test.example",
            "a..b",
            "::1",
            "127.0.0.1:1",
            "300.0.0.0",
            "-name",
        ] {
            assert!(Target::parse(input, "15779").is_err());
        }
        for port in ["", "-1", "65536", "0"] {
            assert!(Target::parse(LOCAL, port).is_err());
        }
    }

    #[test]
    fn reject_incompatible_archives() {
        for bad in [
            &[][..],
            &[18, 1, 1],
            &[22, 1, 5, 0, 0, 0],
            &[18, 2, 0],
            &[18, 1, 255, 255, 255, 255],
        ] {
            assert!(mapped(bad, Ipv4Addr::LOCALHOST).is_err());
        }
    }

    fn create_fixture(root: &Path) -> Result<()> {
        fs::create_dir(root)?;
        File::create(root.join("sro_client.exe"))?;
        assert_eq!(Target::saved(root).host, PUBLIC);
        let path = root.join("Media.pk2");
        let original =
            b"\x12\x01\x05\0\0\0DIV01\0\x02\x09\0\0\x00127.0.0.1\0\x09\0\0\x00127.0.0.1\0";
        {
            let mut p = Pk2::create_new(&path, KEY)?;
            for (name, value) in [
                (DIV, &original[..]),
                (PORT, &b"15779\0\0\0"[..]),
                ("/other", &b"untouched"[..]),
            ] {
                let mut f = p.create_file(name)?;
                f.write_all(value)?;
                f.flush()?;
            }
        }
        Ok(())
    }

    #[test]
    fn two_folders_and_shared_install_can_use_different_servers() -> Result<()> {
        use crate::servers;
        let base = std::env::temp_dir().join(format!("rr-multi-test-{}", std::process::id()));
        fs::create_dir(&base)?;
        let a = base.join("Local Game");
        let b = base.join("Remote Game");
        create_fixture(&a)?;
        create_fixture(&b)?;
        let local = Target::parse(LOCAL, "15779")?;
        let public = Target::parse("203.0.113.125", "15001")?;
        let alternate = a.join("RustyRoad-Profile2.exe");
        fs::write(&alternate, b"test")?;
        fs::write(a.join("Data.pk2"), b"shared pack")?;
        prepare(&a, Some(&local))?;
        let before = fs::read(a.join("Media.pk2"))?;
        let first_lock = File::open(a.join("Media.pk2"))?;
        let b_exe = b.join("sro_client.exe");
        assert_eq!(
            servers::prepare(&b, b_exe.clone(), &public, |_| panic!())?,
            b_exe
        );
        assert_eq!(Target::saved(&b), public);
        assert!(matches_target(&b, &public)?);
        assert_eq!(
            servers::prepare(&a, alternate.clone(), &local, |_| panic!())?,
            alternate
        );
        assert!(servers::prepare(&a, alternate.clone(), &public, |_| false).is_err());
        assert!(!a.join("RustyRoad-Server2").exists());
        let exe = servers::prepare(&a, alternate.clone(), &public, |_| true)?;
        let second = exe.parent().unwrap();
        assert_eq!(second, a.join("RustyRoad-Server2"));
        assert!(matches_target(second, &public)?);
        let identity = |p: &Path| journal::identity(&File::open(p).unwrap()).unwrap();
        assert_eq!(
            identity(&a.join("Data.pk2")),
            identity(&second.join("Data.pk2"))
        );
        assert_ne!(
            identity(&a.join("Media.pk2")),
            identity(&second.join("Media.pk2"))
        );
        let changed = Target::parse(LOCAL, "16000")?;
        servers::prepare(&a, alternate.clone(), &changed, |_| panic!())?;
        assert!(matches_target(second, &changed)?);
        let lock = File::open(second.join("Media.pk2"))?;
        let third = servers::prepare(&a, alternate.clone(), &public, |_| true)?;
        let third_dir = third.parent().unwrap();
        assert_eq!(third_dir, a.join("RustyRoad-Server3"));
        assert!(matches_target(third_dir, &public)?);
        assert!(matches_target(second, &changed)?);
        let third_lock = File::open(third_dir.join("Media.pk2"))?;
        drop(lock);
        assert_eq!(
            servers::prepare(&a, alternate.clone(), &public, |_| panic!())?,
            third
        );
        drop(third_lock);
        assert_eq!(Target::saved(&a), local);
        assert_eq!(fs::read(a.join("Media.pk2"))?, before);
        // Apply patch replaces the root EXE, leaving Server2/3 linked to
        // the previous version. Never run a stale game or change its pack.
        fs::rename(a.join("sro_client.exe"), a.join("previous.exe"))?;
        fs::write(a.join("sro_client.exe"), b"new game")?;
        let new_game = servers::prepare(&a, alternate.clone(), &public, |_| true)?;
        assert_eq!(new_game.parent().unwrap(), a.join("RustyRoad-Server4"));
        assert_eq!(
            fs::read(new_game.with_file_name("sro_client.exe"))?,
            b"new game"
        );
        assert_eq!(fs::read(second.join("sro_client.exe"))?, b"");
        fs::remove_file(second.join("Media.pk2"))?;
        fs::hard_link(a.join("Media.pk2"), second.join("Media.pk2"))?;
        assert!(servers::prepare(&a, alternate, &public, |_| true).is_err());
        drop(first_lock);
        fs::remove_dir_all(base)?;
        Ok(())
    }

    #[test]
    fn patch_switch_restore_in_place() -> Result<()> {
        let root = std::env::temp_dir().join(format!("rr-direct-{}-test", std::process::id()));
        create_fixture(&root)?;
        let path = root.join("Media.pk2");
        let original =
            b"\x12\x01\x05\0\0\0DIV01\0\x02\x09\0\0\x00127.0.0.1\0\x09\0\0\x00127.0.0.1\0";
        let t = Target::parse("203.0.113.125", "15001")?;
        let lock = File::open(&path)?;
        assert!(prepare(&root, Some(&t)).is_err());
        drop(lock);
        prepare(&root, Some(&t))?;
        assert_eq!(Target::saved(&root), t);
        let first = fs::read(&path)?;
        let shared = File::open(&path)?;
        assert!(matches_target(&root, &t)?);
        assert!(!matches_target(&root, &Target::parse(LOCAL, "15001")?)?);
        assert!(!matches_target(&root, &Target::parse(&t.host, "15779")?)?);
        assert_eq!(first, fs::read(&path)?);
        drop(shared);
        assert_eq!(first.len() % 4096, 0);
        // The first release left a partial final block. Recreate it and
        // verify that Play repairs it even for the same server.
        OpenOptions::new()
            .write(true)
            .open(&path)?
            .set_len(first.len() as u64 - 1)?;
        prepare(&root, Some(&t))?;
        assert_eq!(fs::read(&path)?, first);
        let (div, gate) = settings(&mut File::open(&path)?)?;
        assert_eq!(
            div.windows(t.host.len())
                .filter(|v| *v == t.host.as_bytes())
                .count(),
            2
        );
        assert_eq!(gate, b"15001\0\0\0");
        prepare(&root, Some(&Target::parse(LOCAL, "15779")?))?;
        assert_eq!(path.metadata()?.len() % 4096, 0);
        prepare(&root, None)?;
        assert_eq!(
            settings(&mut File::open(&path)?)?,
            (original.to_vec(), b"15779\0\0\0".to_vec())
        );
        assert_eq!(
            Pk2::open_readonly(&path, KEY)?.read("/other")?,
            b"untouched"
        );
        assert!(!root.join("RustyRoad-Direct.pending").exists());
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn partial_block_repair_preserves_payload() -> Result<()> {
        let path = std::env::temp_dir().join(format!("rr-block-{}.tmp", std::process::id()));
        let mut f = File::create_new(&path)?;
        f.write_all(&[77; 4096 + 51])?;
        finish_blocks(&f)?;
        finish_blocks(&f)?;
        let bytes = fs::read(&path)?;
        assert_eq!(bytes.len(), 8192);
        assert_eq!(&bytes[..4147], &[77; 4147]);
        assert!(bytes[4147..].iter().all(|x| *x == 0));
        drop(f);
        fs::remove_file(path)?;
        Ok(())
    }
}
