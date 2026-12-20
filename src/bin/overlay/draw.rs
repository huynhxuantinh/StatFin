use ab_glyph::{Font, FontVec, ScaleFont, point};
use hardware_monitor::{MemorySample, Snapshot};
use std::{io, path::PathBuf};

pub const WIDTH: i32 = 335;
pub const HEIGHT: i32 = 224;
const LABELS: [&str; 8] = ["CPU", "GPU", "RAM", "VRAM", "BAT", "RPM", "SSD", "NET"];
pub const COLORS: [u32; 8] = [
    0x70ddff, 0x75f2ad, 0xffd17d, 0xd4b2ff, 0x66ebc0, 0xffaa85, 0x8bbaff, 0xff97c8,
];

pub const ITEMS: [&str; 16] = [
    "CPU · Mức sử dụng (%)",
    "CPU · Nhiệt độ (°C)",
    "CPU · Xung nhịp (GHz)",
    "CPU · Công suất (W)",
    "GPU · Mức sử dụng (%)",
    "GPU · Nhiệt độ (°C)",
    "GPU · Công suất (W)",
    "RAM · Đang dùng / Tổng",
    "VRAM · Đang dùng / Tổng",
    "Pin · Sạc / xả (W)",
    "Quạt CPU (RPM)",
    "Quạt GPU (RPM)",
    "SSD · Đọc",
    "SSD · Ghi",
    "Mạng · Tải xuống",
    "Mạng · Tải lên",
];
pub const ITEMS_EN: [&str; ITEMS.len()] = [
    "CPU · Usage (%)",
    "CPU · Temperature (°C)",
    "CPU · Clock speed (GHz)",
    "CPU · Power (W)",
    "GPU · Usage (%)",
    "GPU · Temperature (°C)",
    "GPU · Power (W)",
    "RAM · Used / Total",
    "VRAM · Used / Total",
    "Battery · Charge / discharge (W)",
    "CPU fan (RPM)",
    "GPU fan (RPM)",
    "SSD · Read",
    "SSD · Write",
    "Network · Download",
    "Network · Upload",
];
pub const ALL: u16 = ((1u32 << ITEMS.len()) - 1) as u16;
const GROUPS: [std::ops::Range<usize>; 8] = [0..4, 4..7, 7..8, 8..9, 9..10, 10..12, 12..14, 14..16];
const SPANS: [i32; ITEMS.len()] = [
    48, 60, 79, 71, 48, 60, 71, 140, 140, 124, 117, 117, 129, 129, 129, 129,
];

/// Placeholder that panel drawing code swaps for the selected accent color.
/// It must differ from every real color, or that color would change with the accent.
pub(crate) const ACCENT_TOKEN: u32 = 0x01fe02;
/// Text and icons on an accent fill. Every accent is light, so this stays dark.
pub(crate) const ON_ACCENT: u32 = 0x0b1a18;

/// Darkens a color until its luma is at most `max`, for contrast on light surfaces.
pub(crate) fn darken_to(color: u32, max: f32) -> u32 {
    let [b, g, r, _] = color.to_le_bytes();
    let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    if luma <= max {
        return color;
    }
    let channel = |v: u8| (v as f32 * max / luma).round() as u32;
    channel(r) << 16 | channel(g) << 8 | channel(b)
}

fn memory(sample: Option<&MemorySample>) -> String {
    let Some(sample) = sample else {
        return "-- / -- GB".into();
    };
    let (used, total) = sample.gib_strings();
    format!("{used} / {total} GB")
}

