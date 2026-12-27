#![windows_subsystem = "windows"]
//! Option B. The official updater owns all patch, notice and Start controls.
//! This shell only owns the persistent server band and private installations.
#[allow(dead_code)]
mod instances;
mod journal;
mod profile;
#[allow(dead_code)]
mod servers;
mod sessions;
mod startup;
use std::os::windows::io::OwnedHandle;
#[path = "../../launcher-patcher/src/shop_tls.rs"]
mod shop_tls;
use profile::{Target, GATEWAY, LOCAL, PUBLIC};
use std::{
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    process::{Child, Command},
    ptr::{null, null_mut},
    sync::mpsc::{channel, Receiver},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, RECT, WPARAM},
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_SELECTED},
        Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::*,
    },
};
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
fn root() -> PathBuf {
    std::env::current_exe().unwrap().parent().unwrap().to_owned()
}
const TITLE: &str = "RustyRoad - Server selector";
const GOLD: u32 = 0x0058caff;
const INK: u32 = 0x00070808;
unsafe fn message(h: HWND, s: &str, flags: u32) -> i32 {
    MessageBoxW(h, wide(s).as_ptr(), wide(TITLE).as_ptr(), flags)
}
unsafe fn set(h: HWND, id: i32, s: &str) {
    SetDlgItemTextW(h, id, wide(s).as_ptr());
}
unsafe fn get(h: HWND, id: i32) -> String {
    let mut buf = [0u16; 300];
    let n = GetDlgItemTextW(h, id, buf.as_mut_ptr(), 300);
    String::from_utf16_lossy(&buf[..n as usize])
}
unsafe fn place(h: HWND, id: i32, x: i32, y: i32, w: i32, height: i32) {
    SetWindowPos(
        GetDlgItem(h, id),
        null_mut(),
        x,
        y,
        w,
        height,
        SWP_NOACTIVATE | SWP_NOZORDER,
    );
}
type ExtraReady = Result<(PathBuf, Vec<OwnedHandle>), String>;
type Ready = Result<(PathBuf, String), String>;
struct Native {
    child: Child,
    window: HWND,
    profile: String,
    target: Target,
}
#[derive(Default)]
struct State {
    loading: Option<(Target, Receiver<Ready>)>,
    native: Option<Native>,
    pending: Option<Target>,
    closing: bool,
    recent: Option<(String, Instant)>,
    locked: Option<Target>,
    extra: Option<Receiver<ExtraReady>>,
    handoff: Option<Handoff>,
    check: Option<Instant>,
}
unsafe fn chosen(h: HWND) -> usize {
    SendDlgItemMessageW(h, 100, CB_GETCURSEL, 0, 0) as usize
}
unsafe fn select(h: HWND, index: usize) {
    let saved = Target::saved(&root());
    let (addr, port) = match index {
        0 => (PUBLIC, GATEWAY),
        1 => (LOCAL, GATEWAY),
        3 => (LOCAL, 15778),
        _ if saved.host != PUBLIC && saved.host != LOCAL => (saved.host.as_str(), saved.port),
        _ => ("", GATEWAY),
    };
    set(h, 101, addr);
    set(h, 102, &port.to_string());
    for id in [101, 102] {
        EnableWindow(GetDlgItem(h, id), (index == 2) as i32);
    }
}
unsafe fn enable(h: HWND, on: bool) {
    for id in [100, 101, 102, IDOK] {
        EnableWindow(
            GetDlgItem(h, id),
            (on && (id == 100 || id == IDOK || chosen(h) == 2)) as i32,
        );
    }
}
unsafe fn init(h: HWND, _s: &mut State) {
    let module = GetModuleHandleW(null());
    SetWindowTextW(h, wide(TITLE).as_ptr());
    let icon = LoadIconW(module, std::ptr::without_provenance(1));
    for size in [ICON_SMALL, ICON_BIG] {
        SendMessageW(h, WM_SETICON, size as usize, icon as isize);
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 758,
        bottom: 76,
    };
    AdjustWindowRectEx(
        &mut rect,
        GetWindowLongPtrW(h, GWL_STYLE) as u32,
        0,
        GetWindowLongPtrW(h, GWL_EXSTYLE) as u32,
    );
    let (w, b) = (rect.right - rect.left, rect.bottom - rect.top);
    SetWindowPos(
        h,
        null_mut(),
        (GetSystemMetrics(SM_CXSCREEN) - w) / 2,
        (GetSystemMetrics(SM_CYSCREEN) - b + 473) / 2,
        w,
        b,
        SWP_NOZORDER,
    );
    place(h, 113, 12, 17, 48, 24);
    place(h, 100, 63, 13, 189, 168);
    place(h, 101, 260, 13, 212, 25);
    place(h, 102, 480, 13, 65, 25);
    place(h, IDOK, 553, 10, 160, 31);
    place(h, IDCANCEL, 720, 10, 30, 31);
    place(h, 103, 13, 48, 523, 21);
    place(h, 114, 550, 44, 200, 26);
    EnableWindow(GetDlgItem(h, 114), 0);
    for label in ["RustyRoad", "Local server", "Custom server", "Local test bridge"] {
        SendDlgItemMessageW(h, 100, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
    }
    let t = Target::saved(&root());
    let index = match (t.host.as_str(), t.port) {
        (PUBLIC, GATEWAY) => 0,
        (LOCAL, GATEWAY) => 1,
        (LOCAL, 15778) => 3,
        _ => 2,
    };
    SendDlgItemMessageW(h, 100, CB_SETCURSEL, index, 0);
    select(h, index);
    set(h, 101, &t.host);
    set(h, 102, &t.port.to_string());
    SetTimer(h, 9, 150, None);
    PostMessageW(h, WM_APP, 0, 0);
}
unsafe fn prepare(h: HWND, s: &mut State, t: Target) {
    enable(h, false);
    set(
        h,
        103,
        &format!("Preparing {}:{}    |    Checking game files…", t.host, t.port),
    );
    let (tx, rx) = channel();
    s.loading = Some((t.clone(), rx));
    let hwnd = h as usize;
    std::thread::spawn(move || {
        let r=sessions::prepare(&root(),&t,|mb|{
            message(hwnd as HWND,&format!("Create a private copy for {}:{} ({mb} MB)?\n\nThis server can install updates. Only continue if you trust it. The launcher and additional client profiles are modified, unsigned copies. Your original packs are kept separate.",t.host,t.port),MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)==IDYES
        }).map_err(|e|format!("{e:#}"));
        let _ = tx.send(r);
    });
}
struct Find {
    pid: u32,
    window: HWND,
}
unsafe extern "system" fn find(h: HWND, arg: LPARAM) -> i32 {
    let f = &mut *(arg as *mut Find);
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == f.pid && IsWindowVisible(h) != 0 {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        if (r.right - 758).abs() <= 10 && (r.bottom - 473).abs() <= 10 {
            f.window = h;
            return 0;
        }
    }
    1
}
unsafe fn attach(h: HWND, n: &mut Native) {
    let mut f = Find {
        pid: n.child.id(),
        window: null_mut(),
    };
    EnumWindows(Some(find), &mut f as *mut _ as isize);
    let w = f.window;
    if w.is_null() {
        return;
    }
    // Keep the updater top-level. Its browser and Start handlers depend on that.
    n.window = w;
    dock(h, w);
    set(
        h,
        103,
        &format!(
            "{}:{}    |    Use Start above when updates finish.",
            n.target.host, n.target.port
        ),
    );
}

unsafe fn dock(h: HWND, w: HWND) {
    if IsWindowVisible(w) == 0 || IsIconic(w) != 0 {
        return;
    }
    let mut r = RECT::default();
    let mut ours = RECT::default();
    if GetWindowRect(w, &mut r) == 0 || GetWindowRect(h, &mut ours) == 0 {
        return;
    }
    let focused = GetForegroundWindow();
    if r.left != ours.left || r.bottom != ours.top || (focused == w && GetWindow(w, GW_HWNDNEXT) != h) {
        let after = if focused == w { w } else { null_mut() };
        let flags = if focused == w { 0 } else { SWP_NOZORDER };
        SetWindowPos(h, after, r.left, r.bottom, 0, 0, flags | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

struct Handoff {
    endpoint: HWND,
    _startup: Vec<OwnedHandle>,
    child: Child,
    began: Instant,
}
impl Drop for Handoff {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.endpoint);
        }
    }
}
// The game closes the HWND it was handed. Give each start a short-lived
// acknowledgement window so that the persistent server strip survives.
unsafe extern "system" fn ack(h: HWND, msg: u32, _w: WPARAM, _l: LPARAM) -> isize {
    if msg == WM_CLOSE {
        SetWindowLongPtrW(h, GWLP_USERDATA, 1);
        return 1;
    }
    0
}
unsafe fn direct(game: PathBuf, guards: Vec<OwnedHandle>) -> Result<Handoff, String> {
    let endpoint = CreateDialogParamW(
        GetModuleHandleW(null()),
        104usize as *const u16,
        null_mut(),
        Some(ack),
        0,
    );
    if endpoint.is_null() {
        return Err("Could not create the game startup window.".into());
    }
    let child = Command::new(&game)
        .current_dir(game.parent().unwrap())
        .args([&(endpoint as usize as u32).to_string(), "/18", "0", "0", "0"])
        .spawn();
    match child {
        Ok(child) => Ok(Handoff {
            endpoint,
            _startup: guards,
            child,
            began: Instant::now(),
        }),
        Err(e) => {
            DestroyWindow(endpoint);
            Err(e.to_string())
        },
    }
}
unsafe fn lock_strip(h: HWND, s: &mut State, t: Target) {
    enable(h, false);
    let idx = match (t.host.as_str(), t.port) {
        (PUBLIC, GATEWAY) => 0,
        (LOCAL, GATEWAY) => 1,
        (LOCAL, 15778) => 3,
        _ => 2,
    };
    SendDlgItemMessageW(h, 100, CB_SETCURSEL, idx, 0);
    set(h, 101, &t.host);
    set(h, 102, &t.port.to_string());
    set(h, IDOK, "Start another client");
    set(
        h,
        103,
        &format!(
            "Next client: {}:{}    |    Shared graphics and game data",
            t.host, t.port
        ),
    );
    EnableWindow(GetDlgItem(h, IDOK), 1);
    EnableWindow(GetDlgItem(h, 114), (idx != 1) as i32);
    s.locked = Some(t);
    s.recent = None;
}
unsafe fn refresh_lock(h: HWND, s: &mut State) -> bool {
    match sessions::locked(&root()) {
        Ok(Some(t)) => {
            if s.locked.as_ref() != Some(&t) {
                lock_strip(h, s, t);
            }
            true
        },
        Ok(None) => {
            if s.locked.take().is_some() {
                enable(h, true);
                SendDlgItemMessageW(h, 114, BM_SETCHECK, 0, 0);
                EnableWindow(GetDlgItem(h, 114), 0);
                set(h, IDOK, "Load server");
                set(h, 103, "All games closed. Select a server to check for updates.");
            }
            false
        },
        Err(_) => {
            set(
                h,
                103,
                "Cannot check open games. Check the game folders before updating.",
            );
            true
        },
    }
}
unsafe fn extra_start(h: HWND, s: &mut State) {
    let Some(t) = s.locked.clone() else { return };
    let local = SendDlgItemMessageW(h, 114, BM_GETCHECK, 0, 0) == 1;
    // Consume this click's routing override before starting work. Never save
    // localhost into the primary installation or change the session lock.
    SendDlgItemMessageW(h, 114, BM_SETCHECK, 0, 0);
    EnableWindow(GetDlgItem(h, IDOK), 0);
    EnableWindow(GetDlgItem(h, 114), 0);
    set(
        h,
        103,
        if local {
            "Opening the next client on localhost…"
        } else {
            "Opening another client with the same game data…"
        },
    );
    let (tx, rx) = channel();
    s.extra = Some(rx);
    std::thread::spawn(move || {
        let r = (|| -> anyhow::Result<_> {
            let guards = startup::acquire_startup(
                &["Silkroad Online Launcher", "Ready"],
                std::time::Duration::from_secs(30),
            )?;
            let game = sessions::extra(&root(), &t, local, instances::active)?;
            Ok((game, guards))
        })();
        let _ = tx.send(r.map_err(|e| format!("{e:#}")));
    });
}
unsafe fn extra_tick(h: HWND, s: &mut State) -> bool {
    if let Some(rx) = &s.extra {
        let result = match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return true,
            Err(_) => Err("Could not prepare the additional client.".to_owned()),
            Ok(r) => r,
        };
        s.extra = None;
        match result.and_then(|(game, guards)| direct(game, guards)) {
            Ok(handoff) => {
                s.handoff = Some(handoff);
                return true;
            },
            Err(e) => {
                message(h, &e, MB_OK | MB_ICONWARNING);
            },
        }
    } else if let Some(launch) = &mut s.handoff {
        let closed = matches!(launch.child.try_wait(), Ok(Some(_)));
        let acked = GetWindowLongPtrW(launch.endpoint, GWLP_USERDATA) == 1;
        if !closed && !acked && launch.began.elapsed().as_secs() < 30 {
            return true;
        }
        s.handoff = None;
    } else {
        return false;
    }
    if let Some(t) = s.locked.clone() {
        lock_strip(h, s, t);
    }
    refresh_lock(h, s);
    true
}

