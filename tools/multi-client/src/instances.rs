//! Independent local 1.696 profiles. Never replace an installed game file.
use crate::{profile, servers, wide};
use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND},
    System::Threading::{OpenSemaphoreW, SYNCHRONIZATION_SYNCHRONIZE},
};

const PRIMARY: &str = "52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34";
const SECOND: &str = "02f5b4f8c7edc1b4b4511234fa3466f28727dcb000f59a9f97454288e8bdadd6";
pub(crate) const PROFILE_OFFSET: usize = 17_004_398;
const GAME_SIZE: usize = 20_665_840;
// Keep in sync with tools/launcher-patcher/src/report.rs (Global 1.696).
const REPORT: usize = 17_190_900;
const ORIGINAL_URL: &str = "https://bit.ly/Silkroad_FB_ins";
const BROWSER: usize = 0x1065034;
const ORIGINAL_PREFIX: &str = "microsoft-edge:";

pub(crate) fn active(id: &str) -> Result<bool> {
    let name = wide(format!(r"Global\Silkroad Client {id}"));
    unsafe {
        let handle = OpenSemaphoreW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        if !handle.is_null() {
            CloseHandle(handle);
            return Ok(true);
        }
        match GetLastError() {
            ERROR_FILE_NOT_FOUND => Ok(false),
            ERROR_ACCESS_DENIED => Ok(true),
            _ => bail!("Could not check the running game profiles."),
        }
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

// Validate both editable fields first, then hash the entire original image.
// Nothing from the install directory (including backups) supplies a trusted hash.
fn verify(bytes: &[u8]) -> Result<(usize, bool)> {
    ensure!(bytes.len() == GAME_SIZE, "Unsupported game file size.");
    let url = utf16(ORIGINAL_URL);
    let prefix = utf16(ORIGINAL_PREFIX);
    let slot = &bytes[REPORT..REPORT + url.len()];
    let scheme = &bytes[BROWSER..BROWSER + prefix.len()];
    let patched = slot != url;
    if patched {
        let units: Vec<_> = slot
            .as_chunks::<2>().0.iter()
            .map(|u| u16::from_le_bytes([u[0], u[1]]))
            .collect();
        let text = String::from_utf16(&units)?;
        let host = text
            .trim_end_matches('\0')
            .strip_prefix("https://")
            .and_then(|s| s.strip_suffix("/b"))
            .context("Invalid report link.")?;
        ensure!(
            host.is_ascii() && host == host.trim(),
            "Invalid report host."
        );
        profile::Target::parse(host, "443")?;
    }
    ensure!(
        scheme == prefix || (patched && scheme.iter().all(|&b| b == 0)),
        "Unrecognized game browser settings."
    );
    let mut normalized = bytes.to_vec();
    let secure = crate::shop_tls::configure(&mut normalized, false)?;
    ensure!(!secure || patched, "Incomplete shop patch.");
    let bytes = normalized.as_slice();
    let mut hash = Sha256::new();
    hash.update(&bytes[..REPORT]);
    hash.update(&url);
    hash.update(&bytes[REPORT + url.len()..BROWSER]);
    hash.update(&prefix);
    hash.update(&bytes[BROWSER + prefix.len()..]);
    let installed = match format!("{:x}", hash.finalize()).as_str() {
        PRIMARY => 1,
        SECOND => 2,
        _ => bail!("Use the supported Global 1.696 game or its RustyRoad patch. No files changed."),
    };
    Ok((installed, patched))
}

// Keep the two original identifiers compatible with 1.0/1.1. The game reads
// four UTF-16 units. Use the remaining printable base-36 names in order.
pub(crate) fn identifier(n: usize) -> Result<String> {
    if n == 1 {
        return Ok("GSRO".into());
    }
    if n == 2 {
        return Ok("L002".into());
    }
    let mut value = n;
    let mut bytes = [0; 4];
    for c in bytes.iter_mut().rev() {
        *c = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"[value % 36];
        value /= 36;
    }
    ensure!(value == 0, "All game profile identifiers are in use.");
    Ok(String::from_utf8(bytes.to_vec())?)
}

pub(crate) fn free_profile(in_use: impl Fn(&str) -> Result<bool>) -> Result<usize> {
    for n in 1.. {
        let id = identifier(n)?;
        if n > 2 && matches!(id.as_str(), "GSRO" | "L002") {
            continue;
        }
        if !in_use(&id)? {
            return Ok(n);
        }
    }
    unreachable!()
}

pub(crate) fn publish(root: &Path, path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    // Publish a complete file without overwriting an existing executable.
    let temp = root.join(format!("RustyRoad-Profile-{}.tmp", std::process::id()));
    let mut out = fs::File::create_new(&temp)?;
    let result = (|| -> std::io::Result<()> {
        out.write_all(data)?;
        out.sync_all()?;
        drop(out);
        fs::hard_link(&temp, path)
    })();
    let _ = fs::remove_file(&temp);
    result
        .context("Could not create a game profile in this folder. Use a writable NTFS game folder.")
}

pub(crate) fn set_profile(bytes: &mut [u8], n: usize) -> Result<()> {
    let (_, patched) = verify(bytes)?;
    let id = identifier(n)?;
    for (pair, unit) in bytes[PROFILE_OFFSET..PROFILE_OFFSET + 8]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(id.encode_utf16())
    {
        pair.copy_from_slice(&unit.to_le_bytes());
    }
    if n <= 2 {
        ensure!(
            verify(bytes)? == (n, patched),
            "Game profile verification failed."
        );
    }
    Ok(())
}

fn select(root: &Path, n: usize, confirm: &impl Fn(&str) -> bool) -> Result<PathBuf> {
    let standard = root.join("sro_client.exe");
    ensure!(
        standard.metadata()?.len() == GAME_SIZE as u64,
        "Unsupported game file size."
    );
    let mut bytes = fs::read(&standard).context("Could not check the installed game profile.")?;
    let (installed, patched) = verify(&bytes)?;
    if installed == n {
        return Ok(standard);
    }
    // A re-patch or Restore must never overwrite a user's existing profiles.
    let suffix = if patched {
        format!("-{}", &digest(&bytes)[..12])
    } else {
        String::new()
    };
    let path = root.join(format!("RustyRoad-Profile{n}{suffix}.exe"));
    set_profile(&mut bytes, n)?;
    if path.try_exists()? {
        ensure!(
            fs::read(&path)? == bytes,
            "The existing profile {n} has changed. Check {} before trying again.",
            path.display()
        );
    } else {
        ensure!(confirm(&format!("Create game profile {n}?\n\nRusty will create RustyRoad-Profile{n}.exe (20 MB) with a separate window identifier. This modified copy will not have a valid publisher signature. The original game stays unchanged.")), "Profile setup cancelled.");
        publish(root, &path, &bytes)?;
    }
    Ok(path)
}

pub fn prepare(
    root: &Path,
    target: Option<&profile::Target>,
    confirm: impl Fn(&str) -> bool,
) -> Result<PathBuf> {
    let Some(target) = target else {
        ensure!(
            !servers::busy(root)?,
            "Close the game using this folder before restoring its server."
        );
        profile::prepare(root, None)?;
        return Ok(root.join("sro_client.exe"));
    };
    let n = free_profile(active)?;
    let exe = select(root, n, &confirm)?;
    servers::prepare(root, exe, target, confirm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_free_slots_beyond_two_and_reuses_holes() -> Result<()> {
        assert_eq!(free_profile(|id| Ok(matches!(id, "GSRO" | "L002")))?, 3);
        assert_eq!(free_profile(|id| Ok(matches!(id, "GSRO" | "0003")))?, 2);
        assert_eq!(free_profile(|id| Ok(id != "0100"))?, 1296);
        Ok(())
    }
    #[test]
    #[ignore = "requires a patched game and a stock second profile"]
    fn patched_installation() -> Result<()> {
        let root = std::env::temp_dir().join(format!("rr-patched-{}", std::process::id()));
        fs::create_dir(&root)?;
        let original = root.join("sro_client.exe");
        let legacy = root.join("RustyRoad-Profile2.exe");
        let game = fs::read(std::env::var_os("RR_FIRST").unwrap())?;
        let second = fs::read(std::env::var_os("RR_SECOND").unwrap())?;
        assert_eq!(verify(&game)?, (1, true));
        assert_eq!(verify(&second)?, (2, false));
        fs::write(&original, &game)?;
        fs::write(&legacy, &second)?;
        assert_eq!(select(&root, 1, &|_| panic!())?, original);
        assert!(select(&root, 2, &|_| false).is_err());
        let alt = select(&root, 2, &|_| true)?;
        assert_ne!(legacy, alt);
        assert_eq!(select(&root, 2, &|_| panic!())?, alt);
        let third = select(&root, 3, &|_| true)?;
        for (file, id) in [(&alt, "L002"), (&third, "0003")] {
            let mut expected = game.clone();
            expected[PROFILE_OFFSET..PROFILE_OFFSET + 8].copy_from_slice(&utf16(id));
            assert_eq!(fs::read(file)?, expected);
        }
        fs::write(&alt, b"modified")?;
        assert!(select(&root, 2, &|_| true).is_err());
        assert_eq!(fs::read(&alt)?, b"modified");
        assert_eq!(fs::read(&legacy)?, second);
        assert_eq!(fs::read(&original)?, game);
        let mut other = game.clone();
        for index in [0, 0x93dc42, 0x9e0ad1, 0xc0b94c, PROFILE_OFFSET, REPORT, BROWSER, GAME_SIZE - 1] {
            other[index] ^= 1;
            assert!(verify(&other).is_err());
            other[index] ^= 1;
        }
        let slot = &mut other[REPORT..REPORT + ORIGINAL_URL.len() * 2];
        slot.fill(0);
        let link = utf16("https://example.org/b");
        slot[..link.len()].copy_from_slice(&link);
        fs::write(&original, &other)?;
        let switched = select(&root, 2, &|_| true)?;
        assert_ne!(switched, alt);
        assert_eq!(verify(&fs::read(&switched)?)?, (2, true));
        let mut stock = second.clone();
        stock[PROFILE_OFFSET..PROFILE_OFFSET + 8].copy_from_slice(&utf16("GSRO"));
        fs::write(&original, &stock)?;
        assert_eq!(select(&root, 2, &|_| panic!())?, legacy);
        assert_eq!(fs::read(&original)?, stock);
        for path in [switched, alt, third, original, legacy] {
            fs::remove_file(path)?;
        }
        fs::remove_dir(root)?;
        Ok(())
    }

    #[test]
    #[ignore = "requires a patched installation and free disk for a temporary Media.pk2"]
    fn patched_pack_and_profiles() -> Result<()> {
        let game = PathBuf::from(std::env::var_os("RR_FIRST").unwrap());
        let root = std::env::temp_dir().join(format!("rr-pack-{}", std::process::id()));
        fs::create_dir(&root)?;
        let pack = root.join("Media.pk2");
        let primary = root.join("sro_client.exe");
        fs::copy(&game, &primary)?;
        fs::copy(game.with_file_name("Media.pk2"), &pack)?;
        let target = profile::Target::parse(profile::LOCAL, "15778")?;
        let first = select(&root, 1, &|_| panic!())?;
        assert_eq!(
            servers::prepare(&root, first, &target, |_| panic!())?,
            primary
        );
        assert!(profile::matches_target(&root, &target)?);
        assert_eq!(profile::Target::saved(&root), target);
        assert!(!profile::matches_target(&root, &profile::Target::parse(profile::LOCAL, "15779")?)?);
        let running = fs::File::open(&pack)?;
        for n in [2, 3] {
            let profile = select(&root, n, &|_| true)?;
            assert_eq!(
                servers::prepare(&root, profile.clone(), &target, |_| panic!())?,
                profile
            );
            fs::remove_file(profile)?;
        }
        drop(running);
        prepare(&root, None, |_| panic!())?;
        assert_eq!(fs::read(&primary)?, fs::read(game)?);
        for entry in fs::read_dir(&root)? {
            fs::remove_file(entry?.path())?;
        }
        fs::remove_dir(root)?;
        Ok(())
    }

    #[test]
    #[ignore = "requires the two verified local profiles"]
    fn verified_pair() -> Result<()> {
        let a = PathBuf::from(std::env::var_os("RR_STOCK").unwrap());
        let b = PathBuf::from(std::env::var_os("RR_SECOND").unwrap());
        let root = std::env::temp_dir().join(format!("rr-test-profile-{}", std::process::id()));
        fs::create_dir(&root)?;
        let original = root.join("sro_client.exe");
        fs::copy(&a, &original)?;
        assert_eq!(select(&root, 1, &|_| false)?, original);
        assert!(select(&root, 2, &|_| false).is_err());
        let alt = select(&root, 2, &|_| true)?;
        assert_eq!(digest(&fs::read(&alt)?), digest(&fs::read(&b)?));
        assert_eq!(select(&root, 2, &|_| true)?, alt);
        assert_eq!(select(&root, 1, &|_| false)?, original);
        let third = select(&root, 3, &|_| true)?;
        let bytes = fs::read(&third)?;
        let input = fs::read(&original)?;
        assert_eq!(&bytes[..PROFILE_OFFSET], &input[..PROFILE_OFFSET]);
        assert_eq!(
            &bytes[PROFILE_OFFSET..PROFILE_OFFSET + 8],
            b"0\x000\x000\x003\x00"
        );
        assert_eq!(&bytes[PROFILE_OFFSET + 8..], &input[PROFILE_OFFSET + 8..]);
        assert_eq!(select(&root, 3, &|_| panic!())?, third);
        fs::remove_file(third)?;
        let installed = a.parent().unwrap();
        let current = profile::Target::saved(installed);
        assert!(profile::matches_target(installed, &current)?);
        let mut wrong = current.clone();
        wrong.port = if current.port == 1 { 2 } else { 1 };
        assert!(!profile::matches_target(installed, &wrong)?);
        fs::write(&alt, b"unrelated")?;
        assert!(select(&root, 2, &|_| true).is_err());
        assert_eq!(fs::read(&alt)?, b"unrelated");
        assert_eq!(fs::read(&original)?, fs::read(a)?);
        fs::remove_file(alt)?;
        fs::remove_file(original)?;
        fs::remove_dir(root)?;
        Ok(())
    }
}
