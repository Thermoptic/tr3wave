//! The player bar at the bottom of the one-window player: what is playing,
//! the transport buttons, the seek bar with the times, and the volume.
//!
//! [`BarView`] is what the bar shows, taken from the model; [`BarLayout`]
//! says where each control is (and answers clicks); [`draw`] paints it.
//! None of it touches the model's state, so it can be drawn in tests.

use crate::font::Font;
use crate::gfx::{self, Icon, Icons};
use crate::model::Model;
use crate::pen::{screen, Pen};
use crate::theme::*;
use crate::widgets::Rect;
use tr3wave_audio::PlayState;
use tr3wave_core::text::format_duration_ms;
use tr3wave_draw::Bitmap;

/// What the bar shows.
#[derive(Debug, Clone, PartialEq)]
pub struct BarView {
    /// The playing (or selected) track, and the folder it is in.
    pub title: String,
    pub detail: String,
    pub state: PlayState,
    pub pos_ms: u64,
    pub len_ms: Option<u64>,
    /// 0 to 255, as the engine takes it.
    pub volume: i32,
    pub shuffle: bool,
    pub repeat: bool,
    /// The playing track is among the bookmarks: the heart is full.
    pub bookmarked: bool,
}

impl BarView {
    pub fn of(model: &Model) -> BarView {
        let entry = model.playlist.current_entry();
        let title = entry.map(|e| e.display.clone()).unwrap_or_default();
        let detail =
            entry.and_then(|e| std::path::Path::new(&e.location).parent()?.file_name()?.to_str().map(str::to_string)).unwrap_or_default();
        let state = model.state();
        let len_ms = model.engine.shared().length_ms().or(entry.and_then(|e| e.length_ms));
        let s = model.settings();
        BarView {
            title,
            detail,
            state,
            pos_ms: if state == PlayState::Stopped { 0 } else { model.engine.position_ms() },
            len_ms,
            volume: s.volume,
            shuffle: s.shuffle,
            repeat: s.repeat,
            bookmarked: model.is_bookmarked(),
        }
    }

    /// Nothing playing, nothing in the playlist.
    pub fn idle() -> BarView {
        BarView {
            title: String::new(),
            detail: String::new(),
            state: PlayState::Stopped,
            pos_ms: 0,
            len_ms: None,
            volume: 200,
            shuffle: false,
            repeat: false,
            bookmarked: false,
        }
    }

    /// A track playing, for the pictures `--render-shell` writes.
    pub fn sample() -> BarView {
        BarView {
            title: "Tidvatten".into(),
            detail: "Norrsken".into(),
            state: PlayState::Playing,
            pos_ms: 92_000,
            len_ms: Some(245_000),
            volume: 200,
            shuffle: false,
            repeat: true,
            bookmarked: false,
        }
    }

    /// How far into the track: 0.0 to 1.0, nothing when the length is not known.
    pub fn progress(&self) -> Option<f32> {
        let len = self.len_ms.filter(|&l| l > 0)?;
        Some((self.pos_ms as f32 / len as f32).clamp(0.0, 1.0))
    }
}

/// The controls that react to the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Heart,
    Shuffle,
    Prev,
    PlayPause,
    Next,
    Repeat,
    Seek,
    Volume,
}

/// Where the controls are, in dialog pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarLayout {
    pub heart: Rect,
    pub title: Rect,
    pub shuffle: Rect,
    pub prev: Rect,
    pub play: Rect,
    pub next: Rect,
    pub repeat: Rect,
    pub elapsed: Rect,
    pub seek: Rect,
    pub total: Rect,
    pub volume_icon: Rect,
    pub volume: Rect,
}

