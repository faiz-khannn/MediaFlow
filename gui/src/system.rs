//! Windows integration: tray icon, notifications, start-up entry, single instance.
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{fs, os::windows::process::CommandExt, path::PathBuf, process::Command};
use tray_icon::{menu::{Menu, MenuItem}, Icon, TrayIcon, TrayIconBuilder};
use windows_sys::Win32::{Foundation::{GetLastError, ERROR_ALREADY_EXISTS}, System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_HIDE, SW_SHOW}};

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Clone, Copy)]
pub struct Options { pub tray: bool, pub notify: bool, pub log_all: bool, pub sure: u8, pub rename: bool }

fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MediaFlow").join("options.txt")
}

impl Options {
    pub fn load() -> Options {
        let text = fs::read_to_string(file()).unwrap_or_default();
        let sure = text.lines().find_map(|l| l.strip_prefix("sure=")).and_then(|v| v.parse().ok()).unwrap_or(80);
        Options { tray: !text.contains("tray=off"), notify: !text.contains("notify=off"), log_all: !text.contains("log=events"), sure, rename: text.contains("rename=on") }
    }
    pub fn save(&self) {
        let word = |on| if on { "on" } else { "off" };
        let _ = fs::create_dir_all(file().parent().unwrap());
        let log = if self.log_all { "all" } else { "events" };
        let _ = fs::write(file(), format!("tray={}\nnotify={}\nlog={log}\nsure={}\nrename={}", word(self.tray), word(self.notify), self.sure, word(self.rename)));
    }
}

/// Opens Explorer with the file selected. Windows paths cannot contain quotes.
pub fn reveal(path: &str) {
    let _ = Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn();
}

/// Stops child processes from opening console windows.
pub fn hidden(command: &mut Command) -> &mut Command { command.creation_flags(0x0800_0000) }

fn reg(args: &[&str]) -> bool {
    hidden(&mut Command::new("reg")).args(args).output().map_or(false, |o| o.status.success())
}

pub fn autostart() -> bool { reg(&["query", RUN_KEY, "/v", "MediaFlow"]) }

pub fn set_autostart(on: bool) {
    if !on {
        reg(&["delete", RUN_KEY, "/v", "MediaFlow", "/f"]);
    } else if let Ok(exe) = std::env::current_exe() {
        let value = format!("\"{}\" --tray", exe.display());
        reg(&["add", RUN_KEY, "/v", "MediaFlow", "/t", "REG_SZ", "/d", &value, "/f"]);
    }
}

/// False if MediaFlow is already running, so two watchers never compete.
pub fn single_instance() -> bool {
    let name: Vec<u16> = "Local\\MediaFlowWindow\0".encode_utf16().collect();
    // The handle stays open until the process ends.
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        !handle.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

pub fn hwnd(window: &Window) -> isize {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Makes the Windows title bar match the sidebar. Older Windows versions ignore what they lack.
pub fn dark_titlebar(hwnd: isize) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    // 20: dark title bar. 35: title bar colour (Windows 11), written as 0x00BBGGRR.
    for (attribute, value) in [(20u32, 1u32), (35, 0x0020_1815)] {
        unsafe { DwmSetWindowAttribute(hwnd as _, attribute as _, (&value as *const u32).cast(), 4) };
    }
}

pub fn show(hwnd: isize, visible: bool) {
    unsafe {
        ShowWindow(hwnd as _, if visible { SW_SHOW } else { SW_HIDE });
        if visible { SetForegroundWindow(hwnd as _); }
    }
}

pub fn tray() -> Option<TrayIcon> {
    let menu = Menu::new();
    for (id, label) in [("open", "Open MediaFlow"), ("watch", "Start / stop monitoring"), ("exit", "Exit")] {
        menu.append(&MenuItem::with_id(id, label, true, None)).ok()?;
    }
    // The same icon that build.rs embeds in the program (resource 1).
    let icon = Icon::from_resource(1, Some((32, 32))).ok()?;
    TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false)
        .with_tooltip("MediaFlow").with_icon(icon).build().ok()
}

pub fn notify(text: &str) {
    let _ = notify_rust::Notification::new().summary("MediaFlow").body(text).show();
}
