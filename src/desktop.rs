use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{ffi::OsString, io, path::Path};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const PREFS: &str = r"Software\Orbit";
const ENTRY: &str = "Orbit";
const CALLBACK: u32 = WM_APP + 0x245;
const ID: usize = 1;
thread_local! {
    static TRAY_WINDOW: std::cell::Cell<Option<HWND>> = const { std::cell::Cell::new(None) };
    static EXITING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn exiting() -> bool {
    EXITING.get()
}

fn command(path: &Path) -> OsString {
    let mut line = OsString::from("\"");
    line.push(path);
    line.push("\" --startup");
    line
}

fn startup_enabled() -> io::Result<bool> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN)?;
    let value: OsString = key.get_value(ENTRY)?;
    Ok(value == command(&std::env::current_exe()?))
}

fn change_startup(enabled: bool) -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    let line = command(&std::env::current_exe()?);
    if enabled {
        key.set_value(ENTRY, &line)
    } else if key.get_value::<OsString, _>(ENTRY)? == line {
        key.delete_value(ENTRY)
    } else {
        Err(io::Error::other(
            "Startup entry belongs to another installation.",
        ))
    }
}

pub struct Desktop {
    pub close_to_tray: bool,
    pub startup: bool,
    pub error: Option<String>,
    window: Option<HWND>,
    start_hidden: bool,
}

impl Desktop {
    pub fn new() -> Self {
        let close_to_tray = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(PREFS)
            .and_then(|key| key.get_value::<u32, _>("CloseToTray"))
            .unwrap_or(1)
            != 0;
        Self {
            close_to_tray,
            startup: startup_enabled().unwrap_or(false),
            error: None,
            window: None,
            start_hidden: std::env::args_os().any(|a| a == "--startup"),
        }
    }

    pub fn update(&mut self, frame: &eframe::Frame) {
        if self.window.is_none() {
            let Ok(handle) = frame.window_handle() else {
                return;
            };
            let RawWindowHandle::Win32(win) = handle.as_raw() else {
                return;
            };
            let hwnd = HWND(win.hwnd.get() as _);
            self.window = Some(hwnd);
            if self.close_to_tray && !attach(hwnd) {
                self.error =
                    Some("Tray icon unavailable. Closing the window will exit Orbit.".into());
            }
        } else if std::mem::take(&mut self.start_hidden) {
            // eframe shows the root viewport after the first frame.
            self.hide();
        }
    }

    pub fn tray_ready(&self) -> bool {
        self.window.is_some() && TRAY_WINDOW.get() == self.window
    }

    pub fn hide(&self) -> bool {
        if !self.tray_ready() {
            return false;
        }
        unsafe {
            let _ = ShowWindow(self.window.unwrap(), SW_HIDE);
        }
        true
    }

    pub fn set_tray(&mut self, enabled: bool) {
        let Some(hwnd) = self.window else { return };
        if enabled && !attach(hwnd) {
            self.error = Some("Windows could not create the Orbit tray icon.".into());
            return;
        }
        if !enabled {
            detach(hwnd);
        }
        self.close_to_tray = enabled;
        self.error = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(PREFS)
            .and_then(|(key, _)| key.set_value("CloseToTray", &u32::from(enabled)))
            .err()
            .map(|e| format!("Could not save tray preference: {e}"));
    }

    pub fn set_startup(&mut self, enabled: bool) {
        match change_startup(enabled) {
            Ok(()) => {
                self.startup = enabled;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Could not change startup: {e}")),
        }
    }
}

fn notification(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ID as u32,
        ..Default::default()
    }
}

fn add_icon(hwnd: HWND) -> bool {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return false;
        };
        // Resource 1 in assets/orbit.rc. LoadIconW returns a shared handle.
        let Ok(icon) = LoadIconW(Some(HINSTANCE(module.0)), PCWSTR(1usize as _)) else {
            return false;
        };
        let mut data = notification(hwnd);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = icon;
        let tip = w!("Orbit");
        data.szTip[..5].copy_from_slice(tip.as_wide());
        Shell_NotifyIconW(NIM_ADD, &data).as_bool()
    }
}