const SMALL: i32 = 32;
const STEP: i32 = 4;
/// The heart that bookmarks the playing track, a square.
const HEART: i32 = 32;
/// How far in from the bar's left edge the name of the track begins: after the heart.
const TITLE_LEFT: i32 = 75;
/// How far the seek bar is moved right of the middle; the time before it stays.
const SEEK_SHIFT: i32 = 5;
/// The volume slider: how long, and how far in from the bar's right edge.
const VOLUME_W: i32 = 117;
const VOLUME_RIGHT: i32 = 23;

impl BarLayout {
    pub fn new(bar: Rect) -> BarLayout {
        let cx = bar.x + bar.w / 2;
        let row = bar.y + 8;
        let small = |x: i32| Rect::new(x, row + (PLAY_BUTTON - SMALL) / 2, SMALL, SMALL);
        // shuffle, prev, play, next, repeat, centred on the bar.
        let total_w = 4 * SMALL + PLAY_BUTTON + 4 * STEP;
        let mut x = cx - total_w / 2;
        let mut next = |w: i32| {
            let at = x;
            x += w + STEP;
            at
        };
        let (shuffle, prev) = (small(next(SMALL)), small(next(SMALL)));
        let play = Rect::new(next(PLAY_BUTTON), row, PLAY_BUTTON, PLAY_BUTTON);
        let (next_b, repeat) = (small(next(SMALL)), small(next(SMALL)));
        // The seek bar, with the times either side of it.
        let sw = (bar.w * 34 / 100).clamp(220, 520);
        let seek = Rect::new(cx - sw / 2 + SEEK_SHIFT, bar.y + 50, sw, 12);
        let elapsed = Rect::new(seek.x - SEEK_SHIFT - 44, bar.y + 49, 38, 14);
        let total = Rect::new(seek.x + sw + 8, bar.y + 49, 44, 14);
        // The volume near the right edge.
        let volume = Rect::new(bar.x + bar.w - VOLUME_RIGHT - VOLUME_W, bar.y + 29, VOLUME_W, 12);
        let volume_icon = Rect::new(volume.x - 26, bar.y + 26, 18, 18);
        // The title takes what is left of the left side.
        let heart = Rect::new(bar.x + 22, bar.y + (BAR_H - HEART) / 2, HEART, HEART);
        let left = bar.x + TITLE_LEFT;
        let end = (shuffle.x - 16).min(elapsed.x - 12);
        let title = Rect::new(left, bar.y + 16, (end - left).max(40), 40);
        BarLayout { heart, title, shuffle, prev, play, next: next_b, repeat, elapsed, seek, total, volume_icon, volume }
    }

    /// The control under a point.
    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let pad = |r: Rect| Rect::new(r.x - 4, r.y - 6, r.w + 8, r.h + 12);
        [
            (self.heart, Hit::Heart),
            (self.shuffle, Hit::Shuffle),
            (self.prev, Hit::Prev),
            (self.play, Hit::PlayPause),
            (self.next, Hit::Next),
            (self.repeat, Hit::Repeat),
        ]
        .into_iter()
        .find(|(r, _)| r.contains(x, y))
        .map(|(_, h)| h)
        .or_else(|| pad(self.seek).contains(x, y).then_some(Hit::Seek))
        .or_else(|| pad(self.volume).contains(x, y).then_some(Hit::Volume))
    }

    /// How far along a slider the point `x` is: 0.0 to 1.0.
    pub fn fraction(slider: Rect, x: i32) -> f32 {
        ((x - slider.x) as f32 / slider.w.max(1) as f32).clamp(0.0, 1.0)
    }
}

/// `r` in screen pixels at `pct` percent.
fn on_screen(pct: i32, r: Rect) -> Rect {
    let (x, y) = (screen(pct, r.x), screen(pct, r.y));
    Rect::new(x, y, screen(pct, r.x + r.w) - x, screen(pct, r.y + r.h) - y)
}

