#![windows_subsystem = "windows"]
mod journal;
mod mall;
mod profile;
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
    Ok(bytes)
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
    let tmp = root.join(format!("RustyRoad-{}.tmp", std::process::id()));
    let mut f = fs::File::create_new(&tmp)?;
    let result = (|| -> Result<()> {
        f.write_all(&new)?;
        f.sync_all()?;
        drop(f);
        ensure!(fs::read(&tmp)? == new);
        // Replace first, restoring the previous launcher on any pack failure.
        fs::rename(&tmp, &path).context("Close Silkroad.exe before patching")?;
        if let Err(err) = profile::prepare_web(root, target, host) {
            journal::save(&path, &old).context("Restore the launcher from the saved original")?;
            return Err(err);
        }
        journal::save(&stamp, format!("{:X}", Sha256::digest(&new)).as_bytes())?;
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
            let t = Target::saved(&root());
            SetDlgItemTextW(h, 101, wide(&t.host).as_ptr());
            SetDlgItemTextW(h, 102, wide(&t.port.to_string()).as_ptr());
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
            let msg = match result {
                Ok(()) if id == 104 => "Original launcher and gateway and shop settings restored.".into(),
                Ok(()) => "Launcher, gateway and Item Mall configured. Open Silkroad.exe to check for updates.".into(),
                Err(e) => format!("{e:#}"),
            };
            MessageBoxW(
                h,
                wide(&msg).as_ptr(),
                wide("RustyRoad Launcher Patcher").as_ptr(),
                MB_OK,
            );
            1
        },
        _ => 0,
    }
}
fn main() {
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
        patch(root, None, "").unwrap();
    }
    let read = || profile::settings(&mut fs::File::open(root.join("Media.pk2")).unwrap()).unwrap();
    let baseline = read();
    let orig = fs::read(root.join("silkroad.exe")).unwrap();
    let target = Target::parse("pepmedia.duckdns.org", "15779").unwrap();
    patch(root, Some(&target), &target.host).unwrap();
    assert!(profile::matches_target(root, &target).unwrap());
    let check = |host: &str| {
        let data = read().2;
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
    assert_eq!(read(), baseline);
    assert_eq!(orig, fs::read(root.join("silkroad.exe")).unwrap());
    patch(root, Some(&t), &target.host).unwrap();
    assert!(profile::matches_target(root, &t).unwrap());
    check(&target.host);
}
