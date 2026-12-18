use super::*;

pub(super) const NAV_START: i32 = 42;
pub(super) const BAR_HEIGHT: i32 = 38;
pub(super) const WINDOW_MIN: usize = 305;
pub(super) const WINDOW_MAX: usize = 306;
pub(super) const CUSTOMIZE: usize = 301;
pub(super) const THEME_MENU: usize = 302;
pub(super) const LANGUAGE_MENU: usize = 303;
pub(super) const MORE_MENU: usize = 304;

fn icon_left(width: i32, action: usize) -> i32 {
    width - 296 + (action - CUSTOMIZE) as i32 * 37
}

pub(super) fn popup_bounds(width: i32, popup: Option<usize>) -> [i32; 4] {
    let center = icon_left(width, popup.unwrap_or(MORE_MENU)) + 16;
    [
        center - 94,
        BAR_HEIGHT,
        188,
        if popup == Some(THEME_MENU) { 122 } else { 84 },
    ]
}

pub(super) fn hover_menu(action: Option<usize>) -> bool {
    matches!(action, Some(THEME_MENU | LANGUAGE_MENU))
}

pub(super) fn close_popup() -> bool {
    STATE.with_borrow_mut(|s| {
        if s.popup.take().is_none() {
            return false;
        }
        s.hover = None;
        s.focus = None;
        true
    })
}

