//! One writable installation. Only the small window executables differ.
use crate::{
    instances, journal,
    profile::{self, Target},
    servers,
};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

const FILES: &[&str] = &[
    "Media.pk2",
    "Data.pk2",
    "Map.pk2",
    "Particles.pk2",
    "Music.pk2",
    "sro_client.exe",
    "replacer.exe",
    "GFXFileManager.dll",
    "dbghelp.dll",
    "msvcp60.dll",
    "srwb.dll",
    "sro_ad.exe",
    "Silkroad.ico",
    "silkcfg.dat",
    "RustyRoad-StockLauncher.bak",
];

const BASE: &str = "RustyRoad-Base.bin";

fn ordinary(path: &Path, dir: bool) -> Result<()> {
    let m = path
        .symlink_metadata()
        .with_context(|| format!("Check {}", path.display()))?;
    ensure!(
        m.file_attributes() & 0x400 == 0 && m.is_dir() == dir,
        "Use regular files and folders for launcher profiles."
    );
    Ok(())
}

pub(crate) fn public() -> Target {
    Target {
        host: profile::PUBLIC.into(),
        port: profile::GATEWAY,
    }
}

pub(crate) fn locked(root: &Path) -> Result<Option<Target>> {
    if !root.join("Media.pk2").is_file() {
        return Ok(None);
    }
    Ok(servers::busy(root)?.then(public))
}

#[cfg(not(test))]
pub(crate) fn prepare(root: &Path) -> Result<(PathBuf, String)> {
    prepare_with(root, instances::active)
}

fn prepare_with(root: &Path, in_use: impl Fn(&str) -> Result<bool>) -> Result<(PathBuf, String)> {
    let t = public();
    ensure!(locked(root)?.is_none(), "Close all clients before updating.");
    let game = root.join("sro_client.exe");
    let base = root.join(BASE);
    if !base.try_exists()? {
        rusty_launcher_patcher::check_installation(root)?;
        for name in FILES {
            ordinary(&root.join(name), false)?;
        }
        for name in ["Setting", "Dump", "TempPath", "RD"] {
            let path = root.join(name);
            if !path.try_exists()? {
                fs::create_dir(&path)?;
            }
            ordinary(&path, true)?;
        }
        rusty_launcher_patcher::prepare_shared(root, &t.host, t.port, &t.host)?;
        journal::save(&base, &fs::read(&game)?)?;
    }
    ordinary(&base, false)?;
    ordinary(&game, false)?;
    rusty_launcher_patcher::verify_shared(root, &t.host)?;
    let mut image = fs::read(&base)?;
    let n = instances::free_profile(in_use)?;
    instances::set_profile(&mut image, n)?;
    let mut current = fs::read(&game)?;
    // Only our four-character window identifier may differ between starts.
    let offset = instances::PROFILE_OFFSET;
    ensure!(
        current.len() == image.len(),
        "Client was updated. Review the new game version before starting."
    );
    let changed = current != image;
    current[offset..offset + 8].copy_from_slice(&image[offset..offset + 8]);
    ensure!(
        current == image,
        "Game changed outside this launcher. Review the client before starting."
    );

    profile::prepare(root, Some(&t))?;
    profile::setup_local(root)?;
    ensure!(
        profile::matches_target(root, &t)?,
        "Check the RustyRoad server address."
    );
    if changed {
        journal::save(&game, &image)?;
    }
    Ok((root.to_owned(), instances::identifier(n)?))
}

