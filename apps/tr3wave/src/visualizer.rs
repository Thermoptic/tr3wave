//! The visualizer on the player bar (PLAYERWIN): what the music is doing, seen. [`Analyzer`] turns the
//! last stretch of what was played into bands of the spectrum, the bass and a beat; [`draw`] paints it
//! behind the bar as bars, as waves or as a glow along the top edge, as much as the settings ask for.

use crate::theme::ACCENT;
use crate::widgets::Rect;
use tr3wave_draw::bitmap::mix;
use tr3wave_draw::Bitmap;

/// The bands of the spectrum, from the deepest bass to the highest treble.
pub const BANDS: usize = 48;
/// How many samples are looked at each time (a power of two).
pub const WINDOW: usize = 2048;
/// The points of the wave.
pub const WAVE: usize = 160;
/// The lowest and the highest sound of the bands, in Hz.
const LOW_HZ: f32 = 40.0;
const HIGH_HZ: f32 = 16_000.0;
/// The bands below this many are the bass.
const BASS_BANDS: usize = 11;

/// What the music is doing now.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// How loud each band is, 0 to 1 (a band that has been loud before is kept up a little: smoothing).
    pub bands: [f32; BANDS],
    /// How loud the bass is, 0 to 1.
    pub bass: f32,
    /// 1 when a beat has just come (a hit in the bass), falling back to 0.
    pub beat: f32,
    /// The wave as it is now, -1 to 1.
    pub wave: [f32; WAVE],
}

impl Default for Frame {
    fn default() -> Frame {
        Frame { bands: [0.0; BANDS], bass: 0.0, beat: 0.0, wave: [0.0; WAVE] }
    }
}

impl Frame {
    /// Whether nothing shows any more: the sound has died away.
    pub fn is_silent(&self) -> bool {
        self.bass < 0.004 && self.beat < 0.004 && self.bands.iter().all(|&b| b < 0.004) && self.wave.iter().all(|&w| w.abs() < 0.004)
    }
}

/// Turns samples into [`Frame`]s, one after another: it keeps what it needs to tell a beat and to
/// level the volume out.
#[derive(Debug, Default)]
pub struct Analyzer {
    frame: Frame,
    /// The loudest a band has been lately: the spectrum is shown against it, so a quiet song is as lively as a loud one.
    peak: f32,
    /// The bass as it is on average, to tell a hit from a steady note.
    bass_avg: f32,
    /// The loudest the wave has been lately.
    wave_peak: f32,
    /// Seconds since the last beat.
    since_beat: f32,
}

