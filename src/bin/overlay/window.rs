use std::sync::atomic::{AtomicU16, Ordering};
mod panel;

const LANG_VI: usize = 16;
const LANG_EN: usize = 17;

fn language_file() -> Option<std::path::PathBuf> {
    Some(settings_file()?.with_file_name("statfin-language.txt"))
}
thread_local! {
    static ENGLISH: std::cell::Cell<bool> = std::cell::Cell::new(language_file().and_then(|path|std::fs::read_to_string(path).ok()).is_some_and(|s|s.trim()=="en"));
}
pub(super) fn tr<T>(vi: T, en: T) -> T {
    if ENGLISH.get() { en } else { vi }
}
fn set_language(english: bool) {
    ENGLISH.set(english);
    if !language_file().is_some_and(|path| std::fs::write(path, tr("vi", "en")).is_ok()) {
        show_error(tr(
            "Không lưu được ngôn ngữ.",
            "Could not save the language setting.",
        ));
    }
}

use super::draw::{self, Frame};
use hardware_monitor::{GpuMode, GpuView, Monitor, Snapshot, fields::GPU};
use std::sync::atomic::AtomicU8;
use std::{
    io,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        Shell::{
            NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
            Shell_NotifyIconW,
        },
        WindowsAndMessaging::*,
    },
};
use windows_sys::core::w;

const CLASS: *const u16 = w!("RustHardwareMonitor.Overlay");
const TITLE: *const u16 = w!("StatFin");
const TRAY: u32 = WM_APP + 1;
const EVENT: u32 = WM_APP + 2;
const LOCK: usize = 1;
const PIN: usize = 14;
const TOP_RIGHT: usize = 15;
const DISPLAY_CHANGED: usize = 18;
const HIDE: usize = 2;
const QUIT: usize = 3;
const MENU: usize = 4;
const MOVED: usize = 5;
const OPEN: usize = 6;
const REFRESH: usize = 7;
const FAILED: usize = 8;
const RESET: usize = 9;
const SHOW_ALL: usize = 11;
const ZOOM_IN: usize = 12;
const ZOOM_OUT: usize = 13;
const DEFAULT_ZOOM: u32 = 75;
const DEFAULT_FIELDS: u16 = {
    use hardware_monitor::fields::*;
    CPU_USAGE | CPU_TEMP | CPU_POWER | GPU_USAGE | GPU_TEMP | GPU_POWER | RAM
};
const ZOOMS: [u32; 10] = [50, 65, 75, 85, 100, 110, 125, 150, 175, 200];
const FIRST_ZOOM: usize = 200;
const LAST_ZOOM: usize = FIRST_ZOOM + ZOOMS.len() - 1;

fn zoom_file() -> Option<PathBuf> {
    Some(settings_file()?.with_file_name("overlay-zoom.txt"))
}
fn load_zoom() -> u32 {
    zoom_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse().ok())
        .filter(|v| ZOOMS.contains(v))
        .unwrap_or(DEFAULT_ZOOM)
}
fn next_zoom(current: u32, action: usize) -> u32 {
    match action {
        ZOOM_IN => ZOOMS.into_iter().find(|v| *v > current).unwrap_or(current),
        ZOOM_OUT => ZOOMS
            .into_iter()
            .rev()
            .find(|v| *v < current)
            .unwrap_or(current),
        FIRST_ZOOM..=LAST_ZOOM => ZOOMS[action - FIRST_ZOOM],
        _ => current,
    }
}
const FIRST_FIELD: usize = 100;
const LAST_FIELD: usize = FIRST_FIELD + draw::ITEMS.len() - 1;

fn fields_file() -> Option<PathBuf> {
    Some(settings_file()?.with_file_name("overlay-fields.txt"))
}

fn load_fields() -> u16 {
    fields_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse().ok())
        .filter(|v| (1..=draw::ALL).contains(v))
        .unwrap_or(DEFAULT_FIELDS)
}

