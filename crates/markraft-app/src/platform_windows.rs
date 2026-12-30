//! Windows tray, shortcuts and window controls for the standalone application.

use crate::locale::Message;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Mutex, OnceLock};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuId, MenuItem, PredefinedMenuItem},
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GWL_EXSTYLE, GWL_STYLE, GWLP_WNDPROC, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCLIENT, HTLEFT, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindowVisible, IsZoomed,
    NCCALCSIZE_PARAMS, SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CYSIZEFRAME, SW_HIDE, SW_RESTORE,
    SW_SHOW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST,
    WNDPROC, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};

pub use markraft_workspace::standalone::platform::{PlatformEvent, Shortcut};

pub struct Platform {
    tray: Option<TrayIcon>,
    hotkeys: Option<GlobalHotKeyManager>,
    shortcuts: [Option<HotKey>; Shortcut::ALL.len()],
    suspended: bool,
    menu_actions: Vec<(MenuId, PlatformEvent)>,
    menu_items: Vec<(MenuItem, &'static str)>,
}

impl Platform {
    pub fn new() -> Result<Self, Message> {
        let hotkeys = GlobalHotKeyManager::new().ok();
        if hotkeys.is_none() {
            log::warn!("global shortcuts are unavailable");
        }
        let i18n = crate::locale::I18n::english();
        let menu = Menu::new();
        let toggle = MenuItem::new(i18n.text("menu.show-hide"), true, None);
        let new_note = MenuItem::new(i18n.text("menu.new-note"), true, None);
        let settings = MenuItem::new(i18n.text("menu.settings"), true, None);
        let report = MenuItem::new(i18n.text("menu.report"), true, None);
        let quit = MenuItem::new(i18n.text("menu.quit"), true, None);
        let tray = match menu.append_items(&[
            &toggle,
            &new_note,
            &PredefinedMenuItem::separator(),
            &settings,
            &report,
            &PredefinedMenuItem::separator(),
            &quit,
        ]) {
            Ok(()) => TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_icon(tray_icon_image()?)
                .with_tooltip("Markraft")
                .build()
                .map_err(|error| {
                    log::warn!("the tray icon could not be created: {error}");
                    error
                })
                .ok(),
            Err(error) => {
                log::warn!("the tray menu could not be created: {error}");
                None
            }
        };
        Ok(Self {
            tray,
            hotkeys,
            shortcuts: [None; Shortcut::ALL.len()],
            suspended: false,
            menu_actions: vec![
                (toggle.id().clone(), PlatformEvent::Toggle),
                (new_note.id().clone(), PlatformEvent::NewNote),
                (settings.id().clone(), PlatformEvent::Settings),
                (report.id().clone(), PlatformEvent::ReportIssue),
                (quit.id().clone(), PlatformEvent::Quit),
            ],
            menu_items: vec![
                (toggle, "menu.show-hide"),
                (new_note, "menu.new-note"),
                (settings, "menu.settings"),
                (report, "menu.report"),
                (quit, "menu.quit"),
            ],
        })
    }

    pub fn set_locale(&mut self, i18n: &crate::locale::I18n) {
        for (item, key) in &self.menu_items {
            item.set_text(i18n.text(key));
        }
    }

    pub fn set_shortcut(&mut self, which: Shortcut, shortcut: &str) -> Result<(), Message> {
        self.resume_shortcuts()?;
        let Some(hotkeys) = self.hotkeys.as_ref() else {
            return Ok(());
        };
        let next = if shortcut.trim().is_empty() {
            None
        } else {
            Some(HotKey::from_str(shortcut).map_err(|error| {
                log::warn!("{shortcut} is not a hotkey: {error}");
                Message::new("error.shortcut-invalid").arg("shortcut", shortcut.to_owned())
            })?)
        };
        let current = self.shortcuts[which as usize];
        if current == next {
            return Ok(());
        }
        if next.is_some()
            && Shortcut::ALL
                .iter()
                .any(|other| *other != which && self.shortcuts[*other as usize] == next)
        {
            return Err(
                Message::new("error.shortcut-duplicate").arg("shortcut", shortcut.to_owned())
            );
        }
        if let Some(next) = next {
            hotkeys.register(next).map_err(|error| {
                log::warn!("{shortcut} could not be registered: {error}");
                Message::new("error.shortcut-unavailable").arg("shortcut", shortcut.to_owned())
            })?;
        }
        if let Some(previous) = current
            && let Err(error) = hotkeys.unregister(previous)
        {
            if let Some(next) = next {
                let _ = hotkeys.unregister(next);
            }
            log::warn!("a shortcut could not be released: {error}");
            return Err(
                Message::new("error.shortcut-unavailable").arg("shortcut", shortcut.to_owned())
            );
        }
        self.shortcuts[which as usize] = next;
        Ok(())
    }

