//! Window services for hosts that are not macOS.
//!
//! The editor still asks for the same native entry points. Spell checking,
//! printing, translation and system text services are not wired yet, so those
//! calls report that the service is unavailable and the rest of the window
//! keeps working.

use crate::locale::Message;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[path = "platform/translation_disabled.rs"]
pub(crate) mod translation;

/// The version this copy says it is.
pub fn app_version() -> (String, Option<String>) {
    (env!("CARGO_PKG_VERSION").to_owned(), None)
}

/// The Windows product version, when the registry reports one.
pub fn system_version() -> Option<String> {
    #[cfg(windows)]
    {
        windows_product_version()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn windows_product_version() -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "DisplayVersion\0".encode_utf16().collect();
    let mut buffer = [0u16; 64];
    let mut size = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let units = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buffer[..units.min(buffer.len())]))
}

/// What a bug report needs to know about this copy and this machine.
pub fn debug_info() -> String {
    let (version, build) = app_version();
    let build = build.map(|build| format!(" ({build})")).unwrap_or_default();
    let system = system_version().unwrap_or_else(|| "unknown".to_owned());
    format!(
        "Markraft {version}{build}\n{} {system}, {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

/// The global shortcuts: one shows and hides the note, one opens a new note, one opens
/// today's daily note, and one starts an entry in the inbox note.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Shortcut {
    Toggle,
    NewNote,
    DailyNote,
    Inbox,
}

impl Shortcut {
    pub const ALL: [Shortcut; 4] = [
        Shortcut::Toggle,
        Shortcut::NewNote,
        Shortcut::DailyNote,
        Shortcut::Inbox,
    ];
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlatformEvent {
    Toggle,
    NewNote,
    DailyNote,
    Inbox,
    Settings,
    CheckForUpdates,
    ReportIssue,
    Quit,
}

/// Host-owned application services. The embedded workspace never creates these.
pub trait PlatformServices {
    fn set_locale(&mut self, i18n: &crate::locale::I18n);
    fn configure_window(&mut self, window: &mut gpui::Window) -> Result<(), Message>;
    fn set_shortcut(&mut self, shortcut: Shortcut, keys: &str) -> Result<(), Message>;
    fn suspend_shortcuts(&mut self);
    fn resume_shortcuts(&mut self) -> Result<(), Message>;
    fn app_is_active(&self) -> bool;
    fn set_always_on_top(&self, window: &gpui::Window, on: bool) -> Result<(), Message>;
    fn set_all_spaces(&self, window: &gpui::Window, on: bool) -> Result<(), Message>;
    fn set_menu_bar_icon(&self, visible: bool) -> Result<(), Message>;
    fn set_hidden_from_capture(&self, window: &gpui::Window, hidden: bool) -> Result<(), Message>;
    fn launch_at_login_enabled(&self) -> bool;
    fn set_launch_at_login(&mut self, enabled: bool) -> Result<(), Message>;
    fn pointer_inside(&self, window: &gpui::Window) -> bool;
    fn poll_events(&self) -> Vec<PlatformEvent>;
    fn show(&mut self, window: &mut gpui::Window, follow_pointer: bool) -> Result<(), Message>;
    fn hide(&mut self, window: &mut gpui::Window) -> Result<(), Message>;
    fn is_visible(&self, window: &gpui::Window) -> bool;
    fn return_to_previous_app(&self);
    fn remember_frontmost_app(&mut self);
}
pub type Platform = Box<dyn PlatformServices>;

const NO_NATIVE_WINDOW: &str = "error.native-window";

/// A window's native side. Settings asks for it when a page changes height.
pub struct NativeWindow {
    #[cfg(windows)]
    hwnd: windows_sys::Win32::Foundation::HWND,
}

impl NativeWindow {
    pub fn of(window: &gpui::Window) -> Option<Self> {
        #[cfg(windows)]
        {
            Some(Self {
                hwnd: native_hwnd(window)?,
            })
        }
        #[cfg(not(windows))]
        {
            let _ = window;
            None
        }
    }

    /// Only the window's native material follows this, which macOS alone draws.
    pub fn set_appearance(&self, _dark: Option<bool>) {}

    /// Give the window a content height of `height`, keeping its top edge.
    pub fn fit_height(&self, height: f32, _animate: bool) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::Foundation::RECT;
            use windows_sys::Win32::Graphics::Gdi::{
                GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
            };
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GetWindowRect, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
            };
            let mut frame = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(self.hwnd, &mut frame) == 0 {
                return;
            }
            let width = frame.right - frame.left;
            let mut next = height.round().max(1.) as i32;
            let mut top = frame.top;
            let monitor = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                rcMonitor: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                rcWork: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                dwFlags: 0,
            };
            // Keep the settings window inside the work area, above the taskbar.
            if !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0 {
                let work_height = (info.rcWork.bottom - info.rcWork.top).max(1);
                next = next.min(work_height);
                if top < info.rcWork.top {
                    top = info.rcWork.top;
                }
                if top + next > info.rcWork.bottom {
                    top = info.rcWork.bottom - next;
                }
            }
            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                frame.left,
                top,
                width,
                next,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        #[cfg(not(windows))]
        {
            let _ = height;
        }
    }
}

