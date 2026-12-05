//! TrueType text for the playlist, menus and vector skins (fontdue).
//! Characters the font lacks come from a system font that has them,
//! found through fontconfig, the registry on Windows, or (later) CoreText
//! on macOS.

use std::collections::HashMap;
use std::path::PathBuf;
use tr3wave_draw::bitmap::mix;
use tr3wave_draw::Bitmap;

#[cfg(linux_like)]
mod fontconfig;
#[cfg(linux_like)]
use fontconfig as system;
#[cfg(target_os = "macos")]
mod coretext;
#[cfg(target_os = "macos")]
use coretext as system;
#[cfg(any(windows, test))]
mod windows;
#[cfg(windows)]
use windows as system;

/// The typefaces offered under Preferences > Font: the ones for reading text,
/// and the ones for a terminal (fixed width). Only those the system has are listed.
pub const TEXT_FONTS: &[&str] = &[
    "Segoe UI",
    "Calibri",
    "Arial",
    "Verdana",
    "Tahoma",
    "Trebuchet MS",
    "Candara",
    "Corbel",
    "Bahnschrift",
    "Georgia",
    "Cambria",
    "Noto Sans",
    "Inter",
    "Pixelify Sans",
];
pub const TERMINAL_FONTS: &[&str] = &[
    "Cascadia Mono",
    "Cascadia Code",
    "Consolas",
    "Lucida Console",
    "Courier New",
    "JetBrains Mono",
    "Fira Code",
    "Fira Mono",
    "Source Code Pro",
    "IBM Plex Mono",
    "Hack",
    "Roboto Mono",
    "Ubuntu Mono",
    "DejaVu Sans Mono",
    "Inconsolata",
];

/// Typefaces that come with the program, so they are offered on any system
/// (JetBrains Mono and Pixelify Sans, both under the SIL Open Font License: see `assets/fonts`).
const BUNDLED: &[(&str, &[u8])] = &[
    ("JetBrains Mono", include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")),
    ("Pixelify Sans", include_bytes!("../assets/fonts/PixelifySans-Regular.ttf")),
];

fn bundled(family: &str) -> Option<&'static [u8]> {
    BUNDLED.iter().find(|(name, _)| name.eq_ignore_ascii_case(family)).map(|&(_, data)| data)
}

/// The offered typefaces that the program or the system has, as (family, is a terminal one).
pub fn available() -> Vec<(String, bool)> {
    let has = |name: &str| bundled(name).is_some() || system::family(name).is_some();
    let text = TEXT_FONTS.iter().filter(|n| has(n)).map(|n| (n.to_string(), false));
    let terminal = TERMINAL_FONTS.iter().filter(|n| has(n)).map(|n| (n.to_string(), true));
    text.chain(terminal).collect()
}

/// The font files in `dirs` that can be chosen: TrueType and OpenType.
/// Of two with the same name, the one in the earlier folder wins.
#[cfg(test)]
pub fn installed(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    let mut v: Vec<PathBuf> = dirs
        .iter()
        .flat_map(|dir| std::fs::read_dir(dir).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| ["ttf", "otf", "ttc"].iter().any(|x| e.eq_ignore_ascii_case(x))))
        .filter(|p| seen.insert(p.file_name().map(|n| n.to_ascii_lowercase())))
        .collect();
    let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    v.sort_by(|a, b| tr3wave_core::text::natural_cmp(&name(a), &name(b)));
    v
}

/// How text is drawn: the plain way (the default), or with one or more of the refinements chosen
/// under Preferences > Font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextStyle {
    /// Letters on thirds of a pixel: even spaces, no letters running together.
    pub even_spacing: bool,
    /// The red, green and blue parts of a pixel used one by one (ClearType-like).
    pub cleartype: bool,
    /// Thin strokes drawn darker.
    pub stronger: bool,
    /// No antialiasing: every pixel of a letter is all ink or none, which suits pixel fonts.
    pub aliased: bool,
}

thread_local! {
    /// The way text is drawn now. The window and its dialogs are drawn on one thread.
    static STYLE: std::cell::Cell<TextStyle> = const { std::cell::Cell::new(TextStyle { even_spacing: false, cleartype: false, stronger: false, aliased: false }) };
}

/// Draws text in `style` from now on.
pub fn set_style(style: TextStyle) {
    STYLE.set(style);
}