fn toggle_field(mask: u16, index: usize) -> u16 {
    let new = mask ^ (1 << index);
    if new == 0 { mask } else { new }
}
const GPU_MODE: usize = 220;
const GPU_LAST: usize = GPU_MODE + 3;
fn gpu_file() -> Option<PathBuf> {
    Some(settings_file()?.with_file_name("statfin-gpu.txt"))
}
fn load_gpu_mode() -> GpuMode {
    gpu_file()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|s| s.trim().parse::<u8>().ok())
        .map(GpuMode::from)
        .unwrap_or_default()
}
const RECREATE_TRAY: usize = 10;
static TASKBAR_CREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

pub fn show_error(error: &str) {
    let text: Vec<_> = error.encode_utf16().chain([0]).collect();
    // SAFETY: both strings are NUL terminated and live until the dialog closes.
    unsafe {
        MessageBoxW(null_mut(), text.as_ptr(), TITLE, MB_ICONERROR);
    }
}

fn post(window: HWND, action: usize) {
    // SAFETY: messages contain only integer commands, no borrowed pointers.
    unsafe {
        PostMessageW(window, EVENT, action, 0);
    }
}

// Keep state in the outer message loop. Windows can re-enter this callback
// while the user moves the window or opens the context menu.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Win32 supplies the window and parameters for this dispatch.
    unsafe {
        match msg {
            WM_NCHITTEST => {
                return if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0 {
                    HTTRANSPARENT as isize
                } else if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0 {
                    HTCLIENT as isize
                } else {
                    HTCAPTION as isize
                };
            }
            WM_MOUSEWHEEL
                if wp & 0x0008 != 0
                    && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0 =>
            {
                let delta = (wp >> 16) as i16;
                if delta != 0 {
                    post(hwnd, if delta > 0 { ZOOM_IN } else { ZOOM_OUT });
                }
            }
            WM_SYSCOMMAND
                if (wp as u32 & 0xfff0) == SC_MOVE
                    && GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0 =>
            {
                return 0;
            }
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(
                    null_mut(),
                    if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0 {
                        IDC_ARROW
                    } else {
                        IDC_SIZEALL
                    },
                ));
                return 1;
            }
            WM_NCLBUTTONDBLCLK => post(hwnd, LOCK),
            WM_NCRBUTTONUP | WM_RBUTTONUP => post(hwnd, MENU),
            WM_EXITSIZEMOVE => post(hwnd, MOVED),
            WM_DISPLAYCHANGE | WM_DPICHANGED => post(hwnd, DISPLAY_CHANGED),
            WM_HOTKEY => post(hwnd, wp),
            TRAY => match lp as u32 {
                WM_LBUTTONUP => post(hwnd, OPEN),
                WM_RBUTTONUP => post(hwnd, MENU),
                _ => {}
            },
            WM_DESTROY => PostQuitMessage(0),
            _ if msg != 0 && TASKBAR_CREATED.get() == Some(&msg) => post(hwnd, RECREATE_TRAY),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    0
}

fn present(hwnd: HWND, frame: &Frame) -> io::Result<()> {
    let mut bitmap = BITMAPINFO::default();
    bitmap.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bitmap.bmiHeader.biWidth = frame.width;
    bitmap.bmiHeader.biHeight = -frame.height;
    bitmap.bmiHeader.biPlanes = 1;
    bitmap.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let size = SIZE {
        cx: frame.width,
        cy: frame.height,
    };
    let origin = POINT::default();
    assert_eq!(frame.pixels.len(), (size.cx * size.cy) as usize);
    // SAFETY: the 32-bit, top-down DIB has exactly width*height pixels. The
    // previous GDI object is restored before freeing the bitmap and memory DC.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err(io::Error::last_os_error());
        }
        let image = CreateDIBSection(dc, &bitmap, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if image.is_null() {
            let error = io::Error::last_os_error();
            DeleteDC(dc);
            return Err(error);
        }
        std::ptr::copy_nonoverlapping(
            frame.pixels.as_ptr(),
            bits.cast::<u32>(),
            frame.pixels.len(),
        );
        let old = SelectObject(dc, image);
        let ok = UpdateLayeredWindow(
            hwnd,
            null_mut(),
            null(),
            &size,
            dc,
            &origin,
            0,
            &blend,
            ULW_ALPHA,
        );
        let result = if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        };
        SelectObject(dc, old);
        DeleteObject(image);
        DeleteDC(dc);
        result
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Position {
    x: i32,
    y: i32,
    locked: bool,
    pinned: bool,
}

