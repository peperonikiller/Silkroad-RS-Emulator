use crate::wide;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
    System::Threading::CreateMutexW,
};

// Only the short handshake uses the game's global names. A launcher sitting
// at server selection must never hold another folder's startup handles.
pub(crate) fn acquire_startup(names: &[&str], wait: std::time::Duration) -> anyhow::Result<Vec<OwnedHandle>> {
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
