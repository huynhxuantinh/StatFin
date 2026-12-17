use super::*;
use ab_glyph::FontVec;
use std::cell::RefCell;
use windows_sys::Win32::Graphics::Dwm::*;

const WIDTH: i32 = 836;
const HEIGHT: i32 = 650;
const NAME: *const u16 = w!("RustHardwareMonitor.Main");
const WHITE: u32 = 0xf1f5fb;
const MUTED: u32 = 0xa4b2c6;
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
    frame: Option<Frame>,
    buttons: Vec<Button>,
    focus: Option<usize>,
    hover: Option<usize>,
}
thread_local! {static STATE:RefCell<State>=RefCell::default();}

fn hit(hwnd: HWND, lp: LPARAM) -> Option<usize> {
    let mut r = RECT::default();
    // SAFETY: the caller supplies the live panel handle.
    unsafe {
        GetClientRect(hwnd, &mut r);
    }
    let x = (lp as i16 as i32) * WIDTH / r.right.max(1);
    let y = ((lp >> 16) as i16 as i32) * HEIGHT / r.bottom.max(1);
    STATE.with_borrow(|s| s.buttons.iter().position(|b| b.contains(x, y)))
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: messages are handled on the owning thread. Paint buffers remain
    // borrowed only for the synchronous GDI call.
    unsafe {
        match msg {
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
                    if action == MINIMIZE {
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
        let scale = (dpi as f32 / 96.)
            .min((work.right - work.left - 32).max(320) as f32 / WIDTH as f32)
            .min((work.bottom - work.top - 60).max(300) as f32 / HEIGHT as f32);
        let mut r = RECT {
            left: 0,
            top: 0,
            right: (WIDTH as f32 * scale).round() as i32,
            bottom: (HEIGHT as f32 * scale).round() as i32,
        };
        AdjustWindowRectExForDpi(&mut r, style, 0, WS_EX_APPWINDOW, dpi);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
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

struct Board {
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
        for j in y0..y1 {
            let edge = (j - y0).min(y1 - 1 - j);
            let inset = if edge < r { r } else { 0 };
            let left = (j * self.width + x0) as usize;
            let right = (j * self.width + x1) as usize;
            self.pixels[left + inset as usize..right - inset as usize].fill(0xff000000 | color);
            for k in 0..inset {
                let dx = (r - k) as f32 - 0.5;
                let dy = (r - edge) as f32 - 0.5;
                let coverage = (r as f32 + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
                let alpha = (coverage * 255.).round() as u32;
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

    fn wordmark(&mut self) {
        const LOGO: &[u8; 660 * 192 * 4] = include_bytes!("../../../../packaging/StatFin.bgra");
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
                            sum[c] += LOGO[off + c] as u32;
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
            (9. * self.scale) as i32,
        );
    }

    fn preview(&mut self, frame: &Frame) {
        let x = (668. * self.scale).round() as i32 - frame.width / 2;
        let y = (176. * self.scale).round() as i32 - frame.height / 2;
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
    let scale = (r.right as f32 / WIDTH as f32).min(r.bottom as f32 / HEIGHT as f32);
    let mut ink = draw::Canvas::new(font, scale, r.right, r.bottom);
    let mut b = Board {
        pixels: vec![0xff101317; (r.right * r.bottom) as usize],
        width: r.right,
        scale,
        buttons: vec![],
        focus: STATE.with_borrow(|s| s.focus),
        hover: STATE.with_borrow(|s| s.hover),
    };
    const CARD: u32 = 0x1a2029;
    const SEP: u32 = 0x2b3440;
    const RAIL: u32 = 0x161b22;
    const BTN: u32 = 0x26303c;
    b.rect([500, 0, 336, 576], 0, RAIL);
    b.rect([500, 0, 1, 576], 0, SEP);
    b.wordmark();
    ink.text("Performance at a glance", 27, 74, 19., MUTED);
    b.button([365, 24, 109, 36], SHOW_ALL, BTN);
    ink.text("Hiện tất cả", 383, 47, 17., WHITE);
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
        let y = 92 + row as i32 * 137;
        let accent = draw::COLORS[row];
        b.rect([26, y, 448, 125], 13, CARD);
        b.chip(43, y + 14, row == 1, accent);
        ink.text(if row == 0 { "CPU" } else { "GPU" }, 78, y + 33, 24., WHITE);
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
                [231 + 6 * j, y + 20, 4, 13],
                1,
                if lit { accent } else { 0x35404e },
            );
        }
        let width = 432 / n;
        for col in 0..n {
            let i = (start + col) as usize;
            let x = 34 + col * width;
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
        let x = 26 + j as i32 * 230;
        let active = fields & (1 << i) != 0;
        let color = draw::COLORS[2 + j];
        b.button([x, 366, 218, 100], FIRST_FIELD + i, CARD);
        b.check(x + 17, 384, active, color);
        ink.text(
            labels[i],
            x + 40,
            397,
            19.,
            if active { color } else { MUTED },
        );
        ink.text(val(i), x + 17, 430, 25., if active { WHITE } else { MUTED });
        let mem = sample.and_then(|s| {
            if j == 0 {
                s.ram.as_ref()
            } else {
                s.gpu.vram.as_ref()
            }
        });
        b.meter(
            x + 17,
            445,
            184,
            mem.map_or(0., |m| m.used as f32 / m.total as f32),
            color,
        );
    }
    for (j, label) in ["Pin · Sạc / xả", "Quạt CPU", "Quạt GPU"]
        .into_iter()
        .enumerate()
    {
        let i = 9 + j;
        let x = 26 + j as i32 * 153;
        let active = fields & (1 << i) != 0;
        let color = [draw::COLORS[4], draw::COLORS[0], draw::COLORS[1]][j];
        b.button([x, 478, 142, 78], FIRST_FIELD + i, CARD);
        b.check(x + 14, 493, active, color);
        ink.text(label, x + 36, 506, 18., if active { color } else { MUTED });
        ink.text(val(i), x + 14, 539, 23., if active { WHITE } else { MUTED });
    }
    ink.text("Bảng nổi", 524, 43, 27., WHITE);
    ink.text(
        &format!("{} / {} chỉ số", fields.count_ones(), draw::ITEMS.len()),
        -812,
        41,
        17.,
        MUTED,
    );
    b.rect([524, 62, 288, 228], 12, 0x0b1017);
    for y in (72..286).step_by(12) {
        for x in (536..810).step_by(12) {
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
    ink.text("Kích thước", 524, 330, 19., WHITE);
    for (x, label, action) in [(658, "−", ZOOM_OUT), (778, "+", ZOOM_IN)] {
        b.button([x, 307, 34, 34], action, BTN);
        ink.text(label, x + 9, 331, 24., WHITE);
    }
    ink.text(&format!("{zoom}%"), -758, 331, 21., GREEN);
    b.button([524, 350, 288, 31], FIRST_ZOOM + 4, RAIL);
    ink.text("Đặt lại về 100%", 528, 370, 17., GREEN);
    b.rect([524, 391, 288, 1], 0, SEP);
    for (i, (title, on, action, shortcut, available)) in [
        ("Hiện bảng nổi", visible, HIDE, "Ctrl + Alt + H", keys[1]),
        ("Khóa vị trí", pos.pinned, PIN, "Ctrl + Alt + P", keys[2]),
        ("Bấm xuyên", locked, LOCK, "Ctrl + Alt + L", keys[0]),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 396 + 39 * i as i32;
        b.button([518, y, 300, 37], action, RAIL);
        ink.text(title, 526, y + 24, 18., WHITE);
        ink.text(
            if available {
                shortcut
            } else {
                "Phím đã bận"
            },
            -752,
            y + 24,
            16.,
            MUTED,
        );
        b.rect([770, y + 8, 42, 22], 11, if on { GREEN } else { 0x485568 });
        b.rect(
            [if on { 793 } else { 773 }, y + 11, 16, 16],
            8,
            if on { 0x12372e } else { WHITE },
        );
    }
    b.button([524, 520, 288, 36], RESET, BTN);
    ink.text("Đặt lại vị trí bảng nổi", 595, 543, 18., WHITE);
    b.rect([0, 576, WIDTH, 1], 0, SEP);
    b.rect(
        [28, 609, 9, 9],
        4,
        if sample.is_some() { GREEN } else { MUTED },
    );
    ink.text(
        if sample.is_some() {
            "Cập nhật mỗi giây"
        } else {
            "Đang kết nối…"
        },
        48,
        619,
        17.,
        MUTED,
    );
    b.button([528, 593, 94, 40], QUIT, 0x202731);
    ink.text("Thoát", 554, 619, 19., WHITE);
    b.button([634, 593, 178, 40], MINIMIZE, GREEN);
    ink.text("Ẩn xuống khay", 673, 619, 19., 0x092c25);
    STATE.with_borrow_mut(|s| {
        s.frame = Some(ink.into_opaque(b.pixels));
        s.buttons = b.buttons;
    });
    // SAFETY: null rectangle invalidates the whole client area.
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}