/// The way the settings ask text to be drawn.
pub fn style_of(s: &tr3wave_core::config::Settings) -> TextStyle {
    TextStyle { even_spacing: s.font_even_spacing, cleartype: s.font_cleartype, stronger: s.font_stronger, aliased: !s.font_antialias }
}

pub struct Font {
    /// The font itself first, then system fonts picked up for missing
    /// characters.
    faces: Vec<fontdue::Font>,
    /// The system font files already among `faces`.
    files: HashMap<PathBuf, usize>,
    /// Which face draws each character met so far; `None` when none can.
    face_of: HashMap<char, Option<usize>>,
    cache: HashMap<(char, u32), (fontdue::Metrics, Vec<u8>)>,
    /// The same glyphs as red, green and blue parts of each pixel, for the refined ways of drawing.
    sub_cache: HashMap<(char, u32), (fontdue::Metrics, Vec<u8>)>,
}

/// Whether `face` draws `c`: maps it to a glyph with an outline. A font
/// fontdue cannot read the outlines of (ttf-parser 0.25 drops them all
/// when `loca` has 65536 entries) maps characters to empty glyphs.
fn draws(face: &fontdue::Font, c: char) -> bool {
    face.lookup_glyph_index(c) != 0 && (c.is_whitespace() || face.metrics(c, 16.0).width > 0)
}

fn parse(data: Vec<u8>, what: &str) -> Option<fontdue::Font> {
    fontdue::Font::from_bytes(data, fontdue::FontSettings::default()).map_err(|e| log::warn!("cannot parse font {what}: {e}")).ok()
}

impl Font {
    fn new(face: Option<fontdue::Font>) -> Font {
        if face.is_none() {
            log::warn!("no usable TrueType font found; text will be blank");
        }
        Font {
            faces: face.into_iter().collect(),
            files: HashMap::new(),
            face_of: HashMap::new(),
            cache: HashMap::new(),
            sub_cache: HashMap::new(),
        }
    }

    pub fn load(family: &str) -> Font {
        Font::new([family, "sans-serif", "DejaVu Sans"].iter().find_map(|f| {
            if let Some(face) = bundled(f).and_then(|data| parse(data.to_vec(), f)) {
                return Some(face);
            }
            let path = system::family(f)?;
            parse(std::fs::read(&path).ok()?, &path.display().to_string())
        }))
    }

    #[cfg(test)]
    /// A font from a font file's bytes, or the system's sans-serif font.
    pub fn from_data(data: &[u8]) -> Font {
        match parse(data.to_vec(), "from the skin") {
            Some(face) => Font::new(Some(face)),
            None => Font::load("sans-serif"),
        }
    }

    /// The face that draws `c`, looking for a system font the first time
    /// the font itself lacks it.
    fn face(&mut self, c: char) -> Option<usize> {
        if let Some(&f) = self.face_of.get(&c) {
            return f;
        }
        let f = self.faces.iter().position(|f| draws(f, c)).or_else(|| self.system_face(c));
        self.face_of.insert(c, f);
        f
    }

    fn system_face(&mut self, c: char) -> Option<usize> {
        if c.is_control() || self.faces.is_empty() {
            return None;
        }
        let candidates = system::for_char(c);
        let found = candidates.into_iter().find_map(|path| self.system_file(path).filter(|&i| draws(&self.faces[i], c)));
        log::debug!("system font for {c:?}: {:?}", found.and_then(|i| self.files.iter().find(|(_, &f)| f == i).map(|(p, _)| p)));
        found
    }

    /// The face of a system font file, read the first time.
    fn system_file(&mut self, path: PathBuf) -> Option<usize> {
        if let Some(&i) = self.files.get(&path) {
            return Some(i);
        }
        let face = parse(std::fs::read(&path).ok()?, &path.display().to_string())?;
        self.faces.push(face);
        self.files.insert(path, self.faces.len() - 1);
        Some(self.faces.len() - 1)
    }

    fn glyph(&mut self, c: char, px: u32) -> Option<&(fontdue::Metrics, Vec<u8>)> {
        // A character no font has still takes the font's own (blank) glyph.
        let i = self.face(c).or((!self.faces.is_empty()).then_some(0))?;
        let face = &self.faces[i];
        if self.cache.len() > 4096 {
            self.cache.clear();
        }
        Some(self.cache.entry((c, px)).or_insert_with(|| face.rasterize(c, px as f32)))
    }