fn settings_file() -> Option<PathBuf> {
    Some(
        std::env::current_exe()
            .ok()?
            .with_file_name("overlay-position.txt"),
    )
}

enum Placement {
    Current,
    TopRight,
    Saved,
}

impl Position {
    // Placement::TopRight computes the coordinates after the overlay has its real size.
    const FIRST_RUN: Self = Self {
        x: 0,
        y: 0,
        locked: true,
        pinned: false,
    };

    fn parse(text: &str) -> Option<Self> {
        let mut fields = text.split_whitespace();
        let x: i32 = fields.next()?.parse().ok()?;
        let y: i32 = fields.next()?.parse().ok()?;
        let locked = fields.next()?.parse().ok()?;
        let pinned = fields.next().unwrap_or("false").parse().ok()?;
        (x.unsigned_abs() < 1_000_000 && y.unsigned_abs() < 1_000_000).then_some(Self {
            x,
            y,
            locked,
            pinned,
        })
    }

    fn save(self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::write(
                path,
                format!("{} {} {} {}\n", self.x, self.y, self.locked, self.pinned),
            );
        }
    }

    fn fit(&mut self, area: RECT, w: i32, h: i32) {
        self.x = self.x.clamp(area.left, (area.right - w).max(area.left));
        self.y = self.y.clamp(area.top, (area.bottom - h).max(area.top));
    }

    fn place(&mut self, hwnd: HWND, placement: Placement) {
        let mut rect = RECT::default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: hwnd is live and output structs are fully allocated.
        unsafe {
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return;
            }
            let display = match placement {
                Placement::TopRight => MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY),
                Placement::Saved => MonitorFromPoint(
                    POINT {
                        x: self.x,
                        y: self.y,
                    },
                    MONITOR_DEFAULTTONEAREST,
                ),
                Placement::Current => MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
            };
            if GetMonitorInfoW(display, &mut info) == 0 {
                return;
            }
            let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
            (self.x, self.y) = match placement {
                Placement::TopRight => (info.rcWork.right - w - 24, info.rcWork.top + 24),
                Placement::Saved => (self.x, self.y),
                Placement::Current => (rect.left, rect.top),
            };
            self.fit(info.rcWork, w, h);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                self.x,
                self.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

// Look only for the foreground game above StatFin, ignoring unrelated overlays.
// Bound the walk because the desktop can change while enumerating the Z order.
fn covered_by(hwnd: HWND, front: HWND) -> bool {
    let mut current = hwnd;
    for _ in 0..64 {
        // SAFETY: GetWindow returns null at the end or for a stale window handle.
        current = unsafe { GetWindow(current, GW_HWNDPREV) };
        if current.is_null() {
            break;
        }
        if current == front {
            return true;
        }
    }
    false
}

fn fullscreen_window(hwnd: HWND) -> HWND {
    let mut rect = RECT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: both output buffers are valid, and stale foreground handles fail the query.
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null()
            || GetWindowRect(front, &mut rect) == 0
            || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) == 0
        {
            return null_mut();
        }
        let area = info.rcMonitor;
        if rect.left <= area.left
            && rect.top <= area.top
            && rect.right >= area.right
            && rect.bottom >= area.bottom
        {
            return front;
        }
    }
    null_mut()
}