    pub fn suspend_shortcuts(&mut self) {
        if self.suspended {
            return;
        }
        if let Some(hotkeys) = self.hotkeys.as_ref() {
            for shortcut in self.shortcuts.into_iter().flatten() {
                if let Err(error) = hotkeys.unregister(shortcut) {
                    log::warn!("a shortcut could not be suspended: {error}");
                }
            }
        }
        self.suspended = true;
    }

    pub fn resume_shortcuts(&mut self) -> Result<(), Message> {
        if !std::mem::take(&mut self.suspended) {
            return Ok(());
        }
        let Some(hotkeys) = self.hotkeys.as_ref() else {
            return Ok(());
        };
        let mut lost = false;
        for slot in &mut self.shortcuts {
            if let Some(shortcut) = *slot
                && let Err(error) = hotkeys.register(shortcut)
            {
                log::warn!("a shortcut could not be resumed: {error}");
                *slot = None;
                lost = true;
            }
        }
        if lost {
            return Err(Message::new("error.shortcut-taken"));
        }
        Ok(())
    }

    pub fn app_is_active(&self) -> bool {
        let foreground = unsafe { GetForegroundWindow() };
        if foreground.is_null() {
            return false;
        }
        let mut process = 0u32;
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                foreground,
                &mut process,
            );
        }
        process == std::process::id()
    }

    pub fn set_always_on_top(&self, window: &gpui::Window, on_top: bool) -> Result<(), Message> {
        let hwnd = hwnd(window)?;
        let insert = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let ok = unsafe { SetWindowPos(hwnd, insert, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) };
        if ok == 0 {
            Err(Message::new("error.native-window-control"))
        } else {
            Ok(())
        }
    }

    pub fn set_all_spaces(&self, _window: &gpui::Window, _all: bool) -> Result<(), Message> {
        Ok(())
    }

    pub fn set_hidden_from_capture(
        &self,
        window: &gpui::Window,
        hidden: bool,
    ) -> Result<(), Message> {
        let hwnd = hwnd(window)?;
        // WDA_EXCLUDEFROMCAPTURE, or WDA_NONE.
        let affinity = if hidden { 0x11 } else { 0 };
        let ok = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowDisplayAffinity(hwnd, affinity)
        };
        if ok == 0 {
            Err(Message::new("error.native-window-control"))
        } else {
            Ok(())
        }
    }

    pub fn set_menu_bar_icon(&self, visible: bool) -> Result<(), Message> {
        if let Some(tray) = &self.tray {
            tray.set_visible(visible).map_err(|error| {
                log::warn!("the tray icon could not change visibility: {error}");
                Message::new("error.native-window-control")
            })?;
        }
        Ok(())
    }

    pub fn launch_at_login_enabled(&self) -> bool {
        crate::login_windows::enabled()
    }

    pub fn set_launch_at_login(&mut self, enabled: bool) -> Result<(), Message> {
        crate::login_windows::set(enabled)
    }

    pub fn configure_window(&mut self, window: &mut gpui::Window) -> Result<(), Message> {
        let hwnd = hwnd(window)?;
        fill_window_frame(hwnd)?;
        unsafe {
            // A floating note lives in the tray, the way the Mac app stays out of
            // the Dock. The caption is already hidden by the transparent titlebar.
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let floating = (ex_style | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, floating);
            let placed = SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
            if placed == 0 {
                return Err(Message::new("error.native-window-control"));
            }
        }
        Ok(())
    }

    pub fn pointer_inside(&self, window: &gpui::Window) -> bool {
        let Ok(hwnd) = hwnd(window) else {
            return true;
        };
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return false;
            }
            let mut frame = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut frame) == 0 {
                return false;
            }
            let mut point = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            if windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point) == 0 {
                return false;
            }
            point.x >= frame.left
                && point.x < frame.right
                && point.y >= frame.top
                && point.y < frame.bottom
        }
    }

    pub fn system_reduce_motion() -> bool {
        let mut enabled = 1i32;
        let ok = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
                0x1042, // SPI_GETCLIENTAREAANIMATION
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            )
        };
        ok != 0 && enabled == 0
    }

    pub fn launched_as_login_item() -> bool {
        false
    }

    pub fn poll_events(&self) -> Vec<PlatformEvent> {
        let mut events = Vec::new();
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state != HotKeyState::Pressed {
                continue;
            }
            if let Some(which) = Shortcut::ALL.into_iter().find(|which| {
                self.shortcuts[*which as usize].is_some_and(|key| key.id() == event.id)
            }) {
                events.push(match which {
                    Shortcut::Toggle => PlatformEvent::Toggle,
                    Shortcut::NewNote => PlatformEvent::NewNote,
                    Shortcut::DailyNote => PlatformEvent::DailyNote,
                    Shortcut::Inbox => PlatformEvent::Inbox,
                });
            }
        }
        while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
            if let Some((_, action)) = self.menu_actions.iter().find(|(id, _)| *id == event.id) {
                events.push(*action);
            }
        }
        events
    }

    pub fn show(
        &mut self,
        window: &mut gpui::Window,
        _follow_pointer: bool,
    ) -> Result<(), Message> {
        let hwnd = hwnd(window)?;
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            SetForegroundWindow(hwnd);
        }
        window.activate_window();
        Ok(())
    }

    pub fn hide(&mut self, window: &mut gpui::Window) -> Result<(), Message> {
        let hwnd = hwnd(window)?;
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
        Ok(())
    }

    pub fn is_visible(&self, window: &gpui::Window) -> bool {
        hwnd(window).is_ok_and(|hwnd| unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 })
    }

    pub fn return_to_previous_app(&self) {}

    pub fn remember_frontmost_app(&mut self) {}
}

