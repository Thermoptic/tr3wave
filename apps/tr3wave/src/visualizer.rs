//! The visualizer on the player bar (PLAYERWIN): what the music is doing, seen as light. [`Analyzer`] turns
//! the last stretch of what was played into the bass, a beat and the loudness; [`draw`] paints it on the
//! bar as a glow along the top or the bottom edge and rings that spread from the play button, and sets how
//! far the colour of the heart, the play button and the time bar pulses, as much as the settings ask for.

use crate::theme::ACCENT;
use crate::widgets::Rect;
use tr3wave_draw::bitmap::mix;
use tr3wave_draw::Bitmap;

/// The bands of the spectrum, from the deepest bass to the highest treble.
pub const BANDS: usize = 48;
/// How many samples are looked at each time (a power of two).
pub const WINDOW: usize = 2048;
/// The most rings in the air at once.
pub const RINGS: usize = 6;
/// The lowest and the highest sound of the bands, in Hz.
const LOW_HZ: f32 = 40.0;
const HIGH_HZ: f32 = 16_000.0;
/// The bands below this many are the bass.
const BASS_BANDS: usize = 11;
/// How long a ring takes to spread out and die, in seconds.
const RING_SECS: f32 = 1.2;

/// A ring that spreads out from the play button.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ring {
    /// 0 when it is born, 1 when it is gone.
    pub age: f32,
    /// How strong the beat was that made it; 0 when the place is free.
    pub power: f32,
}

/// What the music is doing now.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// How loud each band is, 0 to 1 (a band that has been loud before is kept up a little: smoothing).
    pub bands: [f32; BANDS],
    /// How loud the bass is, 0 to 1.
    pub bass: f32,
    /// 1 when a beat has just come (a hit in the bass), falling back to 0.
    pub beat: f32,
    /// How far the colour of the heart, the play button and the time bar is lifted to a lighter shade, 0 to 1.
    pub flow: f32,
    /// The rings in the air.
    pub rings: [Ring; RINGS],
}

impl Default for Frame {
    fn default() -> Frame {
        Frame { bands: [0.0; BANDS], bass: 0.0, beat: 0.0, flow: 0.0, rings: [Ring::default(); RINGS] }
    }
}

impl Frame {
    /// Whether nothing shows any more: the sound has died away.
    pub fn is_silent(&self) -> bool {
        self.bass < 0.004 && self.beat < 0.004 && self.bands.iter().all(|&b| b < 0.004) && self.rings.iter().all(|r| r.power == 0.0)
    }

    /// How loud the music is: the bass most.
    pub fn energy(&self) -> f32 {
        0.55 * self.bass + 0.45 * self.bands.iter().sum::<f32>() / BANDS as f32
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
    /// How strongly the colour pulses now: 1 on a beat, then quickly down.
    pulse: f32,
    /// Seconds since the last beat, and since the last ring.
    since_beat: f32,
    since_ring: f32,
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
        // The bass, and a beat: a hit well over what the bass has been. A beat is judged on the newest
        // few milliseconds of the sound itself (low-passed, so a kick and not a hi-hat), not on the
        // spectrum, whose long window smears a hit and shows it late.
        let bass = now[..BASS_BANDS].iter().sum::<f32>() / BASS_BANDS as f32;
        let bass_raw = kick_level(samples, rate);
        self.since_beat += dt;
        self.since_ring += dt;
        let beat = bass_raw > self.bass_avg * 1.5 + 0.01 && self.since_beat > 0.14;
        if beat {
            self.frame.beat = 1.0;
            self.since_beat = 0.0;
        } else {
            self.frame.beat *= per_frame(0.82);
        }
        // The pulse jumps up with the hit and is gone again in a tenth of a second.
        self.pulse = if beat { 1.0 } else { self.pulse * per_frame(0.6) };
        self.bass_avg += (bass_raw - self.bass_avg) * (1.0 - per_frame(0.8));
        self.frame.bass = if bass >= self.frame.bass { bass } else { self.frame.bass * fall + bass * (1.0 - fall) };
        // Rings: one for every beat, and a gentle one now and then when the music is loud without any.
        for r in self.frame.rings.iter_mut().filter(|r| r.power > 0.0) {
            r.age += dt / RING_SECS;
            if r.age >= 1.0 {
                *r = Ring::default();
            }
        }
        let spawn = if beat {
            Some(0.55 + 0.45 * bass)
        } else if loud && self.since_ring > 1.1 && self.frame.bass > 0.2 {
            Some(0.4 * self.frame.bass)
        } else {
            None
        };
        if let Some(power) = spawn {
            if let Some(free) = self.frame.rings.iter_mut().find(|r| r.power == 0.0) {
                *free = Ring { age: 0.0, power: power.clamp(0.05, 1.0) };
                self.since_ring = 0.0;
            }
        }
        // The colour pulses with the music: lifted by a hit and by how much bass there is.
        self.frame.flow = (self.pulse + 0.1 * self.frame.bass).clamp(0.0, 1.0);
        &self.frame
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }
}

