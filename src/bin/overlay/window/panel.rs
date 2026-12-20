use super::*;
use ab_glyph::FontVec;
use std::cell::RefCell;
use std::rc::Rc;
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};

mod theme;
mod toolbar;
use theme::*;
use toolbar::*;
const TRANSPARENT: u32 = 0x01000000;
const CARD: u32 = 0x121b29;
const BTN: u32 = 0x253446;
// Borderless window size at 96 DPI.
const WINDOW_WIDTH: i32 = 1440;
const WINDOW_HEIGHT: i32 = 840;
// Give the compact controls more space without shrinking the native window.
const WIDTH: i32 = 1360;
const HEIGHT: i32 = 765;
const NAME: *const u16 = w!("RustHardwareMonitor.Main");
const WHITE: u32 = 0xf1f5fb;
// Looks like WHITE in dark mode. Light mode maps it to a dark ink, unlike toggle knobs.
const ICON: u32 = 0xf1f5fa;
const MUTED: u32 = 0xc0cbda;
const ACC: u32 = draw::ACCENT_TOKEN;
const ON_ACC: u32 = draw::ON_ACCENT;
const MINIMIZE: usize = 300;
const MENU_TIMEOUT: usize = 1;
const MOUSE_LEAVE: u32 = 0x02a3;

#[derive(Clone, Copy)]
struct Button {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    action: usize,
}
impl Button {
    fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Default)]
struct State {
    theme: Theme,
    style: bool,
    popup: Option<usize>,
    closing_menu: bool,
    dragging: Option<Button>,
    processed: Option<Vec<u32>>,
    frosted: Option<Rc<Frame>>,
    preview_blur: Option<Frame>,
    missing: bool,
    gallery_filter: usize,
    settings_tab: usize,
    background: Option<(i32, i32, Vec<u32>)>,
    light: Option<bool>,
    frame: Option<Frame>,
    buttons: Vec<Button>,
    focus: Option<usize>,
    hover: Option<usize>,
}
thread_local! {static STATE:RefCell<State>=RefCell::new(State{theme:Theme::load(),..Default::default()});}

fn layout_scale(w: i32, h: i32) -> f32 {
    (w.max(1) as f32 / WIDTH as f32).min(h.max(1) as f32 / HEIGHT as f32)
}

fn window_size(work: RECT, dpi: u32) -> (i32, i32) {
    let scale = (dpi as f32 / 96.)
        .min((work.right - work.left - 32).max(320) as f32 / WINDOW_WIDTH as f32)
        .min((work.bottom - work.top - 32).max(240) as f32 / WINDOW_HEIGHT as f32);
    (
        (WINDOW_WIDTH as f32 * scale).round() as i32,
        (WINDOW_HEIGHT as f32 * scale).round() as i32,
    )
}

fn pointer(hwnd: HWND, lp: LPARAM) -> (i32, i32, i32) {
    let mut r = RECT::default();
    // SAFETY: the caller supplies the live panel handle.
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    let scale = layout_scale(r.right, r.bottom);
    let x = (lp as i16 as f32 / scale).floor() as i32;
    let y = ((lp >> 16) as i16 as f32 / scale).floor() as i32;
    (x, y, (r.right as f32 / scale).floor() as i32)
}
fn hit(hwnd: HWND, lp: LPARAM) -> Option<usize> {
    let (x, y, _) = pointer(hwnd, lp);
    STATE.with_borrow(|s| s.buttons.iter().rposition(|b| b.contains(x, y)))
}

fn slider_value(button: Button, x: f32) -> usize {
    ((x - (button.x + 6) as f32) * 100. / (button.w - 12) as f32)
        .round()
        .clamp(0., 100.) as usize
}
fn adjust(hwnd: HWND, button: Button, lp: LPARAM) {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    let value = slider_value(button, lp as i16 as f32 / layout_scale(r.right, r.bottom));
    set_level(hwnd, button.action, value);
}
fn level(t: &mut Theme, action: usize) -> &mut usize {
    match action {
        BLUR => &mut t.blur,
        BRIGHTNESS => &mut t.brightness,
        _ => &mut t.glass,
    }
}
fn set_level(hwnd: HWND, action: usize, value: usize) {
    let changed = STATE.with_borrow_mut(|s| {
        let current = level(&mut s.theme, action);
        if *current == value {
            return false;
        }
        *current = value;
        if action != GLASS {
            s.processed = None;
        }
        true
    });
    if changed {
        post(hwnd, REFRESH);
    }
}
fn finish_drag(hwnd: HWND) {
    STATE.with_borrow_mut(|s| {
        if let Some(button) = s.dragging.take()
            && button.action != GLASS
        {
            s.processed = None;
        }
    });
    save_levels();
    post(hwnd, REFRESH);
}