/// GPUI hides the caption but leaves the resize frame outside the client area.
/// That frame is unpainted, so the note shows a transparent gutter. Expanding
/// the client area lets the note paint to the window edge; the hit test below
/// keeps the edges resizable.
fn fill_window_frame(hwnd: HWND) -> Result<(), Message> {
    let procs = original_procs();
    let key = hwnd as isize;
    {
        let installed = procs.lock().unwrap_or_else(|error| error.into_inner());
        if installed.contains_key(&key) {
            return Ok(());
        }
    }
    let previous =
        unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, frame_proc as *const () as isize) };
    if previous == 0 {
        log::warn!("the note window procedure could not be replaced");
        return Err(Message::new("error.native-window-control"));
    }
    procs
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .insert(key, previous);
    Ok(())
}

fn original_procs() -> &'static Mutex<HashMap<isize, isize>> {
    static PROCS: OnceLock<Mutex<HashMap<isize, isize>>> = OnceLock::new();
    PROCS.get_or_init(|| Mutex::new(HashMap::new()))
}

unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCALCSIZE && wparam != 0 {
        let params = unsafe { &mut *(lparam as *mut NCCALCSIZE_PARAMS) };
        // A maximized window still needs the frame inset, or the client area
        // extends past the monitor.
        if unsafe { IsZoomed(hwnd) } != 0 {
            let dpi = unsafe { GetDpiForWindow(hwnd) };
            let frame_x = frame_thickness(dpi, SM_CXSIZEFRAME);
            let frame_y = frame_thickness(dpi, SM_CYSIZEFRAME);
            params.rgrc[0].left += frame_x;
            params.rgrc[0].right -= frame_x;
            params.rgrc[0].top += frame_y;
            params.rgrc[0].bottom -= frame_y;
        }
        return 0;
    }

    let result = unsafe { call_original(hwnd, msg, wparam, lparam) };
    if msg == WM_NCHITTEST && result == HTCLIENT as LRESULT {
        if let Some(hit) = unsafe { resize_hit(hwnd, lparam) } {
            return hit;
        }
    }
    if msg == WM_NCDESTROY {
        original_procs()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&(hwnd as isize));
    }
    result
}

unsafe fn call_original(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let previous = original_procs()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&(hwnd as isize))
        .copied()
        .unwrap_or(0);
    let proc: WNDPROC = unsafe { std::mem::transmute(previous) };
    unsafe { CallWindowProcW(proc, hwnd, msg, wparam, lparam) }
}

fn frame_thickness(dpi: u32, metric: i32) -> i32 {
    unsafe { GetSystemMetricsForDpi(metric, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) }
}

fn resize_margin(dpi: u32) -> i32 {
    ((12 * dpi as i32) + 48) / 96
}