    /// A glyph as three coverages to each pixel (red, green, blue), left to right.
    fn glyph_sub(&mut self, c: char, px: u32) -> Option<&(fontdue::Metrics, Vec<u8>)> {
        let i = self.face(c).or((!self.faces.is_empty()).then_some(0))?;
        let face = &self.faces[i];
        if self.sub_cache.len() > 4096 {
            self.sub_cache.clear();
        }
        Some(self.sub_cache.entry((c, px)).or_insert_with(|| face.rasterize_subpixel(c, px as f32)))
    }

    pub fn ascent(&self, px: u32) -> i32 {
        self.ascent_at(px as f32)
    }

    fn ascent_at(&self, size: f32) -> i32 {
        self.faces.first().and_then(|f| f.horizontal_line_metrics(size)).map(|m| m.ascent.round() as i32).unwrap_or(size.round() as i32)
    }

    pub fn width(&mut self, text: &str, px: u32) -> i32 {
        self.width_at(text, px as f32)
    }

    /// The width of `text` `size` pixels tall, which need not be whole.
    pub fn width_at(&mut self, text: &str, size: f32) -> i32 {
        let (px, step) = raster(size);
        (text.chars().map(|c| self.glyph(c, px).map(|g| g.0.advance_width).unwrap_or(0.0)).sum::<f32>() * step).round() as i32
    }

    /// Draws `text` with its top at `y`, clipped to `clip_x..clip_x+clip_w`.
    /// Returns the x after the last glyph.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, b: &mut Bitmap, x: i32, y: i32, text: &str, px: u32, color: u32, clip_x: i32, clip_w: i32) -> i32 {
        let baseline = y + self.ascent(px);
        self.draw_at(b, x, baseline, text, px as f32, color, clip_x, clip_w)
    }

    /// Draws `text` `size` pixels tall on `baseline`. A size that is not
    /// whole, as a skin's at x1.5, is drawn with the glyphs of the nearest
    /// whole size, which keeps pixel fonts sharp, spaced as at `size`, so
    /// that the text keeps its length against the rest of the window.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_at(&mut self, b: &mut Bitmap, x: i32, baseline: i32, text: &str, size: f32, color: u32, clip_x: i32, clip_w: i32) -> i32 {
        let style = STYLE.get();
        if style.even_spacing || style.cleartype || style.stronger {
            return self.draw_refined(b, x, baseline, text, size, color, (clip_x, clip_w), style);
        }
        let (px, step) = raster(size);
        let mut pen = x as f32;
        for c in text.chars() {
            let Some((m, coverage)) = self.glyph(c, px).map(|(m, c)| (*m, c.clone())) else { continue };
            let gx = pen.round() as i32 + m.xmin;
            let gy = baseline - m.height as i32 - m.ymin;
            for row in 0..m.height as i32 {
                for col in 0..m.width as i32 {
                    let a = coverage[(row * m.width as i32 + col) as usize];
                    let (px_x, px_y) = (gx + col, gy + row);
                    if a == 0 || px_x < clip_x || px_x >= clip_x + clip_w {
                        continue;
                    }
                    if let Some(bg) = b.get(px_x, px_y) {
                        // Without antialiasing a pixel is ink when it is half covered or more.
                        let a = if style.aliased {
                            if a >= 128 {
                                1.0
                            } else {
                                continue;
                            }
                        } else {
                            a as f32 / 255.0
                        };
                        b.set(px_x, px_y, mix(bg, color, a));
                    }
                }
            }
            pen += m.advance_width * step;
            if pen as i32 > clip_x + clip_w {
                break;
            }
        }
        pen.round() as i32
    }

    /// Draws as [`Font::draw_at`] does, with the refinements of `style`: the glyphs are drawn in
    /// thirds of a pixel, so that a letter can start a third of a pixel in (even spaces), and each
    /// colour part of a pixel can have its own coverage (ClearType-like edges).
    #[allow(clippy::too_many_arguments)]
    fn draw_refined(
        &mut self,
        b: &mut Bitmap,
        x: i32,
        baseline: i32,
        text: &str,
        size: f32,
        color: u32,
        clip: (i32, i32),
        style: TextStyle,
    ) -> i32 {
        let (clip_x, clip_w) = clip;
        let (px, step) = raster(size);
        let mut pen = x as f32;
        let channel = |c: u32, shift: u32| ((c >> shift) & 0xff) as f32;
        for c in text.chars() {
            let Some((m, sub)) = self.glyph_sub(c, px).map(|(m, c)| (*m, c.clone())) else { continue };
            let thirds = if style.even_spacing { (pen * 3.0).round() as i32 } else { pen.round() as i32 * 3 };
            let (ix, phase) = (thirds.div_euclid(3), thirds.rem_euclid(3));
            let (gx, gy, w) = (ix + m.xmin, baseline - m.height as i32 - m.ymin, m.width as i32);
            for row in 0..m.height as i32 {
                // The coverage of third of a pixel `j` of this row, counted from the glyph's left edge.
                let third = |j: i32| if j < 0 || j >= 3 * w { 0.0 } else { sub[(row * 3 * w + j) as usize] as f32 / 255.0 };
                // The letter has moved `phase` thirds right, which can take it into one pixel more.
                for col in 0..=w {
                    let (px_x, px_y) = (gx + col, gy + row);
                    if px_x < clip_x || px_x >= clip_x + clip_w {
                        continue;
                    }
                    let s0 = 3 * col - phase;
                    let boost = |a: f32| if style.stronger { a.powf(0.7) } else { a };
                    let a = if style.cleartype {
                        // Each colour part takes the three thirds around its own.
                        [0, 1, 2].map(|k| boost((third(s0 + k - 1) + third(s0 + k) + third(s0 + k + 1)) / 3.0))
                    } else {
                        let a = boost((third(s0) + third(s0 + 1) + third(s0 + 2)) / 3.0);
                        [a; 3]
                    };
                    let a = if style.aliased { a.map(|v| if v >= 0.5 { 1.0 } else { 0.0 }) } else { a };
                    if a.iter().all(|&v| v < 1.0 / 255.0) {
                        continue;
                    }
                    if let Some(bg) = b.get(px_x, px_y) {
                        let mixed =
                            |k: usize, shift: u32| (channel(bg, shift) * (1.0 - a[k]) + channel(color, shift) * a[k]).round() as u32;
                        b.set(px_x, px_y, (mixed(0, 16) << 16) | (mixed(1, 8) << 8) | mixed(2, 0));
                    }
                }
            }
            pen += m.advance_width * step;
            if pen as i32 > clip_x + clip_w {
                break;
            }
        }
        pen.round() as i32
    }

    /// Shortens `text` with an ellipsis so it fits in `max_w` pixels.
    pub fn fit(&mut self, text: &str, px: u32, max_w: i32) -> String {
        if self.width(text, px) <= max_w {
            return text.to_string();
        }
        let ell = self.width("…", px);
        let mut out = String::new();
        let mut w = 0;
        for c in text.chars() {
            let cw = self.width(&c.to_string(), px);
            if w + cw + ell > max_w {
                break;
            }
            out.push(c);
            w += cw;
        }
        out.push('…');
        out
    }
}

