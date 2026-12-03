//! Drawing primitives for the one-window look: anti-aliased rounded
//! rectangles, their outlines, and the vector icons.
//!
//! Everything works in screen pixels on a [`Bitmap`]; callers scale sizes from
//! `theme.rs` themselves. Edges are smoothed by coverage, so the same code is
//! sharp at ×1 and at ×2.

use crate::theme::{flow_for, flow_phase, gradient_for};
use tr3wave_draw::bitmap::mix;
use tr3wave_draw::svg::Svgs;
use tr3wave_draw::{Bitmap, Rect};

/// How much of the pixel at `(x, y)`, counted from the top-left corner of a
/// `w` x `h` box with corner radius `r`, lies inside the box: 0.0 to 1.0.
fn coverage(x: i32, y: i32, w: i32, h: i32, r: i32) -> f32 {
    if w <= 0 || h <= 0 {
        return 0.0;
    }
    let r = r.min(w / 2).min(h / 2).max(0) as f32;
    // Distance from the pixel's centre to the box's, as a signed distance to its edge.
    let (px, py) = (x as f32 + 0.5 - w as f32 / 2.0, y as f32 + 0.5 - h as f32 / 2.0);
    let (qx, qy) = (px.abs() - (w as f32 / 2.0 - r), py.abs() - (h as f32 / 2.0 - r));
    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}

fn blend(b: &mut Bitmap, x: i32, y: i32, color: u32, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    if let Some(under) = b.get(x, y) {
        b.set(x, y, if alpha >= 1.0 { color } else { mix(under, color, alpha) });
    }
}

/// The colour of the pixel `(x, y)` of a `w` x `h` shape: `color`, or its place in the gradient of
/// the theme, running from the left across to the right with a slant downwards.
fn shade(paint: Paint, color: u32, x: i32, y: i32, w: i32, h: i32) -> u32 {
    match paint {
        Paint::Gradient(from, to) => {
            let t = (x as f32 + 0.5) / w.max(1) as f32 * 0.75 + (y as f32 + 0.5) / h.max(1) as f32 * 0.25;
            mix(from, to, t.clamp(0.0, 1.0))
        }
        // Flowing: a few waves that cross each other and rings that spread from a place that wanders,
        // like rain on a puddle, so the colour never just slides in one direction. Every wave moves a whole
        // number of laps while `phase` goes round once, so the picture comes back to itself.
        Paint::Flow(from, to, phase) => {
            let tau = std::f32::consts::TAU;
            let u = (x as f32 + 0.5) / (w as f32).clamp(40.0, 160.0);
            let v = (y as f32 + 0.5) / (h as f32).clamp(12.0, 40.0);
            let (cx, cy) = (0.5 + 0.4 * (tau * phase).sin(), 0.5 + 0.4 * (tau * 2.0 * phase).cos());
            let d = ((u - cx) * 1.2).hypot(v - cy);
            let a = (tau * (0.7 * u - phase)).sin();
            let b = (tau * (0.6 * v + 0.3 * u + 2.0 * phase)).sin();
            let r = (tau * (1.1 * d - 3.0 * phase)).sin();
            let c = (tau * (1.0 * u - 0.5 * v - 2.0 * phase)).sin();
            mix(from, to, (0.5 + 0.17 * (a + b + r + c)).clamp(0.0, 1.0))
        }
        Paint::Plain => color,
    }
}

/// How a shape is painted.
#[derive(Clone, Copy)]
enum Paint {
    Plain,
    Gradient(u32, u32),
    Flow(u32, u32, f32),
}

/// How `color` is painted now: flowing, when the accent is flowing and it is the accent; else in the
/// gradient of the theme, if it is the accent; else plain.
fn paint_for(color: u32) -> Paint {
    if let Some(phase) = flow_phase() {
        if let Some((from, to)) = flow_for(color) {
            return Paint::Flow(from, to, phase);
        }
    }
    match gradient_for(color) {
        Some((from, to)) => Paint::Gradient(from, to),
        None => Paint::Plain,
    }
}