/// How loud the kick is right now: the level of the newest ~9 ms of the samples after a low-pass at
/// about 150 Hz.
fn kick_level(samples: &[f32], rate: u32) -> f32 {
    if rate == 0 || samples.is_empty() {
        return 0.0;
    }
    let a = 1.0 - (-std::f32::consts::TAU * 150.0 / rate as f32).exp();
    let from = samples.len().saturating_sub(1024);
    let tail = samples.len().saturating_sub((rate as usize * 9 / 1000).max(8));
    let (mut y, mut sum, mut n) = (0.0f32, 0.0f32, 0usize);
    for (i, &x) in samples[from..].iter().enumerate() {
        y += a * (x - y);
        if from + i >= tail {
            sum += y * y;
            n += 1;
        }
    }
    (sum / n.max(1) as f32).sqrt()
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
    /// A glow along the top edge.
    pub glow: bool,
    /// A glow along the bottom edge.
    pub bottom: bool,
    /// Rings that spread from the play button.
    pub rings: bool,
    /// The colour of the heart, the play button and the time bar pulses to the music.
    pub flow: bool,
    /// How big everything is: 1.0 is the usual.
    pub strength: f32,
    /// How much the bass counts: 0 not at all, 1 as it is, 2 twice as much.
    pub bass: f32,
}

impl Look {
    pub fn of(s: &tr3wave_core::config::Settings) -> Look {
        Look {
            glow: s.vis_glow,
            bottom: s.vis_bottom,
            rings: s.vis_rings,
            flow: s.vis_flow,
            strength: s.vis_strength.clamp(10, 300) as f32 / 100.0,
            bass: s.vis_bass.clamp(0, 200) as f32 / 100.0,
        }
    }