fn save_levels() {
    if STATE.with_borrow(|s| s.theme.save()).is_err() {
        show_error(tr(
            "Không lưu được giao diện.",
            "Could not save appearance settings.",
        ));
    }
}
fn is_slider(action: usize) -> bool {
    matches!(action, BLUR | BRIGHTNESS | GLASS)
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: messages are handled on the owning thread. Paint buffers remain
    // borrowed only for the synchronous GDI call.
    unsafe {
        match msg {
            WM_NCHITTEST => {
                let mut rect = RECT::default();
                GetWindowRect(hwnd, &mut rect);
                let scale = layout_scale(rect.right - rect.left, rect.bottom - rect.top);
                let x = (lp as i16 as i32 - rect.left) as f32 / scale;
                let y = ((lp >> 16) as i16 as i32 - rect.top) as f32 / scale;
                if (0.0..BAR_HEIGHT as f32).contains(&y)
                    && x >= (NAV_START + 210) as f32
                    && x < ((rect.right - rect.left) as f32 / scale) - 298.
                {
                    return HTCAPTION as LRESULT;
                }
                return HTCLIENT as LRESULT;
            }
            WM_NCLBUTTONDBLCLK if wp == HTCAPTION as usize => {
                toggle_maximize(hwnd);
            }
            WM_NCLBUTTONDOWN if wp == HTCAPTION as usize => {
                if close_popup() {
                    post(hwnd, REFRESH);
                }
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_GETMINMAXINFO => {
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info)
                    != 0
                {
                    let limits = &mut *(lp as *mut MINMAXINFO);
                    let work = info.rcWork;
                    limits.ptMaxPosition = POINT {
                        x: work.left - info.rcMonitor.left,
                        y: work.top - info.rcMonitor.top,
                    };
                    limits.ptMaxSize = POINT {
                        x: work.right - work.left,
                        y: work.bottom - work.top,
                    };
                }
            }
            WM_SHOWWINDOW if wp == 0 => {
                STATE.with_borrow_mut(|s| {
                    s.frosted = None;
                    s.preview_blur = None;
                    s.processed = None;
                    s.background = None;
                    s.frame = None;
                    s.popup = None;
                });
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_CLOSE => {
                ShowWindow(hwnd, SW_HIDE);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut rect = RECT::default();
                GetClientRect(hwnd, &mut rect);
                STATE.with_borrow(|s| {
                    if let Some(f) = &s.frame {
                        let mut b = BITMAPINFO::default();
                        b.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                        b.bmiHeader.biWidth = f.width;
                        b.bmiHeader.biHeight = -f.height;
                        b.bmiHeader.biPlanes = 1;
                        b.bmiHeader.biBitCount = 32;
                        StretchDIBits(
                            dc,
                            0,
                            0,
                            rect.right,
                            rect.bottom,
                            0,
                            0,
                            f.width,
                            f.height,
                            f.pixels.as_ptr().cast(),
                            &b,
                            DIB_RGB_COLORS,
                            SRCCOPY,
                        );
                        let scale = layout_scale(rect.right, rect.bottom);
                        let size = (22. * scale).round() as i32;
                        let y = ((BAR_HEIGHT as f32 * scale).round() as i32 - size) / 2;
                        let icon = GetClassLongPtrW(hwnd, GCLP_HICON) as HICON;
                        DrawIconEx(
                            dc,
                            (14. * scale).round() as i32,
                            y,
                            icon,
                            size,
                            size,
                            0,
                            null_mut(),
                            DI_NORMAL,
                        );
                    }
                });
                EndPaint(hwnd, &ps);
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if let Some(i) = hit(hwnd, lp) {
                    let button = STATE.with_borrow(|s| s.buttons[i]);
                    if is_slider(button.action) {
                        if close_popup() {
                            post(hwnd, REFRESH);
                        }
                        SetCapture(hwnd);
                        STATE.with_borrow_mut(|s| {
                            s.dragging = Some(button);
                            s.hover = Some(i);
                            s.focus = None;
                        });
                        adjust(hwnd, button, lp);
                    }
                }
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                if STATE.with_borrow(|s| s.dragging.is_some()) {
                    finish_drag(hwnd);
                    if msg == WM_CANCELMODE {
                        ReleaseCapture();
                    }
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONUP if STATE.with_borrow(|s| s.dragging.is_some()) => {
                SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                let button = STATE.with_borrow(|s| s.dragging.unwrap());
                if msg == WM_LBUTTONUP || wp & 1 != 0 {
                    adjust(hwnd, button, lp);
                }
                if msg == WM_LBUTTONUP {
                    let hover = hit(hwnd, lp);
                    STATE.with_borrow_mut(|s| s.hover = hover);
                    finish_drag(hwnd);
                    ReleaseCapture();
                }
            }
            WM_KEYDOWN if matches!(wp, 37..=40) => {
                if let Some(action) = STATE.with_borrow(|s| {
                    s.focus
                        .and_then(|i| s.buttons.get(i))
                        .map(|b| b.action)
                        .filter(|&a| is_slider(a))
                }) {
                    let value = STATE.with_borrow_mut(|s| *level(&mut s.theme, action));
                    set_level(
                        hwnd,
                        action,
                        if matches!(wp, 37 | 40) {
                            value.saturating_sub(1)
                        } else {
                            (value + 1).min(100)
                        },
                    );
                    save_levels();
                }
            }
            WM_TIMER if wp == MENU_TIMEOUT => {
                KillTimer(hwnd, MENU_TIMEOUT);
                if STATE
                    .with_borrow_mut(|s| std::mem::take(&mut s.closing_menu) && hover_menu(s.popup))
                    && close_popup()
                {
                    post(hwnd, REFRESH);
                }
            }
            WM_MOUSEMOVE | MOUSE_LEAVE => {
                let (x, y, width) = pointer(hwnd, lp);
                let (hover, changed, timer) = STATE.with_borrow_mut(|s| {
                    let hover = if msg == WM_MOUSEMOVE {
                        s.buttons.iter().rposition(|b| b.contains(x, y))
                    } else {
                        None
                    };
                    let action = hover.map(|i| s.buttons[i].action);
                    let mut changed = std::mem::replace(&mut s.hover, hover) != hover;
                    if hover_menu(action) && s.popup != action {
                        s.popup = action;
                        s.focus = None;
                        changed = true;
                    }
                    let [left, top, w, h] = popup_bounds(width, s.popup);
                    let inside = msg == WM_MOUSEMOVE
                        && (left..left + w).contains(&x)
                        && (BAR_HEIGHT - 4..top + h).contains(&y);
                    let outside = hover_menu(s.popup) && !hover_menu(action) && !inside;
                    let timer = (std::mem::replace(&mut s.closing_menu, outside) != outside)
                        .then_some(outside);
                    (hover, changed, timer)
                });
                // Allow crossing the gap without restarting the timer on every movement.
                if let Some(start) = timer {
                    if start {
                        SetTimer(hwnd, MENU_TIMEOUT, 220, None);
                    } else {
                        KillTimer(hwnd, MENU_TIMEOUT);
                    }
                }
                if changed {
                    if hover.is_some() {
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut track);
                    }
                    post(hwnd, REFRESH);
                }
                if hover.is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
            }
            WM_KILLFOCUS | WM_KEYDOWN if (msg == WM_KILLFOCUS || wp == 27) && close_popup() => {
                post(hwnd, REFRESH);
            }
            WM_KEYDOWN if wp == 9 => {
                let back = GetKeyState(0x10) < 0;
                STATE.with_borrow_mut(|s| {
                    let n = s.buttons.len();
                    if n > 0 {
                        s.focus = Some(match s.focus {
                            None if back => n - 1,
                            None => 0,
                            Some(i) if back => (i + n - 1) % n,
                            Some(i) => (i + 1) % n,
                        });
                    }
                });
                post(hwnd, REFRESH);
            }
            WM_LBUTTONUP | WM_KEYDOWN => {
                let index = if msg == WM_LBUTTONUP {
                    hit(hwnd, lp)
                } else if wp == 13 || wp == 32 {
                    STATE.with_borrow(|s| s.focus)
                } else if wp == 27 {
                    ShowWindow(hwnd, SW_HIDE);
                    None
                } else {
                    return DefWindowProcW(hwnd, msg, wp, lp);
                };
                let action = index.and_then(|i| {
                    STATE.with_borrow_mut(|s| {
                        s.focus = if msg == WM_LBUTTONUP { None } else { Some(i) };
                        s.buttons.get(i).map(|b| b.action)
                    })
                });
                if let Some(action) = action {
                    if matches!(action, THEME_MENU | LANGUAGE_MENU | MORE_MENU) {
                        STATE.with_borrow_mut(|s| {
                            s.popup = (s.popup != Some(action)
                                || (msg == WM_LBUTTONUP && hover_menu(Some(action))))
                            .then_some(action);
                            s.focus = None;
                            s.hover = None;
                        });
                        post(hwnd, REFRESH);
                        return 0;
                    }
                    close_popup();
                    if action == CUSTOMIZE || action == STYLE {
                        theme::change(hwnd, STYLE);
                        theme::change(hwnd, SUBTAB + usize::from(action == CUSTOMIZE));
                        post(hwnd, REFRESH);
                    } else if action >= DASH && !is_slider(action) {
                        theme::change(hwnd, action);
                        post(hwnd, REFRESH);
                    } else if is_slider(action) {
                        return 0;
                    } else if action == WINDOW_MIN {
                        ShowWindow(hwnd, SW_MINIMIZE);
                    } else if action == WINDOW_MAX {
                        toggle_maximize(hwnd);
                    } else if action == MINIMIZE {
                        ShowWindow(hwnd, SW_HIDE);
                    } else {
                        post(hwnd, action);
                    }
                } else if close_popup() {
                    post(hwnd, REFRESH);
                }
            }
            WM_DPICHANGED => {
                // WM_DPICHANGED supplies a valid suggested window rectangle.
                let r = &*(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                post(hwnd, REFRESH);
            }
            WM_SIZE if wp != SIZE_MINIMIZED as usize => post(hwnd, REFRESH),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}

pub(super) fn create(icon: HICON) -> io::Result<HWND> {
    // SAFETY: class name is static and the module owns the shared icon.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            hInstance: instance,
            lpfnWndProc: Some(procedure),
            lpszClassName: NAME,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0);
        let dpi = GetDpiForSystem();
        let (w, h) = window_size(work, dpi);
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            NAME,
            TITLE,
            style,
            (work.right + work.left - w) / 2,
            (work.bottom + work.top - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }

        // Windows rounds restored windows and keeps maximized windows square.
        for (attribute, value) in [
            (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32),
            (DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE),
        ] {
            DwmSetWindowAttribute(
                hwnd,
                attribute as u32,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            );
        }
        Ok(hwnd)
    }
}

pub(super) fn show(hwnd: HWND) {
    // SAFETY: this is the main window owned by this thread.
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
}

fn toggle_maximize(hwnd: HWND) {
    // SAFETY: called from the main window's message handler.
    unsafe {
        ShowWindow(
            hwnd,
            if IsZoomed(hwnd) != 0 {
                SW_RESTORE
            } else {
                SW_MAXIMIZE
            },
        );
    }
}

type PresetThumbs = Option<(bool, Vec<Frame>)>;
thread_local! {static PRESET_THUMBS:RefCell<PresetThumbs>=const {RefCell::new(None)};}
thread_local! {static WALLPAPER_THUMBS:RefCell<Option<Vec<Frame>>>=const {RefCell::new(None)};}

struct Board {
    dragging: bool,
    frosted: Rc<Frame>,
    offset: i32,
    top: i32,
    opacity: u32,
    light: bool,
    accent: u32,
    pixels: Vec<u32>,
    width: i32,
    scale: f32,
    buttons: Vec<Button>,
    focus: Option<usize>,
    hover: Option<usize>,
}

#[derive(Clone, Copy)]
enum Hover {
    Surface,
    Accent,
}

// Distance from a pixel center to the edge of a rounded rectangle, negative inside.
fn edge_distance(x: f32, y: f32, w: f32, h: f32, radius: f32) -> f32 {
    let qx = (x - w / 2.).abs() - (w / 2. - radius);
    let qy = (y - h / 2.).abs() - (h / 2. - radius);
    qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - radius
}

impl Board {
    fn rect(&mut self, bounds: [i32; 4], radius: i32, color: u32) {
        let frost = match color {
            CARD if self.opacity == 0 => return,
            CARD if self.opacity < 255 => (self.opacity * 2).min(255),
            0x09111e => 255,
            _ => 0,
        };
        if frost > 0 {
            self.paint(bounds, radius, None, frost);
        }
        self.tint(bounds, radius, color);
    }
    fn tint(&mut self, bounds: [i32; 4], radius: i32, color: u32) {
        let opacity = match color {
            CARD => self.opacity,
            0x09111e => 255 * 20 / 100,
            0x091320 => 115,

            BTN => {
                if self.light {
                    27
                } else {
                    40
                }
            }
            TRANSPARENT => return,
            _ => 255,
        };
        let color = match color {
            CARD if self.light => 0xd6dbe1,
            CARD => 0x242934,
            BTN => {
                if self.light {
                    0x17202c
                } else {
                    0xffffff
                }
            }

            ACC if self.light => draw::darken_to(self.accent, 175.),
            ACC => self.accent,
            c if self.light => match c {
                0x09111e => 0xffffff,
                ICON => 0x4b5565,
                0x344050 | 0x343e4c => 0xb2b7bf,
                0x35404e | 0x313b48 => 0xb8bec6,
                0x536073 => 0x98a4b3,
                0x181e28 => 0xffffff,
                0x171e28 => 0xf4f6fa,
                0x485568 => 0xaab5c3,
                0x101822 => 0xffffff,
                c if draw::COLORS.contains(&c) => draw::darken_to(c, 135.),
                c => c,
            },
            c => c,
        };
        self.fill(bounds, radius, color, opacity);
    }

    fn fill(&mut self, bounds: [i32; 4], radius: i32, color: u32, opacity: u32) {
        self.paint(bounds, radius, Some(color), opacity);
    }
    fn paint(&mut self, bounds: [i32; 4], radius: i32, fill: Option<u32>, opacity: u32) {
        let [x, y, w, h] = bounds;
        let x = x + self.offset;
        let y = y + self.top;
        let round = |v: i32| (v as f32 * self.scale).round() as i32;
        let (x0, x1, y0, y1) = (round(x), round(x + w), round(y), round(y + h));
        let r = round(radius).min((x1 - x0) / 2).min((y1 - y0) / 2);
        for j in y0..y1 {
            let edge = (j - y0).min(y1 - 1 - j);
            let inset = if edge < r { r } else { 0 };
            let left = (j * self.width + x0) as usize;
            let right = (j * self.width + x1) as usize;
            let range = left + inset as usize..right - inset as usize;
            let line = &mut self.pixels[range.clone()];
            match fill {
                None if opacity == 255 => line.copy_from_slice(&self.frosted.pixels[range]),
                None => {
                    for (dst, &src) in line.iter_mut().zip(&self.frosted.pixels[range]) {
                        draw::blend(dst, src, opacity);
                    }
                }
                Some(color) if opacity == 255 => line.fill(0xff000000 | color),
                Some(color) => {
                    for dst in line {
                        draw::blend(dst, color, opacity);
                    }
                }
            }
            for k in 0..inset {
                let dx = (r - k) as f32 - 0.5;
                let dy = (r - edge) as f32 - 0.5;
                let coverage = (r as f32 + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
                for index in [left + k as usize, right - 1 - k as usize] {
                    let color = fill.unwrap_or_else(|| self.frosted.pixels[index]);
                    draw::blend(
                        &mut self.pixels[index],
                        color,
                        (coverage * opacity as f32).round() as u32,
                    );
                }
            }
        }
    }

    /// An outline drawn just inside `bounds`. The color is used as given.
    fn ring(&mut self, bounds: [i32; 4], radius: i32, thickness: f32, color: u32) {
        let [x, y, w, h] = bounds.map(|v| v as f32 * self.scale);
        let x = x + self.offset as f32 * self.scale;
        let y = y + self.top as f32 * self.scale;
        let (r, t) = (radius as f32 * self.scale, thickness * self.scale);
        let height = self.pixels.len() as i32 / self.width;
        for py in (y.floor() as i32).max(0)..((y + h).ceil() as i32).min(height) {
            for px in (x.floor() as i32).max(0)..((x + w).ceil() as i32).min(self.width) {
                let d = edge_distance(px as f32 + 0.5 - x, py as f32 + 0.5 - y, w, h, r);
                let coverage = (0.5 - d).clamp(0., 1.) - (0.5 - d - t).clamp(0., 1.);
                if coverage > 0. {
                    let at = (py * self.width + px) as usize;
                    draw::blend(
                        &mut self.pixels[at],
                        color,
                        (coverage * 255.).round() as u32,
                    );
                }
            }
        }
    }

    fn accent_ring(&self) -> u32 {
        if self.light {
            draw::darken_to(self.accent, 135.)
        } else {
            self.accent
        }
    }

    /// Registers a clickable area and draws its hover and keyboard-focus states.
    fn area(&mut self, bounds: [i32; 4], radius: i32, action: usize, hover: Hover) {
        let [x, y, w, h] = bounds;
        let index = Some(self.buttons.len());
        if self.hover == index {
            match hover {
                Hover::Accent => self.fill(bounds, radius, 0xffffff, 48),
                Hover::Surface if self.light => self.fill(bounds, radius, 0x0b1220, 18),
                Hover::Surface => self.fill(bounds, radius, 0xffffff, 22),
            }
        }
        if self.focus == index {
            let color = if self.light { 0x202733 } else { WHITE };
            self.ring([x - 3, y - 3, w + 6, h + 6], radius + 3, 2., color);
        }
        self.buttons.push(Button {
            x: x + self.offset,
            y: y + self.top,
            w,
            h,
            action,
        });
    }

    fn button(&mut self, bounds: [i32; 4], action: usize, color: u32) {
        self.rect(bounds, 8, color);
        let hover = if color == ACC {
            Hover::Accent
        } else {
            Hover::Surface
        };
        self.area(bounds, 8, action, hover);
    }

    fn check_badge(&mut self, x: i32, y: i32) {
        self.rect([x, y, 22, 22], 11, ACC);
        for i in 0..4 {
            self.rect([x + 6 + i, y + 10 + i, 2, 2], 1, ON_ACC);
        }
        for i in 0..7 {
            self.rect([x + 9 + i, y + 13 - i, 2, 2], 1, ON_ACC);
        }
    }

    fn check(&mut self, x: i32, y: i32, on: bool, color: u32) {
        self.rect([x, y, 14, 14], 4, if on { color } else { 0x536073 });
        if on {
            for i in 0..4 {
                self.rect([x + 2 + i, y + 6 + i, 2, 2], 0, 0x101822);
            }
            for i in 0..6 {
                self.rect([x + 5 + i, y + 9 - i, 2, 2], 0, 0x101822);
            }
        } else {
            self.rect([x + 1, y + 1, 12, 12], 3, 0x181e28);
        }
    }

    fn meter(&mut self, x: i32, y: i32, w: i32, value: f32, color: u32) {
        self.rect([x, y, w, 5], 2, 0x313b48);
        let filled = (w as f32 * value.clamp(0., 1.)).round() as i32;
        if filled > 0 {
            self.rect([x, y, filled, 5], 2, color);
        }
    }

    fn chip(&mut self, x: i32, y: i32, gpu: bool, color: u32) {
        if gpu {
            self.rect([x, y + 3, 24, 16], 3, color);
            self.rect([x + 2, y + 5, 20, 12], 2, 0x171e28);
            for offset in [4, 13] {
                self.rect([x + offset, y + 7, 7, 8], 4, color);
                self.rect([x + offset + 2, y + 9, 3, 4], 1, 0x171e28);
            }
            self.rect([x + 4, y + 20, 10, 2], 1, color);
        } else {
            for i in [6, 11, 16] {
                self.rect([x + i, y, 2, 24], 1, color);
                self.rect([x, y + i, 24, 2], 1, color);
            }
            for (margin, c) in [(3, color), (5, 0x171e28), (8, color)] {
                self.rect(
                    [x + margin, y + margin, 24 - 2 * margin, 24 - 2 * margin],
                    2,
                    c,
                );
            }
        }
    }

    fn wallpaper_thumb(&mut self, index: usize, x: i32, y: i32, w: i32, h: i32) {
        const THUMBS: [&[u8]; 10] = [
            include_bytes!("../../../../packaging/wallpapers/thumbs/01.png"),
            include_bytes!("../../../../packaging/wallpapers/thumbs/02.png"),
            include_bytes!("../../../../packaging/wallpapers/thumbs/03.png"),
            include_bytes!("../../../../packaging/wallpapers/thumbs/04.png"),
            include_bytes!("../../../../packaging/wallpapers/thumbs/05.png"),
            include_bytes!("../../../../packaging/wallpapers/thumbs/06.png"),
            include_bytes!("../../../../packaging/wallpapers/thumbs/07.png"),
            include_bytes!("../../../../packaging/wallpapers/thumbs/08.png"),
            include_bytes!("../../../../packaging/wallpapers/thumbs/09.png"),
            include_bytes!("../../../../packaging/wallpapers/thumbs/10.png"),
        ];
        let thumb = WALLPAPER_THUMBS.with_borrow_mut(|cache| {
            cache
                .get_or_insert_with(|| {
                    THUMBS
                        .iter()
                        .map(|bytes| {
                            let image = image::load_from_memory(bytes)
                                .expect("bundled StatFin wallpaper thumbnail")
                                .into_rgba8();
                            Frame {
                                width: image.width() as i32,
                                height: image.height() as i32,
                                pixels: image
                                    .pixels()
                                    .map(|p| {
                                        let [r, g, b, a] = p.0;
                                        u32::from_be_bytes([a, r, g, b])
                                    })
                                    .collect(),
                            }
                        })
                        .collect()
                })
                .get(index)
                .cloned()
        });
        if let Some(frame) = thumb {
            self.picture(&frame, [x, y, w, h], 7);
        }
    }

    fn preset_thumb(&mut self, index: usize, bounds: [i32; 4]) {
        let light = self.light;
        let frame = PRESET_THUMBS.with_borrow_mut(|cache| {
            if cache.as_ref().is_none_or(|(mode, _)| *mode != light) {
                let frames = (0..PRESET_NAMES.len())
                    .map(|i| preset_frame(240, 147, i, light))
                    .collect();
                *cache = Some((light, frames));
            }
            cache.as_ref().unwrap().1[index].clone()
        });
        self.picture(&frame, bounds, 7);
    }

    /// Draws `frame` cropped to fill `bounds`, with antialiased rounded corners.
    fn picture(&mut self, frame: &Frame, bounds: [i32; 4], radius: i32) {
        let [x, y, w, h] = bounds;
        let x = x + self.offset;
        let y = y + self.top;
        let round = |v: i32| (v as f32 * self.scale).round() as i32;
        let (left, top) = (round(x), round(y));
        let (ww, hh) = (round(x + w) - left, round(y + h) - top);
        if ww <= 0 || hh <= 0 || frame.width <= 0 || frame.height <= 0 {
            return;
        }
        let zoom = (frame.width as f32 / ww as f32).min(frame.height as f32 / hh as f32);
        let ox = (frame.width as f32 - ww as f32 * zoom) / 2.;
        let oy = (frame.height as f32 - hh as f32 * zoom) / 2.;
        let taps = if self.dragging {
            1
        } else {
            zoom.ceil().clamp(1., 4.) as i32
        };
        let r = radius as f32 * self.scale;
        for dy in 0..hh {
            for dx in 0..ww {
                let d = edge_distance(dx as f32 + 0.5, dy as f32 + 0.5, ww as f32, hh as f32, r);
                let coverage = (0.5 - d).clamp(0., 1.);
                if coverage <= 0. {
                    continue;
                }
                let mut sum = [0u32; 4];
                for ty in 0..taps {
                    for tx in 0..taps {
                        let at = |o: f32, p: i32, t: i32, max: i32| {
                            let v = o + (p as f32 + (t as f32 + 0.5) / taps as f32) * zoom;
                            (v as i32).clamp(0, max - 1)
                        };
                        let (sx, sy) = (at(ox, dx, tx, frame.width), at(oy, dy, ty, frame.height));
                        let [b, g, r, a] =
                            frame.pixels[(sy * frame.width + sx) as usize].to_le_bytes();
                        sum[0] += a as u32;
                        sum[1] += r as u32 * a as u32;
                        sum[2] += g as u32 * a as u32;
                        sum[3] += b as u32 * a as u32;
                    }
                }
                if sum[0] == 0 {
                    continue;
                }
                let color = (sum[1] / sum[0]) << 16 | (sum[2] / sum[0]) << 8 | (sum[3] / sum[0]);
                let alpha = (sum[0] as f32 / (taps * taps) as f32 * coverage).round() as u32;
                let at = ((top + dy) * self.width + left + dx) as usize;
                draw::blend(&mut self.pixels[at], color, alpha);
            }
        }
    }

    fn preview(&mut self, frame: &Frame) {
        let x = ((984. + self.offset as f32) * self.scale).round() as i32 - frame.width / 2;
        let y = ((208. + self.top as f32) * self.scale).round() as i32 - frame.height / 2;
        self.blit(frame, x, y);
    }

    fn blit(&mut self, frame: &Frame, x: i32, y: i32) {
        for (i, px) in frame.pixels.iter().enumerate() {
            let offset = (y + i as i32 / frame.width) * self.width + x + i as i32 % frame.width;
            let Some(dst) = self.pixels.get_mut(offset as usize) else {
                continue;
            };
            let inv = 255 - (px >> 24);
            let channel =
                |shift: u32| (((*dst >> shift) & 255) * inv / 255 + ((px >> shift) & 255)).min(255);
            *dst = 0xff000000 | (channel(16) << 16) | (channel(8) << 8) | channel(0);
        }
    }
}

fn adapter_label(name: &str) -> String {
    name.replace("NVIDIA GeForce ", "")
        .replace(" Laptop GPU", "")
        .replace("AMD ", "")
        .replace("(TM)", "")
        .replace("(R)", "")
        .replace(" Graphics", "")
}
pub(super) fn update(
    hwnd: HWND,
    font: &FontVec,
    sample: Option<&Snapshot>,
    selection: draw::Selection,
    zoom: u32,
    pos: Position,
    controls: (bool, [bool; 3]),
) {
    let fields = selection.enabled;
    let available = selection.available;
    let (visible, keys) = controls;
    let locked = pos.locked;
    let mut r = RECT::default();
    // SAFETY: hwnd is live and the rectangle is writable.
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    if r.right <= 0 || r.bottom <= 0 {
        return;
    }
    let scale = layout_scale(r.right, r.bottom);
    let theme = STATE.with_borrow(|s| s.theme.clone());
    let light = theme.is_light();
    let mut ink = draw::Canvas::themed(
        font,
        scale,
        r.right,
        r.bottom,
        light,
        ACCENTS[theme.accent],
        theme.font,
    );
    let (pixels, style, missing) = STATE.with_borrow_mut(|s| {
        if s.light.replace(light) != Some(light) {
            s.processed = None;
            s.background = None;
        }
        if s.background
            .as_ref()
            .is_none_or(|(w, h, _)| (*w, *h) != (r.right, r.bottom))
        {
            let pixels = s.theme.render(r.right as u32, r.bottom as u32);
            s.missing = pixels.is_err();
            s.processed = None;
            s.background = Some((
                r.right,
                r.bottom,
                pixels.unwrap_or_else(|_| vec![0xff101722; (r.right * r.bottom) as usize]),
            ));
        }
        (
            s.processed
                .get_or_insert_with(|| {
                    s.frosted = None;
                    s.preview_blur = None;
                    let raw = &s.background.as_ref().unwrap().2;
                    let (w, h) = (r.right as u32, r.bottom as u32);
                    if s.dragging.is_some_and(|d| d.action != GLASS) {
                        let (pixels, glass) = theme.drag_preview(raw, w, h, light);
                        s.frosted = Some(Rc::new(Frame {
                            width: r.right,
                            height: r.bottom,
                            pixels: glass,
                        }));
                        pixels
                    } else {
                        theme.effects(raw, w, h, light)
                    }
                })
                .clone(),
            s.style,
            s.missing,
        )
    });
    // Share one blurred wallpaper between all surfaces, including the live preview.
    let frosted = STATE.with_borrow_mut(|s| {
        Rc::clone(s.frosted.get_or_insert_with(|| {
            Rc::new(Frame {
                width: r.right,
                height: r.bottom,
                pixels: blur_pixels(&pixels, r.right as u32, r.bottom as u32, 15),
            })
        }))
    });
    let mut b = Board {
        dragging: STATE.with_borrow(|s| s.dragging.is_some()),
        frosted,
        pixels,
        offset: 0,
        top: 0,
        opacity: (theme.glass as u32 * 255 + 50) / 100,
        light,
        accent: ACCENTS[theme.accent],
        width: r.right,
        scale,
        buttons: vec![],
        focus: STATE.with_borrow(|s| s.focus),
        hover: STATE.with_borrow(|s| s.hover),
    };
    draw_bar(&mut b, &mut ink, style, unsafe { IsZoomed(hwnd) != 0 });
    b.offset = ((r.right as f32 / scale) as i32 - 888) / 2 - 248;
    b.top = ((r.bottom as f32 / scale) as i32 - 656 + BAR_HEIGHT) / 2;
    ink.top = b.top;
    ink.offset = b.offset;
    if style {
        appearance(&mut b, &mut ink, &theme, missing, sample, available);
    } else {
        b.rect([248, 40, 542, 72], 13, CARD);
        ink.fit(
            tr("Thông số máy", "System metrics"),
            265,
            73,
            31.,
            WHITE,
            420,
        );
        ink.fit(
            tr(
                "Chỉ đo các chỉ số được chọn",
                "Only selected metrics are measured",
            ),
            265,
            97,
            17.,
            MUTED,
            420,
        );
        b.button([664, 58, 110, 36], SHOW_ALL, BTN);
        ink.center(
            tr("Hiện tất cả", "Show all"),
            [664, 58, 110, 36],
            16.,
            WHITE,
        );
        const SEP: u32 = 0x344050;

        let metrics = sample.map(draw::values);
        let dual = sample.filter(|s| s.view.dual());
        let both = dual.filter(|s| s.view.both());
        let second = both.map(|s| draw::values_for(s, &s.second));
        let labels = [
            tr("Sử dụng", "Usage"),
            tr("Nhiệt độ", "Temperature"),
            tr("Xung nhịp", "Clock speed"),
            tr("Công suất", "Power"),
            tr("Sử dụng", "Usage"),
            tr("Nhiệt độ", "Temperature"),
            tr("Công suất", "Power"),
            "RAM",
            "VRAM",
        ];
        let val = |i: usize| {
            if fields & (1 << i) == 0 {
                "—"
            } else {
                metrics.as_ref().map_or("…", |m| m[i].as_str())
            }
        };
        use hardware_monitor::fields::{BATTERY, FANS, GPU, READ, VRAM};
        let gpu = available & (GPU & !VRAM) != 0 || dual.is_some();
        let vram = available & VRAM != 0;
        let aux = (available & (BATTERY | FANS)).count_ones() as i32;
        let extra = (if gpu { 0 } else { 116 } + if aux > 0 { 0 } else { 86 })
            / (3 + i32::from(gpu) + i32::from(aux > 0));
        let mut top = 124;
        for (row, (start, n)) in [(0, 4), (4, 3)]
            .into_iter()
            .take(if gpu { 2 } else { 1 })
            .enumerate()
        {
            let y = top + extra / 2;
            let accent = draw::COLORS[row];
            b.rect([248, top, 542, 106 + extra], 13, CARD);
            top += 116 + extra;
            b.chip(265, y + 14, row == 1, accent);
            ink.text(
                if row == 0 { "CPU" } else { "GPU" },
                300,
                y + 33,
                23.,
                WHITE,
            );
            let load = sample.and_then(|s| {
                if row == 0 {
                    s.cpu.usage_percent
                } else {
                    s.gpu.usage_percent.map(|p| p as f32)
                }
            });
            if let Some(s) = dual.filter(|_| row == 1) {
                let names = s.view.names.each_ref().map(|name| adapter_label(name));
                let first = format!("1 · {}", names[0]);
                let second = format!("2 · {}", names[1]);
                segmented(
                    &mut b,
                    &mut ink,
                    [358, y + 6, 422, 36],
                    &[tr("Tự động", "Auto"), &first, &second, tr("Cả hai", "Both")],
                    s.view.mode as usize,
                    GPU_MODE,
                );
            } else {
                for j in 0..38 {
                    let lit = load.is_some_and(|v| v > 0. && j as f32 * 100. < v * 38.);
                    b.rect(
                        [547 + 6 * j, y + 20, 4, 13],
                        1,
                        if lit { accent } else { 0x35404e },
                    );
                }
            }
            let items = (start..start + n).filter(|i| available & (1u16 << i) != 0);
            let width = 526 / items.clone().count().max(1) as i32;
            for (col, i) in items.enumerate() {
                let x = 256 + col as i32 * width;
                let active = fields & (1 << i) != 0;
                b.area(
                    [x, y + 40, width - 2, 62],
                    8,
                    FIRST_FIELD + i,
                    Hover::Surface,
                );
                if col != 0 {
                    b.rect([x - 1, y + 48, 1, 50], 0, 0x343e4c);
                }
                b.check(x + 10, y + 48, active, accent);
                ink.fit(
                    labels[i],
                    x + 30,
                    y + 60,
                    16.,
                    if active { MUTED } else { 0x929cac },
                    width - 38,
                );
                if row == 1
                    && active
                    && let (Some(s), Some(right)) = (both, &second)
                {
                    for (k, v) in [val(i), right[i].as_str()].into_iter().enumerate() {
                        if s.view.masks[k] & (1 << i) == 0 {
                            continue;
                        }
                        let base = y + if k == 0 { 79 } else { 98 };
                        ink.fit(
                            if k == 0 { "GPU1" } else { "GPU2" },
                            x + 10,
                            base,
                            14.,
                            draw::COLORS[if k == 0 { 1 } else { 6 }],
                            46,
                        );
                        ink.fit(v, x + 60, base, 18., WHITE, width - 68);
                    }
                    continue;
                }
                ink.fit(
                    val(i),
                    x + 10,
                    y + 88,
                    23.,
                    if active { WHITE } else { 0x96a3b7 },
                    width - 18,
                );
            }
        }
        let y = top + extra / 2;
        for j in 0..if vram { 2 } else { 1 } {
            let width = if vram { 264 } else { 542 };
            let i = 7 + j;
            let x = 248 + j as i32 * 278;
            let active = fields & (1 << i) != 0;
            let color = draw::COLORS[2 + j];
            b.button([x, top, width, 82 + extra], FIRST_FIELD + i, CARD);
            b.check(x + 17, y + 13, active, color);
            ink.fit(
                labels[i],
                x + 40,
                y + 26,
                18.,
                if active { color } else { MUTED },
                210,
            );
            if j == 1
                && active
                && let (Some(s), Some(right)) = (both, &second)
            {
                for (k, v) in [val(i), right[i].as_str()].into_iter().enumerate() {
                    if s.view.masks[k] & VRAM == 0 {
                        continue;
                    }
                    let base = y + 48 + k as i32 * 22;
                    ink.fit(
                        if k == 0 { "GPU1" } else { "GPU2" },
                        x + 17,
                        base,
                        15.,
                        draw::COLORS[if k == 0 { 1 } else { 6 }],
                        46,
                    );
                    ink.fit(v, x + 72, base, 19., WHITE, width - 84);
                }
                continue;
            }
            ink.fit(
                val(i),
                x + 17,
                y + 54,
                24.,
                if active { WHITE } else { MUTED },
                width - 34,
            );
            let mem = sample.and_then(|s| {
                if j == 0 {
                    s.ram.as_ref()
                } else {
                    s.gpu.vram.as_ref()
                }
            });
            b.meter(
                x + 17,
                y + 66,
                width - 34,
                mem.map_or(0., |m| m.used as f32 / m.total as f32),
                color,
            );
        }
        top += 92 + extra;
        if aux > 0 {
            let y = top + extra / 2;
            let labels = [
                tr("Pin · Sạc / xả", "Battery power"),
                tr("Quạt CPU", "CPU fan"),
                tr("Quạt GPU", "GPU fan"),
            ];
            for (col, i) in (9..12).filter(|i| available & (1 << i) != 0).enumerate() {
                let x = 248 + col as i32 * 554 / aux;
                let width = 248 + (col as i32 + 1) * 554 / aux - 12 - x;
                let label = if i != 9 && selection.single_fan() {
                    tr("Quạt", "Fan")
                } else {
                    labels[i - 9]
                };
                let active = fields & (1 << i) != 0;
                let color = [draw::COLORS[4], draw::COLORS[0], draw::COLORS[1]][i - 9];
                b.button([x, top, width, 76 + extra], FIRST_FIELD + i, CARD);
                b.check(x + 17, y + 13, active, color);
                ink.fit(
                    label,
                    x + 40,
                    y + 26,
                    17.,
                    if active { color } else { MUTED },
                    width - 46,
                );
                ink.fit(
                    val(i),
                    x + 17,
                    y + 58,
                    22.,
                    if active { WHITE } else { MUTED },
                    width - 26,
                );
            }
            top += 86 + extra;
        }
        let y = top + (610 - top - 76) / 2;
        let ssd = available & READ != 0;
        for (group, labels) in [
            [
                tr("SSD · Đọc", "SSD · Read"),
                tr("SSD · Ghi", "SSD · Write"),
            ],
            [tr("Tải xuống", "Download"), tr("Tải lên", "Upload")],
        ]
        .into_iter()
        .enumerate()
        {
            if group == 0 && !ssd {
                continue;
            }
            let left = if ssd { 248 + group as i32 * 278 } else { 248 };
            let width = if ssd { 132 } else { 271 };
            let color = draw::COLORS[6 + group];
            b.rect([left, top, width * 2, 610 - top], 12, CARD);
            b.rect([left + width, y + 12, 1, 52], 0, 0x343e4c);
            for (col, label) in labels.into_iter().enumerate() {
                let i = 12 + group * 2 + col;
                let x = left + col as i32 * width;
                let active = fields & (1 << i) != 0;
                b.area(
                    [x + 2, top + 2, width - 4, 606 - top],
                    8,
                    FIRST_FIELD + i,
                    Hover::Surface,
                );
                b.check(x + 12, y + 13, active, color);
                ink.fit(
                    label,
                    x + 32,
                    y + 26,
                    16.,
                    if active { color } else { MUTED },
                    width - 38,
                );
                ink.fit(
                    val(i),
                    x + 12,
                    y + 58,
                    22.,
                    if active { WHITE } else { MUTED },
                    width - 22,
                );
            }
        }
        b.offset -= 10;
        ink.offset = b.offset;
        let panel = [818, 40, 328, 570];
        b.rect(panel, 13, CARD);
        ink.fit(tr("Bảng nổi", "Overlay"), 840, 75, 26., WHITE, 160);
        ink.text(
            &format!(
                "{} / {} {}",
                fields.count_ones(),
                available.count_ones(),
                tr("chỉ số", "metrics")
            ),
            -1128,
            73,
            16.,
            MUTED,
        );
        let preview_bounds = [840, 94, 288, 228];
        STATE.with_borrow_mut(|s| {
            let wallpaper = s.processed.as_ref().unwrap();
            let background = s.preview_blur.get_or_insert_with(|| {
                // Sample the original wallpaper so the panel blur is not applied twice.
                let [x, y, w, h] = preview_bounds;
                let px = |v: i32| (v as f32 * scale).round() as u32;
                let (left, top) = (px(x + b.offset), px(y + b.top));
                let width = px(x + b.offset + w) - left;
                let height = px(y + b.top + h) - top;
                let region = image::RgbaImage::from_fn(width, height, |i, j| {
                    let at = (top + j) as usize * b.width as usize + (left + i) as usize;
                    image::Rgba(wallpaper[at].to_le_bytes())
                });
                let sigma = 20. * b.width as f32 / 5000.;
                let blurred = image::imageops::fast_blur(&region, sigma);
                Frame {
                    width: width as i32,
                    height: height as i32,
                    pixels: blurred.pixels().map(|p| u32::from_le_bytes(p.0)).collect(),
                }
            });
            b.picture(background, preview_bounds, 12);
        });
        b.rect(preview_bounds, 12, 0x091320);
        for y in (104..318).step_by(12) {
            for x in (852..1126).step_by(12) {
                b.rect([x, y, 1, 1], 0, 0x303e4b);
            }
        }
        let (pw, ph) = draw::dimensions(fields, sample);
        let fit = (26400.0 / pw as f32).min(20800.0 / ph as f32);
        let preview = draw::render(
            font,
            sample,
            96,
            locked,
            selection,
            (scale * fit.min(zoom as f32)).round().max(1.) as u32,
        );
        b.preview(&preview);
        ink.fit(tr("Kích thước", "Size"), 840, 362, 18., WHITE, 126);
        for (x, label, action) in [(974, "−", ZOOM_OUT), (1094, "+", ZOOM_IN)] {
            b.button([x, 339, 34, 34], action, BTN);
            ink.center(label, [x, 339, 34, 34], 23., WHITE);
        }
        ink.center(&format!("{zoom}%"), [1008, 339, 86, 34], 20., ACC);
        b.area([840, 382, 288, 31], 8, FIRST_ZOOM + 4, Hover::Surface);
        ink.center(
            tr("Đặt lại về 100%", "Reset to 100%"),
            [840, 382, 288, 31],
            16.,
            ACC,
        );
        b.rect([840, 423, 288, 1], 0, SEP);
        for (i, (title, on, action, shortcut, available)) in [
            (
                tr("Hiện bảng nổi", "Show overlay"),
                visible,
                HIDE,
                "Ctrl + Alt + H",
                keys[1],
            ),
            (
                tr("Khóa vị trí", "Lock position"),
                pos.pinned,
                PIN,
                "Ctrl + Alt + P",
                keys[2],
            ),
            (
                tr("Bấm xuyên", "Click-through"),
                locked,
                LOCK,
                "Ctrl + Alt + L",
                keys[0],
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 428 + 39 * i as i32;
            b.area([834, y, 300, 37], 8, action, Hover::Surface);
            let hint = if available {
                shortcut
            } else {
                tr("Phím đã bận", "Key in use")
            };
            let room = 1076 - 842 - 10;
            let (title_w, hint_w) = (ink.measure(title, 17.), ink.measure(hint, 16.));
            let shrink = (room as f32 / (title_w + hint_w)).min(1.);
            ink.text(title, 842, y + 24, 17. * shrink, WHITE);
            ink.text(hint, -1076, y + 24, 16. * shrink, MUTED);
            b.rect([1086, y + 8, 42, 22], 11, if on { ACC } else { 0x485568 });
            b.rect(
                [if on { 1109 } else { 1089 }, y + 11, 16, 16],
                8,
                if on { 0x12372e } else { WHITE },
            );
        }
        for (x, action, label) in [
            (840, RESET, tr("Đặt lại vị trí", "Reset position")),
            (988, TOP_RIGHT, tr("Góc trên phải", "Top right")),
        ] {
            let bounds = [x, 552, 140, 36];
            b.button(bounds, action, BTN);
            ink.center(label, bounds, 16., WHITE);
        }
    }
    draw_popup(&mut b, &mut ink, &theme);
    STATE.with_borrow_mut(|s| {
        s.frame = Some(ink.into_opaque(b.pixels));
        s.buttons = b.buttons;
    });
    // SAFETY: null rectangle invalidates the whole client area.
    unsafe {
        InvalidateRect(hwnd, null(), 0);
        // WM_PAINT otherwise waits behind a continuous stream of mouse moves.
        if STATE.with_borrow(|s| s.dragging.is_some()) {
            UpdateWindow(hwnd);
        }
    }
}

fn segmented(
    b: &mut Board,
    ink: &mut draw::Canvas<'_>,
    bounds: [i32; 4],
    labels: &[&str],
    selected: usize,
    first: usize,
) {
    let [x, y, w, h] = bounds;
    b.fill(bounds, 11, if b.light { 0x111827 } else { 0xffffff }, 17);
    let width = (w - 8) / labels.len() as i32;
    for (i, label) in labels.iter().enumerate() {
        let segment = [x + 4 + width * i as i32, y + 4, width, h - 8];
        if i == selected {
            b.button(segment, first + i, ACC);
        } else {
            b.area(segment, 8, first + i, Hover::Surface);
        }
        ink.center(
            label,
            segment,
            16.,
            if i == selected { ON_ACC } else { WHITE },
        );
    }
}

fn appearance(
    b: &mut Board,
    ink: &mut draw::Canvas<'_>,
    theme: &Theme,
    missing: bool,
    sample: Option<&Snapshot>,
    available: u16,
) {
    let tab = STATE.with_borrow(|s| s.settings_tab);

    b.rect([248, 40, 888, 72], 13, CARD);
    ink.fit(tr("Giao diện", "Appearance"), 265, 73, 31., WHITE, 590);
    ink.fit(
        if tab == 0 {
            tr(
                "Chọn hình nền cho cửa sổ StatFin",
                "Choose a wallpaper for StatFin",
            )
        } else {
            tr(
                "Chỉnh màu sắc, phông chữ và độ trong suốt",
                "Adjust colors, fonts and transparency",
            )
        },
        265,
        97,
        17.,
        MUTED,
        600,
    );
    segmented(
        b,
        ink,
        [854, 55, 266, 42],
        &[tr("Hình nền", "Wallpapers"), tr("Tùy chỉnh", "Customize")],
        tab,
        SUBTAB,
    );
    if tab == 1 {
        appearance_settings(b, ink, theme, sample, available);
    } else {
        gallery(b, ink, theme, missing);
    }
}

fn gallery(b: &mut Board, ink: &mut draw::Canvas<'_>, theme: &Theme, missing: bool) {
    b.rect([248, 124, 888, 40], 9, CARD);
    let filter = STATE.with_borrow(|s| s.gallery_filter);
    let mut x = 248;
    for (i, (label, width)) in [
        (tr("Tất cả", "All"), 82),
        (tr("Có sẵn", "Presets"), 88),
        ("Anime & art", 122),
        (tr("Phong cảnh", "Scenery"), 122),
        ("ATK Gear", 102),
    ]
    .into_iter()
    .enumerate()
    {
        let chip = [x, 126, width, 36];
        b.button(
            chip,
            FILTER + i,
            if filter == i { ACC } else { TRANSPARENT },
        );
        ink.center(label, chip, 16., if filter == i { ON_ACC } else { WHITE });
        x += width + 8;
    }
    b.button([980, 124, 156, 40], PICK, ACC);
    b.rect([1003, 143, 14, 2], 1, ON_ACC);
    b.rect([1009, 137, 2, 14], 1, ON_ACC);
    ink.center(
        tr("Nhập ảnh", "Import image"),
        [1019, 124, 110, 40],
        16.,
        ON_ACC,
    );

    let presets =
        (0..PRESET_NAMES.len()).map(|i| (0, PRESET + i, tr(&PRESET_NAMES, &PRESET_NAMES_EN)[i]));
    let images = (0..WALLPAPER_COUNT).map(|i| {
        (
            WALLPAPER_GROUPS[i],
            WALLPAPER + i,
            tr(&WALLPAPER_NAMES, &WALLPAPER_NAMES_EN)[i],
        )
    });
    let tiles: Vec<_> = presets
        .chain(images)
        .filter(|(group, ..)| filter == 0 || *group == filter - 1)
        .collect();
    ink.fit(
        &format!(
            "{} {}",
            tiles.len(),
            tr(
                "hình nền",
                if tiles.len() == 1 {
                    "wallpaper"
                } else {
                    "wallpapers"
                }
            )
        ),
        -964,
        150,
        16.,
        MUTED,
        150,
    );
    for (slot, (_, action, name)) in tiles.into_iter().enumerate() {
        let x = 248 + (slot % 5) as i32 * 180;
        let y = 176 + (slot / 5) as i32 * 146;
        let selected = if action >= WALLPAPER {
            theme.wallpaper == Some(action - WALLPAPER)
        } else {
            theme.wallpaper.is_none() && theme.photo.is_none() && theme.preset == action - PRESET
        };
        b.button([x, y, 168, 136], action, CARD);
        let thumb = [x + 4, y + 4, 160, 98];
        if action >= WALLPAPER {
            b.wallpaper_thumb(action - WALLPAPER, thumb[0], thumb[1], thumb[2], thumb[3]);
        } else {
            b.preset_thumb(action - PRESET, thumb);
        }
        if selected {
            b.ring([x, y, 168, 136], 8, 2., b.accent_ring());
            b.check_badge(x + 136, y + 10);
        }
        ink.center(
            name,
            [x + 4, y + 103, 160, 31],
            15.,
            if selected { ACC } else { WHITE },
        );
    }
    let current = if let Some(i) = theme.wallpaper {
        tr(&WALLPAPER_NAMES, &WALLPAPER_NAMES_EN)[i].to_owned()
    } else if let Some(path) = &theme.photo {
        path.file_name().map_or_else(
            || tr("Ảnh riêng", "Custom image").into(),
            |n| n.to_string_lossy().into_owned(),
        )
    } else {
        tr(&PRESET_NAMES, &PRESET_NAMES_EN)[theme.preset].to_owned()
    };
    let status = if missing {
        if ENGLISH.get() {
            format!("Image “{current}” not found · Choose another image")
        } else {
            format!("Không tìm thấy ảnh “{current}” · Hãy chọn ảnh khác")
        }
    } else {
        format!("{}: {current}", tr("Đang dùng", "Current"))
    };
    ink.fit(&status, 250, 632, 16., MUTED, 884);
}

fn slider(
    b: &mut Board,
    ink: &mut draw::Canvas<'_>,
    bounds: [i32; 4],
    label: &str,
    value: usize,
    action: usize,
) {
    let [x, y, w, h] = bounds;
    b.rect(bounds, 12, CARD);
    ink.fit(label, x + 16, y + 29, 16., WHITE, w - 82);
    ink.text(&format!("{value}%"), -(x + w - 16), y + 29, 15., WHITE);
    let left = x + 18;
    let width = w - 36;
    let cy = y + h - 26;
    let filled = (width * value as i32 + 50) / 100;
    b.rect(
        [left, cy - 2, width, 4],
        2,
        if b.light { 0xc4cbd4 } else { 0x414956 },
    );
    if matches!(action, BRIGHTNESS | GLASS) {
        let mid = (width + 1) / 2;
        b.rect([left + mid - 1, cy - 5, 2, 10], 1, ICON);
        let span = (filled - mid).abs();
        if span > 0 {
            b.rect([left + mid.min(filled), cy - 2, span, 4], 2, ICON);
        }
    } else if filled > 0 {
        b.rect([left, cy - 2, filled, 4], 2, ICON);
    }
    let dragging = STATE.with_borrow(|s| s.dragging.is_some_and(|d| d.action == action));
    let radius = if dragging { 8 } else { 6 };
    b.rect(
        [left + filled - radius, cy - radius, 2 * radius, 2 * radius],
        radius,
        if dragging { ACC } else { ICON },
    );
    b.rect([left + filled - 3, cy - 3, 6, 6], 3, BTN);
    b.area(
        [left - 6, cy - 20, width + 12, 40],
        8,
        action,
        Hover::Surface,
    );
}

fn appearance_settings(
    b: &mut Board,
    ink: &mut draw::Canvas<'_>,
    theme: &Theme,
    sample: Option<&Snapshot>,
    available: u16,
) {
    // Live preview: the real background with miniature cards on top, so every
    // control on the right shows its effect here.
    let frame = [248, 128, 496, 279];
    let background = Rc::clone(&b.frosted);
    b.picture(&background, frame, 14);
    b.ring(frame, 14, 1., if b.light { 0xcbd4df } else { 0x344050 });
    let values = sample.map(draw::values);
    let value = |i: usize| values.as_ref().map_or("…", |v| v[i].as_str());
    b.tint([248, 128, 496, 38], 12, 0x09111e);
    ink.fit(tr("Tổng quan", "Overview"), 264, 152, 15., ACC, 100);
    ink.fit(tr("Hình nền", "Wallpapers"), 372, 152, 15., WHITE, 100);
    for x in [670, 694, 718] {
        b.ring(
            [x, 141, 12, 12],
            6,
            1.5,
            if b.light { 0x303540 } else { WHITE },
        );
    }
    b.tint([264, 180, 464, 99], 10, CARD);
    ink.text("CPU", 280, 210, 17., WHITE);
    ink.fit(value(0), 280, 256, 33., WHITE, 120);
    let usage = sample.and_then(|s| s.cpu.usage_percent).unwrap_or_default();
    for j in 0..30 {
        b.tint(
            [437 + 9 * j, 229, 6, 24],
            2,
            if (j as f32) * 100. < usage * 30. {
                ACC
            } else {
                0x35404e
            },
        );
    }
    let count = if available & hardware_monitor::fields::VRAM != 0 {
        2
    } else {
        1
    };
    let width = if count == 1 { 464 } else { 226 };
    for (j, (label, index)) in [("RAM", 7), ("VRAM", 8)]
        .into_iter()
        .take(count)
        .enumerate()
    {
        let x = 264 + 238 * j as i32;
        b.tint([x, 291, width, 100], 10, CARD);
        ink.text(label, x + 16, 319, 16., WHITE);
        ink.fit(value(index), x + 16, 353, 19., WHITE, width - 32);
        let mem = sample.and_then(|s| {
            if j == 0 {
                s.ram.as_ref()
            } else {
                s.gpu.vram.as_ref()
            }
        });
        b.meter(
            x + 16,
            369,
            width - 32,
            mem.map_or(0., |m| m.used as f32 / m.total as f32),
            ACC,
        );
    }

    slider(
        b,
        ink,
        [248, 423, 241, 86],
        tr("Độ mờ nền", "Background blur"),
        theme.blur,
        BLUR,
    );
    slider(
        b,
        ink,
        [503, 423, 241, 86],
        tr("Độ sáng nền", "Brightness"),
        theme.brightness,
        BRIGHTNESS,
    );
    b.rect([248, 525, 496, 84], 12, CARD);
    ink.fit(
        tr("Khôi phục giao diện", "Reset appearance"),
        266,
        558,
        17.,
        WHITE,
        285,
    );
    ink.fit(
        tr("Nền, màu sắc và phông chữ", "Wallpaper, colors and fonts"),
        266,
        585,
        15.,
        MUTED,
        285,
    );
    let reset = [586, 548, 142, 38];
    b.button(reset, DEFAULT, BTN);
    ink.center(tr("Về mặc định", "Reset defaults"), reset, 16., WHITE);

    b.rect([760, 128, 376, 100], 13, CARD);
    ink.fit(tr("Chế độ màu", "Theme"), 780, 159, 18., WHITE, 330);
    segmented(
        b,
        ink,
        [776, 172, 344, 42],
        &[
            tr("Sáng", "Light"),
            tr("Tối", "Dark"),
            tr("Theo Windows", "System"),
        ],
        theme.mode,
        MODE,
    );

    b.rect([760, 240, 376, 108], 13, CARD);
    ink.fit(tr("Màu chủ đề", "Accent color"), 780, 273, 18., WHITE, 190);
    ink.text(
        tr(&ACCENT_NAMES, &ACCENT_NAMES_EN)[theme.accent],
        -1116,
        273,
        16.,
        MUTED,
    );
    for (i, &color) in ACCENTS.iter().enumerate() {
        let (x, y) = (780 + 58 * i as i32, 290);
        b.fill([x, y, 34, 34], 17, color, 255);
        if theme.accent == i {
            let ring = if b.light { 0x202733 } else { WHITE };
            b.ring([x - 5, y - 5, 44, 44], 22, 2., ring);
            for n in 0..5 {
                b.rect([x + 10 + n, y + 16 + n, 3, 3], 1, ON_ACC);
            }
            for n in 0..9 {
                b.rect([x + 14 + n, y + 20 - n, 3, 3], 1, ON_ACC);
            }
        }
        b.area([x, y, 34, 34], 17, ACCENT + i, Hover::Accent);
    }

    b.rect([760, 360, 376, 100], 13, CARD);
    ink.fit(tr("Phông chữ", "Font"), 780, 391, 18., WHITE, 330);
    segmented(
        b,
        ink,
        [776, 404, 344, 42],
        &draw::FONT_NAMES,
        theme.font,
        FONT,
    );

    slider(
        b,
        ink,
        [760, 472, 376, 86],
        tr("Độ đậm của thẻ", "Card opacity"),
        theme.glass,
        GLASS,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_clamps_and_tracks_between_stops() {
        let b = Button {
            x: 10,
            y: 0,
            w: 212,
            h: 28,
            action: BLUR,
        };
        assert_eq!(slider_value(b, -10.), 0);
        assert_eq!(slider_value(b, 90.), 37);
        assert_eq!(slider_value(b, 300.), 100);
    }
    #[test]
    fn window_includes_frame_and_fits_small_desktops() {
        let work = RECT {
            right: 1920,
            bottom: 1032,
            ..Default::default()
        };
        assert_eq!(window_size(work, 96), (1440, 840));
        let small = RECT {
            right: 1366,
            bottom: 720,
            ..Default::default()
        };
        let (w, h) = window_size(small, 144);
        assert!(w <= 1334 && h <= 688);
        assert!((w * 7 - h * 12).abs() <= 12);
    }
}