impl Analyzer {
    /// The next frame, from the last [`WINDOW`] samples played (mono, oldest first) at `rate` Hz, `dt`
    /// seconds after the one before. `smooth` (0 to 0.95) is how slowly a band falls back.
    pub fn step(&mut self, samples: &[f32], rate: u32, dt: f32, smooth: f32) -> &Frame {
        let dt = dt.clamp(0.001, 0.25);
        let per_frame = |x: f32| x.powf(dt * 30.0);
        let loud = samples.iter().any(|s| s.abs() > 1e-5);
        let mags = if loud && rate > 0 { spectrum(samples) } else { [0.0; WINDOW / 2] };
        // The bands: the loudest bin in each, tilted up a little towards the treble (music has far more bass).
        let nyquist = rate as f32 / 2.0;
        let high = HIGH_HZ.min(nyquist * 0.95).max(LOW_HZ * 2.0);
        let bin_hz = (rate as f32 / WINDOW as f32).max(1.0);
        let mut raw = [0.0f32; BANDS];
        for (i, r) in raw.iter_mut().enumerate() {
            let edge = |k: usize| LOW_HZ * (high / LOW_HZ).powf(k as f32 / BANDS as f32);
            let (lo, hi) = (edge(i) / bin_hz, edge(i + 1) / bin_hz);
            let first = lo.floor() as usize;
            let last = (hi.ceil() as usize).max(first + 1).min(WINDOW / 2 - 1);
            let m = mags[first.min(WINDOW / 2 - 1)..=last].iter().cloned().fold(0.0, f32::max);
            *r = m * (1.0 + 2.0 * i as f32 / BANDS as f32);
        }
        let top = raw.iter().cloned().fold(0.0, f32::max);
        self.peak = (self.peak * per_frame(0.992)).max(top).max(1e-3);
        let fall = per_frame(smooth.clamp(0.0, 0.95));
        let mut now = [0.0f32; BANDS];
        for i in 0..BANDS {
            now[i] = if loud { (raw[i] / self.peak).clamp(0.0, 1.0).sqrt() } else { 0.0 };
            let held = self.frame.bands[i];
            // Up at once, down as slowly as smoothing says.
            self.frame.bands[i] = if now[i] >= held { now[i] } else { held * fall + now[i] * (1.0 - fall) };
        }
        // The bass, and a beat: a hit well over what the bass has been, judged on the sound itself and
        // not on the levelled bands, which a loud hit lifts too.
        let bass = now[..BASS_BANDS].iter().sum::<f32>() / BASS_BANDS as f32;
        let bass_raw = raw[..BASS_BANDS].iter().sum::<f32>() / BASS_BANDS as f32;
        self.since_beat += dt;
        if bass_raw > self.bass_avg * 1.35 + 1e-4 && bass > 0.15 && self.since_beat > 0.14 {
            self.frame.beat = 1.0;
            self.since_beat = 0.0;
        } else {
            self.frame.beat *= per_frame(0.82);
        }
        self.bass_avg += (bass_raw - self.bass_avg) * (1.0 - per_frame(0.9));
        self.frame.bass = if bass >= self.frame.bass { bass } else { self.frame.bass * fall + bass * (1.0 - fall) };
        // The wave: the end of the window, levelled.
        let tail = &samples[samples.len().saturating_sub(WAVE * 8)..];
        let peak = tail.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        self.wave_peak = (self.wave_peak * per_frame(0.99)).max(peak).max(0.02);
        for (i, w) in self.frame.wave.iter_mut().enumerate() {
            let s = tail.get(i * 8).copied().unwrap_or(0.0);
            *w = if loud { (s / self.wave_peak).clamp(-1.0, 1.0) } else { 0.0 };
        }
        &self.frame
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }
}

/// How loud each frequency of the last [`WINDOW`] samples is (the first half of the bins).
fn spectrum(samples: &[f32]) -> [f32; WINDOW / 2] {
    let mut re = vec![0.0f32; WINDOW];
    let mut im = vec![0.0f32; WINDOW];
    let from = samples.len().saturating_sub(WINDOW);
    for (i, s) in samples[from..].iter().enumerate() {
        // A Hann window, so that the edges of the stretch do not smear the spectrum.
        let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (WINDOW as f32 - 1.0)).cos();
        re[i] = s * w;
    }
    fft(&mut re, &mut im);
    let mut out = [0.0f32; WINDOW / 2];
    for (i, o) in out.iter_mut().enumerate() {
        *o = (re[i] * re[i] + im[i] * im[i]).sqrt() / WINDOW as f32;
    }
    out
}

/// A fast Fourier transform in place; the length is a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    // Bit-reversed order.
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -std::f32::consts::TAU / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f32).cos(), (ang * k as f32).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// What to draw and how much of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub bars: bool,
    pub scope: bool,
    pub glow: bool,
    /// How big everything is: 1.0 is the usual.
    pub strength: f32,
    /// How much the bass counts: 0 not at all, 1 as it is, 2 twice as much.
    pub bass: f32,
}

impl Look {
    pub fn of(s: &tr3wave_core::config::Settings) -> Look {
        Look {
            bars: s.vis_bars,
            scope: s.vis_scope,
            glow: s.vis_glow,
            strength: s.vis_strength.clamp(10, 300) as f32 / 100.0,
            bass: s.vis_bass.clamp(0, 200) as f32 / 100.0,
        }
    }

    pub fn any(&self) -> bool {
        self.bars || self.scope || self.glow
    }
}

/// The colours the visualizer is drawn in: the start, the middle and the end of the accent's gradient (all
/// the accent in a theme that has none).
fn colours() -> [u32; 3] {
    match crate::theme::gradient_for(ACCENT()) {
        Some((from, to)) => [from, mix(from, to, 0.5), to],
        None => [ACCENT(); 3],
    }
}

/// How the effect thins out towards the left and right edges of the bar, so that it never ends in a
/// hard line, and nothing reaches the rounded corners.
#[derive(Debug, Clone, Copy)]
struct Edge {
    left: i32,
    right: i32,
    fade: i32,
}