/// The Win32 window GPUI draws into.
#[cfg(windows)]
pub(crate) fn native_hwnd(window: &gpui::Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get() as windows_sys::Win32::Foundation::HWND)
}

#[cfg(windows)]
struct WindowDrag {
    hwnd: windows_sys::Win32::Foundation::HWND,
    start_x: i32,
    start_y: i32,
    left: i32,
    top: i32,
}

#[cfg(windows)]
thread_local! {
    static WINDOW_DRAG: std::cell::RefCell<Option<WindowDrag>> = const { std::cell::RefCell::new(None) };
}

/// Remember where a title-band press started. The window moves only after the
/// pointer travels a few pixels, so a click on the title can still rename.
pub(crate) fn begin_window_drag(window: &gpui::Window) {
    #[cfg(windows)]
    {
        let Some(hwnd) = native_hwnd(window) else {
            return;
        };
        unsafe {
            use windows_sys::Win32::Foundation::{POINT, RECT};
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture;
            use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};
            let mut cursor = POINT { x: 0, y: 0 };
            let mut frame = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetCursorPos(&mut cursor) == 0 || GetWindowRect(hwnd, &mut frame) == 0 {
                return;
            }
            SetCapture(hwnd);
            WINDOW_DRAG.with(|drag| {
                *drag.borrow_mut() = Some(WindowDrag {
                    hwnd,
                    start_x: cursor.x,
                    start_y: cursor.y,
                    left: frame.left,
                    top: frame.top,
                });
            });
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

/// Follow the pointer while a title-band drag is in progress.
pub(crate) fn continue_window_drag() {
    #[cfg(windows)]
    {
        const THRESHOLD: i32 = 4;
        let next = WINDOW_DRAG.with(|drag| {
            let slot = drag.borrow();
            let state = slot.as_ref()?;
            unsafe {
                use windows_sys::Win32::Foundation::POINT;
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
                use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
                if GetAsyncKeyState(0x01) >= 0 {
                    return Some(None);
                }
                let mut cursor = POINT { x: 0, y: 0 };
                if GetCursorPos(&mut cursor) == 0 {
                    return Some(None);
                }
                let dx = cursor.x - state.start_x;
                let dy = cursor.y - state.start_y;
                if dx.abs() < THRESHOLD && dy.abs() < THRESHOLD {
                    return None;
                }
                Some(Some((state.hwnd, state.left + dx, state.top + dy)))
            }
        });
        match next {
            Some(None) => end_window_drag(),
            Some(Some((hwnd, left, top))) => unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
                };
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    left,
                    top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            },
            None => {}
        }
    }
}

/// End a title-band drag and release the pointer.
pub(crate) fn end_window_drag() {
    #[cfg(windows)]
    {
        let active = WINDOW_DRAG.with(|drag| drag.borrow_mut().take().is_some());
        if active {
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
            }
        }
    }
}

#[cfg(windows)]
fn native_window_error() -> Message {
    Message::new(NO_NATIVE_WINDOW)
}

pub(crate) mod checking_panel {
    use super::text_checking::SpellDocument;
    use crate::storage::TextCheckingPreferences;
    use futures_channel::mpsc;