/// A filled rectangle with rounded corners.
pub fn fill_round(b: &mut Bitmap, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
    let r = r.min(w / 2).min(h / 2).max(0);
    let grad = paint_for(color);
    for yy in 0..h {
        for xx in 0..w {
            let corner = (xx < r || xx >= w - r) && (yy < r || yy >= h - r);
            blend(b, x + xx, y + yy, shade(grad, color, xx, yy, w, h), if corner { coverage(xx, yy, w, h, r) } else { 1.0 });
        }
    }
}

/// The outline of a rounded rectangle, `t` pixels thick, drawn inside the box.
#[allow(clippy::too_many_arguments)]
pub fn stroke_round(b: &mut Bitmap, x: i32, y: i32, w: i32, h: i32, r: i32, t: i32, color: u32) {
    // Beyond the corners the outline is only the outermost `t` pixels; in a
    // corner it runs along the arc, which leaves those rows and columns.
    let r = r.min(w / 2).min(h / 2).max(0);
    let grad = paint_for(color);
    for yy in 0..h {
        let edge_row = yy < t || yy >= h - t;
        let corner_row = yy < r || yy >= h - r;
        for xx in 0..w {
            let corner = corner_row && (xx < r || xx >= w - r);
            if !edge_row && !corner && xx >= t && xx < w - t {
                continue;
            }
            let outer = coverage(xx, yy, w, h, r);
            let inner = coverage(xx - t, yy - t, w - 2 * t, h - 2 * t, r - t);
            blend(b, x + xx, y + yy, shade(grad, color, xx, yy, w, h), (outer - inner).max(0.0));
        }
    }
}

/// A panel: filled, with a thin border.
#[allow(clippy::too_many_arguments)]
pub fn panel(b: &mut Bitmap, x: i32, y: i32, w: i32, h: i32, r: i32, fill: u32, border: u32) {
    fill_round(b, x, y, w, h, r, border);
    fill_round(b, x + 1, y + 1, w - 2, h - 2, r - 1, fill);
}

/// Makes a finished picture the contents of a window with round corners, for a window that can be
/// see-through: every pixel gets full alpha, and the pixels in the corners outside the arc get less
/// (colour multiplied by it, as the compositor wants). `r` is the radius in pixels.
pub fn round_corners(buf: &mut [u32], w: usize, h: usize, r: i32) {
    for p in buf.iter_mut() {
        *p |= 0xff00_0000;
    }
    if w == 0 || h == 0 || buf.len() < w * h {
        return;
    }
    let r = r.min(w as i32 / 2).min(h as i32 / 2).max(0);
    for (cx, cy) in [(0, 0), (w as i32 - r, 0), (0, h as i32 - r), (w as i32 - r, h as i32 - r)] {
        for yy in cy..cy + r {
            for xx in cx..cx + r {
                let a = coverage(xx, yy, w as i32, h as i32, r);
                let p = &mut buf[yy as usize * w + xx as usize];
                let ch = |shift: u32| ((((*p >> shift) & 0xff) as f32 * a).round() as u32) << shift;
                *p = ((a * 255.0).round() as u32) << 24 | ch(16) | ch(8) | ch(0);
            }
        }
    }
}

/// A filled circle, as the round play button.
pub fn disc(b: &mut Bitmap, x: i32, y: i32, d: i32, color: u32) {
    fill_round(b, x, y, d, d, d / 2, color);
}

