mod icon;
mod journal;
mod shop_tls;
mod mall;
mod profile;
mod report;
mod skin;
use anyhow::{ensure, Context, Result};
use profile::Target;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

const EXPECTED: &str = "0166E70B247B793ED5EA2A0B21445583D979776A3BD53701ECB66D50905CEC4A";
const STOCK: &str = "RustyRoad-StockLauncher.bak";
fn verify(bytes: &[u8]) -> Result<()> {
    ensure!(format!("{:X}",Sha256::digest(bytes))==EXPECTED,"Unrecognized Silkroad.exe. This patch is only for the verified Global launcher build. No other build is supported.");
    Ok(())
}
fn render(mut bytes: Vec<u8>, host: &str) -> Result<Vec<u8>> {
    verify(&bytes)?;
    Target::parse(host, "443")?;
    // FreeItem used the ring index even after vector disposal. Check unsigned
    // index < (end-start)/4 before writing. On an invalid slot take the
    // existing no-cache exit. Preserve the original wrap and count updates.
    let pos = 0x179ad;
    let original = [
        0x8b, 0x47, 0x28, 0x8b, 0x4f, 0x20, 0x89, 0x1c, 0x88, 0xff, 0x47, 0x20, 0x8b, 0x47, 0x2c, 0x2b, 0x47, 0x28,
        0xc1, 0xf8, 0x02, 0x39, 0x47, 0x20, 0x75, 0x07, 0xc7, 0x47, 0x20, 0, 0, 0, 0,
    ];
    ensure!(bytes[pos..pos + 33] == original);
    bytes[pos..pos + 33].copy_from_slice(&[
        0x8b, 0x47, 0x28, 0x8b, 0x4f, 0x20, 0x8b, 0x57, 0x2c, 0x2b, 0xd0, 0xc1, 0xea, 0x02, 0x3b, 0xca, 0x73, 0x12,
        0x89, 0x1c, 0x88, 0x41, 0x3b, 0xca, 0x72, 0x02, 0x33, 0xc9, 0x89, 0x4f, 0x20, 0x90, 0x90,
    ]);
    let html = format!(
        "<iframe src=\"https://{host}/community/launcher\" width=400 height=300 frameborder=0 scrolling=no></iframe>"
    );
    let mut count = 0;
    for offset in 0..bytes.len() - 220 {
        if !bytes[offset..].starts_with(b"<iframe src=http://") {
            continue;
        }
        let Some(end) = bytes[offset..offset + 220].windows(9).position(|w| w == b"</iframe>") else {
            continue;
        };
        let slot = &mut bytes[offset..offset + end + 9];
        if !slot.windows(20).any(|w| w == b"width=400 height=300") {
            continue;
        }
        ensure!(
            html.len() <= slot.len(),
            "The panel host is too long for the launcher. Use a shorter hostname."
        );
        slot.fill(b' ');
        slot[..html.len()].copy_from_slice(html.as_bytes());
        count += 1;
    }
    ensure!(count == 4, "Unrecognized panel layout.");
    // The original signature covers the stock file only. Ship no signature on the edited copy.
    ensure!(bytes.len() == 0x2eda00 + 0x29f0);
    bytes[0x1c0..0x1c8].fill(0);
    bytes.truncate(0x2eda00);
    brand_version_info(&mut bytes)?;
    // Pass the existing web links to the Windows shell so it uses the
    // user's browser association. Keep the embedded panel unchanged.
    let browser = 0x20bf88;
    let old = wide("IEXPLORE.EXE");
    let shell = wide("explorer.exe");
    ensure!(old.len() == shell.len());
    for (i, ch) in old.iter().enumerate() {
        let start = browser + i * 2;
        let slot = &mut bytes[start..start+2];
        ensure!(slot == ch.to_le_bytes(), "Unexpected launcher browser setting.");
        slot.copy_from_slice(&shell[i].to_le_bytes());
    }
    icon::embed(&mut bytes)?;
    Ok(bytes)
}
// The runtime caption is also a named startup mutex checked by sro_client.
// Brand only FileDescription and ProductName in the verified VERSIONINFO.
fn brand_version_info(bytes: &mut [u8]) -> Result<()> {
    let encode = |s: &str| wide(s).into_iter().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
    let prev = encode("Silkroad Online Launcher");
    let next = encode("RustyRoad Launcher");
    for at in [0x2bf2d8, 0x2bf420] {
        let slot = &mut bytes[at..at + prev.len()];
        ensure!(
            slot == prev && next.len() <= prev.len(),
            "Unexpected launcher metadata."
        );
        slot.fill(0);
        slot[..next.len()].copy_from_slice(&next);
    }
    Ok(())
}