fn rate(value: Option<f64>) -> String {
    let Some(mut n) = value.filter(|n| n.is_finite() && *n >= 0.) else {
        return "--".into();
    };
    for unit in ["B/s", "KB/s", "MB/s", "GB/s", "TB/s"] {
        if n < 999.5 || unit == "TB/s" {
            return if unit == "B/s" || n >= 100. {
                format!("{n:.0} {unit}")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1000.;
    }
    unreachable!()
}

pub(crate) fn values(s: &Snapshot) -> [String; ITEMS.len()] {
    values_for(s, &s.gpu)
}
pub(crate) fn values_for(s: &Snapshot, gpu: &hardware_monitor::GpuSample) -> [String; ITEMS.len()] {
    [
        s.cpu
            .usage_percent
            .map_or_else(|| "--%".into(), |p| format!("{p:.0}%")),
        s.cpu
            .temperature_c
            .map_or_else(|| "--°C".into(), |t| format!("{t:.0}°C")),
        s.cpu
            .ghz
            .map_or_else(|| "-- GHz".into(), |f| format!("{f:.2} GHz")),
        s.cpu
            .power_w
            .map_or_else(|| "-- W".into(), |w| format!("{w:.1} W")),
        gpu.usage_percent
            .map_or_else(|| "--%".into(), |p| format!("{p}%")),
        gpu.temperature_c
            .map_or_else(|| "--°C".into(), |t| format!("{t}°C")),
        gpu.power_w
            .map_or_else(|| "-- W".into(), |w| format!("{w:.1} W")),
        memory(s.ram.as_ref()),
        memory(gpu.vram.as_ref()),
        match s.laptop.battery_w {
            Some(w) if w.abs() < 0.05 => "0 W".into(),
            Some(w) => format!("{w:+.1} W"),
            None => "-- W".into(),
        },
        s.laptop
            .cpu_rpm
            .map_or_else(|| "-- RPM".into(), |rpm| format!("{rpm} RPM")),
        s.laptop
            .gpu_rpm
            .map_or_else(|| "-- RPM".into(), |rpm| format!("{rpm} RPM")),
        rate(s.throughput.disk_read),
        rate(s.throughput.disk_write),
        rate(s.throughput.download),
        rate(s.throughput.upload),
    ]
}

pub(crate) fn layout(mask: u16) -> ([i32; 8], i32, i32) {
    let widths = GROUPS.map(|range| {
        range
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| SPANS[i])
            .sum::<i32>()
    });
    let width = 77 + widths.iter().max().copied().unwrap_or(0);
    let height = 16 + 26 * widths.iter().filter(|&&w| w > 0).count() as i32;
    (widths, width, height)
}

#[derive(Clone)]
pub struct Frame {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

pub fn load_font() -> io::Result<FontVec> {
    let dir = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("Fonts");
    for name in ["segoeuisb.ttf", "segoeuib.ttf", "arialbd.ttf"] {
        if let Some(font) = load_named_font_from(&dir, name) {
            return Ok(font);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        super::window::tr("Không tìm thấy phông chữ Windows", "Windows font not found"),
    ))
}

pub(crate) const FONT_NAMES: [&str; 3] = ["Be Vietnam Pro", "Manrope", "Nunito"];

fn panel_font(index: usize) -> Option<&'static FontVec> {
    use std::sync::OnceLock;
    const FILES: [&[u8]; 3] = [
        include_bytes!("../../../packaging/fonts/bevietnampro.ttf"),
        include_bytes!("../../../packaging/fonts/manrope.ttf"),
        include_bytes!("../../../packaging/fonts/nunito.ttf"),
    ];
    static CACHE: [OnceLock<Option<FontVec>>; 3] = [const { OnceLock::new() }; 3];
    CACHE
        .get(index)?
        .get_or_init(|| FontVec::try_from_vec(FILES[index].to_vec()).ok())
        .as_ref()
}

fn load_named_font_from(dir: &std::path::Path, name: &str) -> Option<FontVec> {
    let bytes = std::fs::read(dir.join(name)).ok()?;
    FontVec::try_from_vec(bytes).ok()
}

// Premultiplied BGRA for UpdateLayeredWindow, in native little-endian order.
pub(crate) fn blend(dst: &mut u32, color: u32, alpha: u32) {
    let keep = 255 - alpha;
    let mix = |shift: u32| {
        (((color >> shift) & 255) * alpha + ((*dst >> shift) & 255) * keep + 127) / 255
    };
    let a = alpha + ((*dst >> 24) * keep + 127) / 255;
    *dst = (a << 24) | (mix(16) << 16) | (mix(8) << 8) | mix(0);
}

pub(crate) struct Canvas<'a> {
    pub offset: i32,
    pub top: i32,
    font: &'a FontVec,
    light: bool,
    accent: u32,
    scale: f32,
    width: i32,
    height: i32,
    ink: Vec<u32>,
}