impl Edge {
    /// 0 at the very edge, 1 from `fade` pixels in; smooth between.
    fn at(&self, x: i32) -> f32 {
        let d = (x - self.left).min(self.right - 1 - x).max(0) as f32;
        let t = (d / self.fade.max(1) as f32).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

fn blend(b: &mut Bitmap, x: i32, y: i32, color: u32, alpha: f32) {
    if alpha <= 0.002 {
        return;
    }
    if let Some(under) = b.get(x, y) {
        b.set(x, y, mix(under, color, alpha.min(1.0)));
    }
}

/// The colour `t` (0 to 1) of the way along the three colours.
fn along(c: [u32; 3], t: f32) -> u32 {
    if t < 0.5 {
        mix(c[0], c[1], t * 2.0)
    } else {
        mix(c[1], c[2], (t - 0.5) * 2.0)
    }
}

/// Paints the visualizer on the bar `bar` (screen pixels) of `b`, behind what the bar shows.
pub fn draw(b: &mut Bitmap, bar: Rect, pct: i32, f: &Frame, look: &Look) {
    if !look.any() || bar.w < 40 || bar.h < 20 {
        return;
    }
    // The whole width of the bar: it thins out to nothing at both ends instead of stopping.
    let area = Rect::new(bar.x, bar.y + 1, bar.w, bar.h - 2);
    let edge = Edge { left: bar.x, right: bar.x + bar.w, fade: (56 * pct / 100).max(8).min(bar.w / 3) };
    let c = colours();
    // A hit in the bass makes everything a little bigger, as much as the bass counts.
    let punch = 1.0 + look.bass * f.beat * 0.55;
    if look.glow {
        draw_glow(b, area, pct, f, look, c, edge);
    }
    if look.bars {
        draw_bars(b, area, f, look, c, punch, edge);
    }
    if look.scope {
        draw_scope(b, area, f, look, c, punch, edge);
    }
}

/// Bars along the foot of the bar, one to each band; the bass bands take more of the look's bass.
fn draw_bars(b: &mut Bitmap, a: Rect, f: &Frame, look: &Look, c: [u32; 3], punch: f32, edge: Edge) {
    let gap = (a.w / BANDS as i32 / 6).max(1);
    let w = ((a.w - gap * (BANDS as i32 - 1)) / BANDS as i32).max(1);
    let used = BANDS as i32 * (w + gap) - gap;
    let x0 = a.x + (a.w - used) / 2;
    let top_alpha = 0.06 * look.strength.clamp(0.5, 1.6);
    let foot_alpha = 0.34 * look.strength.clamp(0.5, 1.6);
    for (i, &v) in f.bands.iter().enumerate() {
        let weight = 1.0 + look.bass * (1.0 - i as f32 / BASS_BANDS as f32).max(0.0) * 0.8;
        let level = (v * weight * look.strength * punch).clamp(0.0, 1.0);
        let h = (level * a.h as f32 * 0.8).round() as i32;
        let x = x0 + i as i32 * (w + gap);
        for k in 0..h {
            let t = k as f32 / (a.h as f32 * 0.8);
            let alpha = foot_alpha + (top_alpha - foot_alpha) * t.min(1.0);
            let colour = mix(c[2], c[0], t.min(1.0));
            let y = a.y + a.h - 1 - k;
            for xx in x..x + w {
                blend(b, xx, y, colour, alpha * edge.at(xx));
            }
        }
    }
}

/// Three waves across the bar: the wave as it is, and two fainter ones that follow it.
fn draw_scope(b: &mut Bitmap, a: Rect, f: &Frame, look: &Look, c: [u32; 3], punch: f32, edge: Edge) {
    let mid = a.y as f32 + a.h as f32 / 2.0;
    let half = a.h as f32 * 0.36;
    let lines: [(f32, i32, f32, i32); 3] = [(1.0, 0, 0.8, 2), (0.6, 37, 0.45, 1), (0.35, 91, 0.28, 1)];
    for (scale, shift, alpha, thick) in lines {
        let amp = half * scale * (0.35 + 0.65 * look.strength.min(2.0)) * punch;
        let at = |x: i32| -> f32 {
            let pos = (x - a.x) as f32 / a.w.max(1) as f32 * (WAVE as f32 - 1.0);
            let (i, frac) = (pos.floor() as usize, pos.fract());
            let s = |k: usize| f.wave[(k + shift as usize * WAVE / 160) % WAVE];
            let (p, q) = (s(i), s((i + 1).min(WAVE - 1)));
            // Never out of the bar, however loud.
            (mid - (p + (q - p) * frac) * amp).clamp(a.y as f32, (a.y + a.h - 2) as f32)
        };
        let mut last = at(a.x);
        for x in a.x..a.x + a.w {
            let y = at(x);
            let (lo, hi) = (y.min(last).floor() as i32, y.max(last).ceil() as i32);
            let colour = along(c, (x - a.x) as f32 / a.w as f32);
            for yy in lo..=hi + thick - 1 {
                blend(b, x, yy, colour, alpha * edge.at(x));
            }
            last = y;
        }
    }
}

/// How much the glow shows, 0 to 1: it follows how loud the music is (the bass most), flashes on every
/// beat, and every one of the look's settings changes it: strength lifts the whole thing, bass punch decides how
/// much the bass and the beats count. Quiet music hardly lights it; a loud hit lights it fully.
fn glow_level(f: &Frame, look: &Look) -> f32 {
    let mean = f.bands.iter().sum::<f32>() / BANDS as f32;
    let energy = 0.55 * f.bass + 0.45 * mean;
    let drive = energy * (0.6 + 0.8 * look.bass) + f.beat * look.bass * 1.1;
    (drive * look.strength * 1.3).max(0.0).powf(1.2).clamp(0.0, 1.0)
}

/// A glow along the top edge that rises and falls with the music: higher, brighter and further down the
/// louder it is, flashing on every beat.
fn draw_glow(b: &mut Bitmap, a: Rect, pct: i32, f: &Frame, look: &Look, c: [u32; 3], edge: Edge) {
    let i = glow_level(f, look);
    let reach = (0.35 + 0.9 * i) * (0.6 + 0.4 * look.strength.min(2.0));
    let depth = (28.0 * pct as f32 / 100.0 * reach).round() as i32;
    for row in 0..depth {
        let t = row as f32 / depth.max(1) as f32;
        let alpha = i * (1.0 - t) * (1.0 - t) * 0.7;
        for x in a.x..a.x + a.w {
            blend(b, x, a.y + row, along(c, (x - a.x) as f32 / a.w as f32), alpha * edge.at(x));
        }
    }
    // The bright line itself.
    for row in 0..2 {
        for x in a.x..a.x + a.w {
            blend(b, x, a.y + row, along(c, (x - a.x) as f32 / a.w as f32), (0.12 + 0.85 * i) * edge.at(x));
        }
    }
}

/// The colour of the panel the visualizer is drawn on, for the tests.
#[cfg(test)]
fn ground() -> u32 {
    crate::theme::PANEL()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, rate: u32, n: usize, amp: f32) -> Vec<f32> {
        (0..n).map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin()).collect()
    }

