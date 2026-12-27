//! Isolated updater installations. No writable archive is shared with a game.
use crate::{
    instances, journal,
    profile::{self, Target},
    servers,
};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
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
const DISPLAY_FILES: &[&str] = &[
    "SROptionSet.dat",
    "wndpos.dat",
    "SRExtQSOption.dat",
    "SRExtQSOption2.dat",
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

fn copy(source: &Path, to: &Path) -> Result<()> {
    ordinary(source, false)?;
    let mut from = File::open(source)?;
    let mut dest = File::create_new(to)?;
    ensure!(
        io::copy(&mut from, &mut dest)? == from.metadata()?.len(),
        "Incomplete copy"
    );
    dest.sync_all()?;
    Ok(())
}

fn web(t: &Target) -> &str {
    if t.host == profile::LOCAL || t.host == "localhost" {
        profile::PUBLIC
    } else {
        &t.host
    }
}

fn slot(root: &Path, t: &Target) -> PathBuf {
    let key = format!("{:x}", Sha256::digest(format!("{}:{}", t.host, t.port)));
    root.join(format!("RustyRoad-{}-1", &key[..16]))
}

fn initialize(root: &Path, dir: &Path, t: &Target) -> Result<()> {
    // Publish only after every copy and gateway read-back succeeds.
    let tmp = root.join(format!(
        "RustyRoad-Copy-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::create_dir(&tmp)?;
    let result = (|| -> Result<()> {
        for name in FILES {
            copy(&root.join(name), &tmp.join(name)).with_context(|| format!("Copying {name}"))?;
        }
        for name in ["Setting", "Dump", "TempPath", "RD"] {
            fs::create_dir(tmp.join(name))?;
        }
        // Seed only saved display preferences. Do not copy account-specific data.
        for name in DISPLAY_FILES {
            let source = root.join("Setting").join(name);
            if source.is_file() {
                copy(&source, &tmp.join("Setting").join(name))?;
            }
        }
        rusty_launcher_patcher::prepare_private(&tmp, &t.host, t.port, web(t))?;
        ensure!(profile::matches_target(&tmp, t)?, "Gateway verification failed.");
        // The updater stores its own preference in RustyRoad-Owner.txt.
        // Save the verified route for the coordinator before publishing the folder.
        journal::save(
            &tmp.join("RustyRoad-Direct.txt"),
            format!("{}:{}", t.host, t.port).as_bytes(),
        )?;
        copy(&tmp.join("sro_client.exe"), &tmp.join(BASE))?;
        fs::rename(&tmp, dir)?;
        Ok(())
    })();
    if result.is_err() {
        // Only our newly created, unpublished staging directory.
        if tmp.parent() == Some(root) && ordinary(&tmp, true).is_ok() {
            let _ = fs::remove_dir_all(&tmp);
        }
    }
    result
}

#[cfg(not(test))]
pub(crate) fn prepare(root: &Path, t: &Target, consent: impl FnOnce(u64) -> bool) -> Result<(PathBuf, String)> {
    prepare_with(root, t, consent, instances::active)
}

fn prepare_with(
    root: &Path,
    t: &Target,
    consent: impl FnOnce(u64) -> bool,
    in_use: impl Fn(&str) -> Result<bool>,
) -> Result<(PathBuf, String)> {
    let dir = slot(root, t);
    ensure!(
        locked(root)?.is_none(),
        "Use Start another client while a game is open."
    );
    if !dir.try_exists()? {
        rusty_launcher_patcher::check_installation(root)?;
        let mut total = 0;
        for file in FILES {
            total += root
                .join(file)
                .metadata()
                .with_context(|| format!("Missing {file}"))?
                .len();
        }
        ensure!(consent(total.div_ceil(1024 * 1024)), "Setup cancelled.");
        initialize(root, &dir, t)?;
    }
    ordinary(&dir, true)?;
    ensure!(
        Target::saved(&dir) == *t && dir.join("RustyRoad-Direct.txt").is_file(),
        "Unexpected server in saved folder."
    );
    ensure!(!running(&dir)?, "Close all clients using these files before updating.");
    for name in FILES.iter().copied().chain([BASE, "Silkroad.exe"]) {
        let path = dir.join(name);
        ordinary(&path, false)?;
        if name.ends_with(".pk2") {
            ensure!(
                journal::identity(&File::open(path)?)? != journal::identity(&File::open(root.join(name))?)?,
                "Server archive shares files with the original installation."
            );
        }
    }
    let mut image = fs::read(dir.join(BASE))?;
    let n = instances::free_profile(in_use)?;
    instances::set_profile(&mut image, n)?;
    let game = dir.join("sro_client.exe");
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
    rusty_launcher_patcher::verify_private(&dir, web(t))?;
    profile::prepare(&dir, Some(t))?;
    ensure!(
        profile::matches_target(&dir, t)?,
        "Wrong gateway. Check DNS and try again."
    );
    if changed {
        journal::save(&game, &image)?;
    }
    Ok((dir, instances::identifier(n)?))
}

const LOOPBACK: &str = "RustyRoad-Local";
fn running(dir: &Path) -> Result<bool> {
    let local = dir.join(LOOPBACK);
    Ok(servers::busy(dir)? || (local.join("Media.pk2").try_exists()? && servers::busy(&local)?))
}

// Recover the lock even when the strip was closed and reopened mid-game.
pub(crate) fn locked(root: &Path) -> Result<Option<Target>> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with("RustyRoad-") || !entry.file_type()?.is_dir() {
            continue;
        }
        let dir = entry.path();
        if !dir.join(BASE).is_file() {
            continue;
        }
        ordinary(&dir, true)?;
        let target = Target::saved(&dir);
        if slot(root, &target) == dir && running(&dir)? {
            return Ok(Some(target));
        }
    }
    Ok(None)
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

fn share_display(dir: &Path, local: &Path) -> Result<()> {
    let settings = dir.join("Setting");
    let local_settings = local.join("Setting");
    ordinary(&settings, true)?;
    ordinary(&local_settings, true)?;
    for name in DISPLAY_FILES {
        let file = settings.join(name);
        if file.is_file() {
            ordinary(&file, false)?;
            servers::link(&file, &local_settings, true)?;
        }
    }
    ordinary(&dir.join("silkcfg.dat"), false)?;
    servers::link(&dir.join("silkcfg.dat"), local, true)
}

// One local connection record per updated installation. Never run an updater
// in this view. Only Media contains gateway data. The large packs are links.
fn local_view(dir: &Path, exe: &Path) -> Result<PathBuf> {
    let local = dir.join(LOOPBACK);
    let t = Target::parse(profile::LOCAL, &local_port().to_string())?;
    if !local.try_exists()? {
        fs::create_dir(&local)?;
    }
    ordinary(&local, true)?;
    let pack = local.join("Media.pk2");
    let source = dir.join("Media.pk2");
    let stamp = local.join("RustyRoad-Source.json");
    let metadata = source.metadata()?;
    let version = serde_json::to_vec(&(
        journal::identity(&File::open(&source)?)?,
        metadata.len(),
        metadata.last_write_time(),
    ))?;
    let busy = pack.try_exists()? && servers::busy(&local)?;
    let game = servers::link_game(dir, exe, &local, !busy && stamp.is_file())?;
    if pack.try_exists()? {
        ordinary(&pack, false)?;
        ensure!(
            journal::identity(&File::open(&source)?)? != journal::identity(&File::open(&pack)?)?,
            "Local Media must be independent."
        );
    }
    if !pack.is_file() || fs::read(&stamp).ok().as_ref() != Some(&version) {
        ensure!(
            !busy,
            "Close the old local client before refreshing its gateway settings."
        );
        let temp = local.join(format!("Media-{}.tmp", std::process::id()));
        let result = (|| -> Result<()> {
            copy(&source, &temp)?;
            fs::rename(&temp, &pack)?;
            profile::prepare(&local, Some(&t))?;
            journal::save(&stamp, &version)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result?;
    }
    for name in ["Setting", "Dump", "RD"] {
        if !local.join(name).try_exists()? {
            fs::create_dir(local.join(name))?;
        }
        ordinary(&local.join(name), true)?;
    }
    if !busy {
        share_display(dir, &local)?;
    }
    if !busy && !profile::matches_target(&local, &t)? {
        profile::prepare(&local, Some(&t))?;
    }
    ensure!(
        profile::matches_target(&local, &t)?,
        "Close the old localhost session before changing the local gateway."
    );
    Ok(game)
}

pub(crate) fn extra(
    root: &Path,
    t: &Target,
    localhost: bool,
    in_use: impl Fn(&str) -> Result<bool>,
) -> Result<PathBuf> {
    let dir = slot(root, t);
    ensure!(
        locked(root)?.as_ref() == Some(t),
        "The original game closed. Load the server again."
    );
    let mut image = fs::read(dir.join(BASE))?;
    let n = instances::free_profile(in_use)?;
    instances::set_profile(&mut image, n)?;
    let digest = format!("{:x}", Sha256::digest(&image));
    let exe = dir.join(format!("RustyRoad-Profile{n}-{}.exe", &digest[..12]));
    if !exe.try_exists()? {
        instances::publish(&dir, &exe, &image)?;
    }
    ordinary(&exe, false)?;
    ensure!(fs::read(&exe)? == image, "The saved game profile has changed.");
    if localhost && (t.host != profile::LOCAL || t.port != local_port()) {
        return local_view(&dir, &exe);
    }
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
    fn localhost_reuses_graphics_and_layout_without_copying_account_files() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("rusty-graphics-{}", std::process::id()));
        let view = dir.join(LOOPBACK);
        fs::create_dir(&dir)?;
        fs::create_dir(dir.join("Setting"))?;
        fs::create_dir(&view)?;
        fs::create_dir(view.join("Setting"))?;
        fs::write(dir.join("silkcfg.dat"), b"resolution")?;
        fs::write(dir.join("Setting/private.dat"), b"test")?;
        for name in DISPLAY_FILES {
            fs::write(dir.join("Setting").join(name), b"saved")?;
            fs::write(view.join("Setting").join(name), b"defaults")?;
        }
        share_display(&dir, &view)?;
        assert!(!view.join("Setting/private.dat").exists());
        assert_eq!(fs::read(view.join("silkcfg.dat"))?, b"resolution");
        for name in DISPLAY_FILES {
            let local = view.join("Setting").join(name);
            assert_eq!(fs::read(&local)?, b"saved");
            fs::write(&local, b"edited")?;
            assert_eq!(fs::read(dir.join("Setting").join(name))?, b"edited");
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn server_folders_are_independent() {
        let root = Path::new("game");
        let a = Target::parse("127.0.0.1", "15779").unwrap();
        let b = Target::parse("127.0.0.1", "15778").unwrap();
        let c = Target::parse("example.net", "15779").unwrap();
        assert_ne!(slot(root, &a), slot(root, &b));
        assert_ne!(slot(root, &a), slot(root, &c));

        assert_eq!(web(&a), profile::PUBLIC);
        assert_eq!(web(&c), "example.net");
    }

    #[test]
    #[ignore = "Read-only check with the public game running in the disposable fixture"]
    fn running_game_reserves_its_real_profile() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("RR_DISPOSABLE_ROOT").unwrap());
        let public = Target::parse(profile::PUBLIC, "15779")?;
        let local = Target::parse(profile::LOCAL, &local_port().to_string())?;
        let first = slot(&root, &public);
        assert!(servers::busy(&first)?);
        assert!(instances::active("GSRO")?);
        assert!(profile::matches_target(&first, &public)?);
        let second = first.join(LOOPBACK);
        assert!(profile::matches_target(&second, &local)?);
        for name in DISPLAY_FILES {
            let settings = first.join("Setting").join(name);
            if settings.is_file() {
                assert_eq!(
                    journal::identity(&File::open(settings)?)?,
                    journal::identity(&File::open(second.join("Setting").join(name))?)?
                );
            }
        }
        assert_eq!(
            journal::identity(&File::open(first.join("silkcfg.dat"))?)?,
            journal::identity(&File::open(second.join("silkcfg.dat"))?)?
        );
        let mut image = fs::read(first.join(BASE))?;
        let n = instances::free_profile(instances::active)?;
        assert_ne!(n, 1);
        instances::set_profile(&mut image, n)?;
        assert_ne!(instances::identifier(n)?, "GSRO");
        Ok(())
    }

    #[test]
    #[ignore = "requires RR_DISPOSABLE_ROOT and space for a server folder and one local Media pack"]
    fn real_archives_stay_separate() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let root = PathBuf::from(std::env::var_os("RR_DISPOSABLE_ROOT").unwrap());
        let a = Target::parse(profile::PUBLIC, "15779")?;
        let b = Target::parse(profile::LOCAL, &local_port().to_string())?;
        let (one, id) = prepare_with(&root, &a, |_| true, |_| Ok(false))?;
        assert_eq!(id, "GSRO");
        let handle = File::options().read(true).share_mode(1).open(one.join("Media.pk2"))?;
        assert!(servers::busy(&one)?);
        assert_eq!(locked(&root)?, Some(a.clone()));
        assert!(prepare_with(&root, &b, |_| panic!("offered full copy"), |_| Ok(false)).is_err());
        let other = extra(&root, &a, false, |id| Ok(id == "GSRO"))?;
        assert_eq!(other.parent(), Some(one.as_path()));
        let local = extra(&root, &a, true, |id| Ok(id == "GSRO" || id == "L002"))?;
        let two = local.parent().unwrap();
        assert_eq!(Target::saved(&one), a);
        assert_eq!(Target::saved(two), b);
        assert!(profile::matches_target(&one, &a)? && profile::matches_target(two, &b)?);
        assert!(!profile::matches_target(&one, &b)? && !profile::matches_target(two, &a)?);
        for name in FILES.iter().filter(|s| s.ends_with(".pk2")) {
            assert_eq!(
                journal::identity(&File::open(one.join(name))?)? == journal::identity(&File::open(two.join(name))?)?,
                *name != "Media.pk2"
            );
        }
        let local_running = File::options().read(true).share_mode(1).open(two.join("Media.pk2"))?;
        drop(handle);
        assert_eq!(locked(&root)?, Some(a.clone()));
        assert_eq!(
            extra(&root, &a, false, |id| Ok(id == "0003"))?.parent(),
            Some(one.as_path())
        );
        assert_eq!(extra(&root, &a, true, |id| Ok(id == "0003"))?.parent(), Some(two));
        drop(local_running);
        assert!(locked(&root)?.is_none());
        let (reused, id) = prepare_with(&root, &a, |_| panic!(), |id| Ok(id == "GSRO" || id == "L002"))?;
        assert_eq!(id, "0003");
        assert_eq!(reused, one);
        assert_eq!(prepare_with(&root, &a, |_| panic!(), |_| Ok(false))?.1, "GSRO");
        let _running = File::options().read(true).share_mode(1).open(one.join("Media.pk2"))?;
        assert_eq!(extra(&root, &a, true, |id| Ok(id == "GSRO"))?.parent(), Some(two));
        Ok(())
    }
}
