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
const MUTED: u32 = 0xc0cbda;
const GREEN: u32 = 0x65ebc0;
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
                if let Some(i) = index {
                    let action = STATE.with_borrow_mut(|s| {
                        s.focus = if msg == WM_LBUTTONUP { None } else { Some(i) };
                        s.buttons[i].action
                    });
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
        for (key, value) in [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, 1u32),
            (DWMWA_CAPTION_COLOR, 0x00171310u32),
        ] {
            DwmSetWindowAttribute(hwnd, key as u32, (&raw const value).cast(), 4);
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

impl Board {
    fn rect(&mut self, bounds: [i32; 4], radius: i32, color: u32) {
        let [x, y, w, h] = bounds;
        let round = |v: i32| (v as f32 * self.scale).round() as i32;
        let (x0, x1, y0, y1) = (round(x), round(x + w), round(y), round(y + h));
        let r = round(radius).min((x1 - x0) / 2).min((y1 - y0) / 2);
        let opacity = match color {
            CARD => self.opacity,
            0x09111e => 205,
            0x091320 => 155,
            0x1b3844 => 215,
            0x314050 => 212,
            0x111e2d => 132,
            _ => 255,
        };
        let color = if color == GREEN { self.accent } else { color };
        let color = if self.light {
            match color {
                0x09111e => 0xe8edf3,
                0x1b3844 => 0xe1e9f2,
                0x111e2d => 0xe9edf2,
                0x121b29 => 0xf4f6fa,
                0x253446 => 0xdce3eb,
                0x344050 | 0x343e4c => 0xcbd4df,
                0x0a1017 => 0xf8fafc,
                0x091320 => 0xecf1f6,
                0x35404e => 0xd0d8e1,
                _ => color,
            }
        } else {
            color
        };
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

    fn button(&mut self, bounds: [i32; 4], action: usize, color: u32) {
        let [x, y, w, h] = bounds;
        let index = Some(self.buttons.len());
        if self.focus == index {
            self.rect([x - 2, y - 2, w + 4, h + 4], 10, WHITE);
        }
        let fill = if self.hover == index {
            if color == GREEN { 0x96ffdf } else { 0x314050 }
        } else {
            color
        };
        self.rect(bounds, 8, fill);
        self.buttons.push(Button { x, y, w, h, action });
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
            let round = |v: i32| (v as f32 * self.scale).round() as i32;
            let (left, top, ww, hh) = (round(x), round(y), round(w), round(h));
            let radius = (round(7)).min(ww / 2).min(hh / 2);
            for dy in 0..hh {
                let edge = dy.min(hh - 1 - dy);
                let inset = if edge < radius { radius - edge } else { 0 };
                for dx in inset..ww - inset {
                    let sx = (dx as i64 * frame.width as i64 / ww as i64) as usize;
                    let sy = (dy as i64 * frame.height as i64 / hh as i64) as usize;
                    let pixel = frame.pixels[sy * frame.width as usize + sx];
                    if pixel >> 24 > 0 {
                        let at = ((top + dy) * self.width + left + dx) as usize;
                        draw::blend(&mut self.pixels[at], pixel & 0xffffff, pixel >> 24);
                    }
                }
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
    let (pixels, style, missing) = STATE.with_borrow_mut(|s| {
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
        (s.background.as_ref().unwrap().2.clone(), s.style, s.missing)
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
    ink.text("Performance at a glance", 26, 94, 18., MUTED);
    for (j, (action, label)) in [(DASH, "Tổng quan"), (STYLE, "Giao diện")]
        .into_iter()
        .enumerate()
    {
        let y = 148 + 58 * j as i32;
        let active = style == (j == 1);
        let c = if active { GREEN } else { WHITE };
        b.button(
            [15, y, 184, 47],
            action,
            if active { 0x1b3844 } else { 0x111e2d },
        );
        if active {
            b.rect([15, y + 11, 3, 25], 1, GREEN);
        }
        if j == 0 {
            for n in 0..4 {
                b.rect([34 + n % 2 * 10, y + 15 + n / 2 * 10, 8, 8], 2, c);
            }
        } else {
            for n in 0..3 {
                b.rect([33, y + 16 + n * 7, 20, 2], 1, c);
                b.rect([36 + (n % 2) * 9, y + 14 + n * 7, 5, 6], 2, c);
            }
        }
        ink.text(label, 68, y + 30, 21., c);
    }
    b.rect(
        [26, 498, 9, 9],
        5,
        if sample.is_some() { GREEN } else { MUTED },
    );
    ink.text(
        if sample.is_some() {
            "Cập nhật mỗi giây"
        } else {
            "Đang kết nối…"
        },
        45,
        507,
        17.,
        MUTED,
    );
    b.button([20, 530, 174, 44], MINIMIZE, GREEN);
    ink.text("Ẩn xuống khay", 54, 558, 20., 0x092c25);
    b.button([20, 586, 174, 40], QUIT, 0x111e2d);
    ink.text("Thoát StatFin", 58, 612, 18., WHITE);
    if style {
        appearance(&mut b, &mut ink, &theme, missing);
    } else {
        ink.text("Thông số máy", 248, 73, 36., WHITE);
        ink.text(
            "Chọn chỉ số để hiển thị trên bảng nổi",
            249,
            101,
            18.,
            WHITE,
        );
        b.button([680, 58, 110, 36], SHOW_ALL, BTN);
        ink.text("Hiện tất cả", 698, 81, 17., WHITE);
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
                ink.text(
                    labels[i],
                    x + 30,
                    y + 68,
                    16.,
                    if active { MUTED } else { 0x929cac },
                );
                ink.text(
                    val(i),
                    x + 10,
                    y + 99,
                    24.,
                    if active { WHITE } else { 0x96a3b7 },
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
            ink.text(
                labels[i],
                x + 40,
                429,
                19.,
                if active { color } else { MUTED },
            );
            ink.text(val(i), x + 17, 462, 25., if active { WHITE } else { MUTED });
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
            ink.text(label, x + 36, 538, 18., if active { color } else { MUTED });
            ink.text(val(i), x + 14, 571, 23., if active { WHITE } else { MUTED });
        }
        ink.text("Bảng nổi", 840, 75, 27., WHITE);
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
        ink.text("Kích thước", 840, 362, 19., WHITE);
        for (x, label, action) in [(974, "−", ZOOM_OUT), (1094, "+", ZOOM_IN)] {
            b.button([x, 339, 34, 34], action, BTN);
            ink.text(label, x + 9, 363, 24., WHITE);
        }
        ink.text(&format!("{zoom}%"), -1074, 363, 21., GREEN);
        b.button([840, 382, 288, 31], FIRST_ZOOM + 4, RAIL);
        ink.text("Đặt lại về 100%", 844, 402, 17., GREEN);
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
            ink.text(title, 842, y + 24, 18., WHITE);
            ink.text(
                if available {
                    shortcut
                } else {
                    "Phím đã bận"
                },
                -1068,
                y + 24,
                16.,
                MUTED,
            );
            b.rect([1086, y + 8, 42, 22], 11, if on { GREEN } else { 0x485568 });
            b.rect(
                [if on { 1109 } else { 1089 }, y + 11, 16, 16],
                8,
                if on { 0x12372e } else { WHITE },
            );
        }
        b.button([840, 552, 288, 36], RESET, BTN);
        ink.text("Đặt lại vị trí bảng nổi", 911, 575, 18., WHITE);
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

fn appearance(b: &mut Board, ink: &mut draw::Canvas<'_>, theme: &Theme, missing: bool) {
    let filter = STATE.with_borrow(|s| s.gallery_filter);
    let tab = STATE.with_borrow(|s| s.settings_tab);
    for (i, label) in ["Hình nền", "Giao diện"].into_iter().enumerate() {
        let x = 248 + i as i32 * 126;
        b.button(
            [x, 112, 116, 34],
            SUBTAB + i,
            if tab == i { GREEN } else { BTN },
        );
        ink.text(
            label,
            x + 14,
            135,
            17.,
            if tab == i { GREEN } else { WHITE },
        );
    }
    if tab == 1 {
        appearance_settings(b, ink, theme);
        return;
    }
    ink.text("Thư viện hình nền", 248, 67, 36., WHITE);
    ink.text("Chọn hình nền cho giao diện StatFin", 249, 96, 18., MUTED);
    b.button([960, 52, 176, 42], PICK, GREEN);
    ink.text("＋  Nhập ảnh", 986, 79, 20., 0x092c25);
    for (i, label) in ["Tất cả", "Anime & art", "Phong cảnh", "ATK Gear"]
        .into_iter()
        .enumerate()
    {
        let x = 248 + i as i32 * 112;
        b.button(
            [x, 128, 104, 34],
            FILTER + i,
            if filter == i { GREEN } else { BTN },
        );
        ink.text(
            label,
            x + 12,
            151,
            16.,
            if filter == i { 0x092c25 } else { WHITE },
        );
    }
    ink.text("10 hình nền", -1136, 151, 16., MUTED);
    for i in 0..WALLPAPER_COUNT {
        if filter != 0 && WALLPAPER_GROUPS[i] != filter {
            continue;
        }
        let visible_before = (0..i)
            .filter(|j| filter == 0 || WALLPAPER_GROUPS[*j] == filter)
            .count();
        let x = 248 + (visible_before % 4) as i32 * 222;
        let y = 177 + (visible_before / 4) as i32 * 142;
        let selected = theme.wallpaper == Some(i);
        b.button(
            [x, y, 210, 132],
            WALLPAPER + i,
            if selected { 0x1b3844 } else { CARD },
        );
        b.wallpaper_thumb(i, x + 4, y + 4, 202, 91);
        if selected {
            b.rect([x + 179, y + 11, 19, 19], 9, GREEN);
            ink.text("✓", x + 184, y + 26, 14., 0x092c25);
        }
        ink.text(
            WALLPAPER_NAMES[i],
            x + 9,
            y + 117,
            16.,
            if selected { GREEN } else { WHITE },
        );
    }
    let status = if missing {
        "Ảnh riêng không tìm thấy · Hãy nhập lại"
    } else if let Some(i) = theme.wallpaper {
        WALLPAPER_NAMES[i]
    } else if theme.photo.is_some() {
        "Ảnh riêng đang được dùng"
    } else {
        "Chọn ảnh để đặt làm nền"
    };
    ink.text(status, 248, 619, 16., MUTED);
}

fn appearance_settings(b: &mut Board, ink: &mut draw::Canvas<'_>, theme: &Theme) {
    ink.text("HUB appearance", 248, 65, 36., WHITE);
    ink.text(
        "Màu sắc, nền và phông chữ theo phong cách của bạn",
        249,
        94,
        18.,
        MUTED,
    );
    // A live preview, matching the split preview and controls in ATK HUB.
    b.rect(
        [248, 128, 526, 478],
        14,
        if b.light { 0xe6eaf0 } else { 0x302b31 },
    );
    b.rect(
        [278, 146, 466, 300],
        13,
        if b.light { 0xf9fafb } else { 0x63383d },
    );
    b.rect(
        [371, 208, 280, 176],
        12,
        if b.light { 0xffffff } else { 0x1b2029 },
    );
    ink.text(
        "StatFin",
        392,
        242,
        23.,
        if b.light { 0x202733 } else { WHITE },
    );
    b.rect(
        [392, 263, 238, 54],
        8,
        if b.light { 0xe8edf3 } else { 0x252d38 },
    );
    b.rect([392, 263, 8, 54], 4, theme_color(theme));
    ink.text(
        "Performance at a glance",
        414,
        297,
        19.,
        if b.light { 0x202733 } else { WHITE },
    );
    for i in 0..3 {
        b.rect(
            [392 + i * 82, 330, 72, 16],
            4,
            if b.light { 0xe8edf3 } else { 0x303844 },
        );
    }
    ink.text("Xem trước", 278, 474, 17., MUTED);
    ink.text("Theme mode", 800, 153, 22., WHITE);
    for (i, label) in ["Sáng", "Tối", "Theo Windows"].into_iter().enumerate() {
        let x = 800 + i as i32 * 108;
        b.button(
            [x, 169, 102, 38],
            MODE + i,
            if theme.mode == i {
                theme_color(theme)
            } else {
                BTN
            },
        );
        ink.text(
            label,
            x + 11,
            194,
            17.,
            if theme.mode == i && b.light {
                0xf9fafb
            } else {
                WHITE
            },
        );
    }
    b.rect(
        [800, 223, 336, 176],
        12,
        if b.light { 0xe6eaf0 } else { 0x202935 },
    );
    ink.text("Màu chủ đề", 820, 255, 20., WHITE);
    for (i, name) in ACCENT_NAMES.iter().enumerate() {
        let x = 820 + i as i32 * 48;
        let c = ACCENTS[i];
        b.rect(
            [x - 3, 272, 38, 38],
            19,
            if theme.accent == i {
                WHITE
            } else {
                if b.light { 0xd1d8e1 } else { 0x273342 }
            },
        );
        b.rect([x, 275, 32, 32], 16, c);
        b.button([x - 2, 273, 36, 36], ACCENT + i, c);
        if theme.accent == i {
            b.rect([x + 9, 286, 4, 9], 2, 0xffffff);
            b.rect([x + 12, 283, 12, 4], 2, 0xffffff);
        }
        let _ = name;
    }
    b.rect(
        [800, 414, 336, 192],
        12,
        if b.light { 0xe6eaf0 } else { 0x202935 },
    );
    ink.text("Font settings", 820, 448, 22., WHITE);
    for (i, (name, family)) in [
        ("Segoe UI", "Born for gaming"),
        ("Arial", "Clear and simple"),
        ("Georgia", "Classic serif"),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 464 + i as i32 * 42;
        let active = theme.font == i;
        b.button(
            [820, y, 296, 36],
            FONT + i,
            if active {
                theme_color(theme)
            } else {
                if b.light { 0xf6f8fb } else { 0x293342 }
            },
        );
        ink.text(
            name,
            834,
            y + 24,
            18.,
            if active && b.light { 0xffffff } else { WHITE },
        );
        let _ = family;
    }
    ink.text("Tùy chọn được lưu tự động", 278, 578, 17., MUTED);
}
fn theme_color(theme: &Theme) -> u32 {
    ACCENTS[theme.accent]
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