/// A slider: the track, the part up to `frac`, and a knob.
fn slider(frame: &mut Bitmap, pct: i32, r: Rect, frac: f32, knob: bool, fill: u32) {
    let track = on_screen(pct, Rect::new(r.x, r.y + (r.h - 4) / 2, r.w, 4));
    gfx::fill_round(frame, track.x, track.y, track.w, track.h, track.h / 2, TRACK());
    let filled = (track.w as f32 * frac).round() as i32;
    if filled > 0 {
        gfx::fill_round(frame, track.x, track.y, filled, track.h, track.h / 2, fill);
    }
    if knob {
        let d = screen(pct, 12);
        gfx::disc(frame, track.x + filled - d / 2, track.y + track.h / 2 - d / 2, d, fill);
    }
}

/// Draws the bar into `frame`, where the bar's rectangle is `bar` (dialog
/// pixels). `seeking` is where the knob is while the mouse holds it.
pub fn draw(frame: &mut Bitmap, font: &mut Font, icons: &Icons, pct: i32, bar: Rect, v: &BarView, seeking: Option<f32>) {
    let l = BarLayout::new(bar);
    let playing = v.state == PlayState::Playing;
    let idle = v.state == PlayState::Stopped && v.title.is_empty();
    // The accent pulses (when the visualizer says so) in the heart, the play button and the time bar only.
    let flow = crate::theme::flow_phase();
    crate::theme::set_flow(None);

    // The heart: an outline, or full when the track is a bookmark; faint with nothing to bookmark.
    let (heart, ink) = if v.bookmarked { (Icon::HeartFill, ACCENT()) } else { (Icon::Heart, if idle { DIM() } else { ACCENT() }) };
    let h = on_screen(pct, l.heart);
    crate::theme::set_flow(flow);
    icons.draw(frame, heart, h.x, h.y, h.w, ink);
    crate::theme::set_flow(None);

    // Transport.
    let icon_in = |frame: &mut Bitmap, r: Rect, icon: Icon, size: i32, color: u32| {
        let s = on_screen(pct, r);
        let px = screen(pct, size);
        icons.draw(frame, icon, s.x + (s.w - px) / 2, s.y + (s.h - px) / 2, px, color);
    };
    // A switch that is off is faint, well apart from the same icon when it is on.
    let off = tr3wave_draw::bitmap::mix(DIM(), PANEL(), 0.6);
    icon_in(frame, l.shuffle, Icon::Shuffle, ICON, if v.shuffle { ACCENT() } else { off });
    icon_in(frame, l.prev, Icon::Prev, ICON, TEXT());
    icon_in(frame, l.next, Icon::Next, ICON, TEXT());
    icon_in(frame, l.repeat, Icon::Repeat, ICON, if v.repeat { ACCENT() } else { off });
    let p = on_screen(pct, l.play);
    crate::theme::set_flow(flow);
    gfx::disc(frame, p.x, p.y, p.w, ACCENT());
    crate::theme::set_flow(None);
    icon_in(frame, l.play, if playing { Icon::Pause } else { Icon::Play }, 24, ON_DARK());

    // Seek and volume.
    let frac = seeking.or(v.progress());
    crate::theme::set_flow(flow);
    slider(frame, pct, l.seek, frac.unwrap_or(0.0), frac.is_some(), ACCENT());
    crate::theme::set_flow(None);
    slider(frame, pct, l.volume, v.volume.clamp(0, 255) as f32 / 255.0, true, TEXT());
    icon_in(frame, l.volume_icon, Icon::Volume, 18, DIM());

    // Text.
    let shown_ms = match (seeking, v.len_ms) {
        (Some(f), Some(len)) => (f * len as f32) as u64,
        _ => v.pos_ms,
    };
    let mut pen = Pen::new(frame, font, pct);
    if idle {
        pen.text(l.title.x, l.title.y + 10, "Nothing playing", DIM(), l.title.x, l.title.w);
    } else {
        let title = pen.fit(&v.title, l.title.w);
        pen.text(l.title.x, l.title.y + 3, &title, TEXT(), l.title.x, l.title.w);
        let detail = pen.fit(&v.detail, l.title.w);
        pen.text(l.title.x, l.title.y + 21, &detail, DIM(), l.title.x, l.title.w);
    }
    let elapsed = format_duration_ms(shown_ms);
    let w = pen.width(&elapsed);
    pen.text(l.elapsed.x + l.elapsed.w - w, l.elapsed.y, &elapsed, DIM(), l.elapsed.x, l.elapsed.w);
    if let Some(len) = v.len_ms {
        pen.text(l.total.x, l.total.y, &format_duration_ms(len), DIM(), l.total.x, l.total.w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar() -> Rect {
        Rect::new(8, 600, 1084, BAR_H)
    }

    fn view() -> BarView {
        BarView::sample()
    }

    fn inside(r: Rect, outer: Rect) -> bool {
        r.x >= outer.x && r.y >= outer.y && r.x + r.w <= outer.x + outer.w && r.y + r.h <= outer.y + outer.h
    }

    fn apart(a: Rect, b: Rect) -> bool {
        a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y
    }

    #[test]
    fn the_controls_fit_in_the_bar_and_keep_apart_at_every_width() {
        for w in [744, 900, 1084, 1920, 2400] {
            let b = Rect::new(8, 600, w, BAR_H);
            let l = BarLayout::new(b);
            let all = [l.heart, l.title, l.shuffle, l.prev, l.play, l.next, l.repeat, l.elapsed, l.seek, l.total, l.volume_icon, l.volume];
            for (i, &r) in all.iter().enumerate() {
                assert!(inside(r, b), "{r:?} is outside the bar at {w}");
                for &o in &all[i + 1..] {
                    assert!(apart(r, o), "{r:?} and {o:?} overlap at {w}");
                }
            }
        }
    }

    #[test]
    fn a_click_finds_its_control() {
        let l = BarLayout::new(bar());
        let mid = |r: Rect| (r.x + r.w / 2, r.y + r.h / 2);
        for (r, want) in [
            (l.heart, Hit::Heart),
            (l.shuffle, Hit::Shuffle),
            (l.prev, Hit::Prev),
            (l.play, Hit::PlayPause),
            (l.next, Hit::Next),
            (l.repeat, Hit::Repeat),
            (l.seek, Hit::Seek),
            (l.volume, Hit::Volume),
        ] {
            let (x, y) = mid(r);
            assert_eq!(l.hit(x, y), Some(want));
        }
        assert_eq!(l.hit(l.title.x, l.title.y), None, "the title is not a control");
        assert_eq!(l.hit(0, 0), None);
    }

    #[test]
    fn the_heart_is_an_outline_until_the_track_is_a_bookmark_and_then_full() {
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let l = BarLayout::new(bar());
        let mut draw_it = |v: &BarView| {
            let mut f = Bitmap::new(1100, 700, WINDOW());
            draw(&mut f, &mut font, &icons, 100, bar(), v, None);
            f
        };
        let inked = |f: &Bitmap| {
            let mut n = 0;
            for y in l.heart.y..l.heart.y + l.heart.h {
                for x in l.heart.x..l.heart.x + l.heart.w {
                    n += (f.get(x, y) == Some(ACCENT())) as i32;
                }
            }
            n
        };
        let (empty, full) = (inked(&draw_it(&view())), inked(&draw_it(&BarView { bookmarked: true, ..view() })));
        assert!(empty > 20, "an outline has ink");
        assert!(full > empty * 2, "a full heart has far more: {full} against {empty}");
        let mid = (l.heart.x + l.heart.w / 2, l.heart.y + l.heart.h / 2 - 2);
        assert_eq!(draw_it(&BarView { bookmarked: true, ..view() }).get(mid.0, mid.1), Some(ACCENT()), "full in the middle");
        assert_ne!(draw_it(&view()).get(mid.0, mid.1), Some(ACCENT()), "hollow in the middle");
        assert_eq!(l.hit(mid.0, mid.1), Some(Hit::Heart));
    }

    #[test]
    fn the_name_of_the_track_starts_after_the_heart_and_the_seek_bar_sits_a_little_right() {
        let b = Rect::new(8, 600, 1084, BAR_H);
        let l = BarLayout::new(b);
        assert!(l.heart.x + l.heart.w < l.title.x, "the name is right of the heart");
        assert_eq!(l.title.x, b.x + TITLE_LEFT);
        assert_eq!(l.seek.x, b.x + b.w / 2 - l.seek.w / 2 + SEEK_SHIFT, "moved right of the middle");
        assert_eq!(l.elapsed.x + l.elapsed.w + 6, l.seek.x - SEEK_SHIFT, "the time before it did not move");
    }

    #[test]
    fn a_slider_position_is_a_fraction_of_its_track() {
        let r = Rect::new(100, 0, 200, 12);
        assert_eq!(BarLayout::fraction(r, 100), 0.0);
        assert_eq!(BarLayout::fraction(r, 200), 0.5);
        assert_eq!(BarLayout::fraction(r, 300), 1.0);
        assert_eq!(BarLayout::fraction(r, 50), 0.0, "left of it counts as the start");
        assert_eq!(BarLayout::fraction(r, 900), 1.0);
    }

    #[test]
    fn progress_needs_a_length() {
        let mut v = view();
        assert!((v.progress().unwrap() - 0.3755).abs() < 0.001);
        v.len_ms = None;
        assert_eq!(v.progress(), None);
        v.len_ms = Some(0);
        assert_eq!(v.progress(), None, "no division by zero");
        v.len_ms = Some(1000);
        assert_eq!(v.progress(), Some(1.0), "past the end is the end");
    }

    #[test]
    fn the_bar_shows_the_state_it_is_given() {
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let mut draw_it = |v: &BarView, seeking| {
            let mut f = Bitmap::new(1100, 700, WINDOW());
            draw(&mut f, &mut font, &icons, 100, bar(), v, seeking);
            f
        };
        let l = BarLayout::new(bar());
        let play_pixel = |f: &Bitmap| f.get(l.play.x + 4, l.play.y + l.play.h / 2);
        assert_eq!(play_pixel(&draw_it(&view(), None)), Some(ACCENT()), "the play button is the accent colour");
        let playing = draw_it(&view(), None);
        let paused = draw_it(&BarView { state: PlayState::Paused, ..view() }, None);
        assert_ne!(playing, paused, "pause and play look different");
        let filled = |f: &Bitmap| (l.seek.x..l.seek.x + l.seek.w).filter(|&x| f.get(x, l.seek.y + 6) == Some(ACCENT())).count();
        assert!(filled(&draw_it(&view(), Some(0.9))) > filled(&playing), "dragging moves the knob");
        let idle = BarView::idle();
        assert_eq!(filled(&draw_it(&idle, None)), 0, "nothing playing leaves the seek bar empty");
    }

    #[cfg(windows)]
    #[test]
    fn the_bar_matches_the_committed_pictures() {
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        for (name, v, seeking) in [
            ("bar-playing.png", view(), None),
            ("bar-paused.png", BarView { state: PlayState::Paused, shuffle: true, ..view() }, None),
            ("bar-idle.png", BarView::idle(), None),
            ("bar-seeking.png", view(), Some(0.8)),
        ] {
            let mut f = Bitmap::new(1100, 100, WINDOW());
            let r = Rect::new(8, 12, 1084, BAR_H);
            gfx::panel(&mut f, r.x, r.y, r.w, r.h, RADIUS_PANEL, PANEL(), BORDER());
            draw(&mut f, &mut font, &icons, 100, r, &v, seeking);
            crate::gfx::tests::check(name, &f);
        }
    }
}