    #[derive(Clone, Copy, Debug)]
    pub(crate) enum CheckingPanel {
        Spelling,
        Substitutions,
    }

    impl CheckingPanel {
        pub(crate) fn menu_label(self, visible: bool) -> &'static str {
            match (self, visible) {
                (Self::Spelling, false) => "command.show-spelling",
                (Self::Spelling, true) => "command.hide-spelling",
                (Self::Substitutions, false) => "command.show-substitutions",
                (Self::Substitutions, true) => "command.hide-substitutions",
            }
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub(crate) enum SubstitutionKind {
        Quotes,
        Dashes,
        Text,
        Links,
        All,
    }

    #[derive(Debug)]
    pub(crate) enum PanelCommand {
        Focus,
        Next,
        Replace(String),
        Ignore,
        Settings(Vec<(crate::storage::TextCheckingSetting, bool)>),
        Substitute { document: bool },
    }

    pub(crate) struct PanelEvent {
        pub generation: u64,
        pub command: PanelCommand,
    }

    pub(crate) struct CheckingPanelSession;

    impl CheckingPanelSession {
        pub(crate) fn attach(
            _window: &gpui::Window,
            _checker: &SpellDocument,
            _settings: TextCheckingPreferences,
            _editable: bool,
        ) -> Result<(Self, mpsc::UnboundedReceiver<PanelEvent>), crate::locale::Message> {
            Err(crate::locale::Message::new("error.native-window-control"))
        }

        pub(crate) fn sync_focus(&self) {}

        pub(crate) fn update(
            &self,
            _generation: u64,
            _settings: TextCheckingPreferences,
            _editable: bool,
            _selected_length: usize,
        ) {
        }
    }
}

pub(crate) mod text_checking {
    use super::checking_panel::CheckingPanel;
    use crate::locale::Message;
    use std::ops::Range;

    #[derive(Clone, Copy, Debug, Default)]
    pub(crate) struct CheckOptions {
        pub spelling: bool,
        pub grammar: bool,
        pub quotes: bool,
        pub dashes: bool,
        pub replacements: bool,
        pub correction: bool,
        pub links: bool,
        pub data_detectors: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum CheckKind {
        Spelling,
        Grammar,
        Quote,
        Dash,
        Replacement,
        Correction,
        Link,
        Date,
        Address,
        Phone,
        Transit,
    }

    #[derive(Clone, Debug)]
    pub(crate) struct DetectedData;

    #[derive(Clone, Debug)]
    pub(crate) struct TextCheck {
        pub kind: CheckKind,
        pub range: Range<usize>,
        pub replacement: Option<String>,
        pub suggestions: Vec<String>,
        pub detail: Option<String>,
        pub url: Option<String>,
        pub data: Option<DetectedData>,
    }

    pub(crate) struct SpellDocument;

    impl SpellDocument {
        pub(crate) fn new() -> Result<Self, Message> {
            Err(Message::new("error.native-window-control"))
        }
        pub(crate) fn check(&self, _text: &str, _options: CheckOptions) -> Vec<TextCheck> {
            Vec::new()
        }
        pub(crate) fn tag(&self) -> isize {
            0
        }
        pub(crate) fn panel_visible(&self, _panel: CheckingPanel) -> bool {
            false
        }
        pub(crate) fn hide_panel(&self, _panel: CheckingPanel) {}
        pub(crate) fn show_panel(&self, _panel: CheckingPanel) {}
        pub(crate) fn update_panel(&self, _word: &str) {}
        pub(crate) fn update_grammar_panel(
            &self,
            _phrase: &str,
            _description: &str,
            _suggestions: &[String],
        ) {
        }
        pub(crate) fn guesses(&self, _text: &str, _range: Range<usize>) -> Vec<String> {
            Vec::new()
        }
        pub(crate) fn ignore(&self, _word: &str) {}
        pub(crate) fn learn(&self, _word: &str) {}
        pub(crate) fn has_learned(&self, _word: &str) -> bool {
            false
        }
        pub(crate) fn unlearn(&self, _word: &str) {}
    }
}

pub(crate) mod text_requestor {
    use super::text_services;
    use crate::locale::Message;
    use futures_channel::oneshot;