    fn settle(a: &mut Analyzer, samples: &[f32], rate: u32, times: usize) {
        for _ in 0..times {
            a.step(samples, rate, 1.0 / 30.0, 0.5);
        }
    }

    #[test]
    fn the_fft_finds_the_frequency_of_a_sine() {
        let s = sine(1000.0, 44_100, WINDOW, 0.8);
        let m = spectrum(&s);
        let best = (1..WINDOW / 2).max_by(|&a, &b| m[a].partial_cmp(&m[b]).unwrap()).unwrap();
        let hz = best as f32 * 44_100.0 / WINDOW as f32;
        assert!((hz - 1000.0).abs() < 30.0, "found {hz} Hz");
    }

    #[test]
    fn a_deep_note_lights_the_low_bands_and_a_high_one_the_high_bands() {
        let mut a = Analyzer::default();
        settle(&mut a, &sine(60.0, 44_100, WINDOW, 0.7), 44_100, 30);
        let f = a.frame().clone();
        let low: f32 = f.bands[..BASS_BANDS].iter().sum();
        let high: f32 = f.bands[BANDS - 12..].iter().sum();
        assert!(low > high * 3.0, "bass {low} against treble {high}");
        assert!(f.bass > 0.3, "the bass reads {}", f.bass);
        let mut a = Analyzer::default();
        settle(&mut a, &sine(8000.0, 44_100, WINDOW, 0.7), 44_100, 30);
        let f = a.frame();
        let (low, high): (f32, f32) = (f.bands[..BASS_BANDS].iter().sum(), f.bands[BANDS - 16..].iter().sum());
        assert!(high > low * 3.0, "treble {high} against bass {low}");
    }