fn apply_controls(hwnd: HWND, pos: Position) {
    let locked = pos.locked;
    // SAFETY: GWLP_USERDATA stores only the pin flag for this overlay window.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, pos.pinned as isize);
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let new_style = if locked {
            style | WS_EX_TRANSPARENT
        } else {
            style & !WS_EX_TRANSPARENT
        };
        SetWindowLongW(hwnd, GWL_EXSTYLE, new_style as i32);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

fn menu(
    hwnd: HWND,
    pos: Position,
    visible: bool,
    keys: [bool; 3],
    selection: draw::Selection,
    zoom: u32,
) -> usize {
    let fields = selection.enabled;
    // SAFETY: menu labels stay alive during each copy; the popup is destroyed
    // before returning, including when the user dismisses without a selection.
    unsafe {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return 0;
        }
        AppendMenuW(
            popup,
            MF_STRING,
            OPEN,
            tr(w!("Mở StatFin"), w!("Open StatFin")),
        );
        let items = CreatePopupMenu();
        if !items.is_null() {
            for (i, label) in draw::ITEMS.iter().enumerate() {
                if selection.available & (1 << i) == 0 {
                    continue;
                }
                if matches!(i, 4 | 7 | 12 | 14)
                    || ((9..12).contains(&i)
                        && selection.available & (0b111 << 9) & ((1 << i) - 1) == 0)
                {
                    AppendMenuW(items, MF_SEPARATOR, 0, null());
                }
                let text = if matches!(i, 10 | 11) && selection.single_fan() {
                    tr("Quạt (RPM)", "Fan (RPM)")
                } else {
                    tr(*label, draw::ITEMS_EN[i])
                };
                let wide: Vec<_> = text.encode_utf16().chain([0]).collect();
                let mut flags = if fields & (1 << i) != 0 {
                    MF_CHECKED
                } else {
                    MF_STRING
                };
                if fields == 1 << i {
                    flags |= MF_GRAYED;
                }
                AppendMenuW(items, flags, FIRST_FIELD + i, wide.as_ptr());
            }
            AppendMenuW(items, MF_SEPARATOR, 0, null());
            AppendMenuW(
                items,
                MF_STRING,
                SHOW_ALL,
                tr(w!("Hiện tất cả"), w!("Show all")),
            );
            AppendMenuW(
                popup,
                MF_POPUP,
                items as usize,
                tr(w!("Thông số hiển thị"), w!("Visible metrics")),
            );
            AppendMenuW(popup, MF_SEPARATOR, 0, null());
        }
        let sizes = CreatePopupMenu();
        if !sizes.is_null() {
            for (index, percent) in ZOOMS.iter().enumerate() {
                let flags = if *percent == zoom {
                    MF_CHECKED
                } else {
                    MF_STRING
                };
                let label: Vec<_> = format!("{percent}%").encode_utf16().chain([0]).collect();
                AppendMenuW(sizes, flags, FIRST_ZOOM + index, label.as_ptr());
            }
            let title: Vec<_> = format!("{} ({zoom}%)", tr("Kích thước", "Size"))
                .encode_utf16()
                .chain([0])
                .collect();
            AppendMenuW(popup, MF_POPUP, sizes as usize, title.as_ptr());
        }
        let pin = if keys[2] {
            tr(
                w!("Khóa vị trí\tCtrl+Alt+P"),
                w!("Lock position\tCtrl+Alt+P"),
            )
        } else {
            tr(w!("Khóa vị trí"), w!("Lock position"))
        };
        AppendMenuW(
            popup,
            if pos.pinned { MF_CHECKED } else { MF_STRING },
            PIN,
            pin,
        );
        let locked = pos.locked;
        let lock = if keys[0] {
            tr(w!("Bấm xuyên\tCtrl+Alt+L"), w!("Click-through\tCtrl+Alt+L"))
        } else {
            tr(w!("Bấm xuyên"), w!("Click-through"))
        };
        AppendMenuW(
            popup,
            if locked { MF_CHECKED } else { MF_STRING },
            LOCK,
            lock,
        );
        let toggle = match (visible, keys[1]) {
            (true, true) => tr(w!("Ẩn bảng\tCtrl+Alt+H"), w!("Hide overlay\tCtrl+Alt+H")),
            (false, true) => tr(w!("Hiện bảng\tCtrl+Alt+H"), w!("Show overlay\tCtrl+Alt+H")),
            (true, false) => tr(w!("Ẩn bảng"), w!("Hide overlay")),
            (false, false) => tr(w!("Hiện bảng"), w!("Show overlay")),
        };
        AppendMenuW(popup, MF_STRING, HIDE, toggle);
        AppendMenuW(
            popup,
            MF_STRING,
            RESET,
            tr(w!("Đưa về góc trên bên phải"), w!("Move to top right")),
        );
        AppendMenuW(popup, MF_SEPARATOR, 0, null());
        AppendMenuW(popup, MF_STRING, QUIT, tr(w!("Thoát"), w!("Exit")));
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        SetForegroundWindow(hwnd);
        let action = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            cursor.x,
            cursor.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(popup);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        action as usize
    }
}

