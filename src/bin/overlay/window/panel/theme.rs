use super::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;

pub(super) const DASH: usize = 401;
pub(super) const STYLE: usize = 402;
pub(super) const PICK: usize = 403;
pub(super) const DEFAULT: usize = 404;
pub(super) const PRESET: usize = 410;
pub(super) const DIM: usize = 420;
pub(super) const GLASS: usize = 430;
pub(super) const WALLPAPER: usize = 440;
pub(super) const FILTER: usize = 460;
pub(super) const SUBTAB: usize = 480;
pub(super) const MODE: usize = 490;
pub(super) const ACCENT: usize = 500;
pub(super) const FONT: usize = 510;
pub(super) const ACCENTS: [u32; 6] = [0x65ebc0, 0x69a8ff, 0xb497ff, 0xff8c74, 0xffc45d, 0xff78bd];
pub(super) const ACCENT_NAMES: [&str; 6] =
    ["Bạc hà", "Xanh dương", "Tím", "San hô", "Hổ phách", "Hồng"];
pub(super) const WALLPAPER_COUNT: usize = 10;
pub(super) const WALLPAPER_FILES: [&str; 10] = [
    "01.jpg", "02.webp", "03.jpg", "04.jpg", "05.jpg", "06.jpg", "07.jpg", "08.jpg", "09.jpg",
    "10.webp",
];
pub(super) const WALLPAPER_NAMES: [&str; 10] = [
    "Manga · Đơn sắc",
    "Anime · Tím đêm",
    "Anime · Sakura",
    "Thiên long",
    "Halloween",
    "Lễ hội",
    "Manga · Tương phản",
    "ATK Studio",
    "Sakura · Hồng",
    "Long · Lam",
];
pub(super) const WALLPAPER_GROUPS: [usize; 10] = [1, 1, 1, 2, 1, 1, 1, 3, 1, 2];
pub(super) const PRESET_NAMES: [&str; 3] = ["Cực quang", "Hoàng hôn", "Sương mù"];
pub(super) const PALETTES: [(u32, u32); 3] = [
    (0x13fbd2, 0x3080ff),
    (0xff9665, 0xb548fd),
    (0x97c4ec, 0x474c75),
];

