//! The look of the one-window player: colours and sizes, in one place.
//!
//! Colours are `0x00RRGGBB`, as everywhere in the drawing code. Sizes are in
//! dialog pixels (×1); a [`crate::pen::Pen`] or the caller scales them to the
//! display. Nothing here comes from a skin. The colours belong to a theme
//! ([`THEMES`]), chosen in Preferences.

/// The colours of one theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub name: &'static str,
    /// The window behind the panels.
    pub window: u32,
    /// A panel: a column, the player bar.
    pub panel: u32,
    /// The thin line round a panel, and between rows.
    pub border: u32,
    /// Text.
    pub text: u32,
    /// Secondary text: counts, years, hints.
    pub dim: u32,
    /// The one accent colour: the play button, the playing track.
    pub accent: u32,
    /// The accent, pressed.
    pub accent_dark: u32,
    /// A selected row, or a folder on the way to the playing track: the accent, faint.
    pub accent_soft: u32,
    /// The picked folder in the tree: it stands out from the panel, with `on_dark` text.
    pub picked: u32,
    /// Text on `picked` and on the accent.
    pub on_dark: u32,
    /// A button with no accent: Blanda, Spela härnäst.
    pub button: u32,
    /// The row under the mouse.
    pub hover: u32,
    /// The thumb of a scroll bar.
    pub scroll: u32,
    /// The unfilled part of a slider.
    pub track: u32,
    /// A theme whose accent is a gradient (from, to) rather than one colour: every filled shape
    /// and outline in the accent is drawn with it. `accent` stays for text, which is one colour.
    pub gradient: Option<(u32, u32)>,
}

#[rustfmt::skip]
const fn pal(name: &'static str, c: [u32; 14]) -> Palette {
    Palette {
        name, window: c[0], panel: c[1], border: c[2], text: c[3], dim: c[4], accent: c[5], accent_dark: c[6],
        accent_soft: c[7], picked: c[8], on_dark: c[9], button: c[10], hover: c[11], scroll: c[12], track: c[13], gradient: None,
    }
}