#[test]
fn branding_preserves_game_handoff() {
    let mut image = vec![0u8; 0x2bf500];
    let title = wide("Silkroad Online Launcher")
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    for at in [0x20b938, 0x2bf2d8, 0x2bf420] {
        image[at..at + title.len()].copy_from_slice(&title);
    }
    let runtime = image[..0x2be000].to_vec();
    brand_version_info(&mut image).unwrap();
    assert_eq!(image[..0x2be000], runtime);
    assert!(image[0x2bf2d8..].starts_with(b"R\0u\0s\0t\0y\0"));
    assert!(image[0x2bf420..].starts_with(b"R\0u\0s\0t\0y\0"));
}

/// Fail before prompting for or copying several GiB from an unsupported installation.
pub fn check_installation(root: &Path) -> Result<()> {
    let stock = root.join(STOCK);
    let missing = "Keep the original Global 1.696 Silkroad.exe as RustyRoad-StockLauncher.bak in this folder. See START-HERE.txt.";
    let unsupported = "Unsupported launcher. Update the clean Global installation to 1.696 before saving RustyRoad-StockLauncher.bak. See START-HERE.txt.";
    ensure!(stock.metadata().context(missing)?.len() == 3_081_200, "{unsupported}");
    verify(&fs::read(stock)?).context(unsupported)?;
    report::Game::plan(root, None)
        .context("Expected the Global 1.696 sro_client.exe. Finish the official update before installing RustyRoad. See START-HERE.txt.")?;
    Ok(())
}

#[test]
fn rejects_missing_and_unknown_stock_before_copy() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("rr-stock-check-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let check = || check_installation(&dir).unwrap_err().to_string();
    assert!(check().contains(STOCK));
    fs::write(dir.join(STOCK), b"invalid")?;
    assert!(check().contains("Unsupported launcher"));
    fs::write(dir.join(STOCK), vec![0; 3_081_200])?;
    assert!(check().contains("Unsupported launcher"));
    fs::remove_file(dir.join(STOCK))?;
    fs::remove_dir(dir)?;
    Ok(())
}

pub const UPDATER: &str = "RustyRoad-Update.exe";

/// Prepare the official updater next to the RustyRoad coordinator.
/// Never use the coordinator executable as input to the launcher's patcher.
pub fn prepare_shared(root: &Path, host: &str, port: u16, web: &str) -> Result<()> {
    let target = Target::parse(host, &port.to_string())?;
    let launcher = render(fs::read(root.join(STOCK))?, web)?;
    let game = report::Game::plan(root, Some(web))?;
    profile::prepare_web(root, Some(&target), web)?;
    game.write(root, false)?;
    journal::save(&root.join(UPDATER), &launcher)?;
    Ok(())
}

pub fn verify_shared(root: &Path, host: &str) -> Result<()> {
    let launcher = render(fs::read(root.join(STOCK))?, host)?;
    ensure!(fs::read(root.join(UPDATER))? == launcher,
        "The native launcher changed. Check the updated version before starting.");
    Ok(())
}