struct Tray(NOTIFYICONDATAW);

impl Tray {
    fn new(hwnd: HWND) -> Self {
        // SAFETY: resource 1 is the icon group embedded from monitor.rc.
        // Without LR_SHARED, Drop owns the returned small icon.
        let handle = unsafe {
            LoadImageW(
                GetModuleHandleW(null()),
                std::ptr::without_provenance(1),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
            )
        };
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: TRAY,
            hIcon: handle,
            ..Default::default()
        };
        Self::set_tip(&mut data);
        Self(data)
    }

    fn set_tip(data: &mut NOTIFYICONDATAW) {
        let tip = tr(
            "StatFin • Nhấp để mở ứng dụng, chuột phải để tùy chỉnh",
            "StatFin • Click to open, right-click for options",
        );
        data.szTip.fill(0);
        for (dst, ch) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
            *dst = ch;
        }
    }

    fn update_tip(&mut self) {
        Self::set_tip(&mut self.0);
        // SAFETY: the icon is registered and self owns its data.
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &self.0);
        }
    }

    fn register(&self) {
        // SAFETY: the tray data and icon live until the message loop ends.
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &self.0);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: this object owns the icon and registration.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.0);
            DestroyIcon(self.0.hIcon);
        }
    }
}

type Latest = Arc<Mutex<Option<(u16, Snapshot)>>>;

fn sample_in_background(
    hwnd: HWND,
    latest: Latest,
    selected: Arc<AtomicU16>,
    gpu_mode: Arc<AtomicU8>,
) {
    let address = hwnd as usize;
    std::thread::spawn(move || {
        let hwnd = address as HWND;
        let Ok(mut monitor) = Monitor::with_fields(selected.load(Ordering::Relaxed)) else {
            post(hwnd, FAILED);
            return;
        };
        let (mut available, detected) = monitor.detect_hardware();
        let mut view = GpuView::default();
        view.masks[0] = available & GPU;
        loop {
            let data = monitor.next_selected(|| {
                if let Ok((fans, mut cards)) = detected.try_recv() {
                    available |= fans;
                    cards.masks[0] |= available & GPU;
                    view = cards;
                }
                view.select(gpu_mode.load(Ordering::Relaxed).into());
                let supported = (available & !GPU) | view.active();
                (
                    draw::Selection::new(selected.load(Ordering::Relaxed), supported).enabled,
                    view.clone(),
                )
            });
            let Ok(mut slot) = latest.lock() else {
                return;
            };
            *slot = Some(((available & !GPU) | data.view.active(), data));
            drop(slot);
            post(hwnd, REFRESH);
        }
    });
}