/// The themes to choose from under Preferences > Interface. The first is the default.
#[rustfmt::skip]
pub const THEMES: [Palette; 20] = [
    //                window    panel     border    text      dim       accent    accent_dk soft      picked    on_dark   button    hover     scroll    track
    // The logo's record: a warm ground with a gradient accent from orange to pink (the single accent is the middle).
    // First the default, then the light themes, then the dark ones; Latte, Dracula and Frappe are Base16 schemes (tinted-theming),
    // their gradient running from base09 to base0E.
    Palette {
        gradient: Some((0xff8a50, 0xf50057)),
        ..pal("tr3wave",  [0xf8eff0, 0xfffcfc, 0xf0dfe2, 0x2e2023, 0x94797f, 0xf74866, 0xd92f52, 0xffe1e6, 0x2a1a1e, 0xffffff, 0xf4e6e8, 0xf9eeef, 0xe4cfd3, 0xf0dfe2])
    },
    pal("Ember",    [0xf6f0ec, 0xfffdfc, 0xe8e0db, 0x2a2522, 0x8d847e, 0xe8532b, 0xc9421e, 0xfde8e1, 0x211d1b, 0xffffff, 0xf1e9e4, 0xf5eeea, 0xdcd3cd, 0xe8e0db]),
    pal("Ocean",    [0xeef3f8, 0xfcfdff, 0xdde6ef, 0x1f2933, 0x7a8794, 0x1f7ae0, 0x1862b8, 0xdfeeff, 0x17212b, 0xffffff, 0xe6eef6, 0xeef4fa, 0xcdd9e5, 0xdde6ef]),
    pal("Forest",   [0xeef4ee, 0xfdfffc, 0xdde8dd, 0x1f2a22, 0x7b8a7f, 0x2e8b57, 0x236f45, 0xddf3e6, 0x17261c, 0xffffff, 0xe5eee6, 0xeef5ef, 0xcbd9cd, 0xdde8dd]),
    pal("Violet",   [0xf3f0fa, 0xfefdff, 0xe5dff2, 0x28223a, 0x877f99, 0x7c4dff, 0x6238e0, 0xe9e1ff, 0x1f1930, 0xffffff, 0xece7f7, 0xf3effb, 0xd6cee8, 0xe5dff2]),
    pal("Rose",     [0xfaf0f3, 0xfffcfd, 0xefdfe5, 0x3a2229, 0x9a8088, 0xe0457b, 0xbf2f63, 0xfde1ea, 0x2a1a20, 0xffffff, 0xf5e8ed, 0xfaeff3, 0xe6d3da, 0xefdfe5]),
    pal("Amber",    [0xf7f1e3, 0xfffdf6, 0xeadfc4, 0x33291a, 0x8f8368, 0xc46f00, 0xa05a00, 0xfdefc9, 0x2b2415, 0xffffff, 0xf2e9d2, 0xf7f0de, 0xe0d4b4, 0xeadfc4]),
    pal("Peach",    [0xfdf0e8, 0xfffcfa, 0xf4ddd0, 0x3b2a22, 0x9c8377, 0xe8845f, 0xc96a45, 0xfee3d4, 0xf0a98a, 0x2a1a12, 0xf8e6da, 0xfcede3, 0xecd2c3, 0xf4ddd0]),
    pal("Tangerine",[0xfff3e3, 0xfffdf8, 0xf8dfbc, 0x3a2412, 0x9a7d5e, 0xf28500, 0xc96e00, 0xffe4bd, 0xf7b955, 0x1f1100, 0xfbe8cb, 0xfff0d9, 0xefd3a8, 0xf8dfbc]),
    pal("Bondi Blue",[0xe6f4f5, 0xfbfeff, 0xcde6e8, 0x0f2b33, 0x5f8890, 0x0095b6, 0x00748d, 0xcdeef4, 0x0d3340, 0xffffff, 0xd8ecee, 0xe3f3f5, 0xb7d6da, 0xcde6e8]),
    pal("Clean",    [0xf4f4f4, 0xffffff, 0xe4e4e4, 0x111111, 0x737373, 0x111111, 0x000000, 0xeeeeee, 0x111111, 0xffffff, 0xececec, 0xf2f2f2, 0xd4d4d4, 0xe4e4e4]),
    pal("Graphite", [0xe6e7e8, 0xf6f7f8, 0xd3d5d7, 0x1f2124, 0x6b6f74, 0x3c4045, 0x2a2d31, 0xdcdedf, 0x2c2f33, 0xffffff, 0xdcdee0, 0xe9eaeb, 0xc2c5c8, 0xd3d5d7]),
    pal("Grey",     [0xdcdcdc, 0xececec, 0xc4c4c4, 0x222222, 0x666666, 0x555555, 0x3a3a3a, 0xcfcfcf, 0x333333, 0xffffff, 0xcdcdcd, 0xe2e2e2, 0xb4b4b4, 0xc4c4c4]),
    Palette {
        gradient: Some((0xfe640b, 0x8839ef)),
        ..pal("Latte", [0xe6e9ef, 0xeff1f5, 0xccd0da, 0x41445a, 0x7c7f93, 0xc34e7d, 0xa44269, 0xe5cddb, 0x4c4f69, 0xffffff, 0xdfe2e9, 0xe6e9ee, 0xacb0be, 0xccd0da])
    },
    pal("Midnight", [0x12141a, 0x1b1e27, 0x2a2e3a, 0xe6e9f0, 0x8b93a5, 0x4f8cff, 0x3a73e0, 0x26324d, 0x394263, 0xffffff, 0x262a36, 0x212530, 0x3b4152, 0x2a2e3a]),
    pal("Charcoal", [0x161616, 0x202020, 0x313131, 0xececec, 0x9a9a9a, 0xee6c2f, 0xd45a20, 0x3b2a22, 0x3a3a3a, 0xffffff, 0x2b2b2b, 0x262626, 0x454545, 0x313131]),
    pal("Terminal", [0x070b07, 0x0d140d, 0x1c2a1c, 0xa8f0a8, 0x5f8f5f, 0x168a35, 0x0f6b27, 0x163a1d, 0x1d4a26, 0xe8ffe8, 0x142014, 0x111b11, 0x2c442c, 0x1c2a1c]),
    pal("Nord",     [0x2e3440, 0x3b4252, 0x4c566a, 0xeceff4, 0x9aa5b8, 0x5e81ac, 0x4c6b92, 0x4a5a74, 0x262b36, 0xffffff, 0x434c5e, 0x404859, 0x5b667b, 0x4c566a]),
    Palette {
        gradient: Some((0xffb86c, 0xff79c6)),
        ..pal("Dracula", [0x21222c, 0x282a36, 0x44475a, 0xf8f8f2, 0x9ea8c7, 0xff79c6, 0xd666a6, 0x573b56, 0xbd93f9, 0x282a36, 0x353746, 0x2f313f, 0x6272a4, 0x44475a])
    },
    Palette {
        gradient: Some((0xef9f76, 0xca9ee6)),
        ..pal("Frappe", [0x292c3c, 0x303446, 0x414559, 0xc6d0f5, 0x838ba7, 0xdc9fab, 0xb98690, 0x564c5c, 0x8caaee, 0x303446, 0x383c4f, 0x34384b, 0x626880, 0x414559])
    },
];

