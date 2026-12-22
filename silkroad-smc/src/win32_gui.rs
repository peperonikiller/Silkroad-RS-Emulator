//! Native Win32 Desktop GUI for Silkroad SMC (zero browser/WebView attack surface).
//! Talks strictly to silkroad-shard's private Admin API (127.0.0.1 / WireGuard VPN + Bearer Token).

#[cfg(windows)]
pub mod native {
    use crate::client::{format_launcher_news_report, format_status_report, SmcClient};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use tokio::runtime::Runtime;

    type HWND = *mut core::ffi::c_void;
    type HINSTANCE = *mut core::ffi::c_void;
    type HMENU = *mut core::ffi::c_void;
    type HBRUSH = *mut core::ffi::c_void;
    type HICON = *mut core::ffi::c_void;
    type HCURSOR = *mut core::ffi::c_void;
    type HFONT = *mut core::ffi::c_void;
    type LPVOID = *mut core::ffi::c_void;
    type WPARAM = usize;
    type LPARAM = isize;
    type LRESULT = isize;

    const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_BORDER: u32 = 0x0080_0000;
    const WS_VSCROLL: u32 = 0x0020_0000;
    const ES_MULTILINE: u32 = 0x0004;
    const ES_READONLY: u32 = 0x0800;
    const ES_AUTOVSCROLL: u32 = 0x0040;
    const ES_AUTOHSCROLL: u32 = 0x0080;
    const ES_WANTRETURN: u32 = 0x1000;
    const BS_PUSHBUTTON: u32 = 0x0000;
    const WM_CREATE: u32 = 0x0001;
    const WM_DESTROY: u32 = 0x0002;
    const WM_COMMAND: u32 = 0x0111;
    const WM_SETFONT: u32 = 0x0030;
    const CW_USEDEFAULT: i32 = -2147483648;
    const SW_SHOW: i32 = 5;
    const MB_YESNO: u32 = 0x0000_0004;
    const MB_ICONWARNING: u32 = 0x0000_0030;
    const IDYES: i32 = 6;
    const COLOR_WINDOW: usize = 5;
    const DEFAULT_GUI_FONT: i32 = 17;

    const ID_BTN_REFRESH: usize = 1001;
    const ID_BTN_INSP_ON: usize = 1002;
    const ID_BTN_INSP_OFF: usize = 1003;
    const ID_BTN_SEND_NOTICE: usize = 1004;
    const ID_BTN_APPLY_BIND: usize = 1005;
    const ID_BTN_SHUTDOWN: usize = 1006;
    const ID_BTN_NEWS_PUBLISH: usize = 1007;
    const ID_BTN_NEWS_LIST: usize = 1008;
    const ID_BTN_NEWS_HIDE: usize = 1009;
    const ID_BTN_NEWS_SHOW: usize = 1010;
    const ID_BTN_NEWS_DELETE: usize = 1011;
    const ID_BTN_COLOR_YELLOW: usize = 1012;
    const ID_BTN_COLOR_CYAN: usize = 1013;
    const ID_BTN_COLOR_GREEN: usize = 1014;
    const ID_BTN_COLOR_ORANGE: usize = 1015;
    const ID_BTN_COLOR_RED: usize = 1016;