// The ordinary gateway may advertise a public agent after a local login.
// Use its opt-in local listener only if the same process owns both ports.
// Inspect local listeners without initiating an incomplete game handshake.
fn choose_port(rows: impl Iterator<Item = (u32, u16, u32)>) -> u16 {
    let (mut normal, mut local) = (None, None);
    for (ip, port, pid) in rows {
        if ip.to_ne_bytes() != [127, 0, 0, 1] || pid == 0 {
            continue;
        }
        match port {
            profile::GATEWAY => normal = Some(pid),
            15778 => local = Some(pid),
            _ => {},
        }
    }
    if normal.is_some() && normal == local {
        15778
    } else {
        profile::GATEWAY
    }
}
pub(crate) fn local_port() -> u16 {
    use windows_sys::Win32::{
        Foundation::ERROR_INSUFFICIENT_BUFFER,
        NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER},
        Networking::WinSock::AF_INET,
    };
    let mut buf = vec![0u32; 1024];
    for _ in 0..3 {
        let mut bytes = (buf.len() * 4) as u32;
        // A MIB_TCPTABLE_OWNER_PID is a u32 count followed by aligned rows.
        let status = unsafe {
            GetExtendedTcpTable(
                buf.as_mut_ptr().cast(),
                &mut bytes,
                0,
                AF_INET as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if status == ERROR_INSUFFICIENT_BUFFER && bytes <= 16 * 1024 * 1024 {
            buf.resize(bytes.div_ceil(4) as usize, 0);
            continue;
        }
        if status != 0 || buf.is_empty() {
            break;
        }
        let count = buf[0] as usize;
        if count > (buf.len() - 1) * 4 / size_of::<MIB_TCPROW_OWNER_PID>() {
            break;
        }
        // Each table entry consists only of DWORD fields. The u32 buffer
        // provides the required alignment and the checked length bounds it.
        let rows = unsafe { std::slice::from_raw_parts(buf[1..].as_ptr().cast::<MIB_TCPROW_OWNER_PID>(), count) };
        return choose_port(
            rows.iter()
                .map(|r| (r.dwLocalAddr, u16::from_be(r.dwLocalPort as u16), r.dwOwningPid)),
        );
    }
    profile::GATEWAY
}

// On the supported Global build the gateway reader opens two UTF-16 pack paths.
// The launcher validates the full game image before selecting these records.
fn route_local(image: &mut [u8], port: u16) -> Result<()> {
    let entry = if port == 15778 {
        profile::TEST_PORT
    } else {
        profile::LOCAL_PORT
    };
    let wide = |name: &str| name.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
    for (at, old, new) in [
        (0x103bce4, "divisioninfo.txt", profile::LOCAL_DIV),
        (0x103bd40, "gateport.txt", entry),
    ] {
        let (old, new) = (wide(old), wide(new));
        ensure!(
            old.len() == new.len() && image.get(at..at + old.len()) == Some(old.as_slice()),
            "Unexpected gateway entry in game."
        );
        image[at..at + old.len()].copy_from_slice(&new);
    }
    Ok(())
}

pub(crate) fn extra(root: &Path, localhost: bool, in_use: impl Fn(&str) -> Result<bool>) -> Result<PathBuf> {
    ensure!(
        locked(root)?.is_some(),
        "Reopen the updater after the last game closes."
    );
    let mut image = fs::read(root.join(BASE))?;
    let n = instances::free_profile(in_use)?;
    instances::set_profile(&mut image, n)?;
    if localhost {
        profile::check_local(root)?;
        route_local(&mut image, local_port())?;
    }
    let digest = format!("{:x}", Sha256::digest(&image));
    let exe = root.join(format!("RustyRoad-Profile{n}-{}.exe", &digest[..12]));
    if !exe.try_exists()? {
        instances::publish(root, &exe, &image)?;
    }
    ordinary(&exe, false)?;
    ensure!(fs::read(&exe)? == image, "The saved window executable has changed.");
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_use_the_dedicated_port_when_it_belongs_to_the_same_local_gateway() {
        let local = u32::from_ne_bytes([127, 0, 0, 1]);
        let gateway = (local, 15779, 42);
        assert_eq!(choose_port([gateway].into_iter()), 15779);
        assert_eq!(choose_port([gateway, (local, 15778, 43)].into_iter()), 15779);
        assert_eq!(choose_port([gateway, (0, 15778, 42)].into_iter()), 15779);
        assert_eq!(choose_port([gateway, (local, 15778, 42)].into_iter()), 15778);
    }

    #[test]
    fn only_two_gateway_paths_change() -> Result<()> {
        let mut data = vec![0; 0x103bd60];
        let write = |data: &mut [u8], at: usize, name: &str| {
            let bytes: Vec<_> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            data[at..at + bytes.len()].copy_from_slice(&bytes);
        };
        assert!(route_local(&mut data, 15778).is_err());
        write(&mut data, 0x103bce4, "divisioninfo.txt");
        write(&mut data, 0x103bd40, "gateport.txt");
        for port in [15778, 15779] {
            let mut local = data.clone();
            route_local(&mut local, port)?;
            let mut want = data.clone();
            write(&mut want, 0x103bce4, profile::LOCAL_DIV);
            write(
                &mut want,
                0x103bd40,
                if port == 15778 {
                    profile::TEST_PORT
                } else {
                    profile::LOCAL_PORT
                },
            );
            assert!(local == want);
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a fresh disposable Global directory in RR_DISPOSABLE_ROOT"]
    fn one_installation_for_all_windows() -> Result<()> {
        use std::{fs::File, os::windows::fs::OpenOptionsExt};
        let root = PathBuf::from(std::env::var_os("RR_DISPOSABLE_ROOT").unwrap());
        let coordinator = fs::read(root.join("Silkroad.exe"))?;
        let (one, id) = prepare_with(&root, |_| Ok(false))?;
        assert_eq!(id, "GSRO");
        assert_eq!(one, root);
        assert_eq!(coordinator, fs::read(root.join("Silkroad.exe"))?);
        let pack = root.join("Media.pk2");
        let before = pack.metadata()?.modified()?;
        let handle = File::options().read(true).share_mode(1).open(&pack)?;
        assert_eq!(locked(&root)?, Some(public()));
        assert!(prepare_with(&root, |_| Ok(false)).is_err());
        let local = extra(&root, true, |id| Ok(id == "GSRO"))?;
        let third = extra(&root, false, |id| Ok(id == "GSRO" || id == "L002"))?;
        assert_eq!(local.parent(), Some(root.as_path()));
        assert_eq!(third.parent(), Some(root.as_path()));
        assert!(!root.join("RustyRoad-Local").exists());
        assert!(profile::matches_target(&root, &public())?);
        profile::check_local(&root)?;
        assert_eq!(before, pack.metadata()?.modified()?);
        drop(handle);
        assert!(locked(&root)?.is_none());
        prepare_with(&root, |_| Ok(false))?;
        assert_eq!(before, pack.metadata()?.modified()?);
        Ok(())
    }
}