unsafe fn resize_hit(hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    if style & WS_THICKFRAME == 0 || unsafe { IsZoomed(hwnd) } != 0 {
        return None;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return None;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    // A frameless note has no visible border, so the grab band is a little
    // wider than the system resize frame.
    let frame_x = frame_thickness(dpi, SM_CXSIZEFRAME).max(resize_margin(dpi));
    let frame_y = frame_thickness(dpi, SM_CYSIZEFRAME).max(resize_margin(dpi));
    let x = (lparam as u32 & 0xffff) as i16 as i32;
    let y = ((lparam as u32 >> 16) & 0xffff) as i16 as i32;
    let left = x < rect.left + frame_x;
    let right = x >= rect.right - frame_x;
    let top = y < rect.top + frame_y;
    let bottom = y >= rect.bottom - frame_y;
    let hit = match (left, right, top, bottom) {
        (true, _, true, _) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (true, _, _, _) => HTLEFT,
        (_, true, _, _) => HTRIGHT,
        (_, _, true, _) => HTTOP,
        (_, _, _, true) => HTBOTTOM,
        _ => return None,
    };
    Some(hit as LRESULT)
}

fn hwnd(window: &gpui::Window) -> Result<HWND, Message> {
    let handle = HasWindowHandle::window_handle(window).map_err(|error| {
        log::warn!("the window handle is unavailable: {error}");
        Message::new("error.native-window")
    })?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err(Message::new("error.native-window-control"));
    };
    Ok(handle.hwnd.get() as HWND)
}

fn tray_icon_image() -> Result<Icon, Message> {
    let bytes = include_bytes!("../../markraft-workspace/assets/icon/Markraft.png");
    let image = image::load_from_memory(bytes).map_err(|error| {
        log::warn!("the tray icon could not be read: {error}");
        Message::new("error.native-window-control")
    })?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Icon::from_rgba(rgba.into_raw(), width, height).map_err(|error| {
        log::warn!("the tray icon could not be created: {error}");
        Message::new("error.native-window-control")
    })
}

impl markraft_workspace::standalone::platform::PlatformServices for Platform {
    fn set_locale(&mut self, i18n: &crate::locale::I18n) {
        Platform::set_locale(self, i18n)
    }
    fn configure_window(&mut self, window: &mut gpui::Window) -> Result<(), Message> {
        Platform::configure_window(self, window)
    }
    fn set_shortcut(&mut self, which: Shortcut, shortcut: &str) -> Result<(), Message> {
        Platform::set_shortcut(self, which, shortcut)
    }
    fn suspend_shortcuts(&mut self) {
        Platform::suspend_shortcuts(self)
    }
    fn resume_shortcuts(&mut self) -> Result<(), Message> {
        Platform::resume_shortcuts(self)
    }
    fn app_is_active(&self) -> bool {
        Platform::app_is_active(self)
    }
    fn set_always_on_top(&self, window: &gpui::Window, value: bool) -> Result<(), Message> {
        Platform::set_always_on_top(self, window, value)
    }
    fn set_all_spaces(&self, window: &gpui::Window, value: bool) -> Result<(), Message> {
        Platform::set_all_spaces(self, window, value)
    }
    fn set_menu_bar_icon(&self, visible: bool) -> Result<(), Message> {
        Platform::set_menu_bar_icon(self, visible)
    }
    fn set_hidden_from_capture(&self, window: &gpui::Window, hidden: bool) -> Result<(), Message> {
        Platform::set_hidden_from_capture(self, window, hidden)
    }
    fn launch_at_login_enabled(&self) -> bool {
        Platform::launch_at_login_enabled(self)
    }
    fn set_launch_at_login(&mut self, value: bool) -> Result<(), Message> {
        Platform::set_launch_at_login(self, value)
    }
    fn pointer_inside(&self, window: &gpui::Window) -> bool {
        Platform::pointer_inside(self, window)
    }
    fn poll_events(&self) -> Vec<PlatformEvent> {
        Platform::poll_events(self)
    }
    fn show(&mut self, window: &mut gpui::Window, follow: bool) -> Result<(), Message> {
        Platform::show(self, window, follow)
    }
    fn hide(&mut self, window: &mut gpui::Window) -> Result<(), Message> {
        Platform::hide(self, window)
    }
    fn is_visible(&self, window: &gpui::Window) -> bool {
        Platform::is_visible(self, window)
    }
    fn return_to_previous_app(&self) {
        Platform::return_to_previous_app(self)
    }
    fn remember_frontmost_app(&mut self) {
        Platform::remember_frontmost_app(self)
    }
}