// Rasterize the outline icons at the current display scale.
fn stroke(b: &mut Board, x: i32, y: i32, points: &[(i32, i32)], color: u32) {
    let scale = b.scale;
    let size = if y == BAR_HEIGHT / 2 - 10 { 0.78 } else { 0.9 };
    for pair in points.windows(2) {
        let point = |(u, v): (i32, i32)| {
            (
                (x as f32 + 10. + (u as f32 - 10.) * size) * scale,
                (y as f32 + 10. + (v as f32 - 10.) * size) * scale,
            )
        };
        let (ax, ay) = point(pair[0]);
        let (bx, by) = point(pair[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let radius = 0.95 * size * scale + 0.5;
        for py in (ay.min(by) - radius).floor() as i32..(ay.max(by) + radius).ceil() as i32 {
            for px in (ax.min(bx) - radius).floor() as i32..(ax.max(bx) + radius).ceil() as i32 {
                let (u, v) = (px as f32 + 0.5 - ax, py as f32 + 0.5 - ay);
                let t = ((u * dx + v * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                let alpha = (radius - (u - t * dx).hypot(v - t * dy)).clamp(0., 1.);
                if alpha > 0.
                    && (0..b.width).contains(&px)
                    && py >= 0
                    && let Some(dst) = b.pixels.get_mut((py * b.width + px) as usize)
                {
                    draw::blend(dst, color, (alpha * 255.) as u32);
                }
            }
        }
    }
}

fn icon(b: &mut Board, action: usize, x: i32, color: u32) {
    let y = BAR_HEIGHT / 2 - 10;
    match action {
        CUSTOMIZE => stroke(
            b,
            x,
            y,
            &[
                (1, 6),
                (6, 2),
                (8, 4),
                (12, 4),
                (14, 2),
                (19, 6),
                (17, 10),
                (15, 9),
                (15, 19),
                (5, 19),
                (5, 9),
                (3, 10),
                (1, 6),
            ],
            color,
        ),
        THEME_MENU => stroke(
            b,
            x,
            y,
            &[
                (9, 1),
                (5, 3),
                (2, 6),
                (1, 10),
                (2, 14),
                (5, 17),
                (9, 19),
                (14, 18),
                (17, 15),
                (19, 11),
                (16, 13),
                (12, 13),
                (9, 11),
                (7, 8),
                (7, 4),
                (9, 1),
            ],
            color,
        ),
        LANGUAGE_MENU => {
            for line in [
                &[(1, 5), (12, 5)][..],
                &[(6, 2), (7, 5)],
                &[(10, 5), (8, 10), (5, 13), (1, 15)],
                &[(3, 8), (6, 11), (9, 13)],
                &[(10, 19), (15, 8), (19, 19)],
                &[(12, 16), (18, 16)],
            ] {
                stroke(b, x, y, line, color);
            }
        }
        _ => {
            for i in 0..3 {
                b.fill([x + 4 + i * 5, y + 9, 2, 2], 2, color, 255);
            }
        }
    }
}

pub(super) fn draw_bar(b: &mut Board, ink: &mut draw::Canvas<'_>, style: bool, maximized: bool) {
    let width = (b.width as f32 / b.scale).floor() as i32;
    let (tab, popup) = STATE.with_borrow(|s| (s.settings_tab, s.popup));
    b.rect([0, 0, width, BAR_HEIGHT], 0, 0x09111e);
    let color = if b.light { 0x18212c } else { 0xf2f4f8 };
    b.fill([0, BAR_HEIGHT - 1, width, 1], 0, color, 28);
    for (x, label, action, active) in [
        (NAV_START, tr("Tổng quan", "Overview"), DASH, !style),
        (
            NAV_START + 104,
            tr("Hình nền", "Wallpapers"),
            STYLE,
            style && tab == 0,
        ),
    ] {
        let bounds = [x, 3, 100, BAR_HEIGHT - 6];
        b.area(bounds, 7, action, Hover::Surface);
        ink.center(label, bounds, 16., WHITE);
        if active {
            b.rect([x + 16, BAR_HEIGHT - 2, 68, 2], 1, ACC);
        }
    }
    for action in [CUSTOMIZE, THEME_MENU, LANGUAGE_MENU, MORE_MENU] {
        let x = icon_left(width, action);
        let bounds = [x, (BAR_HEIGHT - 32) / 2, 32, 32];
        let active = popup == Some(action) || (action == CUSTOMIZE && style && tab == 1);
        if active {
            b.fill(bounds, 8, color, 33);
        }
        b.area(bounds, 8, action, Hover::Surface);
        icon(b, action, x + 6, color);
    }
    b.fill([width - 139, 10, 1, BAR_HEIGHT - 20], 0, color, 48);
    for (i, action) in [WINDOW_MIN, WINDOW_MAX, MINIMIZE].into_iter().enumerate() {
        let x = width - 132 + i as i32 * 44;
        let bounds = [x, 0, 44, BAR_HEIGHT];
        let close_hover = action == MINIMIZE && b.hover == Some(b.buttons.len());
        b.area(bounds, 0, action, Hover::Surface);
        if close_hover {
            b.fill(bounds, 0, 0xd9303e, 255);
        }
        let c = if close_hover { 0xffffff } else { color };
        let y = BAR_HEIGHT / 2;
        match action {
            WINDOW_MIN => b.fill([x + 16, y, 12, 1], 0, c, 255),
            WINDOW_MAX if maximized => {
                b.ring([x + 15, y - 3, 10, 10], 1, 1.3, c);
                stroke(
                    b,
                    x + 12,
                    y - 10,
                    &[(6, 6), (6, 3), (17, 3), (17, 14), (14, 14)],
                    c,
                );
            }
            WINDOW_MAX => b.ring([x + 16, y - 6, 12, 12], 1, 1.35, c),
            _ => {
                stroke(b, x + 12, y - 10, &[(3, 3), (17, 17)], c);
                stroke(b, x + 12, y - 10, &[(3, 17), (17, 3)], c);
            }
        }
    }
}

pub(super) fn draw_popup(b: &mut Board, ink: &mut draw::Canvas<'_>, theme: &Theme) {
    let popup = STATE.with_borrow(|s| s.popup);
    let width = (b.width as f32 / b.scale).floor() as i32;
    let color = if b.light { 0x18212c } else { 0xf2f4f8 };
    let rows = match popup {
        Some(THEME_MENU) => [
            (tr("Sáng", "Light"), MODE, theme.mode == 0),
            (tr("Tối", "Dark"), MODE + 1, theme.mode == 1),
            (tr("Theo Windows", "System"), MODE + 2, theme.mode == 2),
        ],
        Some(LANGUAGE_MENU) => [
            ("Tiếng Việt", LANG_VI, !ENGLISH.get()),
            ("English", LANG_EN, ENGLISH.get()),
            ("", 0, false),
        ],
        Some(MORE_MENU) => [
            (tr("Ẩn xuống khay", "Minimize to tray"), MINIMIZE, false),
            (tr("Thoát StatFin", "Exit StatFin"), QUIT, false),
            ("", 0, false),
        ],
        _ => return,
    };
    let bounds = popup_bounds(width, popup);
    b.offset = 0;
    b.top = 0;
    ink.offset = 0;
    ink.top = 0;
    ink.clear_rect(bounds);
    let x = bounds[0];
    b.fill(bounds, 10, if b.light { 0xf9fafc } else { 0x20232a }, 251);
    b.ring(bounds, 10, 1., if b.light { 0xc1c6ce } else { 0x515762 });
    for (i, (label, action, checked)) in rows.into_iter().enumerate() {
        if action == 0 {
            break;
        }
        let y = bounds[1] + 4 + i as i32 * 38;
        if checked {
            b.fill([x + 4, y, 180, 38], 6, color, 25);
        }
        b.area([x + 4, y, 180, 38], 6, action, Hover::Surface);
        // Include the outer padding in the hit box so clicks cannot pass through.
        let item = b.buttons.last_mut().unwrap();
        item.x = x;
        item.w = bounds[2];
        if i == 0 {
            item.y -= 4;
            item.h += 4;
        }
        if y + 42 == bounds[1] + bounds[3] {
            item.h += 4;
        }
        ink.fit(label, x + 16, y + 24, 17., WHITE, 144);
        if checked {
            stroke(b, x + 158, y + 12, &[(1, 7), (5, 11), (13, 2)], color);
        }
    }
}