    #[derive(Debug, PartialEq)]
    pub(crate) enum TextReplacement {
        PlainText(String),
        PreserveStyles(String),
    }

    pub(crate) struct TextServiceSnapshot {
        pub text: String,
        pub editable: bool,
        pub prose: bool,
    }

    pub(crate) struct TextServiceSession;

    impl TextServiceSession {
        pub(crate) fn attach(
            _window: &gpui::Window,
            _snapshot: TextServiceSnapshot,
            _bounds: gpui::Bounds<gpui::Pixels>,
        ) -> Result<(Self, oneshot::Receiver<TextReplacement>), Message> {
            Err(Message::new("error.native-window-control"))
        }
        pub(crate) fn cancel(&mut self) {}
        pub(crate) fn writing_tools_items(&self) -> Option<&[()]> {
            None
        }
    }

    // Silence an unused import if the snapshot type is only named by callers.
    #[allow(dead_code)]
    fn _anchor(_: text_services::TextAnchor) {}
}

pub(crate) mod text_services {
    use super::text_checking::DetectedData;
    use crate::locale::Message;
    use gpui::{Bounds, Pixels, Window};
    use markraft_gpui::ContextTextPresentation;

    pub(crate) struct TextAnchor;

    impl TextAnchor {
        pub(crate) fn new(_window: &Window, _bounds: Bounds<Pixels>) -> Result<Self, Message> {
            Ok(Self)
        }
        pub(crate) fn show_definition(
            &self,
            _presentation: &ContextTextPresentation,
        ) -> Result<(), Message> {
            Err(Message::new("error.native-window-control"))
        }
        pub(crate) fn data_menu(&self, _action: &DetectedData) -> Result<(), Message> {
            Err(Message::new("error.native-window-control"))
        }
        pub(crate) fn share(&self, _text: &str) -> Result<(), Message> {
            Err(Message::new("error.native-window-control"))
        }
    }

    pub(crate) fn start_speaking(_text: &str) -> Result<(), Message> {
        Err(Message::new("error.native-window-control"))
    }
    pub(crate) fn stop_speaking() {}
    pub(crate) fn is_speaking() -> bool {
        false
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) struct OpenWithApplication {
        pub name: String,
        pub url: String,
        pub is_default: bool,
    }

    pub(crate) fn applications_for_url(_value: &str) -> Vec<OpenWithApplication> {
        Vec::new()
    }
    pub(crate) fn open_with(
        _value: &str,
        _application: &OpenWithApplication,
    ) -> Result<(), Message> {
        Err(Message::new("error.native-window-control"))
    }
}

pub(crate) mod print {
    use crate::locale::Message;
    use futures_channel::oneshot;
    use std::path::PathBuf;

    pub(crate) enum Destination {
        Panel,
        Pdf(PathBuf),
    }

    pub(crate) type Outcome = Result<bool, String>;

    pub(crate) fn print_html(
        _window: &gpui::Window,
        _html: &str,
        _destination: Destination,
    ) -> Result<oneshot::Receiver<Outcome>, Message> {
        Err(Message::new("error.native-window-control"))
    }
}

pub(crate) mod symbols {
    use gpui::{Image, ImageFormat, RenderImage, Rgba, SvgRenderer};
    use std::sync::Arc;

    /// Rasterize a window icon. Windows draws Segoe MDL2 Assets; other hosts
    /// that are not macOS get a simple tinted mark until they have their own.
    pub(crate) fn render(
        name: &str,
        extent: f32,
        scale: f32,
        color: Rgba,
    ) -> Option<Arc<RenderImage>> {
        if !extent.is_finite() || !scale.is_finite() || extent <= 0. || scale <= 0. {
            return None;
        }
        let pixels = (extent * scale).ceil() as u32;
        if pixels == 0 || pixels > 256 {
            return None;
        }
        let rgba = icon_pixels(name, pixels, color)?;
        let mut png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png, pixels, pixels);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().ok()?;
            writer.write_image_data(&rgba).ok()?;
        }
        Image::from_bytes(ImageFormat::Png, png)
            .to_image_data(SvgRenderer::new(Arc::new(())))
            .ok()
    }