    #[test]
    fn a_hit_in_the_bass_after_a_quiet_stretch_is_a_beat_and_it_dies_away() {
        let mut a = Analyzer::default();
        let quiet = sine(60.0, 44_100, WINDOW, 0.03);
        settle(&mut a, &quiet, 44_100, 40);
        assert!(a.frame().beat < 0.2, "a steady quiet note is no beat");
        let hit = sine(60.0, 44_100, WINDOW, 0.9);
        let beat = a.step(&hit, 44_100, 1.0 / 30.0, 0.5).beat;
        assert!(beat > 0.9, "the hit is a beat: {beat}");
        settle(&mut a, &hit, 44_100, 30);
        assert!(a.frame().beat < 0.3, "a note that goes on is not a beat for ever: {}", a.frame().beat);
    }

    #[test]
    fn silence_brings_everything_down_to_nothing() {
        let mut a = Analyzer::default();
        settle(&mut a, &sine(200.0, 44_100, WINDOW, 0.8), 44_100, 20);
        assert!(!a.frame().is_silent());
        settle(&mut a, &vec![0.0; WINDOW], 44_100, 200);
        assert!(a.frame().is_silent(), "{:?}", a.frame().bass);
    }

    #[test]
    fn more_smoothing_makes_the_bands_fall_slower() {
        let loud = sine(200.0, 44_100, WINDOW, 0.8);
        let fall = |smooth: f32| {
            let mut a = Analyzer::default();
            for _ in 0..20 {
                a.step(&loud, 44_100, 1.0 / 30.0, smooth);
            }
            for _ in 0..4 {
                a.step(&vec![0.0; WINDOW], 44_100, 1.0 / 30.0, smooth);
            }
            a.frame().bands.iter().sum::<f32>()
        };
        assert!(fall(0.9) > fall(0.1) * 2.0, "{} against {}", fall(0.9), fall(0.1));
    }

    /// A bar of one colour with a frame in it, drawn on, and what changed.
    fn painted(look: Look, f: &Frame) -> (Bitmap, Rect) {
        let mut b = Bitmap::new(400, 96, ground());
        let bar = Rect::new(8, 0, 384, 96);
        draw(&mut b, bar, 100, f, &look);
        (b, bar)
    }

    fn changed(b: &Bitmap, from: (i32, i32), to: (i32, i32)) -> usize {
        (from.0..to.0).flat_map(|x| (from.1..to.1).map(move |y| (x, y))).filter(|&(x, y)| b.get(x, y) != Some(ground())).count()
    }

    fn loud() -> Frame {
        Frame { bands: [0.9; BANDS], bass: 0.9, beat: 1.0, wave: std::array::from_fn(|i| (i as f32 * 0.3).sin()) }
    }

    #[test]
    fn every_style_thins_out_to_nothing_at_the_ends_of_the_bar_instead_of_stopping() {
        let look = Look { bars: true, scope: true, glow: true, strength: 1.5, bass: 1.0 };
        let (b, bar) = painted(look, &loud());
        // How much a column differs from the bare panel, in all its pixels.
        let diff = |p: u32, q: u32| (0..3).map(|k| ((p >> (8 * k)) & 0xff).abs_diff((q >> (8 * k)) & 0xff) as usize).sum::<usize>();
        let ink = |x: i32| (0..96).map(|y| diff(b.get(x, y).unwrap(), ground())).sum::<usize>();
        assert_eq!(ink(bar.x), 0, "nothing at the very edge, where the corners round off");
        assert_eq!(ink(bar.x + bar.w - 1), 0);
        let (near, far) = (ink(bar.x + 6), ink(bar.x + 120));
        assert!(near < far, "faint near the edge, full further in: {near} against {far}");
        // And it does not stop at a line: seen in steps of eight columns (the bars have gaps) it grows steadily.
        let steps: Vec<usize> = (0..7).map(|k| (0..8).map(|j| ink(bar.x + k * 8 + j)).sum()).collect();
        assert!(steps.windows(2).all(|w| w[1] > w[0]), "growing: {steps:?}");
    }