pub fn run() -> io::Result<()> {
    let startup = std::env::args_os().any(|arg| arg == "--startup");
    // SAFETY: setup runs on the UI thread before any windows are created.
    let (hwnd, mut position, reset) = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        TASKBAR_CREATED.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")));
        let previous = FindWindowW(CLASS, null());
        if !previous.is_null() {
            if !startup {
                post(previous, OPEN);
            }
            return Ok(());
        }
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(procedure),
            lpszClassName: CLASS,
            style: CS_DBLCLKS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        let stored = settings_file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|s| Position::parse(&s));
        let pos = stored.unwrap_or(Position::FIRST_RUN);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            CLASS,
            TITLE,
            WS_POPUP,
            pos.x,
            pos.y,
            draw::WIDTH,
            draw::HEIGHT,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        (hwnd, pos, stored.is_none())
    };
    let font = draw::load_font()?;
    let mut tray = Tray::new(hwnd);
    tray.register();
    let latest = Latest::default();
    let mut visible = true;
    let mut fullscreen = null_mut();
    let mut snapshot = None;
    let mut saved = load_fields();
    let mut selection = draw::Selection::new(saved, draw::ALL & !hardware_monitor::fields::FANS);
    let mut zoom = load_zoom();
    // SAFETY: Windows owns this shared class icon for the module lifetime.
    let icon = unsafe { LoadIconW(GetModuleHandleW(null()), std::ptr::without_provenance(1)) };
    let panel = panel::create(icon)?;
    let render = |sample: Option<&Snapshot>, locked, fields, zoom| {
        // SAFETY: hwnd belongs to this thread and is live during drawing.
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        present(
            hwnd,
            &draw::render(&font, sample, dpi, locked, fields, zoom),
        )
    };
    apply_controls(hwnd, position);
    render(None, position.locked, selection, zoom)?;
    position.place(
        hwnd,
        if reset {
            Placement::TopRight
        } else {
            Placement::Saved
        },
    );
    let selected = Arc::new(AtomicU16::new(saved));
    let gpu_mode = Arc::new(AtomicU8::new(load_gpu_mode() as u8));
    sample_in_background(hwnd, latest.clone(), selected.clone(), gpu_mode.clone());

    // SAFETY: all dispatch and window operations occur on the owning UI thread.
    unsafe {
        let modifiers = MOD_ALT | MOD_CONTROL | MOD_NOREPEAT;
        let keys = [
            RegisterHotKey(hwnd, LOCK as i32, modifiers, 'L' as u32) != 0,
            RegisterHotKey(hwnd, HIDE as i32, modifiers, 'H' as u32) != 0,
            RegisterHotKey(hwnd, PIN as i32, modifiers, 'P' as u32) != 0,
        ];
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if !startup {
            panel::show(panel);
        }
        let mut update = true;
        let mut msg = MSG::default();
        loop {
            if update && IsWindowVisible(panel) != 0 && IsIconic(panel) == 0 {
                panel::update(
                    panel,
                    &font,
                    snapshot.as_ref(),
                    selection,
                    zoom,
                    position,
                    (visible, keys),
                );
            }
            update = false;
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err(io::Error::last_os_error()),
                0 => break,
                _ => {}
            }
            if msg.message != EVENT {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                continue;
            }
            let mut action = msg.wParam;
            if action == MENU {
                action = menu(hwnd, position, visible, keys, selection, zoom);
            }
            update = true;
            match action {
                LANG_VI | LANG_EN => {
                    set_language(action == LANG_EN);
                    tray.update_tip();
                    continue;
                }
                OPEN => {
                    panel::show(panel);
                    continue;
                }
                ZOOM_IN | ZOOM_OUT | FIRST_ZOOM..=LAST_ZOOM => {
                    let next = next_zoom(zoom, action);
                    if next == zoom {
                        continue;
                    }
                    let mut old = RECT::default();
                    let mut area = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    let anchored = GetWindowRect(hwnd, &mut old) != 0
                        && GetMonitorInfoW(
                            MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                            &mut area,
                        ) != 0;
                    zoom = next;
                    render(snapshot.as_ref(), position.locked, selection, zoom)?;
                    let mut new = RECT::default();
                    if anchored && GetWindowRect(hwnd, &mut new) != 0 {
                        // Keep the nearest work-area edges fixed during zoom.
                        let work = area.rcWork;
                        let x = if old.left - work.left > work.right - old.right {
                            old.right - (new.right - new.left)
                        } else {
                            old.left
                        };
                        let y = if old.top - work.top > work.bottom - old.bottom {
                            old.bottom - (new.bottom - new.top)
                        } else {
                            old.top
                        };
                        SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE);
                    }
                    position.place(hwnd, Placement::Current);
                    position.save();
                    if let Some(path) = zoom_file() {
                        let _ = std::fs::write(path, zoom.to_string());
                    }
                    continue;
                }
                GPU_MODE..=GPU_LAST => {
                    let Some(s) = snapshot.as_mut() else {
                        continue;
                    };
                    if !s.view.dual() {
                        continue;
                    }
                    let mode = (action - GPU_MODE) as u8;
                    if s.view.mode as u8 == mode {
                        continue;
                    }
                    gpu_mode.store(mode, Ordering::Relaxed);
                    s.view.select(mode.into());
                    s.gpu = Default::default();
                    s.second = Default::default();
                    selection =
                        draw::Selection::new(saved, (selection.available & !GPU) | s.view.active());
                    if let Some(path) = gpu_file() {
                        let _ = std::fs::write(path, mode.to_string());
                    }
                    render(snapshot.as_ref(), position.locked, selection, zoom)?;
                    position.place(hwnd, Placement::Current);
                    continue;
                }
                FIRST_FIELD..=LAST_FIELD | SHOW_ALL => {
                    let fields = if action == SHOW_ALL {
                        selection.available
                    } else {
                        let index = action - FIRST_FIELD;
                        if selection.available & (1 << index) == 0 {
                            continue;
                        }
                        toggle_field(selection.enabled, index)
                    };
                    // Keep choices for hardware not present on this machine.
                    saved = (saved & !selection.available) | fields;
                    selection.enabled = fields;
                    selected.store(saved, Ordering::Relaxed);
                    if let Some(path) = fields_file() {
                        let _ = std::fs::write(path, saved.to_string());
                    }
                    render(snapshot.as_ref(), position.locked, selection, zoom)?;
                    position.place(hwnd, Placement::Current);
                    position.save();
                    continue;
                }
                RECREATE_TRAY => {
                    tray.register();
                    continue;
                }
                REFRESH => {
                    let front = if visible {
                        fullscreen_window(hwnd)
                    } else {
                        null_mut()
                    };
                    if !front.is_null() && (front != fullscreen || covered_by(hwnd, front)) {
                        SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                    fullscreen = front;
                    if let Ok(mut slot) = latest.lock()
                        && let Some((available, data)) = slot.take()
                        && (!data.view.dual()
                            || data.view.mode as u8 == gpu_mode.load(Ordering::Relaxed))
                    {
                        let resize = selection.available != available
                            || snapshot
                                .as_ref()
                                .is_none_or(|s| s.view.mode != data.view.mode);
                        selection = draw::Selection::new(saved, available);
                        snapshot = Some(data);
                        if resize && visible {
                            render(snapshot.as_ref(), position.locked, selection, zoom)?;
                            position.place(hwnd, Placement::Current);
                            continue;
                        }
                    }
                }
                PIN => {
                    position.pinned = !position.pinned;
                    apply_controls(hwnd, position);
                    position.save();
                    continue;
                }
                TOP_RIGHT => {
                    position.place(hwnd, Placement::TopRight);
                    position.save();
                    visible = true;
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                LOCK | RESET => {
                    if action == RESET {
                        position.pinned = false;
                    }
                    position.locked = action == LOCK && !position.locked;
                    apply_controls(hwnd, position);
                    if action != LOCK {
                        visible = true;
                        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    }
                    if action == RESET {
                        position.place(hwnd, Placement::TopRight);
                    }
                    position.save();
                }
                DISPLAY_CHANGED => {
                    render(snapshot.as_ref(), position.locked, selection, zoom)?;
                    // Keep the saved desktop position across temporary game resolutions.
                    let mut temporary = position;
                    temporary.place(hwnd, Placement::Saved);
                    fullscreen = null_mut();
                    continue;
                }
                MOVED => {
                    render(snapshot.as_ref(), position.locked, selection, zoom)?;
                    position.place(hwnd, Placement::Current);
                    position.save();
                    continue;
                }
                HIDE => {
                    visible = !visible;
                    fullscreen = null_mut();
                    ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
                }
                QUIT => {
                    DestroyWindow(panel);
                    DestroyWindow(hwnd);
                    break;
                }
                FAILED => {
                    return Err(io::Error::other(tr(
                        "Không thể khởi tạo bộ đọc thông số.",
                        "Could not start the sensor reader.",
                    )));
                }
                _ => continue,
            }
            if visible {
                render(snapshot.as_ref(), position.locked, selection, zoom)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_run_is_compact_and_click_through() {
        use hardware_monitor::fields::*;
        assert_eq!(DEFAULT_FIELDS.count_ones(), 7);
        assert_eq!(draw::layout(DEFAULT_FIELDS).2, 94);
        let cpu_only = draw::Selection::new(DEFAULT_FIELDS, !GPU);
        assert_eq!(cpu_only.enabled, CPU_USAGE | CPU_TEMP | CPU_POWER | RAM);
        assert!(ZOOMS.contains(&DEFAULT_ZOOM));
        assert_eq!(next_zoom(DEFAULT_ZOOM, ZOOM_IN), 85);
        let pos = Position::FIRST_RUN;
        assert!(pos.locked && !pos.pinned);
        let saved = Position::parse("40 50 false true").unwrap();
        assert!(!saved.locked && saved.pinned);
    }

    #[test]
    fn zoom_steps_stop_at_limits_and_allow_reset() {
        assert_eq!(next_zoom(50, ZOOM_OUT), 50);
        assert_eq!(next_zoom(200, ZOOM_IN), 200);
        assert_eq!(next_zoom(100, ZOOM_IN), 110);
        assert_eq!(next_zoom(110, ZOOM_OUT), 100);
        assert_eq!(next_zoom(175, FIRST_ZOOM + 4), 100);
    }

    #[test]
    fn can_hide_and_restore_each_item_but_not_the_last_one() {
        for i in 0..draw::ITEMS.len() {
            assert_eq!(toggle_field(1 << i, i), 1 << i);
            assert_eq!(toggle_field(toggle_field(draw::ALL, i), i), draw::ALL);
        }
    }
    #[test]
    fn pin_and_click_through_persist_independently() {
        for pin in [true, false] {
            for pass in [true, false] {
                let pos = Position::parse(&format!("20 25 {pass} {pin}")).unwrap();
                assert_eq!((pos.locked, pos.pinned), (pass, pin));
            }
        }
        assert!(!Position::parse("20 25 true").unwrap().pinned);
    }

    #[test]
    fn accepts_a_left_monitor_and_rejects_corrupted_settings() {
        assert_eq!(
            Position::parse("-450 22 true"),
            Some(Position {
                x: -450,
                y: 22,
                locked: true,
                pinned: false
            })
        );
        assert_eq!(Position::parse("4 8"), None);
        assert_eq!(Position::parse("2147483647 7 false"), None);
    }
    #[test]
    fn keeps_the_window_on_screen_after_a_display_is_removed() {
        let mut pos = Position {
            x: -640,
            y: 1200,
            locked: true,
            pinned: false,
        };
        pos.fit(
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            },
            264,
            120,
        );
        assert_eq!((pos.x, pos.y), (0, 920));
    }
}