unsafe fn tick(h: HWND, s: &mut State) {
    if extra_tick(h, s) {
        return;
    }
    if let Some((t, rx)) = &s.loading {
        let result = match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Could not prepare this version of the game.".into()),
            Ok(r) => r,
        };
        let target = t.clone();
        s.loading = None;
        match result.and_then(|(dir, profile)| {
            Command::new(dir.join("Silkroad.exe"))
                .current_dir(&dir)
                .spawn()
                .map(|child| Native {
                    child,
                    window: null_mut(),
                    profile,
                    target: target.clone(),
                })
                .map_err(|e| e.to_string())
        }) {
            Ok(native) => {
                s.native = Some(native);
                let _ = journal::save(
                    &root().join("RustyRoad-Direct.txt"),
                    format!("{}:{}", target.host, target.port).as_bytes(),
                );
                set(h, IDOK, "Switch server");
                set(h, 103, "Starting the official updater…");
            },
            Err(err) => {
                set(h, 103, "Check the server and try again.");
                if err != "Setup cancelled." {
                    message(h, &err, MB_OK | MB_ICONWARNING);
                }
            },
        }
        enable(h, true);
    }
    if let Some(n) = &mut s.native {
        if !matches!(n.child.try_wait(), Ok(Some(_))) {
            if n.window.is_null() || IsWindow(n.window) == 0 {
                attach(h, n);
            } else {
                dock(h, n.window);
            }
            return;
        }
        let id = n.profile.clone();

        s.native = None;
        if s.closing {
            EndDialog(h, 0);
            return;
        }
        if let Some(next) = s.pending.take() {
            prepare(h, s, next);
            return;
        }
        set(h, IDOK, "Load server");
        set(h, 103, "Official window closed. Select a server to reopen it.");
        if instances::active(&id).unwrap_or(false) || refresh_lock(h, s) {
            if s.locked.is_none() {
                lock_strip(h, s, Target::saved(&root()));
            }
        } else {
            s.recent = Some((id, Instant::now()));
            enable(h, false);
            set(h, 103, "Waiting for the game to open…");
        }
    }
    if let Some((id, when)) = &s.recent {
        if instances::active(id).unwrap_or(false) {
            lock_strip(h, s, Target::saved(&root()));
        } else if when.elapsed().as_secs() >= 6 {
            s.recent = None;
            enable(h, true);
        }
    }
    if s.recent.is_none()
        && s.native.is_none()
        && s.loading.is_none()
        && s.check.is_none_or(|last| last.elapsed().as_millis() >= 850)
    {
        refresh_lock(h, s);
        s.check = Some(Instant::now());
    }
}
unsafe fn close_native(h: HWND, s: &mut State, next: Option<Target>) {
    let Some(n) = &s.native else { return };
    if n.window.is_null() || IsWindow(n.window) == 0 {
        set(
            h,
            103,
            "Finish the current update or close its window before continuing.",
        );
        return;
    }
    if message(
        h,
        "Has the update finished? Close the current launcher window only if no download or update is in progress.",
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
    ) != IDYES
    {
        return;
    }
    if PostMessageW(n.window, WM_CLOSE, 0, 0) != 0 {
        s.closing = next.is_none();
        s.pending = next;
        enable(h, false);
        set(h, 103, "Waiting for the updater to close…");
    }
}
unsafe fn start(h: HWND, s: &mut State, auto: bool) {
    if s.extra.is_some()
        || s.handoff.is_some()
        || s.recent.is_some()
        || s.loading.is_some()
        || s.pending.is_some()
        || s.closing
    {
        return;
    }
    if s.native.is_none() {
        let locked_before = s.locked.is_some();
        if refresh_lock(h, s) {
            if !auto && locked_before && s.locked.is_some() {
                extra_start(h, s);
            }
            return;
        }
        if locked_before {
            return;
        }
    }
    let t = match Target::parse(&get(h, 101), &get(h, 102)) {
        Ok(t) => t,
        Err(e) => {
            message(h, &e.to_string(), MB_OK | MB_ICONWARNING);
            return;
        },
    };
    if let Some(n) = &s.native {
        if n.target == t {
            set(
                h,
                103,
                "This server is selected. Press Start above when updates finish.",
            );
        } else {
            close_native(h, s, Some(t));
        }
    } else {
        s.recent = None;
        prepare(h, s, t);
    }
}
unsafe extern "system" fn dialog(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
    match m {
        WM_LBUTTONDOWN => {
            SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            return 1;
        },
        WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let dc = w as HDC;
            SetTextColor(dc, GOLD);
            SetBkColor(dc, INK);
            SetDCBrushColor(dc, INK);
            return GetStockObject(DC_BRUSH) as isize;
        },
        WM_DRAWITEM if w == IDOK as usize || w == IDCANCEL as usize => {
            let it = &*(l as *const DRAWITEMSTRUCT);
            let dc = it.hDC;
            let color = if it.itemState & ODS_DISABLED != 0 {
                0x606060
            } else if it.itemState & ODS_SELECTED != 0 {
                0x3098da
            } else {
                GOLD
            };
            SetDCBrushColor(dc, color);
            let mut rect = it.rcItem;
            FillRect(dc, &rect, GetStockObject(DC_BRUSH));
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, INK);
            let mut label = wide(get(h, w as i32));
            DrawTextW(
                dc,
                label.as_mut_ptr(),
                -1,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            return 1;
        },
        WM_INITDIALOG => {
            SetWindowLongPtrW(h, GWLP_USERDATA, l);
            init(h, &mut *(l as *mut State));
            return 1;
        },
        _ => {},
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
    if ptr.is_null() {
        return if m == WM_CLOSE { 1 } else { 0 };
    }
    // A message box can run another message loop on this thread.
    if !matches!(m, WM_TIMER | WM_APP | WM_CLOSE | WM_COMMAND) {
        return 0;
    }
    SetWindowLongPtrW(h, GWLP_USERDATA, 0);
    let s = &mut *ptr;
    match m {
        WM_TIMER => tick(h, s),
        WM_APP => start(h, s, true),
        WM_COMMAND if (w & 65535) == 114 && s.locked.is_some() => {
            set(
                h,
                103,
                if SendDlgItemMessageW(h, 114, BM_GETCHECK, 0, 0) == 1 {
                    "Only the next client will connect to localhost."
                } else {
                    "Next client will use the locked server."
                },
            );
        },
        WM_COMMAND if s.locked.is_none() && (w & 65535) == 100 && w >> 16 == CBN_SELCHANGE as usize => {
            select(h, chosen(h));
            set(
                h,
                103,
                if s.native.is_some() {
                    "Use Switch server to load this selection. Start above still uses the current server."
                } else {
                    "Load the selected server to check for updates."
                },
            );
        },
        WM_COMMAND if (w & 65535) == IDOK as usize => start(h, s, false),
        WM_CLOSE | WM_COMMAND
            if (m == WM_CLOSE || (w & 65535) == IDCANCEL as usize)
                && s.loading.is_none()
                && s.extra.is_none()
                && s.handoff.is_none() =>
        {
            if s.native.is_some() {
                close_native(h, s, None)
            } else {
                EndDialog(h, 0);
            }
        },
        _ => {},
    }
    SetWindowLongPtrW(h, GWLP_USERDATA, ptr as isize);
    1
}
fn main() {
    unsafe {
        let lock = CreateMutexW(null(), 0, wide("Local\\RustyRoadIntegratedUpdater").as_ptr());
        if lock.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            let current = FindWindowW(wide("#32770").as_ptr(), wide(TITLE).as_ptr());
            if !current.is_null() {
                ShowWindowAsync(current, SW_RESTORE);
                SetForegroundWindow(current);
                return;
            }
            message(
                null_mut(),
                "Use the open RustyRoad window to start another client.",
                MB_OK,
            );
            return;
        }
        let mut s = State::default();
        if DialogBoxParamW(
            GetModuleHandleW(null()),
            103usize as *const u16,
            null_mut(),
            Some(dialog),
            &mut s as *mut _ as isize,
        ) == -1
        {
            message(null_mut(), "Could not open the launcher window.", MB_OK | MB_ICONERROR);
        }
        CloseHandle(lock);
    }
}
