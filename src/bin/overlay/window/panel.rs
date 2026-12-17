use super::*;
use ab_glyph::FontVec;
use std::cell::RefCell;
use windows_sys::Win32::Graphics::Dwm::*;

mod theme;
use theme::*;
const CARD: u32 = 0x121b29;
const BTN: u32 = 0x253446;
// The outer size includes the native caption and window borders.
const WINDOW_WIDTH: i32 = 1440;
const WINDOW_HEIGHT: i32 = 840;
const WIDTH: i32 = 1166;
const HEIGHT: i32 = 656;
const NAME: *const u16 = w!("RustHardwareMonitor.Main");
const WHITE: u32 = 0xf1f5fb;
// Looks like WHITE in dark mode. Light mode maps it to a dark ink, unlike toggle knobs.
const ICON: u32 = 0xf1f5fa;
const MUTED: u32 = 0xc0cbda;
const ACC: u32 = draw::ACCENT_TOKEN;
const ON_ACC: u32 = draw::ON_ACCENT;
const MINIMIZE: usize = 300;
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

fn hit(hwnd: HWND, lp: LPARAM) -> Option<usize> {
    let mut r = RECT::default();
    // SAFETY: the caller supplies the live panel handle.
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    let scale = layout_scale(r.right, r.bottom);
    let x = (lp as i16 as f32 / scale).floor() as i32;
    let y = ((lp >> 16) as i16 as f32 / scale).floor() as i32;
    STATE.with_borrow(|s| s.buttons.iter().position(|b| b.contains(x, y)))
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: messages are handled on the owning thread. Paint buffers remain
    // borrowed only for the synchronous GDI call.
    unsafe {
        match msg {
            WM_SHOWWINDOW if wp == 0 => {
                STATE.with_borrow_mut(|s| {
                    s.background = None;
                    s.frame = None;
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
                    }
                });
                EndPaint(hwnd, &ps);
            }
            WM_MOUSEMOVE | MOUSE_LEAVE => {
                let hover = if msg == WM_MOUSEMOVE {
                    hit(hwnd, lp)
                } else {
                    None
                };
                if STATE.with_borrow_mut(|s| std::mem::replace(&mut s.hover, hover) != hover) {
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
                    if action >= DASH {
                        theme::change(hwnd, action);
                        post(hwnd, REFRESH);
                    } else if action == MINIMIZE {
                        ShowWindow(hwnd, SW_HIDE);
                    } else {
                        post(hwnd, action);
                    }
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
            WM_SIZE if wp == SIZE_RESTORED as usize => post(hwnd, REFRESH),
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
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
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
        caption(hwnd, false);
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

/// Matches the native title bar to the selected color mode.
fn caption(hwnd: HWND, light: bool) {
    let color: u32 = if light { 0x00f0ede8 } else { 0x00171310 };
    for (key, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(!light)),
        (DWMWA_CAPTION_COLOR, color),
    ] {
        // SAFETY: hwnd is live and both attributes take one DWORD.
        unsafe {
            DwmSetWindowAttribute(hwnd, key as u32, (&raw const value).cast(), 4);
        }
    }
}

type PresetThumbs = Option<(bool, Vec<Frame>)>;
thread_local! {static PRESET_THUMBS:RefCell<PresetThumbs>=const {RefCell::new(None)};}
thread_local! {static WALLPAPER_THUMBS:RefCell<Option<Vec<Frame>>>=const {RefCell::new(None)};}

struct Board {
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
        let opacity = match color {
            CARD => self.opacity,
            0x09111e => 205,
            // The overlay preview stays dark, because the overlay text is white.
            0x091320 if self.light => 225,
            0x091320 => 155,
            0x1b3844 => 215,
            0x111e2d => 132,
            _ => 255,
        };
        let color = match color {
            ACC if self.light => draw::darken_to(self.accent, 175.),
            ACC => self.accent,
            c if self.light => match c {
                ICON => 0x4b5565,
                0x09111e => 0xe8edf3,
                0x1b3844 => 0xe1e9f2,
                0x111e2d => 0xe9edf2,
                0x121b29 => 0xf4f6fa,
                0x253446 => 0xdce3eb,
                0x344050 | 0x343e4c => 0xcbd4df,
                0x35404e | 0x313b48 => 0xd0d8e1,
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
        let [x, y, w, h] = bounds;
        let round = |v: i32| (v as f32 * self.scale).round() as i32;
        let (x0, x1, y0, y1) = (round(x), round(x + w), round(y), round(y + h));
        let r = round(radius).min((x1 - x0) / 2).min((y1 - y0) / 2);
        for j in y0..y1 {
            let edge = (j - y0).min(y1 - 1 - j);
            let inset = if edge < r { r } else { 0 };
            let left = (j * self.width + x0) as usize;
            let right = (j * self.width + x1) as usize;
            let line = &mut self.pixels[left + inset as usize..right - inset as usize];
            if opacity == 255 {
                line.fill(0xff000000 | color);
            } else {
                for dst in line {
                    draw::blend(dst, color, opacity);
                }
            }
            for k in 0..inset {
                let dx = (r - k) as f32 - 0.5;
                let dy = (r - edge) as f32 - 0.5;
                let coverage = (r as f32 + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
                let alpha = (coverage * opacity as f32).round() as u32;
                draw::blend(&mut self.pixels[left + k as usize], color, alpha);
                draw::blend(&mut self.pixels[right - 1 - k as usize], color, alpha);
            }
        }
    }

    /// An outline drawn just inside `bounds`. The color is used as given.
    fn ring(&mut self, bounds: [i32; 4], radius: i32, thickness: f32, color: u32) {
        let [x, y, w, h] = bounds.map(|v| v as f32 * self.scale);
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
        self.buttons.push(Button { x, y, w, h, action });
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
        let round = |v: i32| (v as f32 * self.scale).round() as i32;
        let (left, top) = (round(x), round(y));
        let (ww, hh) = (round(x + w) - left, round(y + h) - top);
        if ww <= 0 || hh <= 0 || frame.width <= 0 || frame.height <= 0 {
            return;
        }
        let zoom = (frame.width as f32 / ww as f32).min(frame.height as f32 / hh as f32);
        let ox = (frame.width as f32 - ww as f32 * zoom) / 2.;
        let oy = (frame.height as f32 - hh as f32 * zoom) / 2.;
        let taps = zoom.ceil().clamp(1., 4.) as i32;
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

    fn wordmark(&mut self) {
        const DARK_LOGO: &[u8; 660 * 192 * 4] =
            include_bytes!("../../../../packaging/StatFin.bgra");
        const LIGHT_LOGO: &[u8; 660 * 192 * 4] =
            include_bytes!("../../../../packaging/StatFinLight.bgra");
        let logo = if self.light { LIGHT_LOGO } else { DARK_LOGO };
        let w = (165. * self.scale).round() as usize;
        let h = (48. * self.scale).round() as usize;
        let mut pixels = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 4];
                let mut count = 0;
                for sy in y * 192 / h..((y + 1) * 192 / h).max(y * 192 / h + 1) {
                    for sx in x * 660 / w..((x + 1) * 660 / w).max(x * 660 / w + 1) {
                        let off = (sy * 660 + sx) * 4;
                        for c in 0..4 {
                            sum[c] += logo[off + c] as u32;
                        }
                        count += 1;
                    }
                }
                pixels.push(u32::from_le_bytes(sum.map(|c| (c / count) as u8)));
            }
        }
        self.blit(
            &Frame {
                width: w as i32,
                height: h as i32,
                pixels,
            },
            (23. * self.scale) as i32,
            (30. * self.scale) as i32,
        );
    }

    fn preview(&mut self, frame: &Frame) {
        let x = (984. * self.scale).round() as i32 - frame.width / 2;
        let y = (208. * self.scale).round() as i32 - frame.height / 2;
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

pub(super) fn update(
    hwnd: HWND,
    font: &FontVec,
    sample: Option<&Snapshot>,
    fields: u16,
    zoom: u32,
    pos: Position,
    controls: (bool, [bool; 3]),
) {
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
    let (pixels, style, tab, missing) = STATE.with_borrow_mut(|s| {
        if s.light.replace(light) != Some(light) {
            caption(hwnd, light);
            s.background = None;
        }
        if s.background
            .as_ref()
            .is_none_or(|(w, h, _)| (*w, *h) != (r.right, r.bottom))
        {
            let pixels = s.theme.render(r.right as u32, r.bottom as u32);
            s.missing = pixels.is_err();
            s.background = Some((
                r.right,
                r.bottom,
                pixels.unwrap_or_else(|_| vec![0xff101722; (r.right * r.bottom) as usize]),
            ));
        }
        (
            s.background.as_ref().unwrap().2.clone(),
            s.style,
            s.settings_tab,
            s.missing,
        )
    });
    let backdrop = (style && tab == 1).then(|| Frame {
        width: r.right,
        height: r.bottom,
        pixels: pixels.clone(),
    });
    let mut b = Board {
        pixels,
        opacity: 145 + theme.glass as u32 * 26,
        light,
        accent: ACCENTS[theme.accent],
        width: r.right,
        scale,
        buttons: vec![],
        focus: STATE.with_borrow(|s| s.focus),
        hover: STATE.with_borrow(|s| s.hover),
    };
    b.rect([0, 0, 214, HEIGHT], 0, 0x09111e);
    b.rect([213, 0, 1, HEIGHT], 0, 0x253446);
    b.wordmark();
    ink.fit("Performance at a glance", 26, 94, 18., MUTED, 176);
    for (j, (action, label)) in [(DASH, "Tổng quan"), (STYLE, "Giao diện")]
        .into_iter()
        .enumerate()
    {
        let y = 148 + 58 * j as i32;
        let active = style == (j == 1);
        let c = if active { ACC } else { WHITE };
        let icon = if active { ACC } else { ICON };
        b.button(
            [15, y, 184, 47],
            action,
            if active { 0x1b3844 } else { 0x111e2d },
        );
        if active {
            b.rect([15, y + 11, 3, 25], 1, ACC);
        }
        if j == 0 {
            for n in 0..4 {
                b.rect([34 + n % 2 * 10, y + 15 + n / 2 * 10, 8, 8], 2, icon);
            }
        } else {
            for n in 0..3 {
                b.rect([33, y + 16 + n * 7, 20, 2], 1, icon);
                b.rect([36 + (n % 2) * 9, y + 14 + n * 7, 5, 6], 2, icon);
            }
        }
        ink.fit(label, 68, y + 30, 21., c, 122);
    }
    b.rect(
        [26, 498, 9, 9],
        5,
        if sample.is_some() { ACC } else { 0x929cac },
    );
    ink.fit(
        if sample.is_some() {
            "Cập nhật mỗi giây"
        } else {
            "Đang kết nối…"
        },
        45,
        507,
        17.,
        MUTED,
        160,
    );
    b.button([20, 530, 174, 44], MINIMIZE, ACC);
    ink.center("Ẩn xuống khay", [20, 530, 174, 44], 19., ON_ACC);
    b.button([20, 586, 174, 40], QUIT, 0x111e2d);
    ink.center("Thoát StatFin", [20, 586, 174, 40], 18., WHITE);
    if style {
        appearance(&mut b, &mut ink, &theme, missing, sample, backdrop.as_ref());
    } else {
        ink.fit("Thông số máy", 248, 73, 36., WHITE, 420);
        ink.fit(
            "Chọn chỉ số để hiển thị trên bảng nổi",
            249,
            101,
            18.,
            MUTED,
            420,
        );
        b.button([680, 58, 110, 36], SHOW_ALL, BTN);
        ink.center("Hiện tất cả", [680, 58, 110, 36], 17., WHITE);
        b.rect([818, 40, 328, 570], 18, CARD);
        const SEP: u32 = 0x344050;
        const RAIL: u32 = 0x111e2d;
        let metrics = sample.map(draw::values);
        let labels = [
            "Sử dụng",
            "Nhiệt độ",
            "Xung nhịp",
            "Công suất",
            "Sử dụng",
            "Nhiệt độ",
            "Công suất",
            "RAM",
            "VRAM",
        ];
        let val = |i: usize| metrics.as_ref().map_or("…", |m| m[i].as_str());
        for (row, (start, n)) in [(0, 4), (4, 3)].into_iter().enumerate() {
            let y = 124 + row as i32 * 137;
            let accent = draw::COLORS[row];
            b.rect([248, y, 542, 125], 13, CARD);
            b.chip(265, y + 14, row == 1, accent);
            ink.text(
                if row == 0 { "CPU" } else { "GPU" },
                300,
                y + 33,
                24.,
                WHITE,
            );
            let load = sample.and_then(|s| {
                if row == 0 {
                    s.cpu.usage_percent
                } else {
                    s.gpu.usage_percent.map(|p| p as f32)
                }
            });
            for j in 0..38 {
                let lit = load.is_some_and(|v| v > 0. && j as f32 * 100. < v * 38.);
                b.rect(
                    [547 + 6 * j, y + 20, 4, 13],
                    1,
                    if lit { accent } else { 0x35404e },
                );
            }
            let width = 526 / n;
            for col in 0..n {
                let i = (start + col) as usize;
                let x = 256 + col * width;
                let active = fields & (1 << i) != 0;
                b.button([x, y + 48, width - 2, 68], FIRST_FIELD + i, CARD);
                if col != 0 {
                    b.rect([x - 1, y + 56, 1, 50], 0, 0x343e4c);
                }
                b.check(x + 10, y + 56, active, accent);
                ink.fit(
                    labels[i],
                    x + 30,
                    y + 68,
                    16.,
                    if active { MUTED } else { 0x929cac },
                    width - 38,
                );
                ink.fit(
                    val(i),
                    x + 10,
                    y + 99,
                    24.,
                    if active { WHITE } else { 0x96a3b7 },
                    width - 18,
                );
            }
        }
        for j in 0..2 {
            let i = 7 + j;
            let x = 248 + j as i32 * 278;
            let active = fields & (1 << i) != 0;
            let color = draw::COLORS[2 + j];
            b.button([x, 398, 264, 100], FIRST_FIELD + i, CARD);
            b.check(x + 17, 416, active, color);
            ink.fit(
                labels[i],
                x + 40,
                429,
                19.,
                if active { color } else { MUTED },
                210,
            );
            ink.fit(
                val(i),
                x + 17,
                462,
                25.,
                if active { WHITE } else { MUTED },
                230,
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
                477,
                230,
                mem.map_or(0., |m| m.used as f32 / m.total as f32),
                color,
            );
        }
        for (j, label) in ["Pin · Sạc / xả", "Quạt CPU", "Quạt GPU"]
            .into_iter()
            .enumerate()
        {
            let i = 9 + j;
            let x = 248 + j as i32 * 186;
            let active = fields & (1 << i) != 0;
            let color = [draw::COLORS[4], draw::COLORS[0], draw::COLORS[1]][j];
            b.button([x, 510, 170, 78], FIRST_FIELD + i, CARD);
            b.check(x + 14, 525, active, color);
            ink.fit(
                label,
                x + 36,
                538,
                18.,
                if active { color } else { MUTED },
                126,
            );
            ink.fit(
                val(i),
                x + 14,
                571,
                23.,
                if active { WHITE } else { MUTED },
                146,
            );
        }
        ink.fit("Bảng nổi", 840, 75, 27., WHITE, 160);
        ink.text(
            &format!("{} / {} chỉ số", fields.count_ones(), draw::ITEMS.len()),
            -1128,
            73,
            17.,
            MUTED,
        );
        b.rect([840, 94, 288, 228], 12, 0x091320);
        for y in (104..318).step_by(12) {
            for x in (852..1126).step_by(12) {
                b.rect([x, y, 1, 1], 0, 0x303e4b);
            }
        }
        let (_, pw, ph) = draw::layout(fields);
        let fit = (26400.0 / pw as f32).min(20800.0 / ph as f32);
        let preview = draw::render(
            font,
            sample,
            96,
            locked,
            fields,
            (scale * fit.min(zoom as f32)).round().max(1.) as u32,
        );
        b.preview(&preview);
        ink.fit("Kích thước", 840, 362, 19., WHITE, 126);
        for (x, label, action) in [(974, "−", ZOOM_OUT), (1094, "+", ZOOM_IN)] {
            b.button([x, 339, 34, 34], action, BTN);
            ink.center(label, [x, 339, 34, 34], 24., WHITE);
        }
        ink.center(&format!("{zoom}%"), [1008, 339, 86, 34], 21., ACC);
        b.button([840, 382, 288, 31], FIRST_ZOOM + 4, RAIL);
        ink.center("Đặt lại về 100%", [840, 382, 288, 31], 17., ACC);
        b.rect([840, 423, 288, 1], 0, SEP);
        for (i, (title, on, action, shortcut, available)) in [
            ("Hiện bảng nổi", visible, HIDE, "Ctrl + Alt + H", keys[1]),
            ("Khóa vị trí", pos.pinned, PIN, "Ctrl + Alt + P", keys[2]),
            ("Bấm xuyên", locked, LOCK, "Ctrl + Alt + L", keys[0]),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 428 + 39 * i as i32;
            b.button([834, y, 300, 37], action, RAIL);
            let hint = if available {
                shortcut
            } else {
                "Phím đã bận"
            };
            let room = 1076 - 842 - 10;
            let (title_w, hint_w) = (ink.measure(title, 18.), ink.measure(hint, 16.));
            let shrink = (room as f32 / (title_w + hint_w)).min(1.);
            ink.text(title, 842, y + 24, 18. * shrink, WHITE);
            ink.text(hint, -1076, y + 24, 16. * shrink, MUTED);
            b.rect([1086, y + 8, 42, 22], 11, if on { ACC } else { 0x485568 });
            b.rect(
                [if on { 1109 } else { 1089 }, y + 11, 16, 16],
                8,
                if on { 0x12372e } else { WHITE },
            );
        }
        b.button([840, 552, 288, 36], RESET, BTN);
        ink.center("Đặt lại vị trí bảng nổi", [840, 552, 288, 36], 18., WHITE);
    }
    STATE.with_borrow_mut(|s| {
        s.frame = Some(ink.into_opaque(b.pixels));
        s.buttons = b.buttons;
    });
    // SAFETY: null rectangle invalidates the whole client area.
    unsafe {
        InvalidateRect(hwnd, null(), 0);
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
    b.rect(bounds, 11, BTN);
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
    backdrop: Option<&Frame>,
) {
    let tab = STATE.with_borrow(|s| s.settings_tab);
    ink.fit("Giao diện", 248, 73, 36., WHITE, 590);
    ink.fit(
        if tab == 0 {
            "Chọn hình nền cho cửa sổ StatFin"
        } else {
            "Chỉnh màu sắc, phông chữ và độ trong suốt"
        },
        249,
        101,
        18.,
        MUTED,
        600,
    );
    segmented(
        b,
        ink,
        [870, 48, 266, 42],
        &["Hình nền", "Tùy chỉnh"],
        tab,
        SUBTAB,
    );
    if tab == 1 {
        appearance_settings(b, ink, theme, sample, backdrop);
    } else {
        gallery(b, ink, theme, missing);
    }
}

fn gallery(b: &mut Board, ink: &mut draw::Canvas<'_>, theme: &Theme, missing: bool) {
    let filter = STATE.with_borrow(|s| s.gallery_filter);
    let mut x = 248;
    for (i, (label, width)) in [
        ("Tất cả", 82),
        ("Có sẵn", 88),
        ("Anime & art", 122),
        ("Phong cảnh", 122),
        ("ATK Gear", 102),
    ]
    .into_iter()
    .enumerate()
    {
        let chip = [x, 126, width, 36];
        b.button(chip, FILTER + i, if filter == i { ACC } else { BTN });
        ink.center(label, chip, 16., if filter == i { ON_ACC } else { WHITE });
        x += width + 8;
    }
    b.button([980, 124, 156, 40], PICK, ACC);
    b.rect([1003, 143, 14, 2], 1, ON_ACC);
    b.rect([1009, 137, 2, 14], 1, ON_ACC);
    ink.center("Nhập ảnh", [1019, 124, 110, 40], 17., ON_ACC);

    let presets = (0..PRESET_NAMES.len()).map(|i| (0, PRESET + i, PRESET_NAMES[i]));
    let images =
        (0..WALLPAPER_COUNT).map(|i| (WALLPAPER_GROUPS[i], WALLPAPER + i, WALLPAPER_NAMES[i]));
    let tiles: Vec<_> = presets
        .chain(images)
        .filter(|(group, ..)| filter == 0 || *group == filter - 1)
        .collect();
    ink.fit(
        &format!("{} hình nền", tiles.len()),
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
        WALLPAPER_NAMES[i].to_owned()
    } else if let Some(path) = &theme.photo {
        path.file_name()
            .map_or_else(|| "Ảnh riêng".into(), |n| n.to_string_lossy().into_owned())
    } else {
        PRESET_NAMES[theme.preset].to_owned()
    };
    let status = if missing {
        format!("Không tìm thấy ảnh “{current}” · Hãy chọn ảnh khác")
    } else {
        format!("Đang dùng: {current}")
    };
    ink.fit(&status, 250, 632, 16., MUTED, 884);
}

fn slider(
    b: &mut Board,
    ink: &mut draw::Canvas<'_>,
    label: &str,
    baseline: i32,
    value: usize,
    first: usize,
) {
    ink.fit(label, 780, baseline, 18., WHITE, 240);
    ink.text(&format!("{} / 5", value + 1), -1116, baseline, 15., MUTED);
    let (x, y, step) = (792, baseline + 16, 78);
    b.rect([x, y + 9, 4 * step, 6], 3, 0x313b48);
    if value > 0 {
        b.rect([x, y + 9, value as i32 * step, 6], 3, ACC);
    }
    for k in 0..5 {
        let cx = x + step * k as i32;
        if k == value {
            b.rect([cx - 12, y, 24, 24], 12, ACC);
            b.rect([cx - 5, y + 7, 10, 10], 5, ON_ACC);
        } else {
            b.rect(
                [cx - 6, y + 6, 12, 12],
                6,
                if k < value { ACC } else { 0x536073 },
            );
        }
        b.area([cx - 16, y - 4, 32, 32], 16, first + k, Hover::Surface);
    }
}

fn appearance_settings(
    b: &mut Board,
    ink: &mut draw::Canvas<'_>,
    theme: &Theme,
    sample: Option<&Snapshot>,
    backdrop: Option<&Frame>,
) {
    // Live preview: the real background with miniature cards on top, so every
    // control on the right shows its effect here.
    let frame = [248, 128, 496, 279];
    if let Some(background) = backdrop {
        b.picture(background, frame, 14);
    }
    b.ring(frame, 14, 1., if b.light { 0xcbd4df } else { 0x344050 });
    let values = sample.map(draw::values);
    let value = |i: usize| values.as_ref().map_or("…", |v| v[i].as_str());
    b.rect([264, 144, 112, 247], 10, 0x09111e);
    ink.text("StatFin", 280, 180, 21., WHITE);
    b.rect([274, 204, 92, 32], 7, 0x1b3844);
    b.rect([274, 213, 3, 14], 1, ACC);
    ink.fit("Tổng quan", 286, 225, 13., ACC, 74);
    ink.fit("Giao diện", 286, 265, 13., WHITE, 74);
    b.rect([274, 345, 92, 32], 7, ACC);
    ink.center("Ẩn xuống khay", [274, 345, 92, 32], 12., ON_ACC);
    b.rect([388, 144, 340, 117], 10, CARD);
    ink.text("CPU", 404, 177, 18., WHITE);
    ink.fit(value(0), 404, 236, 36., WHITE, 110);
    for j in 0..19 {
        b.rect(
            [538 + 9 * j, 206, 6, 28],
            2,
            if j < 11 { ACC } else { 0x35404e },
        );
    }
    for (j, (label, index)) in [("RAM", 7), ("VRAM", 8)].into_iter().enumerate() {
        let x = 388 + 176 * j as i32;
        b.rect([x, 273, 164, 118], 10, CARD);
        ink.text(label, x + 16, 306, 17., WHITE);
        ink.fit(value(index), x + 16, 343, 19., WHITE, 136);
        b.meter(x + 16, 359, 132, if j == 0 { 0.64 } else { 0.6 }, ACC);
    }

    b.rect([248, 421, 496, 96], 13, CARD);
    ink.fit("Khôi phục giao diện", 268, 459, 19., WHITE, 300);
    ink.fit(
        "Nền, màu, phông chữ và độ trong suốt",
        268,
        487,
        15.,
        MUTED,
        306,
    );
    let reset = [586, 449, 142, 40];
    b.button(reset, DEFAULT, BTN);
    ink.center("Về mặc định", reset, 16., WHITE);
    ink.text("Tùy chọn được lưu tự động", 250, 550, 15., MUTED);

    b.rect([760, 128, 376, 100], 13, CARD);
    ink.fit("Chế độ màu", 780, 159, 19., WHITE, 330);
    segmented(
        b,
        ink,
        [776, 172, 344, 42],
        &["Sáng", "Tối", "Theo Windows"],
        theme.mode,
        MODE,
    );

    b.rect([760, 240, 376, 108], 13, CARD);
    ink.fit("Màu chủ đề", 780, 273, 19., WHITE, 190);
    ink.text(ACCENT_NAMES[theme.accent], -1116, 273, 16., MUTED);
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
    ink.fit("Phông chữ", 780, 391, 19., WHITE, 330);
    segmented(
        b,
        ink,
        [776, 404, 344, 42],
        &["Segoe UI", "Arial", "Georgia"],
        theme.font,
        FONT,
    );

    b.rect([760, 472, 376, 158], 13, CARD);
    let dim = if b.light {
        "Độ sáng nền"
    } else {
        "Độ tối nền"
    };
    slider(b, ink, dim, 505, theme.dim, DIM);
    slider(b, ink, "Độ đậm thẻ", 580, theme.glass, GLASS);
}

#[cfg(test)]
mod tests {
    use super::*;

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