#[derive(Clone)]
pub(super) struct Theme {
    pub preset: usize,
    pub dim: usize,
    pub glass: usize,
    pub mode: usize,
    pub accent: usize,
    pub font: usize,
    pub wallpaper: Option<usize>,
    pub photo: Option<PathBuf>,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            preset: 0,
            dim: 1,
            glass: 2,
            mode: 1,
            accent: 0,
            font: 0,
            wallpaper: None,
            photo: None,
        }
    }
}
fn wallpaper_path(exe: &std::path::Path, file: &str) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let installed = dir.join("wallpapers").join(file);
    if installed.is_file() {
        return Some(installed);
    }
    // A Cargo build leaves the binary in target/<profile>, while the images stay
    // in the repository.
    dir.ancestors()
        .take(4)
        .map(|d| d.join("packaging").join("wallpapers").join(file))
        .find(|path| path.is_file())
        .or(Some(installed))
}
fn system_uses_light() -> bool {
    use windows_sys::Win32::System::Registry::*;
    let mut value = 1u32;
    let mut size = 4u32;
    // SAFETY: both strings are static and the output buffer holds one DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    // Windows treats a missing value as the light theme.
    status != 0 || value != 0
}
pub(super) fn preset_frame(w: i32, h: i32, index: usize, light: bool) -> Frame {
    let render = if light { waves_light } else { waves };
    Frame {
        width: w,
        height: h,
        pixels: render(w as u32, h as u32, index),
    }
}
fn config() -> Option<PathBuf> {
    Some(settings_file()?.with_file_name("statfin-theme.txt"))
}
impl Theme {
    fn parse(s: &str) -> Option<Self> {
        let mut lines = s.lines();
        let mut nums = lines
            .next()?
            .split_whitespace()
            .map(|v| v.parse::<usize>().ok());
        Some(Self {
            preset: nums.next()??.min(2),
            dim: nums.next()??.min(4),
            glass: nums.next()??.min(4),
            photo: lines.next().filter(|v| !v.is_empty()).map(PathBuf::from),
            wallpaper: lines
                .next()
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|i| *i < WALLPAPER_COUNT),
            mode: lines
                .next()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                .min(2),
            accent: lines
                .next()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0)
                .min(5),
            font: lines
                .next()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0)
                .min(2),
        })
    }
    pub fn load() -> Self {
        config()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| Self::parse(&s))
            .unwrap_or_default()
    }
    fn save(&self) -> io::Result<()> {
        let path = config().ok_or_else(|| io::Error::other("Thư mục không khả dụng"))?;
        std::fs::write(
            path,
            format!(
                "{} {} {}\n{}\n{}\n{}\n{}\n{}",
                self.preset,
                self.dim,
                self.glass,
                self.photo
                    .as_ref()
                    .map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
                self.wallpaper.map_or_else(String::new, |i| i.to_string()),
                self.mode,
                self.accent,
                self.font
            ),
        )
    }
    pub fn is_light(&self) -> bool {
        match self.mode {
            0 => true,
            2 => system_uses_light(),
            _ => false,
        }
    }
    pub fn render(&self, w: u32, h: u32) -> Result<Vec<u32>, image::ImageError> {
        let builtin = self.wallpaper.and_then(|i| {
            let exe = std::env::current_exe().ok()?;
            wallpaper_path(&exe, WALLPAPER_FILES[i])
        });
        let source = builtin.as_ref().or(self.photo.as_ref());
        let light = self.is_light();
        let mut pixels = if let Some(path) = source {
            let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
            let mut limit = image::Limits::default();
            limit.max_image_width = Some(10000);
            limit.max_image_height = Some(10000);
            limit.max_alloc = Some(160 * 1024 * 1024);
            reader.limits(limit);
            let src = reader.decode()?;
            let (cw, ch) = crop(src.width(), src.height(), w, h);
            let crop = src.crop_imm((src.width() - cw) / 2, (src.height() - ch) / 2, cw, ch);
            crop.resize_exact(w, h, image::imageops::FilterType::Triangle)
                .into_rgba8()
                .pixels()
                .map(|p| {
                    let [r, g, b, a] = p.0;
                    let mut c = 0xff0a0e18;
                    draw::blend(&mut c, u32::from_be_bytes([0, r, g, b]), a as u32);
                    c
                })
                .collect()
        } else if light {
            waves_light(w, h, self.preset)
        } else {
            waves(w, h, self.preset)
        };
        for (y, row) in pixels.chunks_exact_mut(w as usize).enumerate() {
            let dim = self.dim as u32;
            let (tint, shade) = if source.is_some() && light {
                (0xf0f3f8, 115 + dim * 30)
            } else if source.is_some() {
                // Photos keep a darker top edge behind the page title.
                let header = 175.0 * (2.0 - 6.0 * y as f32 / h as f32).clamp(0., 1.);
                (0x040913, (header as u32).max(dim * 45))
            } else if light {
                (0xf0f3f8, dim * 45)
            } else {
                (0x040913, dim * 45)
            };
            for px in row {
                draw::blend(px, tint, shade);
            }
        }
        Ok(pixels)
    }
}
fn waves_light(w: u32, h: u32, index: usize) -> Vec<u32> {
    let (a, b) = PALETTES[index];
    let mut buf = vec![0xfff0f3f8; (w * h) as usize];
    for x in 0..w {
        let u = x as f32 / w as f32;
        for y in 0..h {
            let v = y as f32 / h as f32;
            let d = ((v - (0.45 + 0.22 * (u * 5.0).sin())).abs() * 255.0).clamp(0., 255.) as u32;
            let t = (u * 255.) as u32;
            let mut c = a;
            draw::blend(&mut c, b, t);
            draw::blend(
                &mut buf[(y * w + x) as usize],
                c,
                (90.0 / (1.0 + d as f32 / 22.)) as u32,
            );
        }
    }
    buf
}
fn crop(sw: u32, sh: u32, w: u32, h: u32) -> (u32, u32) {
    ((sh * w / h).clamp(1, sw), (sw * h / w).clamp(1, sh))
}
fn waves(w: u32, h: u32, index: usize) -> Vec<u32> {
    let (a, b) = PALETTES[index];
    let mut buf = vec![0xff080e1b; (w * h) as usize];
    for x in 0..w {
        let u = x as f32 / w as f32;
        let center = 0.44 + 0.27 * (u * 5.6 - 0.8).sin();
        let spread = 0.12 + 0.16 * (u * 4.7).cos();
        for y in 0..h {
            let v = y as f32 / h as f32;
            let dst = &mut buf[(y * w + x) as usize];
            for (d, c) in [(v - center + spread, b), (v - center - spread, a)] {
                draw::blend(dst, c, (150. / (1. + 62. * d * d)) as u32);
            }
        }
        for i in 0..220 {
            let t = i as f32 / 219.;
            let mut color = a;
            draw::blend(&mut color, b, (t * 255.) as u32);
            let pos =
                (center + spread * (1. - 2. * t) + 0.075 * (8. * u + 5. * t).sin()) * h as f32;
            if pos < 0. {
                continue;
            }
            for (y, cov) in [
                (pos as u32, 1. - pos.fract()),
                (pos as u32 + 1, pos.fract()),
            ] {
                if y < h {
                    draw::blend(
                        &mut buf[(y * w + x) as usize],
                        color,
                        ((if i % 6 == 0 { 160. } else { 58. }) * cov) as u32,
                    );
                }
            }
        }
    }
    buf
}
fn pick(hwnd: HWND) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut file = vec![0u16; 32768];
    let mut dlg = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrTitle: w!("Chọn ảnh nền StatFin"),
        lpstrFilter: w!("Ảnh (JPG, PNG, WebP, BMP)\0*.jpg;*.jpeg;*.png;*.webp;*.bmp\0"),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    // SAFETY: dialog buffer and owner window remain alive through the call.
    if unsafe { GetOpenFileNameW(&mut dlg) } == 0 {
        return None;
    }
    Some(std::ffi::OsString::from_wide(&file[..file.iter().position(|v| *v == 0)?]).into())
}
pub(super) fn change(hwnd: HWND, action: usize) {
    if (FILTER..=464).contains(&action) {
        STATE.with_borrow_mut(|s| s.gallery_filter = action - FILTER);
        return;
    }
    let mut theme = STATE.with_borrow(|s| s.theme.clone());
    let mut cache = None;
    match action {
        DASH | STYLE => {
            STATE.with_borrow_mut(|s| {
                s.style = action == STYLE;
                s.hover = None;
                s.focus = None;
            });
            return;
        }
        PICK => {
            let Some(path) = pick(hwnd) else { return };
            theme.photo = Some(path);
            theme.wallpaper = None;
            let mut r = RECT::default();
            unsafe { GetClientRect(hwnd, &mut r) };
            if r.right <= 0 || r.bottom <= 0 {
                return;
            }
            match theme.render(r.right as u32, r.bottom as u32) {
                Ok(p) => cache = Some((r.right, r.bottom, p)),
                Err(_) => {
                    show_error("Không đọc được ảnh. Hãy chọn ảnh JPG, PNG, WebP hoặc BMP nhỏ hơn.");
                    return;
                }
            }
        }
        SUBTAB..=481 => {
            STATE.with_borrow_mut(|s| {
                s.settings_tab = action - SUBTAB;
                s.focus = None;
            });
            return;
        }
        DEFAULT => theme = Theme::default(),
        PRESET..=412 => {
            theme.preset = action - PRESET;
            theme.photo = None;
            theme.wallpaper = None;
        }
        WALLPAPER..=449 => {
            theme.wallpaper = Some(action - WALLPAPER);
            theme.photo = None;
        }
        MODE..=492 => theme.mode = action - MODE,
        ACCENT..=505 => theme.accent = action - ACCENT,
        FONT..=512 => theme.font = action - FONT,
        DIM..=424 => theme.dim = action - DIM,
        GLASS..=434 => theme.glass = action - GLASS,
        _ => return,
    }
    if theme.save().is_err() {
        show_error("Không lưu được giao diện. Kiểm tra quyền ghi thư mục StatFin.");
    }
    STATE.with_borrow_mut(|s| {
        let same_background = (ACCENT..=505).contains(&action)
            || (FONT..=512).contains(&action)
            || (GLASS..=434).contains(&action);
        if !same_background {
            s.background = cache;
            s.missing = false;
        }
        s.theme = theme;
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crop_is_centered_to_fill() {
        assert_eq!(crop(1000, 2000, 800, 400), (1000, 500));
        assert_eq!(crop(2000, 500, 800, 400), (1000, 500));
    }
    #[test]
    fn finds_wallpapers_beside_the_binary_or_in_the_repository() {
        let root = std::env::temp_dir().join(format!("statfin-test-{}", std::process::id()));
        let bin = root.join("target").join("release");
        let repo = root.join("packaging").join("wallpapers");
        std::fs::create_dir_all(bin.join("wallpapers")).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        let exe = bin.join("overlay.exe");
        std::fs::write(repo.join("01.jpg"), b"x").unwrap();
        assert_eq!(wallpaper_path(&exe, "01.jpg"), Some(repo.join("01.jpg")));
        std::fs::write(bin.join("wallpapers").join("01.jpg"), b"x").unwrap();
        assert_eq!(
            wallpaper_path(&exe, "01.jpg"),
            Some(bin.join("wallpapers").join("01.jpg"))
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn theme_preserves_photo_path_and_library_selection() {
        let t = Theme::parse(
            "9 10 2
D:\\ảnh nền.png
4
1
3
2",
        )
        .unwrap();
        assert_eq!((t.preset, t.dim, t.glass), (2, 4, 2));
        assert_eq!(t.wallpaper, Some(4));
        assert_eq!((t.mode, t.accent, t.font), (1, 3, 2));
        assert!(!t.is_light());
        let light = Theme {
            mode: 0,
            ..t.clone()
        };
        assert!(light.is_light());
        assert_eq!(t.photo.unwrap(), PathBuf::from("D:\\ảnh nền.png"));
        let old = Theme::parse(
            "1 2 2
D:\\wallpaper.png",
        )
        .unwrap();
        assert_eq!(old.wallpaper, None);
        assert_eq!(old.mode, 1);
        assert!(Theme::parse("broken").is_none());
    }
}