impl Palette {
    /// Whether the window is dark: a theme with a dark ground (Midnight, Terminal ...).
    pub fn is_dark(&self) -> bool {
        let (r, g, b) = ((self.window >> 16 & 0xff) as f32, (self.window >> 8 & 0xff) as f32, (self.window & 0xff) as f32);
        0.2126 * r + 0.7152 * g + 0.0722 * b < 128.0
    }
}

/// A theme of the other kind than `name`: a dark one for a light theme and the other way round.
/// `roll` picks among them (any number: it is taken modulo how many there are).
pub fn opposite(name: &str, roll: usize) -> &'static str {
    let dark = THEMES[index_of(name)].is_dark();
    let others: Vec<&Palette> = THEMES.iter().filter(|t| t.is_dark() != dark).collect();
    others[roll % others.len()].name
}

/// Whether the theme called `name` is dark.
pub fn is_dark(name: &str) -> bool {
    THEMES[index_of(name)].is_dark()
}

thread_local! {
    /// The theme in use. The window and its dialogs are drawn on one thread.
    ///
    /// The tests draw in Ember, a theme of single colours, so that their pictures and colour
    /// checks do not depend on which theme is the default of the program.
    #[allow(clippy::missing_const_for_thread_local)]
    static CURRENT: std::cell::Cell<usize> = std::cell::Cell::new(if cfg!(test) { index_of("Ember") } else { 0 });
}

/// The names of the themes, in the order they are offered.
pub fn names() -> Vec<&'static str> {
    THEMES.iter().map(|t| t.name).collect()
}

/// The place of the theme called `name` (any case) among [`THEMES`]; the first if there is none.
pub fn index_of(name: &str) -> usize {
    THEMES.iter().position(|t| t.name.eq_ignore_ascii_case(name)).unwrap_or(0)
}

/// Draws in the theme called `name` from now on.
pub fn set(name: &str) {
    CURRENT.set(index_of(name));
}

/// How `color` is to be painted: the gradient of the theme when it is the accent (or the accent
/// pressed, a little darker), else `None`.
pub fn gradient_for(color: u32) -> Option<(u32, u32)> {
    let p = current();
    let (from, to) = p.gradient?;
    if color == p.accent {
        Some((from, to))
    } else if color == p.accent_dark {
        let dark = |c: u32| tr3wave_draw::bitmap::mix(c, 0x000000, 0.14);
        Some((dark(from), dark(to)))
    } else {
        None
    }
}

thread_local! {
    /// How far the accent's colour has flowed along what is being drawn (in laps), while the visualizer's
    /// flowing colour is on and the heart, the play button and the time bar are drawn; `None` otherwise.
    static FLOW: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

/// Starts (`Some`, laps so far) or stops (`None`) the accent flowing along what is drawn from now on.
pub fn set_flow(phase: Option<f32>) {
    FLOW.set(phase);
}

/// How far the accent has flowed, while it flows.
pub fn flow_phase() -> Option<f32> {
    FLOW.get()
}

/// The two colours the accent flows between: its gradient, or in a theme of single colours a darker and a
/// lighter shade of the accent. `None` for any other colour.
pub fn flow_for(color: u32) -> Option<(u32, u32)> {
    gradient_for(color).or_else(|| {
        (color == current().accent)
            .then(|| (tr3wave_draw::bitmap::mix(color, 0x000000, 0.2), tr3wave_draw::bitmap::mix(color, 0xffffff, 0.3)))
    })
}

/// The theme in use.
pub fn current() -> &'static Palette {
    &THEMES[CURRENT.get()]
}