/// The whole pixel size the glyphs of a text `size` pixels tall are drawn
/// at, and how far apart they go per pixel of their own advance.
fn raster(size: f32) -> (u32, f32) {
    let px = size.round().max(1.0);
    (px as u32, size / px)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn the_terminal_fonts_offered_have_letters_of_one_width_and_the_text_ones_do_not() {
        let available = available();
        assert!(!available.is_empty(), "a Windows system has some of them");
        for (name, terminal) in available {
            let mut font = Font::load(&name);
            let (narrow, wide) = (font.width("iiiiii", 14), font.width("MMMMMM", 14));
            assert_eq!(narrow == wide, terminal, "{name}: {narrow} against {wide}");
        }
    }

    #[test]
    fn jetbrains_mono_comes_with_the_program_and_has_letters_of_one_width() {
        assert!(available().contains(&("JetBrains Mono".to_string(), true)), "offered as a terminal font on any system");
        let mut font = Font::load("JetBrains Mono");
        assert_eq!(font.width("iiiiii", 14), font.width("MMMMMM", 14));
        assert!(font.width("Hello", 14) > 0, "its outlines can be read");
    }

    #[test]
    fn pixelify_sans_comes_with_the_program_as_a_text_font() {
        assert!(available().contains(&("Pixelify Sans".to_string(), false)), "offered as a text font on any system");
        let mut font = Font::load("Pixelify Sans");
        assert!(font.width("iiiiii", 14) < font.width("MMMMMM", 14), "letters of different widths");
        assert!(font.width("Hello", 14) > 0, "its outlines can be read");
    }

    #[test]
    fn text_at_a_size_between_whole_pixels_keeps_its_length() {
        let mut font = Font::new(parse(CLOCK.to_vec(), "clock"));
        let at_13 = font.width_at("01:23", 13.0);
        // 19.5 is drawn with 20-pixel glyphs, spaced as at 19.5.
        assert_eq!(font.width_at("01:23", 19.5), (at_13 as f32 * 1.5).round() as i32);
        assert!(font.width_at("01:23", 20.0) > font.width_at("01:23", 19.5));
    }

    const CLOCK: &[u8] = include_bytes!("../tests/fixtures/clock.ttf");

    #[test]
    fn the_fonts_folders_list_truetype_and_opentype_files_by_name() {
        let root = std::env::temp_dir().join(format!("tr3wave-installed-fonts-{}", std::process::id()));
        let (user, system) = (root.join("user"), root.join("system"));
        for d in [&user, &system] {
            std::fs::create_dir_all(d).unwrap();
        }
        for (d, n) in [
            (&user, "B.ttf"),
            (&user, "notes.txt"),
            (&user, "old.fon"),
            (&system, "a.OTF"),
            (&system, "b.TTF"),
            (&system, "c10.ttf"),
            (&system, "c9.ttf"),
        ] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let names: Vec<String> = installed(&[user, system, root.join("missing")])
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.OTF", "B.ttf", "c9.ttf", "c10.ttf"], "no .txt or .fon; the user's B.ttf hides the other");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_font_draws_the_characters_it_has_outlines_for() {
        let face = parse(CLOCK.to_vec(), "clock").unwrap();
        assert!(draws(&face, '7') && draws(&face, ' '));
        assert!(!draws(&face, 'A'));
    }

    #[test]
    fn a_font_whose_outlines_cannot_be_read_draws_nothing() {
        // The same font with its `glyf` table hidden: characters still map
        // to glyphs, as in fonts ttf-parser drops the outlines of.
        let mut data = CLOCK.to_vec();
        let at = data.windows(4).position(|w| w == b"glyf").unwrap();
        data[at..at + 4].copy_from_slice(b"xxxx");
        let face = parse(data, "broken").unwrap();
        assert_ne!(face.lookup_glyph_index('7'), 0);
        assert!(!draws(&face, '7'));
    }

    #[test]
    fn the_refined_ways_of_drawing_change_the_picture_and_the_plain_way_is_left_alone() {
        let draw = |style: TextStyle| {
            set_style(style);
            let mut font = Font::load("JetBrains Mono");
            let mut b = Bitmap::new(120, 24, 0xffffff);
            font.draw(&mut b, 4, 4, "Illinois il1", 12, 0x000000, 0, 120);
            set_style(TextStyle::default());
            b
        };
        let ink = |b: &Bitmap| {
            (0..120).flat_map(|x| (0..24).map(move |y| (x, y))).map(|(x, y)| 255 - (b.get(x, y).unwrap() & 0xff) as i32).sum::<i32>()
        };
        let plain = draw(TextStyle::default());
        let all_or_nothing_of = |b: &Bitmap| (0..120).all(|x| (0..24).all(|y| matches!(b.get(x, y), Some(0xffffff | 0x000000))));
        let same = |a: &Bitmap, b: &Bitmap| (0..120).all(|x| (0..24).all(|y| a.get(x, y) == b.get(x, y)));
        assert!(same(&plain, &draw(TextStyle::default())), "the same every time");
        let even = draw(TextStyle { even_spacing: true, ..TextStyle::default() });
        assert!(!same(&plain, &even), "letters on thirds of a pixel are not where the whole pixels put them");
        let lcd = draw(TextStyle { cleartype: true, ..TextStyle::default() });
        let fringed = (0..120).any(|x| (0..24).any(|y| lcd.get(x, y).is_some_and(|p| (p >> 16 & 0xff) != (p & 0xff))));
        assert!(fringed, "the colour parts of an edge differ");
        let hard = draw(TextStyle { aliased: true, ..TextStyle::default() });
        let all_or_nothing = (0..120).all(|x| (0..24).all(|y| matches!(hard.get(x, y), Some(0xffffff | 0x000000))));
        assert!(all_or_nothing && !same(&plain, &hard), "without antialiasing every pixel is ink or paper");
        assert!(!all_or_nothing_of(&plain), "and the plain way has edges in between");
        let strong = draw(TextStyle { stronger: true, ..TextStyle::default() });
        assert!(ink(&strong) > ink(&plain), "thin strokes are darker: {} against {}", ink(&strong), ink(&plain));
    }
}