    pub fn any(&self) -> bool {
        self.glow || self.bottom || self.rings || self.flow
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

/// How much the effects show, 0 to 1: it follows how loud the music is (the bass most), flashes on every
/// beat, and every one of the look's settings changes it: strength lifts the whole thing, bass punch decides how
/// much the bass and the beats count. Quiet music hardly lights it; a loud hit lights it fully.
fn level(f: &Frame, look: &Look) -> f32 {
    let drive = f.energy() * (0.6 + 0.8 * look.bass) + f.beat * look.bass * 1.1;
    (drive * look.strength * 1.3).max(0.0).powf(1.2).clamp(0.0, 1.0)
}

/// Paints the visualizer on the bar `bar` (screen pixels) of `b`, behind what the bar shows. `centre` is
/// the middle of the play button.
pub fn draw(b: &mut Bitmap, bar: Rect, pct: i32, f: &Frame, look: &Look, centre: (i32, i32)) {
    if !look.any() || bar.w < 40 || bar.h < 20 {
        return;
    }
    // The whole width of the bar: it thins out to nothing at both ends instead of stopping.
    let area = Rect::new(bar.x, bar.y + 1, bar.w, bar.h - 2);
    let edge = Edge { left: bar.x, right: bar.x + bar.w, fade: (56 * pct / 100).max(8).min(bar.w / 3) };
    let c = colours();
    let i = level(f, look);
    if look.glow {
        draw_glow(b, area, pct, i, look, c, edge, true);
    }
    if look.bottom {
        draw_glow(b, area, pct, i, look, c, edge, false);
    }
    if look.rings {
        draw_rings(b, area, pct, f, look, c, centre);
    }
}

/// A glow along the top (or bottom) edge that rises and falls with the music: higher, brighter and further
/// in the louder it is, flashing on every beat.
#[allow(clippy::too_many_arguments)]
fn draw_glow(b: &mut Bitmap, a: Rect, pct: i32, i: f32, look: &Look, c: [u32; 3], edge: Edge, top: bool) {
    let reach = (0.35 + 0.9 * i) * (0.6 + 0.4 * look.strength.min(2.0));
    let depth = (28.0 * pct as f32 / 100.0 * reach).round() as i32;
    let y_of = |row: i32| if top { a.y + row } else { a.y + a.h - 1 - row };
    for row in 0..depth {
        let t = row as f32 / depth.max(1) as f32;
        let alpha = i * (1.0 - t) * (1.0 - t) * 0.7;
        for x in a.x..a.x + a.w {
            blend(b, x, y_of(row), along(c, (x - a.x) as f32 / a.w as f32), alpha * edge.at(x));
        }
    }
    // The bright line itself.
    for row in 0..2 {
        for x in a.x..a.x + a.w {
            blend(b, x, y_of(row), along(c, (x - a.x) as f32 / a.w as f32), (0.12 + 0.85 * i) * edge.at(x));
        }
    }
}

/// Rings that spread out from the middle of the play button, one for every beat, fading as they go.
fn draw_rings(b: &mut Bitmap, a: Rect, pct: i32, f: &Frame, look: &Look, c: [u32; 3], centre: (i32, i32)) {
    let scale = pct as f32 / 100.0;
    let weight = (0.4 + 0.6 * look.bass).min(1.6) * look.strength.clamp(0.4, 2.0);
    for ring in f.rings.iter().filter(|r| r.power > 0.0) {
        let radius = 24.0 * scale + ring.age * (a.h as f32 * 1.7);
        let thick = (3.0 + 4.0 * (1.0 - ring.age)) * scale;
        let alpha = ring.power * (1.0 - ring.age).powf(1.6) * 0.85 * weight;
        let colour = mix(c[0], c[2], ring.age);
        let reach = radius + thick + 6.0 * scale;
        let (x0, x1) = ((centre.0 as f32 - reach).floor() as i32, (centre.0 as f32 + reach).ceil() as i32);
        for x in x0.max(a.x)..x1.min(a.x + a.w) {
            for y in a.y..a.y + a.h {
                let d = ((x - centre.0) as f32).hypot((y - centre.1) as f32);
                let off = (d - radius).abs();
                let falloff = (1.0 - off / (thick + 6.0 * scale)).clamp(0.0, 1.0);
                blend(b, x, y, colour, alpha * falloff * falloff);
            }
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
    fn a_beat_sends_a_ring_that_spreads_and_dies() {
        let mut a = Analyzer::default();
        settle(&mut a, &sine(60.0, 44_100, WINDOW, 0.03), 44_100, 40);
        a.step(&sine(60.0, 44_100, WINDOW, 0.9), 44_100, 1.0 / 30.0, 0.5);
        let alive: Vec<Ring> = a.frame().rings.iter().copied().filter(|r| r.power > 0.0).collect();
        assert!(alive.iter().any(|r| r.age < 0.05 && r.power > 0.5), "a beat makes a new, strong ring: {alive:?}");
        settle(&mut a, &vec![0.0; WINDOW], 44_100, 12);
        let later: Vec<f32> = a.frame().rings.iter().filter(|r| r.power > 0.0).map(|r| r.age).collect();
        assert!(later.iter().all(|&g| g > 0.2), "the rings have spread: {later:?}");
        settle(&mut a, &vec![0.0; WINDOW], 44_100, 60);
        assert!(a.frame().rings.iter().all(|r| r.power == 0.0), "and are gone");
    }

    #[test]
    fn the_colour_pulses_with_the_bass_and_rests_in_silence() {
        let mut a = Analyzer::default();
        settle(&mut a, &vec![0.0; WINDOW], 44_100, 30);
        let quiet = a.frame().flow;
        assert_eq!(quiet, 0.0, "no music, no pulse");
        let loud = a.step(&sine(60.0, 44_100, WINDOW, 0.9), 44_100, 1.0 / 30.0, 0.5).flow;
        assert!(loud > 0.5, "a bass hit lifts the colour: {loud}");
        settle(&mut a, &vec![0.0; WINDOW], 44_100, 90);
        let later = a.frame().flow;
        assert!(later < 0.05, "and it settles again: {later}");
    }

    #[test]
    fn a_kick_at_the_very_end_of_the_window_is_a_beat_at_once() {
        let mut a = Analyzer::default();
        settle(&mut a, &vec![0.0; WINDOW], 44_100, 10);
        let mut w = vec![0.0f32; WINDOW];
        for (i, x) in w[WINDOW - 400..].iter_mut().enumerate() {
            *x = 0.8 * (std::f32::consts::TAU * 55.0 * i as f32 / 44_100.0).sin().max(-0.2);
        }
        let f = a.step(&w, 44_100, 1.0 / 30.0, 0.5).clone();
        assert_eq!(f.beat, 1.0, "the hit shows in the frame that has it");
        assert!(f.flow > 0.9, "and the colour pulses with it: {}", f.flow);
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

    const CENTRE: (i32, i32) = (200, 38);

    fn none() -> Look {
        Look { glow: false, bottom: false, rings: false, flow: false, strength: 1.0, bass: 1.0 }
    }

    /// A bar of one colour with a frame in it, drawn on, and what changed.
    fn painted(look: Look, f: &Frame) -> (Bitmap, Rect) {
        let mut b = Bitmap::new(400, 96, ground());
        let bar = Rect::new(8, 0, 384, 96);
        draw(&mut b, bar, 100, f, &look, CENTRE);
        (b, bar)
    }

    fn changed(b: &Bitmap, from: (i32, i32), to: (i32, i32)) -> usize {
        (from.0..to.0).flat_map(|x| (from.1..to.1).map(move |y| (x, y))).filter(|&(x, y)| b.get(x, y) != Some(ground())).count()
    }

    fn loud() -> Frame {
        let mut rings = [Ring::default(); RINGS];
        rings[0] = Ring { age: 0.25, power: 1.0 };
        rings[1] = Ring { age: 0.55, power: 0.8 };
        Frame { bands: [0.9; BANDS], bass: 0.9, beat: 1.0, flow: 0.1, rings }
    }

    #[test]
    fn nothing_is_drawn_unless_a_style_is_on() {
        let (b, _) = painted(none(), &loud());
        assert_eq!(changed(&b, (0, 0), (400, 96)), 0);
    }

    #[test]
    fn the_top_glow_hangs_from_the_top_the_bottom_glow_rises_from_the_foot() {
        let (b, _) = painted(Look { glow: true, ..none() }, &loud());
        assert!(changed(&b, (8, 0), (392, 8)) > 1000, "a glow at the top");
        assert_eq!(changed(&b, (8, 70), (392, 95)), 0, "none at the foot");
        let (b, _) = painted(Look { bottom: true, ..none() }, &loud());
        assert!(changed(&b, (8, 88), (392, 96)) > 1000, "a glow at the foot");
        assert_eq!(changed(&b, (8, 0), (392, 25)), 0, "none at the top");
    }

    #[test]
    fn the_rings_are_round_the_play_button_and_the_flow_draws_nothing_itself() {
        let (b, _) = painted(Look { rings: true, ..none() }, &loud());
        // A ring at 0.25 of the way: 24 + 0.25 * 94 * 1.7 = about 64 pixels from the middle.
        let on_ring = (0..96).filter(|&y| b.get(CENTRE.0 + 64, y) != Some(ground())).count();
        assert!(on_ring > 0, "a ring crosses the column 64 pixels from the button");
        assert_eq!(b.get(CENTRE.0 + 3, CENTRE.1 + 3), Some(ground()), "the button itself is clear");
        let (b, _) = painted(Look { flow: true, ..none() }, &loud());
        assert_eq!(changed(&b, (0, 0), (400, 96)), 0, "the pulsing colour is in the bar's own drawing, not here");
    }

    #[test]
    fn a_bigger_look_draws_more_and_a_bass_hit_draws_more_when_the_bass_counts() {
        let base = Look { glow: true, bottom: true, ..none() };
        let mid = Frame { bands: [0.35; BANDS], bass: 0.35, ..Frame::default() };
        let small = changed(&painted(Look { strength: 0.5, ..base }, &mid).0, (0, 0), (400, 96));
        let big = changed(&painted(Look { strength: 2.0, ..base }, &mid).0, (0, 0), (400, 96));
        assert!(big > small, "{big} against {small}");
        let hit = Frame { beat: 1.0, ..mid.clone() };
        let (with, without) = (Look { bass: 2.0, ..base }, Look { bass: 0.0, ..base });
        let a = changed(&painted(with, &hit).0, (0, 0), (400, 96));
        let b = changed(&painted(without, &hit).0, (0, 0), (400, 96));
        assert!(a > b, "with bass {a}, without {b}");
    }

    #[test]
    fn the_glow_follows_the_music_and_every_setting_changes_it() {
        let look = Look { glow: true, ..none() };
        let quiet = Frame { bands: [0.05; BANDS], bass: 0.05, ..Frame::default() };
        let steady = Frame { bands: [0.25; BANDS], bass: 0.3, ..Frame::default() };
        let hit = Frame { beat: 1.0, ..steady.clone() };
        assert!(level(&quiet, &look) < 0.12, "quiet music hardly lights it: {}", level(&quiet, &look));
        assert!(level(&steady, &look) > level(&quiet, &look) * 3.0, "louder, brighter");
        assert!(level(&hit, &look) > level(&steady, &look) + 0.25, "a beat flashes it");
        assert!(level(&steady, &Look { strength: 2.0, ..look }) > level(&steady, &Look { strength: 0.5, ..look }) * 2.0);
        let flash = |bass: f32| level(&hit, &Look { bass, ..look }) - level(&steady, &Look { bass, ..look });
        assert!(flash(2.0) > flash(0.0) + 0.1, "{} against {}", flash(2.0), flash(0.0));
        let lit = |f: &Frame| changed(&painted(look, f).0, (0, 0), (400, 96));
        assert!(lit(&hit) > lit(&quiet) * 2, "{} against {}", lit(&hit), lit(&quiet));
    }

    #[test]
    fn the_glows_thin_out_to_nothing_at_the_ends_of_the_bar_instead_of_stopping() {
        let look = Look { glow: true, bottom: true, strength: 1.5, ..none() };
        let (b, bar) = painted(look, &loud());
        let diff = |p: u32, q: u32| (0..3).map(|k| ((p >> (8 * k)) & 0xff).abs_diff((q >> (8 * k)) & 0xff) as usize).sum::<usize>();
        let ink = |x: i32| (0..96).map(|y| diff(b.get(x, y).unwrap(), ground())).sum::<usize>();
        assert_eq!(ink(bar.x), 0, "nothing at the very edge, where the corners round off");
        assert_eq!(ink(bar.x + bar.w - 1), 0);
        let steps: Vec<usize> = (0..7).map(|k| (0..8).map(|j| ink(bar.x + k * 8 + j)).sum()).collect();
        assert!(steps.windows(2).all(|w| w[1] > w[0]), "growing: {steps:?}");
    }
}