// The colours are written as they were when there was one palette: in capitals,
// but they are calls now, since the theme can change while the player runs.
#[allow(non_snake_case)]
mod colours {
    use super::current;
    pub fn WINDOW() -> u32 {
        current().window
    }
    pub fn PANEL() -> u32 {
        current().panel
    }
    pub fn BORDER() -> u32 {
        current().border
    }
    pub fn TEXT() -> u32 {
        current().text
    }
    pub fn DIM() -> u32 {
        current().dim
    }
    pub fn ACCENT() -> u32 {
        current().accent
    }
    pub fn ACCENT_DARK() -> u32 {
        current().accent_dark
    }
    pub fn ACCENT_SOFT() -> u32 {
        current().accent_soft
    }
    pub fn PICKED() -> u32 {
        current().picked
    }
    pub fn ON_DARK() -> u32 {
        current().on_dark
    }
    pub fn BUTTON() -> u32 {
        current().button
    }
    pub fn HOVER() -> u32 {
        current().hover
    }
    pub fn SCROLL() -> u32 {
        current().scroll
    }
    pub fn TRACK() -> u32 {
        current().track
    }
}
pub use colours::*;

/// The corner radius of a panel.
pub const RADIUS_PANEL: i32 = 10;
/// The corner radius of a button, a picked row, a field.
pub const RADIUS_BUTTON: i32 = 7;
/// The space between panels, and round the window's edge.
pub const GAP: i32 = 8;
/// The height of a row in a list.
pub const ROW_H: i32 = 30;
/// The height of a row in the playlist, which has only one line.
pub const ROW_H_PLAYLIST: i32 = 30;
/// The height of the player bar.
pub const BAR_H: i32 = 70;
/// The size of a transport icon, and of the round play button.
pub const ICON: i32 = 18;
pub const PLAY_BUTTON: i32 = 40;

#[cfg(test)]
mod tests {
    use super::*;

    /// The contrast ratio of two colours, 1 to 21 (WCAG).
    fn contrast(a: u32, b: u32) -> f64 {
        let lum = |c: u32| {
            let f = |v: u32| {
                let v = v as f64 / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c >> 16 & 0xff) + 0.7152 * f(c >> 8 & 0xff) + 0.0722 * f(c & 0xff)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn there_are_twenty_themes_with_names_of_their_own() {
        let names = names();
        assert_eq!(names.len(), 20);
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 20, "no name twice");
        assert_eq!(names[0], "tr3wave", "the first is the default");
        assert!(
            ["Clean", "Graphite", "Grey"].iter().all(|n| names.contains(n) && !is_dark(n)),
            "three light themes in black, grey and white"
        );
    }

    #[test]
    fn every_theme_can_be_read() {
        for t in THEMES {
            let name = t.name;
            assert!(contrast(t.text, t.panel) >= 7.0, "{name}: text on the panel");
            assert!(contrast(t.text, t.window) >= 7.0, "{name}: text on the window");
            assert!(contrast(t.text, t.accent_soft) >= 4.5, "{name}: text on a picked row");
            assert!(contrast(t.dim, t.panel) >= 3.0, "{name}: the faint text");
            assert!(contrast(t.on_dark, t.picked) >= 4.5, "{name}: text on the picked folder");
            assert!(contrast(t.on_dark, t.accent) >= 3.0, "{name}: text on the accent");
            assert_ne!(t.panel, t.picked, "{name}: the picked folder stands out");
            assert_ne!(t.accent_soft, t.panel, "{name}: a picked row stands out");
        }
    }

    #[test]
    fn six_themes_are_dark_and_the_opposite_of_one_kind_is_always_the_other() {
        let dark: Vec<&str> = THEMES.iter().filter(|t| t.is_dark()).map(|t| t.name).collect();
        assert_eq!(dark, ["Midnight", "Charcoal", "Terminal", "Nord", "Dracula", "Frappe"]);
        for t in THEMES {
            for roll in 0..14 {
                let other = opposite(t.name, roll);
                assert_ne!(is_dark(other), t.is_dark(), "{} -> {other}", t.name);
            }
        }
        let all: std::collections::HashSet<_> = (0..13).map(|r| opposite("Ember", r)).collect();
        assert_eq!(all.len(), 6, "every dark theme can come up from a light one");
    }

    #[test]
    fn a_theme_is_found_by_name_and_set_for_the_thread() {
        assert_eq!(index_of("midnight"), 14);
        assert_eq!(index_of("no such theme"), 0, "an unknown name is the default");
        set("Terminal");
        assert_eq!(ACCENT(), 0x168a35);
        set("Ember");
        assert_eq!(WINDOW(), 0xf6f0ec);
    }
}