    #[repr(C)]
    struct WNDCLASSW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: HINSTANCE,
        h_icon: HICON,
        h_cursor: HCURSOR,
        hbr_background: HBRUSH,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct MSG {
        hwnd: HWND,
        message: u32,
        w_param: WPARAM,
        l_param: LPARAM,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(wc: *const WNDCLASSW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: HWND,
            menu: HMENU,
            instance: HINSTANCE,
            param: LPVOID,
        ) -> HWND;
        fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
        fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const MSG) -> i32;
        fn DispatchMessageW(msg: *const MSG) -> LRESULT;
        fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
        fn PostQuitMessage(code: i32);
        fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
        fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max_count: i32) -> i32;
        fn SendMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
        fn MessageBoxW(hwnd: HWND, text: *const u16, caption: *const u16, utype: u32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn GetStockObject(i: i32) -> HFONT;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    }

    struct AppHandles {
        client: SmcClient,
        rt: Runtime,
        edit_status: usize,
        edit_notice: usize,
        edit_area: usize,
        edit_gsid: usize,
        edit_news_cat: usize,
        edit_news_title: usize,
        edit_news_body: usize,
        edit_news_id: usize,
        edit_news_color: usize,
    }

    static APP: OnceLock<AppHandles> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    unsafe fn read_edit(hwnd: HWND) -> String {
        let mut buf = vec![0u16; 8192];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    unsafe fn set_status_text(text: &str) {
        if let Some(app) = APP.get() {
            let w = wide(text);
            SetWindowTextW(app.edit_status as HWND, w.as_ptr());
        }
    }

    unsafe fn refresh_now() {
        if let Some(app) = APP.get() {
            let txt = match app.rt.block_on(app.client.fetch_status()) {
                Ok(st) => format_status_report(&st),
                Err(e) => format!("Failed to fetch cluster status:\r\n{e}"),
            };
            set_status_text(&txt);
        }
    }

    unsafe fn refresh_news_list() {
        if let Some(app) = APP.get() {
            let txt = match app.rt.block_on(app.client.fetch_launcher_news()) {
                Ok(items) => format_launcher_news_report(&items),
                Err(e) => format!("Failed to fetch launcher news:\r\n{e}"),
            };
            set_status_text(&txt);
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_CREATE => 0,
            WM_COMMAND => {
                let id = wp & 0xFFFF;
                if let Some(app) = APP.get() {
                    match id {
                        ID_BTN_REFRESH => refresh_now(),
                        ID_BTN_INSP_ON => {
                            let res = app.rt.block_on(app.client.set_inspection(true));
                            match res {
                                Ok(_) => refresh_now(),
                                Err(e) => set_status_text(&e),
                            }
                        },
                        ID_BTN_INSP_OFF => {
                            let res = app.rt.block_on(app.client.set_inspection(false));
                            match res {
                                Ok(_) => refresh_now(),
                                Err(e) => set_status_text(&e),
                            }
                        },
                        ID_BTN_SEND_NOTICE => {
                            let msg_txt = read_edit(app.edit_notice as HWND);
                            if !msg_txt.trim().is_empty() {
                                let res = app.rt.block_on(app.client.send_notice(msg_txt.trim()));
                                match res {
                                    Ok(ack) => set_status_text(&format!(
                                        "Global Notice delivered to {} cluster nodes: \"{}\"",
                                        ack.notified_nodes,
                                        msg_txt.trim()
                                    )),
                                    Err(e) => set_status_text(&e),
                                }
                            }
                        },
                        ID_BTN_APPLY_BIND => {
                            let area = read_edit(app.edit_area as HWND);
                            let gsid_s = read_edit(app.edit_gsid as HWND);
                            match gsid_s.trim().parse::<u16>() {
                                Ok(gs_id) if !area.trim().is_empty() => {
                                    let res = app
                                        .rt
                                        .block_on(app.client.set_region_bind(area.trim(), gs_id));
                                    match res {
                                        Ok(_) => refresh_now(),
                                        Err(e) => set_status_text(&e),
                                    }
                                },
                                _ => set_status_text(
                                    "Invalid AreaName or GS ID (enter 0 to disable, or 1..N for GameServer ID).",
                                ),
                            }
                        },
                        ID_BTN_COLOR_YELLOW => {
                            SetWindowTextW(app.edit_news_color as HWND, wide("#FFFF00").as_ptr());
                        },
                        ID_BTN_COLOR_CYAN => {
                            SetWindowTextW(app.edit_news_color as HWND, wide("#00FFFF").as_ptr());
                        },
                        ID_BTN_COLOR_GREEN => {
                            SetWindowTextW(app.edit_news_color as HWND, wide("#00FF7F").as_ptr());
                        },
                        ID_BTN_COLOR_ORANGE => {
                            SetWindowTextW(app.edit_news_color as HWND, wide("#FFA500").as_ptr());
                        },
                        ID_BTN_COLOR_RED => {
                            SetWindowTextW(app.edit_news_color as HWND, wide("#FF5555").as_ptr());
                        },
                        ID_BTN_NEWS_PUBLISH => {
                            let cat = read_edit(app.edit_news_cat as HWND);
                            let title = read_edit(app.edit_news_title as HWND);
                            let body = read_edit(app.edit_news_body as HWND);
                            let color = read_edit(app.edit_news_color as HWND);
                            if title.trim().is_empty() || body.trim().is_empty() {
                                set_status_text("Launcher News requires both a Title and Body.");
                            } else {
                                match app.rt.block_on(app.client.create_launcher_news(
                                    cat.trim(),
                                    title.trim(),
                                    body.trim(),
                                    true,
                                    color.trim(),
                                )) {
                                    Ok(created) => {
                                        let list = app
                                            .rt
                                            .block_on(app.client.fetch_launcher_news())
                                            .map(|v| format_launcher_news_report(&v))
                                            .unwrap_or_default();
                                        set_status_text(&format!(
                                            "Published Launcher Notice #{} (Heading Color {}): {}\r\n(Live in silkroad.exe within ~2s)\r\n\r\n{}",
                                            created.id, color.trim(), created.title, list
                                        ));
                                    },
                                    Err(e) => set_status_text(&e),
                                }
                            }
                        },
                        ID_BTN_NEWS_LIST => refresh_news_list(),
                        ID_BTN_NEWS_HIDE | ID_BTN_NEWS_SHOW => {
                            let visible = id == ID_BTN_NEWS_SHOW;
                            let id_str = read_edit(app.edit_news_id as HWND);
                            match id_str.trim().parse::<i32>() {
                                Ok(news_id) => {
                                    match app.rt.block_on(app.client.toggle_launcher_news(news_id, visible)) {
                                        Ok(_) => refresh_news_list(),
                                        Err(e) => set_status_text(&e),
                                    }
                                },
                                Err(_) => set_status_text("Enter a valid numeric Launcher News ID."),
                            }
                        },
                        ID_BTN_NEWS_DELETE => {
                            let id_str = read_edit(app.edit_news_id as HWND);
                            match id_str.trim().parse::<i32>() {
                                Ok(news_id) => {
                                    match app.rt.block_on(app.client.delete_launcher_news(news_id)) {
                                        Ok(_) => refresh_news_list(),
                                        Err(e) => set_status_text(&e),
                                    }
                                },
                                Err(_) => set_status_text("Enter a valid numeric Launcher News ID to delete."),
                            }
                        },
                        ID_BTN_SHUTDOWN => {
                            let q = wide("Trigger Graceful Shutdown across ALL cluster nodes?");
                            let cap = wide("Confirm Graceful Shutdown");
                            if MessageBoxW(hwnd, q.as_ptr(), cap.as_ptr(), MB_YESNO | MB_ICONWARNING)
                                == IDYES
                            {
                                let res = app
                                    .rt
                                    .block_on(app.client.trigger_shutdown("SMC Desktop Operator"));
                                match res {
                                    Ok(ack) => set_status_text(&format!(
                                        "Graceful Shutdown broadcasted to {} nodes.",
                                        ack.notified_nodes
                                    )),
                                    Err(e) => set_status_text(&e),
                                }
                            }
                        },
                        _ => {},
                    }
                }
                0
            },
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            },
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    pub fn launch_windows_gui(client: SmcClient, rt: Runtime) {
        unsafe {
            let hinst = GetModuleHandleW(null());
            let class_name = wide("SilkroadSmcDesktopClass");
            let wc = WNDCLASSW {
                style: 0,
                lpfn_wnd_proc: Some(wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: null_mut(),
                h_cursor: null_mut(),
                hbr_background: (COLOR_WINDOW + 1) as HBRUSH,
                lpsz_menu_name: null(),
                lpsz_class_name: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let title = wide("Silkroad SMC — Native Windows Cluster & Launcher News Console");
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                960,
                760,
                null_mut(),
                null_mut(),
                hinst,
                null_mut(),
            );

            let font = GetStockObject(DEFAULT_GUI_FONT);
            let cls_btn = wide("BUTTON");
            let cls_edit = wide("EDIT");

            let mk_btn = |txt: &str, x: i32, y: i32, w: i32, h: i32, id: usize| {
                let wt = wide(txt);
                let b = CreateWindowExW(
                    0,
                    cls_btn.as_ptr(),
                    wt.as_ptr(),
                    WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON,
                    x,
                    y,
                    w,
                    h,
                    hwnd,
                    id as HMENU,
                    hinst,
                    null_mut(),
                );
                SendMessageW(b, WM_SETFONT, font as WPARAM, 1);
                b
            };

            let mk_edit = |txt: &str, style: u32, x: i32, y: i32, w: i32, h: i32| {
                let e = CreateWindowExW(
                    0,
                    cls_edit.as_ptr(),
                    wide(txt).as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_BORDER | style,
                    x,
                    y,
                    w,
                    h,
                    hwnd,
                    null_mut(),
                    hinst,
                    null_mut(),
                );
                SendMessageW(e, WM_SETFONT, font as WPARAM, 1);
                e
            };

            // Row 1: Cluster controls
            mk_btn("Refresh Status", 12, 12, 130, 30, ID_BTN_REFRESH);
            mk_btn("Inspection ON", 152, 12, 120, 30, ID_BTN_INSP_ON);
            mk_btn("Inspection OFF", 282, 12, 120, 30, ID_BTN_INSP_OFF);
            mk_btn("List Launcher News", 412, 12, 150, 30, ID_BTN_NEWS_LIST);
            mk_btn("Graceful Shutdown", 780, 12, 150, 30, ID_BTN_SHUTDOWN);

            // Row 2: In-game Global Notice
            let edit_notice = mk_edit("In-game global notice message...", ES_AUTOHSCROLL, 12, 52, 758, 26);
            mk_btn("Send In-Game Notice", 780, 50, 150, 30, ID_BTN_SEND_NOTICE);

            // Row 3: Area Binding
            let edit_area = mk_edit("ARABIA_TOWN", ES_AUTOHSCROLL, 12, 88, 220, 26);
            let edit_gsid = mk_edit("0", ES_AUTOHSCROLL, 242, 88, 70, 26);
            mk_btn("Apply Area Bind (0=OFF, 1..N=GS)", 322, 86, 240, 30, ID_BTN_APPLY_BIND);

            // Row 4, 5 & 6: Launcher Notices Manager (Category, Title, Heading Color Presets, Body, ID actions)
            let edit_news_cat = mk_edit("Notice", ES_AUTOHSCROLL, 12, 126, 110, 26);
            let edit_news_title = mk_edit("Server Maintenance Notice", ES_AUTOHSCROLL, 130, 126, 360, 26);
            let edit_news_color = mk_edit("#FFFF00", ES_AUTOHSCROLL, 498, 126, 82, 26);
            mk_btn("Yellow", 586, 124, 56, 30, ID_BTN_COLOR_YELLOW);
            mk_btn("Cyan", 646, 124, 50, 30, ID_BTN_COLOR_CYAN);
            mk_btn("Green", 700, 124, 54, 30, ID_BTN_COLOR_GREEN);
            mk_btn("Orange", 758, 124, 58, 30, ID_BTN_COLOR_ORANGE);
            mk_btn("Red", 820, 124, 46, 30, ID_BTN_COLOR_RED);

            let edit_news_body = mk_edit(
                "All Servers will be undergoing maintenance.\r\n\r\n[Patch List]\r\n- Use ## Heading or [Section] for colored bold headers!",
                ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | WS_VSCROLL,
                12,
                160,
                608,
                76,
            );
            let edit_news_id = mk_edit("1", ES_AUTOHSCROLL, 630, 160, 52, 26);
            mk_btn("Show ID", 688, 158, 76, 30, ID_BTN_NEWS_SHOW);
            mk_btn("Hide ID", 770, 158, 76, 30, ID_BTN_NEWS_HIDE);
            mk_btn("Del ID", 852, 158, 78, 30, ID_BTN_NEWS_DELETE);
            mk_btn("Publish Launcher News", 630, 196, 300, 40, ID_BTN_NEWS_PUBLISH);

            // Output / Status Console
            let edit_status = mk_edit(
                "Connecting to silkroad-shard private Admin API...",
                ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | WS_VSCROLL,
                12,
                248,
                918,
                460,
            );

            let _ = APP.set(AppHandles {
                client,
                rt,
                edit_status: edit_status as usize,
                edit_notice: edit_notice as usize,
                edit_area: edit_area as usize,
                edit_gsid: edit_gsid as usize,
                edit_news_cat: edit_news_cat as usize,
                edit_news_title: edit_news_title as usize,
                edit_news_body: edit_news_body as usize,
                edit_news_id: edit_news_id as usize,
                edit_news_color: edit_news_color as usize,
            });

            ShowWindow(hwnd, SW_SHOW);
            refresh_now();

            let mut m = MSG {
                hwnd: null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt_x: 0,
                pt_y: 0,
            };
            while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
}