/// The pictures the player draws as vectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Prev,
    Next,
    Shuffle,
    Repeat,
    Folder,
    Note,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Plus,
    Volume,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    Heart,
    HeartFill,
    Moon,
    Sun,
    Fullscreen,
    FullscreenExit,
    ToggleOff,
    ToggleOn,
    Equalizer,
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Icon {
    pub const ALL: [Icon; 30] = [
        Icon::Play,
        Icon::Pause,
        Icon::Stop,
        Icon::Prev,
        Icon::Next,
        Icon::Shuffle,
        Icon::Repeat,
        Icon::Folder,
        Icon::Note,
        Icon::ChevronRight,
        Icon::ChevronDown,
        Icon::ChevronUp,
        Icon::Plus,
        Icon::Volume,
        Icon::ArrowLeft,
        Icon::ArrowRight,
        Icon::ArrowUp,
        Icon::Heart,
        Icon::HeartFill,
        Icon::Moon,
        Icon::Sun,
        Icon::Fullscreen,
        Icon::FullscreenExit,
        Icon::ToggleOff,
        Icon::ToggleOn,
        Icon::Equalizer,
        Icon::Minimize,
        Icon::Maximize,
        Icon::Restore,
        Icon::Close,
    ];

    /// The drawing on a 24 x 24 canvas. What is drawn gives the shape; the
    /// colour is chosen when it is put on the screen.
    fn svg(self) -> String {
        const STROKE: &str = r##"fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round""##;
        const HEART: &str = "M12 21s-7.5-4.6-9.6-9.4C.9 8.2 3 4.5 6.6 4.5c2 0 3.7 1.1 5.4 3.1 1.7-2 3.4-3.1 5.4-3.1 3.6 0 5.7 3.7 4.2 7.1C19.5 16.4 12 21 12 21z";
        const PREV: &str = r#"<rect x="5.5" y="5" width="2.6" height="14" rx="1.1"/><path d="M19 6.2v11.6a.8.8 0 0 1-1.25.66L9.6 12.66a.8.8 0 0 1 0-1.32l8.15-5.8A.8.8 0 0 1 19 6.2z"/>"#;
        let body = match self {
            // Moved two pixels left: a triangle looks centred when its weight, not its box, is in the middle.
            Icon::Play => r#"<path transform="translate(-1 0)" d="M8 5.6v12.8a1 1 0 0 0 1.5.86l10.4-6.4a1 1 0 0 0 0-1.72L9.5 4.74A1 1 0 0 0 8 5.6z"/>"#.to_string(),
            Icon::Pause => r#"<rect x="6.5" y="5" width="4" height="14" rx="1.2"/><rect x="13.5" y="5" width="4" height="14" rx="1.2"/>"#.to_string(),
            Icon::Stop => r#"<rect x="6" y="6" width="12" height="12" rx="2"/>"#.to_string(),
            Icon::Prev => PREV.to_string(),
            Icon::Next => format!(r#"<g transform="translate(24 0) scale(-1 1)">{PREV}</g>"#),
            Icon::Shuffle => format!(
                r#"<g {STROKE}><path d="M3 7h3.5c1.8 0 3 .8 4 2.3l2.5 3.4c1 1.5 2.2 2.3 4 2.3H21"/><path d="M3 17h3.5c1.8 0 3-.8 4-2.3"/><path d="M13.8 9.3C14.8 7.8 16 7 17.5 7H21"/><path d="M18.5 4.5 21 7l-2.5 2.5"/><path d="M18.5 14.5 21 17l-2.5 2.5"/></g>"#
            ),
            Icon::Repeat => format!(
                r#"<g {STROKE}><path d="M17 3l3 3-3 3"/><path d="M4 11v-1a4 4 0 0 1 4-4h12"/><path d="M7 21l-3-3 3-3"/><path d="M20 13v1a4 4 0 0 1-4 4H4"/></g>"#
            ),
            Icon::Folder => r#"<path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H10l2 2.5h6.5A2.5 2.5 0 0 1 21 10v7.5a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5z"/>"#.to_string(),
            Icon::Note => r#"<path d="M10 4.6v11.1A3.5 3.5 0 1 0 12 19V9.2l7-1.4v5.1A3.5 3.5 0 1 0 21 16.2V3.2z"/>"#.to_string(),
            Icon::ChevronRight => format!(r#"<path {STROKE} d="M9 6l6 6-6 6"/>"#),
            Icon::ChevronDown => format!(r#"<path {STROKE} d="M6 9l6 6 6-6"/>"#),
            Icon::ChevronUp => format!(r#"<path {STROKE} d="M6 15l6-6 6 6"/>"#),
            Icon::ArrowLeft => format!(r#"<path {STROKE} d="M19 12H5M11 6l-6 6 6 6"/>"#),
            Icon::ArrowRight => format!(r#"<path {STROKE} d="M5 12h14M13 6l6 6-6 6"/>"#),
            Icon::ArrowUp => format!(r#"<path {STROKE} d="M12 19V5M6 11l6-6 6 6"/>"#),
            Icon::Heart => format!(r#"<path {STROKE} d="{HEART}"/>"#),
            Icon::HeartFill => format!(r#"<path d="{HEART}"/>"#),
            Icon::Moon => format!(r#"<path {STROKE} d="M20 14.2A8.2 8.2 0 0 1 9.8 4a8.2 8.2 0 1 0 10.2 10.2z"/>"#),
            Icon::Sun => format!(
                r#"<g {STROKE}><circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M4.6 4.6l1.4 1.4M18 18l1.4 1.4M2.5 12h2M19.5 12h2M4.6 19.4L6 18M18 6l1.4-1.4"/></g>"#
            ),
            Icon::Fullscreen => format!(r#"<path {STROKE} d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>"#),
            Icon::FullscreenExit => format!(r#"<path {STROKE} d="M9 4v5H4M15 4v5h5M20 15h-5v5M4 15h5v5"/>"#),
            Icon::ToggleOff => format!(r#"<g {STROKE}><rect x="2.5" y="7" width="19" height="10" rx="5"/></g><circle cx="8" cy="12" r="2.6"/>"#),
            Icon::ToggleOn => r#"<path fill-rule="evenodd" d="M7.5 7h9a5 5 0 0 1 0 10h-9a5 5 0 0 1 0-10zM16 9.4a2.6 2.6 0 1 0 0 5.2a2.6 2.6 0 1 0 0-5.2z"/>"#.to_string(),
            Icon::Equalizer => r#"<rect x="4.5" y="12" width="3.4" height="8" rx="1.2"/><rect x="10.3" y="4" width="3.4" height="16" rx="1.2"/><rect x="16.1" y="8.5" width="3.4" height="11.5" rx="1.2"/>"#.to_string(),
            Icon::Minimize => format!(r#"<path {STROKE} d="M5 12h14"/>"#),
            Icon::Maximize => format!(r#"<rect {STROKE} x="5" y="5" width="14" height="14" rx="2"/>"#),
            Icon::Restore => format!(r#"<path {STROKE} d="M9 8V6.5A1.5 1.5 0 0 1 10.5 5h7A1.5 1.5 0 0 1 19 6.5v7a1.5 1.5 0 0 1-1.5 1.5H16"/><rect {STROKE} x="5" y="9" width="11" height="10" rx="1.5"/>"#),
            Icon::Close => format!(r#"<path {STROKE} d="M6 6l12 12M18 6L6 18"/>"#),
            Icon::Plus => format!(r#"<path {STROKE} d="M12 5v14M5 12h14"/>"#),
            Icon::Volume => format!(
                r#"<path d="M4 9.5v5h3.5l4.5 4v-13l-4.5 4z"/><g {STROKE}><path d="M15.5 9a4 4 0 0 1 0 6"/><path d="M18 6.5a8 8 0 0 1 0 11"/></g>"#
            ),
        };
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">{body}</svg>"#)
    }
}

/// The icons, parsed once. Not shared between threads: the window that
/// draws owns one.
pub struct Icons {
    svgs: Svgs,
    ids: Vec<(Icon, u16)>,
}

impl Default for Icons {
    fn default() -> Self {
        Icons::new()
    }
}

impl Icons {
    pub fn new() -> Icons {
        let mut svgs = Svgs::default();
        let ids = Icon::ALL.iter().map(|&i| (i, svgs.add(i.svg().as_bytes(), None).expect("a built-in icon parses"))).collect();
        Icons { svgs, ids }
    }

    /// `icon` in `color`, `size` pixels square with its corner at `(x, y)`.
    pub fn draw(&self, b: &mut Bitmap, icon: Icon, x: i32, y: i32, size: i32, color: u32) {
        let Some(&(_, id)) = self.ids.iter().find(|(i, _)| *i == icon) else { return };
        let Some(mask) = self.svgs.raster(id, Rect { x: 0, y: 0, w: 24, h: 24 }, size, size) else { return };
        let grad = paint_for(color);
        for yy in 0..mask.h {
            for xx in 0..mask.w {
                let alpha = (mask.px[(yy * mask.w + xx) as usize] >> 24) as f32 / 255.0;
                blend(b, x + xx, y + yy, shade(grad, color, xx, yy, mask.w, mask.h), alpha);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::theme::*;
    use std::path::{Path, PathBuf};

    fn golden(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden-shell").join(name)
    }

    /// Compares `got` with the committed picture; `TR3WAVE_BLESS=1` writes it.
    pub(crate) fn check(name: &str, got: &Bitmap) {
        let path = golden(name);
        if std::env::var_os("TR3WAVE_BLESS").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            got.save_png(&path).unwrap();
        }
        let want = Bitmap::decode(&std::fs::read(&path).unwrap_or_else(|_| panic!("{} is missing; bless it", path.display()))).unwrap();
        assert!(want == *got, "{name} changed; bless it with TR3WAVE_BLESS=1 and look at it");
    }

    #[test]
    fn a_filled_corner_is_smoothed_and_the_middle_is_solid() {
        let mut b = Bitmap::new(40, 40, 0xffffff);
        fill_round(&mut b, 0, 0, 40, 40, 10, 0x000000);
        assert_eq!(b.get(0, 0), Some(0xffffff), "the very corner is left alone");
        assert_eq!(b.get(20, 20), Some(0x000000));
        assert_eq!(b.get(20, 0), Some(0x000000), "straight edges are solid");
        assert_eq!(b.get(2, 2), Some(0xffffff), "outside the curve");
        let mid = b.get(3, 2).unwrap() & 0xff;
        assert!(mid > 0 && mid < 255, "a pixel on the curve is a mix, got {mid}");
    }

    #[test]
    fn the_accent_flows_along_a_shape_and_only_the_accent_does() {
        let row = |color: u32, phase: Option<f32>| {
            crate::theme::set_flow(phase);
            let mut b = Bitmap::new(100, 4, 0x000000);
            fill_round(&mut b, 0, 0, 100, 4, 0, color);
            crate::theme::set_flow(None);
            (0..100).map(|x| b.get(x, 1).unwrap()).collect::<Vec<u32>>()
        };
        let still = row(ACCENT(), None);
        assert!(still.iter().all(|&p| p == still[0]), "no flow, one colour in a theme of single colours");
        let (a, b) = (row(ACCENT(), Some(0.0)), row(ACCENT(), Some(0.5)));
        assert!(a.windows(2).any(|w| w[0] != w[1]), "the colour changes along the shape");
        assert_ne!(a, b, "and moves as the phase grows");
        let (p, q) = (row(ACCENT(), Some(0.25)), row(ACCENT(), Some(1.25)));
        let near = |a: u32, b: u32| (0..3).all(|k| ((a >> (8 * k)) & 0xff).abs_diff((b >> (8 * k)) & 0xff) <= 2);
        assert!(p.iter().zip(&q).all(|(&a, &b)| near(a, b)), "a whole lap is the same picture");
        assert!(row(0x336699, Some(0.5)).iter().all(|&p| p == 0x336699), "other colours do not flow");
    }

    #[test]
    fn an_outline_leaves_the_inside_alone() {
        let mut b = Bitmap::new(30, 30, 0xffffff);
        stroke_round(&mut b, 0, 0, 30, 30, 8, 1, 0x000000);
        assert_eq!(b.get(15, 0), Some(0x000000));
        assert_eq!(b.get(0, 15), Some(0x000000));
        assert_eq!(b.get(15, 15), Some(0xffffff));
        assert_eq!(b.get(15, 1), Some(0xffffff));
    }

    #[test]
    fn an_outline_runs_unbroken_round_the_corner() {
        // Every row and every column of a corner has a dark pixel: the arc has no gap.
        let mut b = Bitmap::new(30, 30, 0xffffff);
        stroke_round(&mut b, 0, 0, 30, 30, 8, 1, 0x000000);
        for i in 0..8 {
            assert!((0..8).any(|x| b.get(x, i).unwrap() & 0xff < 0xc0), "row {i} of the corner has no outline");
            assert!((0..8).any(|y| b.get(i, y).unwrap() & 0xff < 0xc0), "column {i} of the corner has no outline");
        }
        assert_eq!(b.get(4, 4), Some(0xffffff), "inside the arc");
    }

    #[test]
    fn a_shape_outside_the_bitmap_is_cut_not_a_crash() {
        let mut b = Bitmap::new(10, 10, 0xffffff);
        fill_round(&mut b, -5, -5, 30, 30, 6, 0x123456);
        stroke_round(&mut b, 5, 5, 30, 30, 6, 1, 0x123456);
        Icons::new().draw(&mut b, Icon::Play, 8, 8, 24, 0);
    }

    #[test]
    fn an_icon_colours_only_what_it_draws() {
        let icons = Icons::new();
        let mut b = Bitmap::new(24, 24, 0xffffff);
        icons.draw(&mut b, Icon::Stop, 0, 0, 24, 0xff0000);
        assert_eq!(b.get(12, 12), Some(0xff0000), "inside the square");
        assert_eq!(b.get(1, 1), Some(0xffffff), "outside it");
    }

    #[test]
    fn every_icon_draws_something() {
        let icons = Icons::new();
        for icon in Icon::ALL {
            let mut b = Bitmap::new(24, 24, 0xffffff);
            icons.draw(&mut b, icon, 0, 0, 24, 0);
            assert!(b.px.iter().any(|&p| p != 0xffffff), "{icon:?} drew nothing");
        }
    }

    /// Every primitive in the new look, on one sheet, at ×1 and ×2.
    fn sheet(scale: i32) -> Bitmap {
        let s = |n: i32| n * scale;
        let mut b = Bitmap::new(s(450), s(190), WINDOW());
        let icons = Icons::new();
        panel(&mut b, s(GAP), s(GAP), s(190), s(90), s(RADIUS_PANEL), PANEL(), BORDER());
        // Row styles of the lists.
        fill_round(&mut b, s(16), s(16), s(174), s(26), s(RADIUS_BUTTON), PICKED());
        fill_round(&mut b, s(16), s(46), s(174), s(26), s(RADIUS_BUTTON), ACCENT_SOFT());
        stroke_round(&mut b, s(16), s(46), s(174), s(26), s(RADIUS_BUTTON), scale, ACCENT());
        fill_round(&mut b, s(16), s(76), s(174), s(20), s(RADIUS_BUTTON), BUTTON());
        // The play button and the transport.
        disc(&mut b, s(220), s(12), s(PLAY_BUTTON), ACCENT());
        icons.draw(&mut b, Icon::Pause, s(220 + 8), s(12 + 8), s(24), ON_DARK());
        disc(&mut b, s(268), s(12), s(PLAY_BUTTON), ACCENT());
        icons.draw(&mut b, Icon::Play, s(268 + 8), s(12 + 8), s(24), ON_DARK());
        // All the icons, in the text colour and in the accent.
        for (n, icon) in Icon::ALL.into_iter().enumerate() {
            let x = s(12 + n as i32 * 30);
            icons.draw(&mut b, icon, x, s(110), s(ICON + 6), TEXT());
            icons.draw(&mut b, icon, x, s(145), s(ICON), ACCENT());
        }
        // A slider: track, filled part, knob.
        fill_round(&mut b, s(330), s(30), s(80), s(4), s(2), TRACK());
        fill_round(&mut b, s(330), s(30), s(30), s(4), s(2), ACCENT());
        disc(&mut b, s(354), s(26), s(12), ACCENT());
        b
    }

    #[test]
    fn the_sheet_matches_the_committed_picture() {
        check("gfx-x1.png", &sheet(1));
        check("gfx-x2.png", &sheet(2));
    }
}