    fn tint(color: Rgba) -> [u8; 4] {
        [
            (color.r.clamp(0., 1.) * 255.) as u8,
            (color.g.clamp(0., 1.) * 255.) as u8,
            (color.b.clamp(0., 1.) * 255.) as u8,
            (color.a.clamp(0., 1.) * 255.) as u8,
        ]
    }

    #[cfg(windows)]
    fn icon_pixels(name: &str, pixels: u32, color: Rgba) -> Option<Vec<u8>> {
        let glyph = mdl2_glyph(name)?;
        rasterize_glyph(glyph, pixels, color)
    }

    #[cfg(not(windows))]
    fn icon_pixels(_name: &str, pixels: u32, color: Rgba) -> Option<Vec<u8>> {
        let mut rgba = vec![0u8; (pixels * pixels * 4) as usize];
        let inset = (pixels / 6).max(1);
        let [red, green, blue, alpha] = tint(color);
        for y in 0..pixels {
            for x in 0..pixels {
                let edge = x < inset || y < inset || x + inset >= pixels || y + inset >= pixels;
                let mark = !edge && (x == y || x + y + 1 == pixels || x == pixels / 2);
                if mark {
                    let at = ((y * pixels + x) * 4) as usize;
                    rgba[at] = red;
                    rgba[at + 1] = green;
                    rgba[at + 2] = blue;
                    rgba[at + 3] = alpha;
                }
            }
        }
        Some(rgba)
    }

    /// Segoe MDL2 Assets code points for the symbols the window asks for.
    #[cfg(windows)]
    fn mdl2_glyph(name: &str) -> Option<char> {
        Some(match name {
            "plus" => '\u{E710}',
            "calendar" => '\u{E787}',
            "tray.and.arrow.down" => '\u{E896}',
            "chevron.backward" => '\u{E76B}',
            "chevron.forward" => '\u{E76C}',
            "plus.square.on.square" => '\u{E8C8}',
            "rectangle.dashed" => '\u{E722}',
            "arrow.backward" => '\u{E72B}',
            "arrow.forward" => '\u{E72A}',
            "arrow.uturn.backward" => '\u{E7A7}',
            "arrow.uturn.forward" => '\u{E7A6}',
            "eye.slash" => '\u{E7B3}',
            "power" => '\u{E7E8}',
            "magnifyingglass" => '\u{E721}',
            "ellipsis.circle" | "ellipsis" => '\u{E712}',
            "paintbrush" => '\u{E790}',
            "xmark.circle" | "xmark.circle.fill" => '\u{E711}',
            "chevron.up" => '\u{E70E}',
            "chevron.down" => '\u{E70D}',
            "arrow.up" => '\u{E74A}',
            "arrow.down" => '\u{E74B}',
            "textformat" | "textformat.abc.dottedunderline" | "character.cursor.ibeam" => {
                '\u{E8D2}'
            }
            "asterisk" => '\u{E735}',
            "chevron.up.chevron.down" => '\u{E70D}',
            "checkmark" => '\u{E73E}',
            "pin" | "pin.fill" => '\u{E718}',
            "trash" => '\u{E74D}',
            "eraser" => '\u{E75C}',
            "doc.on.clipboard" => '\u{E8C8}',
            "square.and.arrow.up" => '\u{E72D}',
            "printer" => '\u{E749}',
            "paperplane" => '\u{E724}',
            "doc.text" | "doc.plaintext" => '\u{E8A5}',
            "gearshape" => '\u{E713}',
            "keyboard" => '\u{E765}',
            "info.circle" | "questionmark" => '\u{E946}',
            "bold" => '\u{E8DD}',
            "italic" => '\u{E8DB}',
            "chevron.left.forwardslash.chevron.right" | "curlybraces.square" => '\u{E943}',
            "strikethrough" => '\u{EDE0}',
            "underline" => '\u{E8DC}',
            "link" => '\u{E71B}',
            "pencil" => '\u{E70F}',
            "folder" => '\u{E8B7}',
            "arrow.up.right.square" => '\u{E8A7}',
            "lock" => '\u{E72E}',
            "exclamationmark.triangle" => '\u{E7BA}',
            "arrow.triangle.branch" => '\u{E8AB}',
            "arrow.down.doc" => '\u{E74E}',
            "arrow.counterclockwise" => '\u{E72C}',
            "number" | "list.number" => '\u{E8EF}',
            "textformat.size" => '\u{E8E9}',
            "text.quote" => '\u{E8A1}',
            "paragraphsign" | "list.bullet" => '\u{E8FD}',
            "checklist" => '\u{E9D5}',
            "minus" => '\u{E738}',
            "tablecells" => '\u{E80A}',
            "arrow.up.to.line" => '\u{E74A}',
            "arrow.down.to.line" => '\u{E74B}',
            "arrow.left.to.line" => '\u{E72B}',
            "arrow.right.to.line" => '\u{E72A}',
            "square.split.1x2" | "square.split.2x1" => '\u{E74D}',
            "text.alignleft" => '\u{E8E4}',
            "text.aligncenter" => '\u{E8E3}',
            "text.alignright" => '\u{E8E2}',
            _ => return None,
        })
    }