impl Canvas<'_> {
    pub(crate) fn themed(
        font: &FontVec,
        scale: f32,
        width: i32,
        height: i32,
        light: bool,
        accent: u32,
        index: usize,
    ) -> Canvas<'_> {
        Canvas {
            offset: 0,
            top: 0,
            font: panel_font(index).unwrap_or(font),
            light,
            accent,
            scale,
            width,
            height,
            ink: vec![0; (width * height) as usize],
        }
    }

    pub(crate) fn clear_rect(&mut self, [x, y, w, h]: [i32; 4]) {
        let px = |n: i32| (n as f32 * self.scale).round() as usize;
        for row in self
            .ink
            .chunks_exact_mut(self.width as usize)
            .take(px(y + h))
            .skip(px(y))
        {
            row[px(x)..px(x + w).min(self.width as usize)].fill(0);
        }
    }

    pub(crate) fn into_opaque(self, mut pixels: Vec<u32>) -> Frame {
        for (dst, ink) in pixels.iter_mut().zip(self.ink) {
            if ink >> 24 != 0 {
                blend(dst, ink, ink >> 24);
            }
        }
        Frame {
            width: self.width,
            height: self.height,
            pixels,
        }
    }
    /// Width of `text` in logical (unscaled) pixels.
    pub(crate) fn measure(&self, text: &str, size: f32) -> f32 {
        let font = self.font;
        let scaled = font.as_scaled(size);
        text.chars()
            .map(|ch| scaled.h_advance(scaled.glyph_id(ch)))
            .sum()
    }

    fn size_within(&self, text: &str, size: f32, max: i32) -> f32 {
        let width = self.measure(text, size);
        if width > max as f32 {
            size * max as f32 / width
        } else {
            size
        }
    }

    /// Like `text`, but shrinks the text when it would be wider than `max`.
    pub(crate) fn fit(
        &mut self,
        text: &str,
        anchor: i32,
        baseline: i32,
        size: f32,
        color: u32,
        max: i32,
    ) {
        let size = self.size_within(text, size, max);
        self.text(text, anchor, baseline, size, color);
    }

    /// Centers text inside logical bounds, shrinking it to keep side padding.
    pub(crate) fn center(&mut self, text: &str, bounds: [i32; 4], size: f32, color: u32) {
        let [x, y, w, h] = bounds;
        let size = self.size_within(text, size, w - 12);
        let left = x as f32 + (w as f32 - self.measure(text, size)) / 2.;
        let baseline = y as f32 + h as f32 / 2. + size * 0.28;
        self.text_at(text, left, baseline, size, color);
    }

    // A negative anchor right-aligns a value so changing digits do not shift columns.
    pub(crate) fn text(&mut self, text: &str, anchor: i32, baseline: i32, size: f32, color: u32) {
        let mut left = anchor.unsigned_abs() as f32;
        if anchor < 0 {
            left -= self.measure(text, size);
        }
        self.text_at(text, left, baseline as f32, size, color);
    }

    fn text_at(&mut self, text: &str, left: f32, baseline: f32, size: f32, color: u32) {
        let font = self.font;
        let color = match color {
            ACCENT_TOKEN if self.light => darken_to(self.accent, 100.),
            ACCENT_TOKEN => self.accent,
            0xf1f5fb | 0xf7faff | 0xc0cbda | 0x929cac | 0x96a3b7 if self.light => 0x000000,
            c if self.light && COLORS.contains(&c) => darken_to(c, 100.),
            c => c,
        };
        let scaled = font.as_scaled(size * self.scale);
        let mut x = (left + self.offset as f32) * self.scale;
        let y = ((baseline + self.top as f32) * self.scale).round();
        for ch in text.chars() {
            let mut glyph = scaled.scaled_glyph(ch);
            glyph.position = point(x, y);
            x += scaled.h_advance(glyph.id);
            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|dx, dy, coverage| {
                let px = bounds.min.x as i32 + dx as i32;
                let py = bounds.min.y as i32 + dy as i32;
                if (0..self.width).contains(&px) && (0..self.height).contains(&py) {
                    // Glyph bounding boxes overlap. Keep the stronger coverage so one
                    // glyph's empty pixels do not erase the edge of its neighbor.
                    let dst = &mut self.ink[(py * self.width + px) as usize];
                    let alpha = (coverage * 255.0).round() as u32;
                    if alpha > *dst >> 24 {
                        *dst = alpha << 24 | color;
                    }
                }
            });
        }
    }

    fn finish(self, locked: bool) -> Frame {
        let mut pixels = vec![0; self.ink.len()];
        let radius = (self.scale * 1.2).round().max(1.0) as i32;
        let corner = 12.0 * self.scale;
        let w = self.width;
        let h = self.height;
        if !locked {
            // A translucent hit area makes the gaps between glyphs draggable.
            for y in 0..h {
                for x in 0..w {
                    let dx = (corner - x.min(w - 1 - x) as f32).max(0.0);
                    let dy = (corner - y.min(h - 1 - y) as f32).max(0.0);
                    let a = (corner + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                    blend(
                        &mut pixels[(y * w + x) as usize],
                        0x0a111d,
                        (a * 166.0) as u32,
                    );
                }
            }
        }
        // Outline text only. In click-through mode the rest is fully transparent.
        let mut shade = vec![0u8; pixels.len()];
        for (index, &ink) in self.ink.iter().enumerate() {
            let a = (ink >> 24) as u8;
            if a == 0 {
                continue;
            }
            let x = index as i32 % w;
            let y = index as i32 / w;
            for sy in (y - radius).max(0)..=(y + radius + 1).min(h - 1) {
                for sx in (x - radius).max(0)..=(x + radius).min(w - 1) {
                    let entry = &mut shade[(sy * w + sx) as usize];
                    *entry = (*entry).max(a);
                }
            }
        }
        for ((dst, ink), shadow) in pixels.iter_mut().zip(self.ink).zip(shade) {
            if shadow > 0 {
                blend(
                    dst,
                    0x030711,
                    u32::from(shadow) * (if locked { 205 } else { 93 }) / 255,
                );
            }
            if ink >> 24 != 0 {
                blend(dst, ink, ink >> 24);
            }
        }
        Frame {
            width: w,
            height: h,
            pixels,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Selection {
    pub enabled: u16,
    pub available: u16,
}

impl Selection {
    pub fn new(saved: u16, available: u16) -> Self {
        let enabled = saved & available;
        Self {
            enabled: if enabled == 0 {
                hardware_monitor::fields::RAM
            } else {
                enabled
            },
            available,
        }
    }
    pub fn single_fan(self) -> bool {
        (self.available & hardware_monitor::fields::FANS).count_ones() == 1
    }
}

pub(crate) fn dimensions(mask: u16, sample: Option<&Snapshot>) -> (i32, i32) {
    let (_, w, mut h) = layout(mask);
    if let Some(s) = sample.filter(|s| s.view.both()) {
        for group in [1, 3] {
            if s.view
                .masks
                .iter()
                .all(|m| GROUPS[group].clone().any(|i| mask & m & (1 << i) != 0))
            {
                h += 26;
            }
        }
    }
    (w, h)
}

pub fn render(
    font: &FontVec,
    sample: Option<&Snapshot>,
    dpi: u32,
    locked: bool,
    selection: Selection,
    zoom: u32,
) -> Frame {
    let mask = selection.enabled;
    let scale = dpi.clamp(96, 480) as f32 / 96.0 * (zoom as f32 / 100.0);
    let (logical_width, logical_height) = dimensions(mask, sample);
    let width = (logical_width as f32 * scale).round() as i32;
    let height = (logical_height as f32 * scale).round() as i32;
    let mut canvas = Canvas {
        offset: 0,
        top: 0,
        font,
        light: false,
        accent: 0x65ebc0,
        scale,
        width,
        height,
        ink: vec![0; (width * height) as usize],
    };
    let cells = sample.map(values);
    let dual = sample.filter(|s| s.view.both());
    let second = dual.map(|s| values_for(s, &s.second));
    let mut y = 27;
    for (row, group) in GROUPS.into_iter().enumerate() {
        let pair = dual.filter(|_| matches!(row, 1 | 3));
        for card in 0..if pair.is_some() { 2 } else { 1 } {
            let mask = mask & pair.map_or(ALL, |s| s.view.masks[card]);
            if !group.clone().any(|i| mask & (1 << i) != 0) {
                continue;
            }
            let label = match (pair.is_some(), row, card) {
                (true, 1, 0) => "GPU1",
                (true, 1, 1) => "GPU2",
                (true, 3, 0) => "VRAM1",
                (true, 3, 1) => "VRAM2",
                _ => LABELS[row],
            };
            canvas.fit(
                label,
                15,
                y,
                19.,
                if card == 1 { COLORS[6] } else { COLORS[row] },
                if row == 3 { 60 } else { 46 },
            );
            let cells = if card == 1 { &second } else { &cells };
            if let Some(cells) = cells {
                let mut x = 62;
                for i in group.clone().filter(|i| mask & (1 << i) != 0) {
                    x += SPANS[i];
                    if i >= 12 {
                        let prefix = ["R", "W", "↓", "↑"][i - 12];
                        canvas.fit(
                            &format!("{prefix}  {}", cells[i]),
                            x - SPANS[i] + 8,
                            y,
                            20.,
                            0xf7faff,
                            SPANS[i] - 10,
                        );
                        continue;
                    }
                    if row == 5 {
                        if selection.single_fan() {
                            canvas.fit(&cells[i], 78, y, 21., 0xf7faff, SPANS[i] - 12);
                            continue;
                        }
                        let label = if i == 10 { "CPU" } else { "GPU" };
                        let rpm = cells[i].trim_end_matches(" RPM");
                        canvas.text(
                            &format!("{label}  {rpm}"),
                            x - SPANS[i] + 16,
                            y,
                            21.0,
                            0xf7faff,
                        );
                        continue;
                    }
                    let anchor = if row >= 2 { 78 } else { -x };
                    canvas.text(&cells[i], anchor, y, 21.0, 0xf7faff);
                }
            } else {
                canvas.text("…", -110, y, 21.0, 0xf7faff);
            }
            y += 26;
        }
    }
    canvas.finish(locked)
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_fonts_cover_vietnamese_ui() {
        for (index, name) in FONT_NAMES.iter().enumerate() {
            let font = panel_font(index).unwrap();
            for ch in "Độ đậm của thẻ • Nhiệt độ − 65°C …"
                .chars()
                .chain('ạ'..='ỹ')
            {
                assert_ne!(font.glyph_id(ch).0, 0, "{name}: {ch}");
            }
        }
    }

    use super::*;
    use hardware_monitor::{CpuSample, GpuSample};

    fn snapshot() -> Snapshot {
        Snapshot {
            view: Default::default(),
            second: Default::default(),
            throughput: hardware_monitor::Throughput {
                disk_read: Some(1_500_000.),
                disk_write: Some(0.),
                download: Some(52300.),
                upload: None,
            },
            laptop: hardware_monitor::LaptopSample {
                battery_w: Some(45.0),
                cpu_rpm: Some(3200),
                gpu_rpm: Some(2900),
            },
            cpu: CpuSample {
                usage_percent: Some(14.0),
                temperature_c: Some(74.6),
                ghz: Some(3.79),
                power_w: Some(24.1),
            },
            gpu: GpuSample {
                usage_percent: Some(0),
                temperature_c: Some(50),
                power_w: Some(9.2),
                vram: Some(MemorySample {
                    used: 630 << 20,
                    total: 4 << 30,
                }),
            },
            ram: Some(MemorySample {
                used: 8909 << 20,
                total: 16 << 30,
            }),
        }
    }

    #[test]
    fn hardware_limits_visibility_without_changing_preferences() {
        use hardware_monitor::fields::*;
        let saved = CPU_FAN | GPU_FAN | VRAM;
        let one = Selection::new(saved, ALL & !GPU & !CPU_FAN);
        assert_eq!(one.enabled, GPU_FAN);
        assert!(one.single_fan());
        let none = Selection::new(saved, ALL & !GPU & !FANS);
        assert_eq!(none.enabled, RAM);
        assert!(!none.single_fan());
        let both = Selection::new(saved, ALL);
        assert_eq!(both.enabled, saved);
        assert!(!both.single_fan());
    }

    #[test]
    fn dual_rows_only_render_supported_fields() {
        use hardware_monitor::{GpuMode, fields::*};
        let mut s = snapshot();
        s.view.masks = [GPU, GPU_USAGE | VRAM];
        s.view.select(GpuMode::Both);
        assert_eq!(dimensions(ALL, Some(&s)).1, HEIGHT + 52);
        assert_eq!(dimensions(GPU_TEMP, Some(&s)).1, 42);
        assert_eq!(dimensions(GPU_USAGE, Some(&s)).1, 68);
        s.view.select(GpuMode::Second);
        assert_eq!(s.view.active(), GPU_USAGE | VRAM);
        assert_eq!(dimensions(GPU_USAGE, Some(&s)).1, 42);
        s.view.masks[1] = 0;
        s.view.select(GpuMode::Both);
        assert_eq!(s.view.mode, GpuMode::Auto);
    }
    #[test]
    fn renders_all_rows() {
        assert_eq!(
            values(&snapshot()),
            [
                "14%",
                "75°C",
                "3.79 GHz",
                "24.1 W",
                "0%",
                "50°C",
                "9.2 W",
                "8.7 / 16 GB",
                "0.6 / 4 GB",
                "+45.0 W",
                "3200 RPM",
                "2900 RPM",
                "1.5 MB/s",
                "0 B/s",
                "52.3 KB/s",
                "--"
            ]
        );
    }

    #[test]
    fn unavailable_values_stay_in_their_columns() {
        let mut s = snapshot();
        s.cpu.power_w = None;
        s.gpu = GpuSample::default();
        let fields = values(&s);
        assert_eq!(fields[3], "-- W");
        assert_eq!(fields[1], "75°C");
        assert_eq!(fields[8], "-- / -- GB");
    }

    #[test]
    fn compact_rows_match_selected_metrics() {
        assert_eq!(layout(1 << 3), ([71, 0, 0, 0, 0, 0, 0, 0], 148, 42));
        assert_eq!(
            layout((1 << 1) | (1 << 6) | (1 << 8)),
            ([60, 71, 0, 140, 0, 0, 0, 0], 217, 94)
        );
        assert_eq!(layout(ALL).1, WIDTH);
        assert_eq!(layout(ALL).2, HEIGHT);
    }

    #[test]
    fn zoom_scales_both_dimensions_and_respects_dpi() {
        let font = load_font().unwrap();
        for (dpi, zoom, w, h) in [
            (96, 50, 168, 112),
            (96, 125, 419, 280),
            (96, 200, 670, 448),
            (192, 50, 335, 224),
        ] {
            let frame = render(
                &font,
                Some(&snapshot()),
                dpi,
                true,
                Selection::new(ALL, ALL),
                zoom,
            );
            assert_eq!((frame.width, frame.height), (w, h));
        }
    }

    #[test]
    fn transparent_background_in_locked_mode_across_dpi_settings() {
        let font = load_font().expect("Windows font");
        for dpi in [96, 120, 144, 192] {
            let locked = render(
                &font,
                Some(&snapshot()),
                dpi,
                true,
                Selection::new(ALL, ALL),
                100,
            );
            let edit = render(
                &font,
                Some(&snapshot()),
                dpi,
                false,
                Selection::new(ALL, ALL),
                100,
            );
            let (w, h) = (locked.width as usize, locked.height as usize);
            assert_eq!(w, (WIDTH as usize * dpi as usize + 48) / 96);
            assert_eq!(h, HEIGHT as usize * dpi as usize / 96);
            assert_eq!(locked.pixels.len(), w * h);
            let blank = (h - 5) * w + w / 2;
            assert_eq!(locked.pixels[blank], 0);
            assert!((1..255).contains(&(edit.pixels[blank] >> 24)));
            assert_eq!(edit.pixels[0], 0);
            for i in 0..6 {
                let row = &locked.pixels[w * (i * h / 6)..w * ((i + 1) * h / 6)];
                assert!(row.iter().any(|px| px >> 24 > 230));
            }
            for px in locked.pixels.iter().chain(&edit.pixels) {
                let [b, g, r, a] = px.to_le_bytes();
                assert!(b <= a && g <= a && r <= a);
            }
        }
    }
}
