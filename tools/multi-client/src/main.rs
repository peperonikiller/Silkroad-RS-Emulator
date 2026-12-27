#![windows_subsystem = "windows"]
mod instances;
mod journal;
#[path = "../../launcher-patcher/src/shop_tls.rs"]
mod shop_tls;
mod profile;
mod servers;
use profile::{Target, GATEWAY, LOCAL, PUBLIC};
use std::{
    ffi::OsStr,
    os::windows::{
        ffi::OsStrExt,
        io::{FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Input::KeyboardAndMouse::EnableWindow, Shell::ShellExecuteW, WindowsAndMessaging::*},
};

const FINISHED: u32 = WM_APP + 1;
type Launch = (PathBuf, Vec<OwnedHandle>);
static RESULT: std::sync::Mutex<Option<(i32, Result<Launch, String>)>> =
    std::sync::Mutex::new(None);
thread_local! {
    static HANDOFF: std::cell::RefCell<Vec<OwnedHandle>> = const { std::cell::RefCell::new(Vec::new()) };
}

// Only the short handshake uses the game's global names. A launcher sitting
// at server selection must never hold another folder's startup handles.
fn acquire_startup(names: &[&str], wait: std::time::Duration) -> anyhow::Result<Vec<OwnedHandle>> {
    let until = std::time::Instant::now() + wait;
    loop {
        let mut handles = Vec::new();
        for name in names {
            let wide_name = wide(name);
            let raw = unsafe { CreateMutexW(std::ptr::null(), 0, wide_name.as_ptr()) };
            let status = unsafe { GetLastError() };
            if raw.is_null() {
                anyhow::bail!("Windows could not start the game launcher session ({status}).");
            }
            handles.push(unsafe { OwnedHandle::from_raw_handle(raw) });
            if status == ERROR_ALREADY_EXISTS {
                break;
            }
            if handles.len() == names.len() {
                return Ok(handles);
            }
        }
        drop(handles);
        anyhow::ensure!(
            std::time::Instant::now() < until,
            "Another game is still starting. Wait for its login screen and press Play again."
        );
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}
#[test]
fn overlapping_play_waits_for_handoff_and_releases_locks() {
    use std::time::Duration;
    let a = format!("rr-test-a-{}", std::process::id());
    let b = format!("rr-test-b-{}", std::process::id());
    let names = [a.as_str(), b.as_str()];
    let first = acquire_startup(&names, Duration::ZERO).unwrap();
    assert!(acquire_startup(&names, Duration::ZERO).is_err());
    let handoff = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        drop(first);
    });
    let second = acquire_startup(&names, Duration::from_secs(2)).unwrap();
    handoff.join().unwrap();
    assert_eq!(second.len(), 2);
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
fn folder() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned()
}
fn alert(h: HWND, s: &str) {
    unsafe {
        MessageBoxW(
            h,
            wide(s).as_ptr(),
            wide("RustyRoad Launcher").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}
fn launch(h: HWND, root: &Path, executable: &Path) -> bool {
    // The client requests elevation itself. Leave credentials and login to the game.
    let result = unsafe {
        ShellExecuteW(
            h,
            wide("open").as_ptr(),
            wide(executable).as_ptr(),
            wide(format!("{} /18 0 0 0", h as usize as u32)).as_ptr(),
            wide(root).as_ptr(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result <= 32 {
        alert(h,"Windows did not start the game. Check that you approved the game prompt and that no other copy of this client is running.");
        return false;
    }
    true
}

unsafe fn set(h: HWND, id: i32, s: &str) {
    SetDlgItemTextW(h, id, wide(s).as_ptr());
}
unsafe fn get(h: HWND, id: i32) -> String {
    let mut buf = [0u16; 300];
    let n = GetDlgItemTextW(h, id, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize])
}
unsafe fn select(h: HWND, index: usize) {
    let saved = Target::saved(&folder());
    let (addr, port) = match index {
        0 => (PUBLIC, GATEWAY),
        1 => (LOCAL, GATEWAY),
        3 => (LOCAL, 15778),
        _ if saved.host != PUBLIC && saved.host != LOCAL || saved.port != GATEWAY => {
            (saved.host.as_str(), saved.port)
        }
        _ => ("", GATEWAY),
    };
    set(h, 101, addr);
    set(h, 102, &port.to_string());
    for id in [101, 102] {
        EnableWindow(GetDlgItem(h, id), (index == 2) as i32);
    }
}
unsafe fn init(h: HWND) {
    let saved = Target::saved(&folder());
    let index = match saved.host.as_str() {
        PUBLIC if saved.port == GATEWAY => 0,
        LOCAL if saved.port == GATEWAY => 1,
        LOCAL if saved.port == 15778 => 3,
        _ => 2,
    };
    SendDlgItemMessageW(h, 100, CB_SETCURSEL, index, 0);
    select(h, index);
    EnableWindow(
        GetDlgItem(h, 104),
        folder().join("RustyRoad-Original.json").is_file() as i32,
    );
}
unsafe extern "system" fn dialog(h: HWND, msg: u32, w: WPARAM, _l: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => {
            let icon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1usize as *const u16);
            for size in [ICON_SMALL, ICON_BIG] {
                SendMessageW(h, WM_SETICON, size as usize, icon as isize);
            }
            let root = folder();
            SetWindowTextW(
                h,
                wide(format!(
                    "RustyRoad Launcher   |   {}",
                    root.file_name().unwrap_or_default().to_string_lossy()
                ))
                .as_ptr(),
            );
            for label in [
                "RustyRoad    /    Public server",
                "Local server    /    This computer",
                "Custom server",
                "Local test bridge    /    127.0.0.1:15778",
            ] {
                SendDlgItemMessageW(h, 100, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
            }
            init(h);
            1
        }
        WM_CLOSE => {
            if GetWindowLongPtrW(h, GWLP_USERDATA) != 1 {
                EndDialog(h, 0);
            }
            1
        }
        WM_TIMER if w == 99 => {
            EndDialog(h, 1);
            1
        }
        WM_COMMAND => {
            if GetWindowLongPtrW(h, GWLP_USERDATA) != 0 {
                if w == IDCANCEL as usize {
                    SendMessageW(h, WM_CLOSE, 0, 0);
                }
                return 1;
            }
            let id = (w & 65535) as i32;
            if id == 100 && w >> 16 == CBN_SELCHANGE as usize {
                select(h, SendDlgItemMessageW(h, 100, CB_GETCURSEL, 0, 0) as usize);
            } else if id == IDCANCEL {
                EndDialog(h, 0);
            } else if id == 105 {
                match rusty_launcher_patcher::setup(h) {
                    -1 => alert(h, "Could not open launcher setup."),
                    1 => {
                        SendDlgItemMessageW(h, 100, CB_SETCURSEL, 2, 0);
                        for field in [101, 102] {
                            EnableWindow(GetDlgItem(h, field), 1);
                        }
                        set(h, 103, "Open Silkroad.exe to update before using Play.");
                    }
                    104 => {
                        init(h);
                        set(h, 103, "Launcher restored. Check your server before playing.");
                    }
                    _ => {}
                }
            } else if id == IDOK || id == 104 {
                let target = if id == IDOK {
                    match Target::parse(&get(h, 101), &get(h, 102)) {
                        Ok(t) => Some(t),
                        Err(e) => {
                            alert(h, &e.to_string());
                            return 1;
                        }
                    }
                } else {
                    None
                };
                SetWindowLongPtrW(h, GWLP_USERDATA, 1);
                for item in [100, 101, 102, 104, 105, IDOK, IDCANCEL] {
                    EnableWindow(GetDlgItem(h, item), 0);
                }
                set(
                    h,
                    103,
                    "Preparing this server. If another game is opening, this one will start next.",
                );
                let handle = h as usize;
                std::thread::spawn(move || {
                    let result = std::panic::catch_unwind(|| -> anyhow::Result<Launch> {
                        let guards = acquire_startup(
                            &["Silkroad Online Launcher", "Ready"],
                            std::time::Duration::from_secs(35),
                        )?;
                        let exe = instances::prepare(&folder(), target.as_ref(), |message| {
                            MessageBoxW(
                                handle as HWND,
                                wide(message).as_ptr(),
                                wide("RustyRoad Launcher").as_ptr(),
                                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                            ) == IDYES
                        })?;
                        Ok((exe, guards))
                    })
                    .map_err(|_| {
                        "Unable to open this archive. Check your game version.".to_string()
                    })
                    .and_then(|r| r.map_err(|e| format!("{e:#}")));
                    *RESULT.lock().unwrap() = Some((id, result));
                    PostMessageW(handle as HWND, FINISHED, 0, 0);
                });
            }
            1
        }
        FINISHED => {
            if GetWindowLongPtrW(h, GWLP_USERDATA) == 0 {
                return 1;
            }
            let Some((action, result)) = RESULT.lock().unwrap().take() else {
                return 1;
            };
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);

            for id in [100, 105, IDOK, IDCANCEL] {
                EnableWindow(GetDlgItem(h, id), 1);
            }
            match result {
                Ok(_) if action == 104 => {
                    init(h);
                    set(
                        h,
                        103,
                        "Original server settings restored. You can close this window.",
                    );
                }
                Ok((executable, guards)) => {
                    if launch(h, executable.parent().unwrap(), &executable) {
                        HANDOFF.with(|hold| *hold.borrow_mut() = guards);
                        // The game uses our decimal HWND to signal that it has taken over.
                        // Keep the launcher handles until WM_CLOSE or a failed-start timeout.
                        SetWindowLongPtrW(h, GWLP_USERDATA, 2);
                        for id in [100, IDOK, 104, 101, 102] {
                            EnableWindow(GetDlgItem(h, id), 0);
                        }
                        set(h, 103, "Waiting for the game to open...");
                        SetTimer(h, 99, 30000, None);
                    } else {
                        init(h);
                        set(h, 103, "Server saved. Press Play to try again.");
                    }
                }
                Err(e) => {
                    alert(h, &e);
                    init(h);
                    set(h, 103, "Check your settings and try again.");
                }
            }
            1
        }
        _ => 0,
    }
}

fn main() {
    let root = folder();
    if !root.join("sro_client.exe").is_file() || !root.join("Media.pk2").is_file() {
        alert(
            null_mut(),
            "Place RustyRoad Launcher beside sro_client.exe and Media.pk2 first.",
        );
        return;
    }
    unsafe {
        if DialogBoxParamW(
            GetModuleHandleW(std::ptr::null()),
            101usize as *const u16,
            null_mut(),
            Some(dialog),
            0,
        ) == -1
        {
            alert(null_mut(), "Could not open the server selection window.");
        }
        HANDOFF.with(|hold| hold.borrow_mut().clear());
    }
}

#[test]
fn both_windows_ship_and_the_test_profile_uses_the_private_port() {
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let main = CreateDialogParamW(module, 101usize as *const u16, null_mut(), Some(dialog), 0);
        assert!(!main.is_null());
        assert!(!GetDlgItem(main, 105).is_null());
        select(main, 3);
        assert_eq!((get(main, 101), get(main, 102)), (LOCAL.into(), "15778".into()));
        let setup = CreateDialogParamW(module, 102usize as *const u16, main, None, 0);
        assert!(!setup.is_null());
        for field in [101, 102, 103, 104, IDOK, IDCANCEL] {
            assert!(!GetDlgItem(setup, field).is_null());
        }
        DestroyWindow(setup);
        DestroyWindow(main);
    }
}