    #[cfg(windows)]
    fn rasterize_glyph(glyph: char, pixels: u32, color: Rgba) -> Option<Vec<u8>> {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::Graphics::Gdi::{
            ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, CLIP_DEFAULT_PRECIS, CreateCompatibleDC,
            CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
            DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FF_DONTCARE, FW_NORMAL,
            GdiFlush, OUT_TT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
        };

        let side = pixels as i32;
        let face: Vec<u16> = "Segoe MDL2 Assets\0".encode_utf16().collect();
        let text = [glyph as u16];
        unsafe {
            let hdc = CreateCompatibleDC(std::ptr::null_mut());
            if hdc.is_null() {
                return None;
            }
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
            info.bmiHeader.biWidth = side;
            info.bmiHeader.biHeight = -side;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = std::ptr::null_mut();
            let dib = CreateDIBSection(
                hdc,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            if dib.is_null() || bits.is_null() {
                DeleteDC(hdc);
                return None;
            }
            let previous_bitmap = SelectObject(hdc, dib);
            let font = CreateFontW(
                -((pixels as i32 * 3) / 4).max(8),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_TT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                ANTIALIASED_QUALITY as u32,
                FF_DONTCARE as u32,
                face.as_ptr(),
            );
            if font.is_null() {
                SelectObject(hdc, previous_bitmap);
                DeleteObject(dib);
                DeleteDC(hdc);
                return None;
            }
            let previous_font = SelectObject(hdc, font);
            std::ptr::write_bytes(bits, 0, (pixels * pixels * 4) as usize);
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, 0x00FF_FFFF);
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: side,
                bottom: side,
            };
            DrawTextW(
                hdc,
                text.as_ptr(),
                1,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            GdiFlush();
            let source =
                std::slice::from_raw_parts(bits as *const u8, (pixels * pixels * 4) as usize);
            let [red, green, blue, alpha] = tint(color);
            let mut rgba = vec![0u8; source.len()];
            let mut inked = false;
            for (src, dst) in source.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
                // The DIB is BGRA. White text on black leaves coverage in the
                // brightest channel, which becomes the icon's alpha.
                let coverage = src[0].max(src[1]).max(src[2]);
                if coverage == 0 {
                    continue;
                }
                inked = true;
                dst[0] = red;
                dst[1] = green;
                dst[2] = blue;
                dst[3] = ((u16::from(coverage) * u16::from(alpha)) / 255) as u8;
            }
            SelectObject(hdc, previous_font);
            SelectObject(hdc, previous_bitmap);
            DeleteObject(font);
            DeleteObject(dib);
            DeleteDC(hdc);
            inked.then_some(rgba)
        }
    }
}

pub(crate) mod context_menu {
    use super::text_checking::DetectedData;
    use crate::locale::Message;
    use gpui::{Bounds, Pixels, Point, Window};

    #[derive(Clone, Copy, Debug)]
    pub(crate) enum TitleStyle {
        Bold,
        Italic,
        Underline,
    }

    #[derive(Clone, Debug, Default)]
    pub(crate) struct ItemAppearance {
        title_style: Option<TitleStyle>,
    }