fn attach(hwnd: HWND) -> bool {
    unsafe {
        let recreated = RegisterWindowMessageW(w!("TaskbarCreated"));
        if !SetWindowSubclass(hwnd, Some(tray_proc), ID, recreated as usize).as_bool() {
            return false;
        }
        if !add_icon(hwnd) {
            let _ = RemoveWindowSubclass(hwnd, Some(tray_proc), ID);
            return false;
        }
        TRAY_WINDOW.set(Some(hwnd));
        EXITING.set(false);
    }
    true
}

fn detach(hwnd: HWND) {
    TRAY_WINDOW.set(None);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &notification(hwnd));
        let _ = RemoveWindowSubclass(hwnd, Some(tray_proc), ID);
    }
}

pub fn restore(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(
            hwnd,
            if IsIconic(hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        let _ = SetForegroundWindow(hwnd);
    }
}

fn request_exit(hwnd: HWND) {
    // eframe processes CloseRequested on a root repaint. A hidden or minimized
    // window may never paint, so wake it without flashing or taking focus.
    unsafe {
        EXITING.set(true);
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            let _ = SetLayeredWindowAttributes(hwnd, Default::default(), 0, LWA_ALPHA);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        if PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_err() {
            EXITING.set(false);
            restore(hwnd);
        }
    }
}

unsafe extern "system" fn tray_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    recreated: usize,
) -> LRESULT {
    match msg {
        WM_CLOSE if !exiting() && crate::RESTART.get().is_none() => {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return LRESULT(0);
        }
        CALLBACK => {
            match lparam.0 as u32 {
                WM_LBUTTONUP => restore(hwnd),
                WM_RBUTTONUP => {
                    let mut pt = POINT::default();
                    if let Ok(menu) = CreatePopupMenu() {
                        let _ = AppendMenuW(menu, MF_STRING, 1, w!("Open Orbit"));
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                        let _ = AppendMenuW(menu, MF_STRING, 2, w!("Exit Orbit"));
                        let _ = GetCursorPos(&mut pt);
                        let _ = SetForegroundWindow(hwnd);
                        let action = TrackPopupMenu(
                            menu,
                            TPM_RETURNCMD | TPM_RIGHTBUTTON,
                            pt.x,
                            pt.y,
                            None,
                            hwnd,
                            None,
                        )
                        .0;
                        let _ = DestroyMenu(menu);
                        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                        match action {
                            1 => restore(hwnd),
                            2 => request_exit(hwnd),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            detach(hwnd);
            EXITING.set(false);
        }
        _ if recreated != 0 && msg == recreated as u32 => {
            if !add_icon(hwnd) {
                detach(hwnd);
                restore(hwnd);
            }
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[test]
fn quoted_startup_path() {
    assert_eq!(
        command(Path::new(r"C:\My Apps\Orbit.exe")),
        r#""C:\My Apps\Orbit.exe" --startup"#
    );
}

#[test]
#[ignore = "requires an interactive Windows notification area"]
fn tray_window_lifecycle() {
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("Orbit tray test"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert!(attach(hwnd));
        let mut prefs = Desktop::new();
        prefs.window = Some(hwnd);
        assert!(prefs.tray_ready());
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SendMessageW(hwnd, WM_CLOSE, None, None);
        assert!(IsWindow(Some(hwnd)).as_bool());
        assert!(!IsWindowVisible(hwnd).as_bool());
        SendMessageW(
            hwnd,
            CALLBACK,
            Some(WPARAM(ID)),
            Some(LPARAM(WM_LBUTTONUP as isize)),
        );
        assert!(IsWindowVisible(hwnd).as_bool());
        assert!(prefs.hide());
        request_exit(hwnd);
        assert!(prefs.tray_ready());
        assert!(exiting());
        let mut msg = MSG::default();
        assert!(PeekMessageW(&mut msg, Some(hwnd), WM_CLOSE, WM_CLOSE, PM_REMOVE).as_bool());
        DispatchMessageW(&msg);
        assert!(!IsWindow(Some(hwnd)).as_bool());
        assert!(!prefs.tray_ready());
        assert!(!exiting());
    }
}
