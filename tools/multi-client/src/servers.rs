//! The game reads its gateway from Media.pk2. Never edit a running game's pack.
use crate::{
    journal,
    profile::{self, Target},
};
use anyhow::{ensure, Context, Result};
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;

const MARKER: &str = "RustyRoad-Media.json";
const PACK: &str = "Media.pk2";

pub fn busy(root: &Path) -> Result<bool> {
    match OpenOptions::new().read(true).share_mode(0).open(root.join(PACK)) {
        Ok(_) => Ok(false),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) => Ok(true),
        Err(e) => Err(e.into()),
    }
}

pub(crate) fn link(source: &Path, dir: &Path, refresh: bool) -> Result<()> {
    let dest = dir.join(source.file_name().unwrap());
    if dest.try_exists()? {
        let current = journal::identity(&File::open(&dest)?)?;
        if current != journal::identity(&File::open(source)?)? {
            // The updater can atomically replace a file, leaving a link to its old
            // contents. Only the idle, launcher-owned localhost view may refresh.
            ensure!(
                refresh && !dest.symlink_metadata()?.file_type().is_symlink(),
                "Game files changed. Close all games and rename the affected server folder before rebuilding."
            );
            let staging = dir.join(format!("link-{}.tmp", std::process::id()));
            fs::hard_link(source, &staging)?;
            if let Err(e) = fs::rename(&staging, &dest) {
                let _ = fs::remove_file(&staging);
                return Err(e.into());
            }
        }
    } else {
        fs::hard_link(source, dest).context("Use a writable NTFS game folder or two separate installs.")?;
    }
    Ok(())
}

fn copy_new(source: &Path, destination: &Path) -> Result<()> {
    let mut input = File::open(source)?;
    let mut output = File::create_new(destination)?;
    let count = io::copy(&mut input, &mut output)?;
    ensure!(count == input.metadata()?.len(), "The game pack changed while copying.");
    output.sync_all()?;
    Ok(())
}

fn secondary(root: &Path, exe: &Path, target: &Target, confirm: impl FnOnce(&str) -> bool) -> Result<PathBuf> {
    // Prefer a matching busy pack even if an earlier server slot is free.
    let mut free = None;
    let mut next = 2usize;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(n) = name
            .to_str()
            .and_then(|s| s.strip_prefix("RustyRoad-Server"))
            .and_then(|s| s.parse::<usize>().ok())
        else {
            continue;
        };
        let dir = entry.path();
        if n < 2 || name != format!("RustyRoad-Server{n}").as_str() {
            continue;
        }
        next = next.max(n.saturating_add(1));
        if !dir.join(MARKER).is_file() {
            continue;
        }
        let expected: [u32; 3] = serde_json::from_slice(&fs::read(dir.join(MARKER))?)?;
        let actual = journal::identity(&File::open(dir.join(PACK))?)?;
        ensure!(
            expected == actual && actual != journal::identity(&File::open(root.join(PACK))?)?,
            "Media.pk2 was replaced in {}. Rename that folder before continuing.",
            dir.display()
        );
        // Patcher Apply/Restore replaces the game file. A secondary folder
        // linked to the prior installation also has its old private Media.
        let client = dir.join("sro_client.exe");
        if client.try_exists()?
            && journal::identity(&File::open(client)?)? != journal::identity(&File::open(root.join("sro_client.exe"))?)?
        {
            continue;
        }
        if busy(&dir)? {
            if profile::matches_target(&dir, target)? {
                return link_game(root, exe, &dir, false);
            }
        } else {
            free = Some(free.map_or(n, |prev: usize| prev.min(n)));
        }
    }
    let name = format!("RustyRoad-Server{}", free.unwrap_or(next));
    let dir = root.join(&name);
    if !dir.try_exists()? {
        let size = root.join(PACK).metadata()?.len().div_ceil(1024 * 1024);
        ensure!(confirm(&format!("Use a different server in this folder?\n\nThe running game needs its current Media.pk2. Create a private copy ({size} MB) in {name} for this server? The other packs share disk space.\n\nFor different game content, use two separate installations.")), "Server setup cancelled.");
        let temp = root.join(format!("RustyRoad-Setup-{}", std::process::id()));
        fs::create_dir(&temp)?;
        let setup = (|| -> Result<()> {
            copy_new(&root.join(PACK), &temp.join(PACK))?;
            let identity = journal::identity(&File::open(temp.join(PACK))?)?;
            journal::save(&temp.join(MARKER), &serde_json::to_vec(&identity)?)?;
            if root.join("silkcfg.dat").is_file() {
                copy_new(&root.join("silkcfg.dat"), &temp.join("silkcfg.dat"))?;
            }
            for folder in ["Setting", "Dump", "RD"] {
                fs::create_dir(temp.join(folder))?;
            }
            fs::rename(&temp, &dir)?;
            Ok(())
        })();
        if setup.is_err() {
            for file in [PACK, MARKER, "silkcfg.dat"] {
                let _ = fs::remove_file(temp.join(file));
            }
            for folder in ["Setting", "Dump", "RD"] {
                let _ = fs::remove_dir(temp.join(folder));
            }
            let _ = fs::remove_dir(&temp);
        }
        setup.context("Could not create the server folder. Check free disk space and folder permissions.")?;
    }
    let game = link_game(root, exe, &dir, false)?;
    profile::prepare(&dir, Some(target))?;
    Ok(game)
}

pub(crate) fn link_game(root: &Path, exe: &Path, dir: &Path, refresh: bool) -> Result<PathBuf> {
    for name in [
        "Data.pk2",
        "Map.pk2",
        "Particles.pk2",
        "Music.pk2",
        "GFXFileManager.dll",
        "dbghelp.dll",
        "msvcp60.dll",
        "srwb.dll",
        "sro_client.exe",
    ] {
        if root.join(name).is_file() {
            link(&root.join(name), dir, refresh)?;
        }
    }
    link(exe, dir, refresh)?;
    Ok(dir.join(exe.file_name().unwrap()))
}

pub fn prepare(root: &Path, exe: PathBuf, target: &Target, confirm: impl FnOnce(&str) -> bool) -> Result<PathBuf> {
    // A global game profile can belong to a different installation. Decide
    // which pack is in use here independently of the window identifier.
    if busy(root)? {
        if profile::matches_target(root, target)? {
            return Ok(exe);
        }
        secondary(root, &exe, target, confirm)
    } else {
        profile::prepare(root, Some(target))?;
        Ok(exe)
    }
}
#[test]
fn only_idle_managed_views_refresh_replaced_links() -> Result<()> {
    let root = std::env::temp_dir().join(format!("rr-link-{}", std::process::id()));
    let view = root.join("local");
    fs::create_dir(&root)?;
    fs::create_dir(&view)?;
    let source = root.join("Data.pk2");
    fs::write(&source, b"previous")?;
    link(&source, &view, false)?;
    journal::save(&source, b"updated")?;
    assert!(link(&source, &view, false).is_err());
    assert_eq!(fs::read(view.join("Data.pk2"))?, b"previous");
    link(&source, &view, true)?;
    assert_eq!(
        journal::identity(&File::open(view.join("Data.pk2"))?)?,
        journal::identity(&File::open(&source)?)?
    );
    fs::remove_file(view.join("Data.pk2"))?;
    fs::remove_file(source)?;
    fs::remove_dir(view)?;
    fs::remove_dir(root)?;
    Ok(())
}