    #[derive(Clone, Debug)]
    pub(crate) enum Row {
        Item {
            id: usize,
            label: String,
            enabled: bool,
            checked: Option<bool>,
            symbol: Option<&'static str>,
            appearance: ItemAppearance,
        },
        Separator,
        WritingTools,
        Submenu {
            label: String,
            enabled: bool,
            children: Vec<Row>,
            symbol: Option<&'static str>,
        },
        DetectedData {
            result: DetectedData,
        },
    }

    impl Row {
        pub(crate) fn with_title_style(mut self, style: TitleStyle) -> Self {
            if let Self::Item { appearance, .. } = &mut self {
                appearance.title_style = Some(style);
            }
            self
        }
        pub(crate) fn with_symbol(mut self, name: &'static str) -> Self {
            match &mut self {
                Self::Item { symbol, .. } | Self::Submenu { symbol, .. } => *symbol = Some(name),
                _ => {}
            }
            self
        }
    }

    pub(crate) fn selection_label(text: &str) -> String {
        let collapsed = text
            .split(['\n', '\r'])
            .collect::<Vec<_>>()
            .join(" ")
            .replace('\u{a0}', " ");
        let trimmed = collapsed.trim();
        let mut label: String = trimmed.chars().take(30).collect();
        if trimmed.chars().count() > 30 {
            label.push('…');
        }
        label
    }

    pub(crate) struct PreparedMenu {
        rows: Vec<Row>,
        #[cfg(windows)]
        hwnd: windows_sys::Win32::Foundation::HWND,
    }

    impl PreparedMenu {
        pub(crate) fn new(
            rows: &[Row],
            window: &Window,
            _anchor: Bounds<Pixels>,
            _writing_tools: Option<&[()]>,
        ) -> Result<Self, Message> {
            #[cfg(windows)]
            {
                let hwnd = super::native_hwnd(window)
                    .ok_or_else(|| Message::new("error.native-window"))?;
                Ok(Self {
                    rows: rows.to_vec(),
                    hwnd,
                })
            }
            #[cfg(not(windows))]
            {
                let _ = (rows, window);
                Err(Message::new("error.native-window-control"))
            }
        }

        pub(crate) fn show(self, position: Point<Pixels>) -> Option<usize> {
            #[cfg(windows)]
            {
                show_menu(self.hwnd, &self.rows, position)
            }
            #[cfg(not(windows))]
            {
                let _ = (self, position);
                None
            }
        }
    }

    #[cfg(windows)]
    fn show_menu(
        hwnd: windows_sys::Win32::Foundation::HWND,
        rows: &[Row],
        position: Point<Pixels>,
    ) -> Option<usize> {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
            MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
        };

        fn wide(text: &str) -> Vec<u16> {
            text.encode_utf16().chain(std::iter::once(0)).collect()
        }
        fn append(menu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU, rows: &[Row]) {
            for row in rows {
                match row {
                    Row::Item {
                        id, label, enabled, ..
                    } => {
                        let flags = MF_STRING | if *enabled { 0 } else { MF_GRAYED };
                        let text = wide(label);
                        unsafe {
                            AppendMenuW(menu, flags, *id + 1, text.as_ptr());
                        }
                    }
                    Row::Separator | Row::WritingTools => unsafe {
                        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                    },
                    Row::Submenu {
                        label,
                        enabled,
                        children,
                        ..
                    } => {
                        let child = unsafe { CreatePopupMenu() };
                        if child.is_null() {
                            continue;
                        }
                        append(child, children);
                        let flags = MF_POPUP | if *enabled { 0 } else { MF_GRAYED };
                        let text = wide(label);
                        unsafe {
                            AppendMenuW(menu, flags, child as usize, text.as_ptr());
                        }
                    }
                    Row::DetectedData { .. } => {}
                }
            }
        }

        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return None;
        }
        append(menu, rows);
        let mut point = POINT {
            x: f32::from(position.x).round() as i32,
            y: f32::from(position.y).round() as i32,
        };
        unsafe {
            ClientToScreen(hwnd, &mut point);
            let chosen = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            (chosen > 0).then_some((chosen - 1) as usize)
        }
    }
}