    #[test]
    fn the_glow_follows_the_music_and_every_setting_changes_it() {
        let look = Look { bars: false, scope: false, glow: true, strength: 1.0, bass: 1.0 };
        let level = |f: &Frame, l: &Look| glow_level(f, l);
        let quiet = Frame { bands: [0.05; BANDS], bass: 0.05, beat: 0.0, wave: [0.0; WAVE] };
        let steady = Frame { bands: [0.25; BANDS], bass: 0.3, beat: 0.0, wave: [0.0; WAVE] };
        let hit = Frame { beat: 1.0, ..steady.clone() };
        assert!(level(&quiet, &look) < 0.12, "quiet music hardly lights it: {}", level(&quiet, &look));
        assert!(level(&steady, &look) > level(&quiet, &look) * 3.0, "louder, brighter");
        assert!(level(&hit, &look) > level(&steady, &look) + 0.25, "a beat flashes it");
        // Strength lifts it, and a bigger bass punch makes a hit count for more.
        assert!(level(&steady, &Look { strength: 2.0, ..look }) > level(&steady, &Look { strength: 0.5, ..look }) * 2.0);
        let flash = |bass: f32| level(&hit, &Look { bass, ..look }) - level(&steady, &Look { bass, ..look });
        assert!(flash(2.0) > flash(0.0) + 0.1, "{} against {}", flash(2.0), flash(0.0));
        // And it shows: more of the bar is lit by a hit than by quiet.
        let lit = |f: &Frame| changed(&painted(look, f).0, (0, 0), (400, 96));
        assert!(lit(&hit) > lit(&quiet) * 2, "{} against {}", lit(&hit), lit(&quiet));
    }

    #[test]
    fn nothing_is_drawn_unless_a_style_is_on() {
        let off = Look { bars: false, scope: false, glow: false, strength: 1.0, bass: 1.0 };
        let (b, _) = painted(off, &loud());
        assert_eq!(changed(&b, (0, 0), (400, 96)), 0);
    }

    #[test]
    fn the_bars_rise_from_the_foot_the_glow_hangs_from_the_top_and_the_waves_cross_the_middle() {
        let base = Look { bars: false, scope: false, glow: false, strength: 1.0, bass: 1.0 };
        let (b, _) = painted(Look { bars: true, ..base }, &loud());
        assert!(changed(&b, (8, 60), (392, 95)) > 2000, "bars at the foot");
        assert_eq!(changed(&b, (8, 0), (392, 8)), 0, "none at the top");
        let (b, _) = painted(Look { glow: true, ..base }, &loud());
        assert!(changed(&b, (8, 0), (392, 8)) > 1000, "a glow at the top");
        assert_eq!(changed(&b, (8, 70), (392, 95)), 0, "none at the foot");
        let (b, _) = painted(Look { scope: true, ..base }, &loud());
        assert!(changed(&b, (8, 20), (392, 76)) > 300, "waves across the middle");
    }

    #[test]
    fn a_bigger_look_draws_more_and_a_bass_hit_draws_more_when_the_bass_counts() {
        let base = Look { bars: true, scope: false, glow: false, strength: 1.0, bass: 1.0 };
        let mid = Frame { bands: [0.35; BANDS], bass: 0.35, beat: 0.0, wave: [0.0; WAVE] };
        let small = changed(&painted(Look { strength: 0.5, ..base }, &mid).0, (0, 0), (400, 96));
        let big = changed(&painted(Look { strength: 2.0, ..base }, &mid).0, (0, 0), (400, 96));
        assert!(big > small * 3 / 2, "{big} against {small}");
        let hit = Frame { beat: 1.0, ..mid.clone() };
        let (with, without) = (Look { bass: 2.0, ..base }, Look { bass: 0.0, ..base });
        let a = changed(&painted(with, &hit).0, (0, 0), (400, 96));
        let b = changed(&painted(without, &hit).0, (0, 0), (400, 96));
        assert!(a > b, "with bass {a}, without {b}");
    }
}