fn patch(root: &Path, target: Option<&Target>, host: &str) -> Result<()> {
    let path = root.join("Silkroad.exe");
    let bak = root.join(STOCK);
    let old = fs::read(&path).context("Place this utility next to Silkroad.exe")?;
    let stamp = root.join("RustyRoad-Launcher.sha256");
    let original = if bak.exists() {
        let stock = fs::read(&bak)?;
        verify(&stock)?;
        ensure!(
            old == stock || fs::read_to_string(&stamp).unwrap_or_default() == format!("{:X}", Sha256::digest(&old)),
            "Launcher changed since the previous patch. Check the installed version."
        );
        stock
    } else {
        ensure!(target.is_some(), "No saved launcher found.");
        verify(&old)?;
        old.clone()
    };
    let new = if target.is_some() {
        render(original.clone(), host)?
    } else {
        original.clone()
    };
    if !bak.exists() {
        journal::save(&bak, &original)?;
    }
    let game = report::Game::plan(root, target.map(|_|host))?;
    let icon = icon::Change::plan(root, target.is_some())?;
    let tmp = root.join(format!("RustyRoad-{}.tmp", std::process::id()));
    let mut f = fs::File::create_new(&tmp)?;
    let result = (|| -> Result<()> {
        f.write_all(&new)?;
        f.sync_all()?;
        drop(f);
        ensure!(fs::read(&tmp)? == new);
        // Replace first, restoring the previous launcher on any pack failure.
        fs::rename(&tmp, &path).context("Close Silkroad.exe before patching")?;
        // Persist the new fingerprint before changing Media. A failed fingerprint
        // write must not leave an installation that cannot run Restore.
        let mut game_written=false;
        if let Err(err) = journal::save(&stamp, format!("{:X}", Sha256::digest(&new)).as_bytes())
            .map_err(anyhow::Error::from)
            .and_then(|_| icon.write(root, false))
            .and_then(|_| {game.write(root,false)?;game_written=true;Ok(())})
            .and_then(|_| profile::prepare_web(root, target, host))
        {
            let game_revert=if game_written {game.write(root,true)}else{Ok(())};
            let revert = icon.write(root, true);
            journal::save(&path, &old).context("Restore the launcher from the saved original")?;
            if old != original {
                journal::save(&stamp, format!("{:X}", Sha256::digest(&old)).as_bytes())?;
            }
            revert.context("Check the backup of Silkroad.ico")?;
            game_revert.context("Unable to restore the game shortcut")?;
            return Err(err);
        }
        Ok(())
    })();
    if tmp.exists() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn get(h: HWND, id: i32) -> String {
    let mut buf = [0u16; 300];
    let n = GetDlgItemTextW(h, id, buf.as_mut_ptr(), 300);
    String::from_utf16_lossy(&buf[..n as usize]).trim().to_owned()
}
fn root() -> std::path::PathBuf {
    std::env::current_exe().unwrap().parent().unwrap().to_owned()
}
unsafe extern "system" fn dialog(h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
    match m {
        WM_INITDIALOG => {
            let icon = LoadIconW(GetModuleHandleW(null()), 1usize as *const u16);
            for kind in [ICON_SMALL, ICON_BIG] {
                SendMessageW(h, WM_SETICON, kind as usize, icon as isize);
            }
            let owner = GetParent(h);
            if owner.is_null() {
                let t = Target::saved(&root());
                SetDlgItemTextW(h, 101, wide(&t.host).as_ptr());
                SetDlgItemTextW(h, 102, wide(&t.port.to_string()).as_ptr());
            } else {
                for id in [101, 102] {
                    SetDlgItemTextW(h, id, wide(&get(owner, id)).as_ptr());
                }
                if get(owner, 101) == "127.0.0.1" {
                    SetDlgItemTextW(h, 103, wide(profile::PUBLIC).as_ptr());
                }
            }
            1
        },
        WM_CLOSE => {
            EndDialog(h, 0);
            1
        },
        WM_COMMAND => {
            let id = w & 65535;
            if id == 2 {
                EndDialog(h, 0);
                return 1;
            }
            if id != 1 && id != 104 {
                return 0;
            }
            let result = (|| -> Result<()> {
                if id == 104 {
                    return patch(&root(), None, "");
                }
                let t = Target::parse(&get(h, 101), &get(h, 102))?;
                let panel = get(h, 103);
                let host = if panel.is_empty() {
                    t.host.clone()
                } else {
                    Target::parse(&panel, "443")?.host
                };
                patch(&root(), Some(&t), &host)
            })();
            let success = result.is_ok();
            let msg = match result {
                Ok(()) if id == 104 => "Original launcher, report shortcut, theme, icon and server settings restored.".into(),
                Ok(()) => {
                    "RustyRoad theme, Report a bug shortcut and game settings applied. Open Silkroad.exe to check for updates."
                        .into()
                },
                Err(e) => format!("{e:#}"),
            };
            MessageBoxW(
                h,
                wide(&msg).as_ptr(),
                wide("RustyRoad Launcher Patcher").as_ptr(),
                MB_OK,
            );
            if success && !GetParent(h).is_null() {
                if id == 1 {
                    for field in [101, 102] {
                        SetDlgItemTextW(GetParent(h), field, wide(&get(h, field)).as_ptr());
                    }
                }
                EndDialog(h, id as isize);
            }
            1
        },
        _ => 0,
    }
}
/// # Safety
/// The owner must be a live launcher dialog with server and port controls.
pub unsafe fn setup(owner: HWND) -> isize {
    DialogBoxParamW(GetModuleHandleW(null()), 102usize as *const u16, owner, Some(dialog), 0)
}

pub fn standalone() {
    unsafe {
        DialogBoxParamW(
            GetModuleHandleW(null()),
            101usize as *const u16,
            null_mut(),
            Some(dialog),
            0,
        );
    }
}
#[test]
fn isolated() {
    let Some(dir) = std::env::var_os("OWNER_PATCH_TEST") else {
        return;
    };
    let root = Path::new(&dir);
    assert!(root.ends_with("owner-test"));
    let t = Target::parse("127.0.0.1", "15779").unwrap();
    if root.join(STOCK).exists() {
        // Exercise a direct upgrade from the previously published patcher.
        patch(root, Some(&t), profile::PUBLIC).unwrap();
        assert_eq!(fs::read(root.join("Silkroad.ico")).unwrap(), icon::ICON);
        let upgraded = fs::read(root.join("Silkroad.exe")).unwrap();
        let stock = fs::read(root.join(STOCK)).unwrap();
        assert_eq!(&upgraded[0x20a000..0x20bf88], &stock[0x20a000..0x20bf88]);
        assert_eq!(&upgraded[0x20bfa0..0x20c000], &stock[0x20bfa0..0x20c000]);
        patch(root, None, "").unwrap();
    }
    let read = || profile::settings(&mut fs::File::open(root.join("Media.pk2")).unwrap()).unwrap();
    let baseline = read();
    let original_game=fs::read(root.join("sro_client.exe")).unwrap();
    // Fixture for the multi-client compatibility test in this disposable folder.
    fs::write(root.join("verified-original.bin"), &original_game).unwrap();
    let orig_icon = fs::read(root.join("Silkroad.ico")).ok();
    let orig = fs::read(root.join("silkroad.exe")).unwrap();
    let target = Target::parse("pepmedia.duckdns.org", "15779").unwrap();
    let locked = fs::File::open(root.join("Media.pk2")).unwrap();
    assert!(patch(root, Some(&target), &target.host).is_err());
    drop(locked);
    assert_eq!(orig, fs::read(root.join("Silkroad.exe")).unwrap());
    assert_eq!(orig_icon, fs::read(root.join("Silkroad.ico")).ok());
    patch(root, Some(&target), &target.host).unwrap();
    assert!(profile::matches_target(root, &target).unwrap());
    let check = |host: &str| {
        let (_, _, data, theme, icons) = read();
        assert_ne!(icons,baseline.4);
        let client=fs::read(root.join("sro_client.exe")).unwrap();
        assert!(shop_tls::configure(&mut client.clone(), true).unwrap());
        let mut partial = client.clone();
        partial[0x93dc42] = 0x5d;
        assert!(shop_tls::configure(&mut partial, true).is_err());
        assert_eq!(&client[0x10ae208..0x10ae211], b"https://\0");
        let url=report::address(host).unwrap().encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        assert!(client.windows(url.len()).any(|v|v==url));
        let prefix: Vec<_> = "microsoft-edge:".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(!client.windows(prefix.len()).any(|v| v == prefix));
        assert_eq!(theme, skin::render(host).unwrap());
        assert_eq!(fs::read(root.join("Silkroad.ico")).unwrap(), icon::ICON);
        let exe = fs::read(root.join("Silkroad.exe")).unwrap();
        assert_eq!(&exe[0x20a000..0x20bf88], &orig[0x20a000..0x20bf88]);
        assert_eq!(&exe[0x20bfa0..0x20c000], &orig[0x20bfa0..0x20c000]);
        assert_eq!(exe, render(orig.clone(), host).unwrap());
        let browser: Vec<_> = wide("explorer.exe").into_iter().flat_map(u16::to_le_bytes).collect();
        assert_eq!(&exe[0x20bf88..0x20bf88+browser.len()], browser.as_slice());
        let config = std::str::from_utf8(&data[0]).unwrap();
        assert_eq!(config.matches(&format!("{host}/community/gameMallGate.asp")).count(), 4);
        assert!(config.contains(&format!("{host}/community/mall-preview")));
        for bytes in &data[1..] {
            let txt = String::from_utf16(
                &bytes
                    .chunks_exact(2)
                    .map(|a| u16::from_le_bytes([a[0], a[1]]))
                    .collect::<Vec<_>>(),
            )
            .unwrap();
            assert!(txt.contains(&format!("https://{host}/")));
            for row in txt
                .lines()
                .filter(|r| r.contains("UIIT_STT_SILKMALL_") && r.contains("LINK"))
            {
                assert!(
                    !row.contains("joymax.com")
                        && !row.contains("jcplanet.com")
                        && !row.contains("pmang.com")
                        && !row.contains("gamegami.com")
                );
            }
        }
    };
    check(&target.host);
    patch(root, Some(&t), "shop.example.org").unwrap();
    check("shop.example.org");
    patch(root, None, "").unwrap();
    assert_eq!(fs::read(root.join("Silkroad.ico")).ok(), orig_icon);
    assert_eq!(read(), baseline);
    assert_eq!(original_game,fs::read(root.join("sro_client.exe")).unwrap());
    assert_eq!(orig, fs::read(root.join("silkroad.exe")).unwrap());
    patch(root, Some(&t), &target.host).unwrap();
    assert!(profile::matches_target(root, &t).unwrap());
    check(&target.host);
}
