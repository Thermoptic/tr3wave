//! The one-window player's frame: where the parts are, and how the empty
//! frame is drawn. Windowing is in `shellwin.rs`; this file draws into a
//! [`Bitmap`] and so can also run without a display (`--render-shell`).
//!
//! ```text
//! +------------------------------------------------+
//! | logo, menu bar ............ minimize maximize x |
//! | toolbar                                        |
//! | +-------+ +----------+ +---------------------+ |
//! | | tree  | | contents | | playlist            | |
//! | +-------+ +----------+ +---------------------+ |
//! | +--------------------------------------------+ |
//! | | player bar                                 | |
//! | +--------------------------------------------+ |
//! +------------------------------------------------+
//! ```
//!
//! All sizes are in dialog pixels (×1); `pct` is the display's scaling.

use crate::find::{self, Col, Find};
use crate::foldertree::FolderTree;
use crate::font::Font;
use crate::gfx::{self, Icon, Icons};
use crate::library::Place;
use crate::menu::FONT_PX;
use crate::pen::{dialog, screen, Pen};
use crate::shellbar::{self, BarView};
use crate::shellmenu::{self, OpenMenu};
use crate::shellplaylist::{self, PlView, HEAD_H};
use crate::theme::*;
use crate::widgets::Rect;
use std::path::Path;
use tr3wave_core::playlist::Playlist;
use tr3wave_draw::Bitmap;

/// The size a new window opens at, and the least it can be.
pub const DEFAULT_SIZE: (i32, i32) = (1100, 700);
pub const MIN_SIZE: (i32, i32) = (760, 480);

/// The least width of each column, when dragged.
const TREE_MIN: i32 = 120;
const CONTENTS_MIN: i32 = 200;
const PLAYLIST_MIN: i32 = 240;
const MENU_H: i32 = 34;
/// The width of each of the three window buttons at the right end of the top row.
const WINBTN_W: i32 = 44;
/// The corner radius of the window itself (not of its parts), when it is not maximized.
pub const WINDOW_RADIUS: i32 = 14;
const TOOLBAR_H: i32 = 40;

/// Where each part of the window is, for a window of a given size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub menu: Rect,
    pub toolbar: Rect,
    pub tree: Rect,
    pub contents: Rect,
    pub playlist: Rect,
    pub bar: Rect,
    /// The size of the text of the columns, which decides how wide a date column has to be.
    pub text_px: i32,
    /// The column that has a search bar open at its foot, which takes some of its height.
    pub find: Option<Col>,
    /// The widths of the toolbar's buttons (Play, Add to playlist, Clear), made to fit their words.
    pub tool_w: [i32; 3],
}

/// The space inside a toolbar button on each side of what it says.
pub const TOOL_PAD: i32 = 14;
/// The width of a toolbar button's picture, and the space between it and the words.
const TOOL_ICON: i32 = 14;
const TOOL_GAP: i32 = 7;

/// What the toolbar buttons say, and whether each has a picture before it.
const TOOL_WORDS: [(&str, bool); 3] = [("Play", true), ("Add to playlist", true), ("Clear", false)];

/// The widths of the toolbar buttons in dialog pixels: the picture and the words with the same
/// space round them in each, so that the buttons match and the words sit in the middle.
pub fn tool_widths(font: &mut Font, pct: i32, menu_px: i32) -> [i32; 3] {
    let kept = crate::pen::size();
    crate::pen::set_size(menu_px);
    let w = TOOL_WORDS.map(|(words, icon)| {
        let picture = if icon { TOOL_ICON + TOOL_GAP } else { 0 };
        2 * TOOL_PAD + picture + crate::pen::text_width(font, words, pct)
    });
    crate::pen::set_size(kept);
    w
}

impl Layout {
    /// The layout for a window `w` x `h` dialog pixels. A window smaller than
    /// [`MIN_SIZE`] gets the layout of that size (the window itself cannot be
    /// made smaller).
    #[cfg(test)]
    pub fn new(w: i32, h: i32) -> Layout {
        Layout::with_cols(w, h, (0, 0))
    }

    /// The same, with the widths of the folder column and the contents
    /// column as the user dragged them (0: as the window's width gives).
    pub fn with_cols(w: i32, h: i32, cols: (i32, i32)) -> Layout {
        let (w, h) = (w.max(MIN_SIZE.0), h.max(MIN_SIZE.1));
        let bar = Rect::new(GAP, h - GAP - BAR_H, w - 2 * GAP, BAR_H);
        let top = MENU_H + TOOLBAR_H;
        let col_h = bar.y - GAP - top;
        // Three columns with a gap between and round them.
        let inner = w - 4 * GAP;
        let tree_w =
            if cols.0 > 0 { cols.0.clamp(TREE_MIN, inner - CONTENTS_MIN - PLAYLIST_MIN) } else { (inner * 20 / 100).clamp(160, 260) };
        let room = inner - tree_w - PLAYLIST_MIN;
        let contents_w = if cols.1 > 0 { cols.1.clamp(CONTENTS_MIN.min(room), room) } else { (inner * 28 / 100).clamp(200, 380).min(room) };
        let playlist_w = inner - tree_w - contents_w;
        let tree = Rect::new(GAP, top, tree_w, col_h);
        let contents = Rect::new(tree.x + tree_w + GAP, top, contents_w, col_h);
        let playlist = Rect::new(contents.x + contents_w + GAP, top, playlist_w, col_h);
        Layout {
            menu: Rect::new(0, 0, w, MENU_H),
            toolbar: Rect::new(0, MENU_H, w, TOOLBAR_H),
            tree,
            contents,
            playlist,
            bar,
            text_px: FONT_PX as i32,
            find: None,
            tool_w: [82, 142, 110],
        }
    }
}

impl Layout {
    /// The same layout for text `px` pixels big in the columns.
    pub fn with_text(self, px: i32) -> Layout {
        Layout { text_px: px.clamp(6, 40), ..self }
    }

    /// The same layout with a search bar open in `find`.
    /// The same with the toolbar buttons as wide as [`tool_widths`] made them.
    pub fn with_tools(self, tool_w: [i32; 3]) -> Layout {
        Layout { tool_w, ..self }
    }

    pub fn with_find(self, find: Option<Col>) -> Layout {
        Layout { find, ..self }
    }

    /// The height a search bar takes off the foot of column `c`.
    fn reserve(&self, c: Col) -> i32 {
        if self.find == Some(c) {
            find::FIND_H
        } else {
            0
        }
    }

    /// The playlist column as far down as its rows go: a search bar takes the foot.
    pub fn playlist_panel(&self) -> Rect {
        Rect::new(self.playlist.x, self.playlist.y, self.playlist.w, self.playlist.h - self.reserve(Col::Playlist))
    }

    /// Where the search bar is, in the foot of the column it searches.
    pub fn find_bar(&self) -> Option<Rect> {
        let panel = match self.find? {
            Col::Tree => self.tree,
            Col::Contents => self.contents,
            Col::Playlist => self.playlist,
        };
        Some(Rect::new(panel.x + 8, panel.y + panel.h - 8 - find::BAR_H, panel.w - 16, find::BAR_H))
    }

    /// The Jump button, left of the close button at the right end of the search bar.
    pub fn find_button(&self) -> Option<Rect> {
        let b = self.find_bar()?;
        Some(Rect::new(b.x + b.w - find::BAR_H - 6 - find::BUTTON_W, b.y, find::BUTTON_W, b.h))
    }

    /// The cross at the very end of the search bar: closes it.
    pub fn find_close(&self) -> Option<Rect> {
        let b = self.find_bar()?;
        Some(Rect::new(b.x + b.w - find::BAR_H, b.y, find::BAR_H, b.h))
    }

    /// Where the folder tree's two lists are: the rows of the left column,
    /// and the right list from its header down in the middle one.
    pub fn tree_place(&self) -> Place {
        let inner = |r: Rect, c: Col| Rect::new(r.x + 8, r.y + HEAD_H, r.w - 16, r.h - HEAD_H - 8 - self.reserve(c));
        let (left, right) = (inner(self.tree, Col::Tree), inner(self.contents, Col::Contents));
        let (px, gap) = (self.text_px, ROW_H - self.text_px);
        // The library code has its own rectangle type.
        let skin = |r: Rect| tr3wave_draw::Rect { x: r.x, y: r.y, w: r.w, h: r.h };
        let all = Rect::new(self.tree.x, self.tree.y, self.contents.x + self.contents.w - self.tree.x, self.tree.h);
        Place { r: skin(all), px, gap, thumb: None, panes: Some((skin(left), skin(right))) }
    }

    /// The window's own buttons, flush with the right end of the top row: minimize, maximize (or
    /// restore) and close.
    pub fn window_buttons(&self) -> [(WinBtn, Rect); 3] {
        let x = self.menu.w - 3 * WINBTN_W;
        [WinBtn::Minimize, WinBtn::Maximize, WinBtn::Close]
            .into_iter()
            .enumerate()
            .map(|(i, b)| (b, Rect::new(x + i as i32 * WINBTN_W, 0, WINBTN_W, MENU_H)))
            .collect::<Vec<_>>()
            .try_into()
            .unwrap_or_else(|_| unreachable!())
    }

    /// The window button under a point.
    pub fn window_button_at(&self, x: i32, y: i32) -> Option<WinBtn> {
        self.window_buttons().into_iter().find(|(_, r)| r.contains(x, y)).map(|(b, _)| b)
    }

    /// The empty part of the top row, after the names of the menus `titles_end` and before the
    /// window buttons: what the window is dragged by, and what a double click maximizes.
    pub fn drag_area(&self, titles_end: i32) -> Rect {
        let end = self.window_buttons()[0].1.x;
        Rect::new(titles_end, 0, (end - titles_end).max(0), MENU_H)
    }

    /// The border between two columns under a point: 0 between the folder
    /// column and the contents, 1 between the contents and the playlist.
    pub fn splitter_at(&self, x: i32, y: i32) -> Option<usize> {
        if y < self.tree.y || y >= self.tree.y + self.tree.h {
            return None;
        }
        let near = |a: Rect, b: Rect| x >= a.x + a.w - 1 && x < b.x + 1;
        if near(self.tree, self.contents) {
            Some(0)
        } else if near(self.contents, self.playlist) {
            Some(1)
        } else {
            None
        }
    }

    /// The widths of the two columns when border `which` is dragged to `x`:
    /// the folder column's and the contents column's, the playlist taking
    /// what is left.
    pub fn dragged(&self, which: usize, x: i32) -> (i32, i32) {
        match which {
            0 => (x - GAP - GAP / 2, self.contents.w),
            _ => (self.tree.w, x - GAP / 2 - self.contents.x),
        }
    }

    /// The buttons of the toolbar, in order.
    pub fn tool_buttons(&self) -> [(Tool, Rect); 3] {
        let y = self.toolbar.y + 6;
        let mut x = GAP + 4;
        let w = self.tool_w;
        [(Tool::Play, w[0]), (Tool::Add, w[1]), (Tool::Clear, w[2])].map(|(tool, w)| {
            let r = Rect::new(x, y, w, 28);
            x += w + TOOLBAR_GAP;
            (tool, r)
        })
    }

    /// The navigation buttons after the toolbar's others: back, forward, up.
    pub fn nav_buttons(&self) -> [(Nav, Rect); 3] {
        let (_, last) = self.tool_buttons()[2];
        let y = self.toolbar.y + 6;
        let mut x = last.x + last.w + TOOLBAR_GAP;
        [Nav::Back, Nav::Forward, Nav::Up].map(|nav| {
            let r = Rect::new(x, y, 30, 28);
            x += 30 + TOOLBAR_GAP;
            (nav, r)
        })
    }

    /// The navigation button under a point.
    pub fn nav_at(&self, x: i32, y: i32) -> Option<Nav> {
        self.nav_buttons().into_iter().find(|(_, r)| r.contains(x, y)).map(|(n, _)| n)
    }

    /// The buttons in the toolbar's right corner: the equalizer (on or off, the auto-load, the
    /// presets), then the light or dark look and the full screen, all the same distance apart.
    pub fn corner_buttons(&self) -> [(Corner, Rect); 5] {
        let y = self.toolbar.y + 6;
        let (_, up) = self.nav_buttons()[2];
        let path_from = up.x + up.w + TOOLBAR_GAP;
        // The name of the preset gets what the path can spare, between 80 and 150.
        let name_w = (self.toolbar.w - GAP - (3 * 30 + 3 * CORNER_GAP + CORNER_GAP + 30) - path_from - 60).clamp(80, 150);
        let fullscreen = self.toolbar.w - GAP - 30;
        let mode = fullscreen - CORNER_GAP - 30;
        let presets = mode - CORNER_GAP - name_w;
        let auto = presets - CORNER_GAP - 30;
        let on = auto - CORNER_GAP - 30;
        [
            (Corner::EqOn, on, 30),
            (Corner::EqAuto, auto, 30),
            (Corner::EqPresets, presets, name_w),
            (Corner::Mode, mode, 30),
            (Corner::Fullscreen, fullscreen, 30),
        ]
        .map(|(c, x, w)| (c, Rect::new(x, y, w, 28)))
    }

    /// The corner button under a point.
    pub fn corner_at(&self, x: i32, y: i32) -> Option<Corner> {
        self.corner_buttons().into_iter().find(|(_, r)| r.contains(x, y)).map(|(c, _)| c)
    }

    /// Where the path of the folder on screen is written, after the navigation buttons.
    pub fn path_rect(&self) -> Rect {
        let (_, last) = self.nav_buttons()[2];
        let x = last.x + last.w + TOOLBAR_GAP;
        let (_, first) = self.corner_buttons()[0];
        Rect::new(x, self.toolbar.y + 6, (first.x - 10 - x).max(0), 28)
    }

    /// The toolbar button under a point.
    pub fn tool_at(&self, x: i32, y: i32) -> Option<Tool> {
        self.tool_buttons().into_iter().find(|(_, r)| r.contains(x, y)).map(|(t, _)| t)
    }

    /// The `+` button in the heading of the folder column.
    pub fn add_button(&self) -> Rect {
        Rect::new(self.tree.x + self.tree.w - 38, self.tree.y + 8, 28, 28)
    }
}

/// An edge or corner of the window the size can be dragged by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

/// How wide, in dialog pixels, the edge is that the size is dragged by.
const EDGE_W: i32 = 6;

/// The edge or corner of a window `size` big that the point is at, if any.
pub fn edge_at((w, h): (i32, i32), (x, y): (i32, i32)) -> Option<Edge> {
    let (l, r, t, b) = (x < EDGE_W, x >= w - EDGE_W, y < EDGE_W, y >= h - EDGE_W);
    match (l, r, t, b) {
        (true, _, true, _) => Some(Edge::NorthWest),
        (_, true, true, _) => Some(Edge::NorthEast),
        (true, _, _, true) => Some(Edge::SouthWest),
        (_, true, _, true) => Some(Edge::SouthEast),
        (true, ..) => Some(Edge::West),
        (_, true, ..) => Some(Edge::East),
        (_, _, true, _) => Some(Edge::North),
        (.., true) => Some(Edge::South),
        _ => None,
    }
}

/// The window's own buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinBtn {
    Minimize,
    /// Fills the screen, or goes back to the size it had.
    Maximize,
    Close,
}

/// The buttons that move through the folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Back,
    Forward,
    Up,
}

/// The space between the equalizer's buttons and the next, which holds a dot.
/// The space between the buttons in the toolbar's right corner.
const CORNER_GAP: i32 = 4;
/// The space between the toolbar's buttons on the left (Play ... Clear, back, forward, up) and before the path.
const TOOLBAR_GAP: i32 = 8;

/// The buttons in the toolbar's right corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    /// The equalizer on or off.
    EqOn,
    /// The presets that belong to the files are loaded by themselves, or not.
    EqAuto,
    /// The name of the preset in use; a press opens the list of them all.
    EqPresets,
    /// A moon in a light theme, a sun in a dark one: a press picks a theme of the other kind.
    Mode,
    /// The window fills the screen, or goes back.
    Fullscreen,
}

/// The toolbar's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// Play what is picked in the library, or the whole folder, in place of the playlist.
    Play,
    /// Add it to the end of the playlist.
    Add,
    /// Empty the playlist.
    Clear,
}

/// Playlist rows being carried by the mouse.
pub struct Ghost {
    /// Where the pointer is, in dialog pixels.
    pub at: (i32, i32),
    /// What letting go would do, written next to the icon; none when it would do nothing special.
    pub text: Option<String>,
    /// Whether letting go would do that (false: it cannot, and the icon is dimmed).
    pub ok: bool,
}

/// What the window shows, apart from its frame.
pub struct Content<'a> {
    pub bar: &'a BarView,
    /// Where the seek knob is while the mouse holds it.
    pub seeking: Option<f32>,
    pub tree: &'a FolderTree,
    /// The file that is playing, to mark it in the lists.
    pub playing: Option<&'a str>,
    pub playlist: &'a Playlist,
    pub pl_view: &'a PlView,
    /// The track of the playlist is playing (not paused or stopped).
    pub is_playing: bool,
    /// Which column has the keyboard: only that column shows its selected rows.
    pub focus: Focus,
    /// How much of the selected rows each column shows (middle, playlist) while Tab moves the mark
    /// from one to the other; None when it is at rest and the column with the keys shows all.
    pub tab: Option<(f32, f32)>,
    /// The playlist row that tracks carried over it would go in front of.
    pub drop_at: Option<usize>,
    /// Playlist rows carried by the mouse: drawn at the pointer, on top of everything but the menu.
    pub ghost: Option<Ghost>,
    /// A menu that is open, drawn on top of everything.
    pub menu: Option<&'a OpenMenu>,
    /// The widths of the folder and contents columns as dragged (0: automatic).
    pub cols: (i32, i32),
    /// The size of the text of the menus, the columns and the player bar.
    pub sizes: (i32, i32, i32),
    /// Which of back, forward and up can be used now.
    pub nav: [bool; 3],
    /// The path of the folder on screen.
    pub path: &'a str,
    /// What `path` says is a notice (typed out in the accent colour), not the path.
    pub notice: bool,
    /// The window fills the screen: the button shows the way back.
    pub fullscreen: bool,
    /// The equalizer is on, loads presets by itself, and the name of the preset in use.
    pub eq: (bool, bool, &'a str),
    /// The window fills the screen: square corners and no outline.
    pub maximized: bool,
    /// The window button the mouse is over.
    pub hover: Option<WinBtn>,
    /// The search bar that is open, if one is.
    pub find: Option<&'a Find>,
    /// The visualizer behind the player bar: what the music is doing and how much of it to show.
    pub vis: Option<(&'a crate::visualizer::Frame, crate::visualizer::Look)>,
}

impl<'a> Content<'a> {
    /// Content with nothing special going on: no seeking, nothing playing, the library has the keys.
    pub fn new(bar: &'a BarView, tree: &'a FolderTree, playlist: &'a Playlist, pl_view: &'a PlView) -> Content<'a> {
        Content {
            bar,
            seeking: None,
            tree,
            playing: None,
            playlist,
            pl_view,
            is_playing: false,
            focus: Focus::Library,
            tab: None,
            drop_at: None,
            ghost: None,
            menu: None,
            cols: (0, 0),
            sizes: (12, 12, 12),
            nav: [false; 3],
            path: "",
            notice: false,
            fullscreen: false,
            eq: (false, false, "Presets"),
            maximized: false,
            hover: None,
            find: None,
            vis: None,
        }
    }
}

/// The column the keys go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Library,
    Playlist,
}

/// How long the mark takes to move from one column to the other when Tab is pressed.
pub const TAB_SECS: f32 = 0.16;

/// How much of the selected rows the middle column and the playlist show `t` (0 to 1) of the way
/// through the move: the column it leaves drains towards the other side while the one it enters fills
/// from the near edge, a little later, as water poured from one vessel into the next.
pub fn tab_fractions(to_playlist: bool, t: f32) -> (f32, f32) {
    let ease = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let (drain, fill) = (1.0 - ease(t / 0.75), ease((t - 0.25) / 0.75));
    if to_playlist {
        (drain, fill)
    } else {
        (fill, drain)
    }
}

/// `r` in screen pixels at `pct` percent: edges are rounded, not sizes, so
/// neighbours that touch in dialog pixels still touch.
fn on_screen(pct: i32, r: Rect) -> Rect {
    let (x, y) = (screen(pct, r.x), screen(pct, r.y));
    Rect::new(x, y, screen(pct, r.x + r.w) - x, screen(pct, r.y + r.h) - y)
}

/// Draws the frame into a window of `w` x `h` screen pixels at `pct`
/// percent: the panels with their headings, the menu bar's names, the
/// folder lists and the player bar.
pub fn render(w: i32, h: i32, pct: i32, font: &mut Font, icons: &Icons, c: &Content) -> Bitmap {
    let mut frame = Bitmap::new(w, h, WINDOW());
    let l = Layout::with_cols(dialog(pct, w), dialog(pct, h), c.cols).with_text(c.sizes.1).with_find(c.find.map(|f| f.col));
    let l = l.with_tools(tool_widths(font, pct, c.sizes.0));
    for r in [l.tree, l.contents, l.playlist, l.bar] {
        let s = on_screen(pct, r);
        gfx::panel(&mut frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_PANEL), PANEL(), BORDER());
    }
    // The visualizer: behind everything the player bar shows.
    if let Some((f, look)) = c.vis {
        // The middle of the play button, for the rings.
        let play = crate::shellbar::BarLayout::new(l.bar).play;
        let centre = (screen(pct, play.x + play.w / 2), screen(pct, play.y + play.h / 2));
        crate::visualizer::draw(&mut frame, on_screen(pct, l.bar), pct, f, &look, centre);
    }
    // The button that adds a folder, at the right of the tree's heading.
    let add = on_screen(pct, l.add_button());
    let plus = screen(pct, ICON);
    icons.draw(&mut frame, Icon::Plus, add.x + (add.w - plus) / 2, add.y + (add.h - plus) / 2, plus, DIM());

    for (tool, r) in l.tool_buttons() {
        let (fill, ink, icon) = match tool {
            Tool::Play => (ACCENT(), ON_DARK(), Some(Icon::Play)),
            Tool::Add => (BUTTON(), TEXT(), Some(Icon::Plus)),
            Tool::Clear => (BUTTON(), TEXT(), None),
        };
        let s = on_screen(pct, r);
        gfx::fill_round(&mut frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), fill);
        let size = screen(pct, TOOL_ICON);
        if let Some(icon) = icon {
            icons.draw(&mut frame, icon, s.x + screen(pct, TOOL_PAD), s.y + (s.h - size) / 2, size, ink);
        }
    }
    for ((nav, r), can) in l.nav_buttons().into_iter().zip(c.nav) {
        let s = on_screen(pct, r);
        let icon = match nav {
            Nav::Back => Icon::ArrowLeft,
            Nav::Forward => Icon::ArrowRight,
            Nav::Up => Icon::ArrowUp,
        };
        if can {
            gfx::fill_round(&mut frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), BUTTON());
        }
        let size = screen(pct, 16);
        icons.draw(&mut frame, icon, s.x + (s.w - size) / 2, s.y + (s.h - size) / 2, size, if can { TEXT() } else { SCROLL() });
    }
    for (corner, r) in l.corner_buttons() {
        // The icon, and whether the button is lit: the equalizer's two are, while they are on.
        let (icon, lit) = match corner {
            Corner::EqOn => (if c.eq.0 { Icon::ToggleOn } else { Icon::ToggleOff }, c.eq.0),
            Corner::EqAuto => (Icon::Equalizer, c.eq.1),
            Corner::EqPresets => (Icon::ChevronDown, false),
            Corner::Mode if crate::theme::current().is_dark() => (Icon::Sun, false),
            Corner::Mode => (Icon::Moon, false),
            Corner::Fullscreen if c.fullscreen => (Icon::FullscreenExit, false),
            Corner::Fullscreen => (Icon::Fullscreen, false),
        };
        let s = on_screen(pct, r);
        gfx::fill_round(&mut frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), if lit { ACCENT_SOFT() } else { BUTTON() });
        let ink = if lit {
            ACCENT()
        } else if matches!(corner, Corner::EqOn | Corner::EqAuto) {
            DIM()
        } else {
            TEXT()
        };
        if corner == Corner::EqPresets {
            // The arrow at the right; the name is written after the icons.
            let size = screen(pct, 14);
            icons.draw(&mut frame, icon, s.x + s.w - size - screen(pct, 8), s.y + (s.h - size) / 2, size, DIM());
        } else {
            let size = screen(pct, 16);
            icons.draw(&mut frame, icon, s.x + (s.w - size) / 2, s.y + (s.h - size) / 2, size, ink);
        }
    }
    let (menu_px, window_px, player_px) = c.sizes;
    {
        crate::pen::set_size(menu_px);
        let r = l.path_rect();
        let mut pen = Pen::new(&mut frame, font, pct);
        let text = pen.fit(c.path, r.w);
        pen.text(r.x, r.y + (r.h - crate::pen::size()) / 2 - 1, &text, if c.notice { ACCENT() } else { DIM() }, r.x, r.w);
        // The name of the preset in use, on its button.
        let (_, b) = l.corner_buttons()[2];
        let name = pen.fit(c.eq.2, b.w - 32);
        pen.text(b.x + 10, b.y + (b.h - crate::pen::size()) / 2 - 1, &name, TEXT(), b.x + 10, b.w - 32);
    }
    crate::pen::set_size(player_px);
    // The accent pulses in the heart, the play button and the time bar when the visualizer's pulsing colour is on.
    crate::theme::set_flow(c.vis.and_then(|(f, look)| look.flow.then_some(f.flow)));
    shellbar::draw(&mut frame, font, icons, pct, l.bar, c.bar, c.seeking);
    crate::theme::set_flow(None);
    crate::pen::set_size(window_px);
    let (mid, pl) = c.tab.unwrap_or(match (c.focus, c.tree.left_has_focus()) {
        (Focus::Library, false) => (1.0, 0.0),
        // The folder list has the keys: no selected row shows in the other two.
        (Focus::Library, true) => (0.0, 0.0),
        (Focus::Playlist, _) => (0.0, 1.0),
    });
    c.tree.draw_shell(&mut frame, font, icons, pct, l.tree_place(), c.playing, mid);
    shellplaylist::draw(&mut frame, font, icons, pct, l.playlist_panel(), c.playlist, c.pl_view, c.is_playing, c.drop_at, pl);
    if let (Some(f), Some(bar), Some(button), Some(close)) = (c.find, l.find_bar(), l.find_button(), l.find_close()) {
        draw_find(&mut frame, font, icons, pct, bar, button, close, f);
    }

    // Menu bar: the names, side by side; the one whose menu is open is lit.
    let titles = shellmenu::bar_titles(font, pct, l.menu);
    if let Some(open) = c.menu.and_then(|m| m.bar).and_then(|b| titles.get(b)) {
        let s = on_screen(pct, *open);
        gfx::fill_round(&mut frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), ACCENT_SOFT());
    }
    let mut pen = Pen::new(&mut frame, font, pct);
    crate::pen::set_size(menu_px);
    for (name, r) in shellmenu::TITLES.iter().zip(&titles) {
        pen.text(r.x + 10, r.y + (r.h - crate::pen::size()) / 2 - 1, name, TEXT(), r.x, r.w);
    }
    // Headings of the columns.
    crate::pen::set_size(window_px);
    pen.text(l.tree.x + 14, l.tree.y + 12, "Folders", DIM(), l.tree.x, l.tree.w - 28);
    // The playlist column: its name, and how much is in it.
    pen.text(l.playlist.x + 14, l.playlist.y + 12, "Playlist", TEXT(), l.playlist.x, l.playlist.w - 28);
    let after = l.playlist.x + 14 + pen.width("Playlist") + 10;
    pen.text(
        after,
        l.playlist.y + 12,
        &shellplaylist::summary(c.playlist),
        DIM(),
        after,
        (l.playlist.x + l.playlist.w - 14 - after).max(0),
    );
    // The middle column is named after the folder on screen.
    let (name, what) = c.tree.summary();
    let name = pen.fit(&name, l.contents.w - 28);
    pen.text(l.contents.x + 14, l.contents.y + 12, &name, TEXT(), l.contents.x, l.contents.w - 28);
    let after = l.contents.x + 14 + pen.width(&name) + 10;
    pen.text(after, l.contents.y + 12, &what, DIM(), after, (l.contents.x + l.contents.w - 14 - after).max(0));
    crate::pen::set_size(menu_px);
    for (tool, r) in l.tool_buttons() {
        let (label, ink) = match tool {
            Tool::Play => ("Play", ON_DARK()),
            Tool::Add => ("Add to playlist", TEXT()),
            Tool::Clear => ("Clear", TEXT()),
        };
        let indent = TOOL_PAD + if tool == Tool::Clear { 0 } else { TOOL_ICON + TOOL_GAP };
        pen.text(r.x + indent, r.y + (r.h - crate::pen::size()) / 2 - 1, label, ink, r.x, r.w);
    }
    crate::pen::set_size(menu_px);
    // The logo before the menus, and the window's own buttons after them.
    let logo = screen(pct, 16);
    crate::logo::draw(&mut frame, screen(pct, GAP + 4), screen(pct, (MENU_H - 16) / 2), logo);
    for (btn, r) in l.window_buttons() {
        let icon = match btn {
            WinBtn::Minimize => Icon::Minimize,
            WinBtn::Maximize if c.maximized => Icon::Restore,
            WinBtn::Maximize => Icon::Maximize,
            WinBtn::Close => Icon::Close,
        };
        let hot = c.hover == Some(btn);
        let s = on_screen(pct, Rect::new(r.x + 4, r.y + 4, r.w - 8, r.h - 8));
        let close = btn == WinBtn::Close;
        if hot {
            // Four pixels in from the window's edge with the radius four less than the window's: the corner of
            // the button has the same centre as the corner of the window, so the two curves run side by side.
            let radius = if c.maximized { RADIUS_BUTTON } else { WINDOW_RADIUS - 4 };
            gfx::fill_round(&mut frame, s.x, s.y, s.w, s.h, screen(pct, radius), if close { 0xe5484d } else { BUTTON() });
        }
        let size = screen(pct, 14);
        let ink = if hot && close { 0xffffff } else { TEXT() };
        icons.draw(&mut frame, icon, s.x + (s.w - size) / 2, s.y + (s.h - size) / 2, size, ink);
    }
    if let Some(menu) = c.menu {
        menu.draw(&mut frame, font, icons, pct);
    }
    if let Some(g) = &c.ghost {
        draw_ghost(&mut frame, font, icons, pct, g, c.sizes.0);
    }
    if !c.maximized {
        // The window's own edge, with the corners the present step makes round.
        let edge = tr3wave_draw::bitmap::mix(WINDOW(), TEXT(), 0.24);
        gfx::stroke_round(&mut frame, 0, 0, w, h, screen(pct, WINDOW_RADIUS), screen(pct, 1).max(1), edge);
    }
    crate::pen::set_size(crate::menu::FONT_PX as i32);
    frame
}

/// The little note carried by the pointer, with what letting go would do beside it.
fn draw_ghost(frame: &mut Bitmap, font: &mut Font, icons: &Icons, pct: i32, g: &Ghost, text_px: i32) {
    let (w, h) = (frame.w, frame.h);
    let icon = screen(pct, 18);
    let (x, y) = (screen(pct, g.at.0 + 14), screen(pct, g.at.1 + 14));
    let ink = if g.ok { ACCENT() } else { DIM() };
    crate::pen::set_size(text_px);
    let (pill_w, text) = match &g.text {
        Some(t) => {
            let mut pen = Pen::new(frame, font, pct);
            let tw = screen(pct, pen.width(t));
            (icon + tw + screen(pct, 24), Some(t))
        }
        None => (icon + screen(pct, 12), None),
    };
    let pill_h = screen(pct, 28);
    // Inside the window, whatever the pointer is near.
    let (x, y) = (x.min(w - pill_w - 2).max(2), y.min(h - pill_h - 2).max(2));
    gfx::panel(frame, x, y, pill_w, pill_h, screen(pct, RADIUS_BUTTON), PANEL(), if g.ok { ACCENT() } else { BORDER() });
    icons.draw(frame, Icon::Note, x + screen(pct, 6), y + (pill_h - icon) / 2, icon, ink);
    if let Some(t) = text {
        let mut pen = Pen::new(frame, font, pct);
        let tx = (x + icon + screen(pct, 12)) as f32 / pct as f32 * 100.0;
        let ty = (y as f32 / pct as f32 * 100.0) as i32 + (28 - crate::pen::size()) / 2 - 1;
        pen.text(tx as i32, ty, t, if g.ok { TEXT() } else { DIM() }, 0, 4000);
    }
}

/// The search bar at the foot of a column: the field, with a cursor, the Jump button and a cross that closes it.
#[allow(clippy::too_many_arguments)]
fn draw_find(frame: &mut Bitmap, font: &mut Font, icons: &Icons, pct: i32, bar: Rect, button: Rect, close: Rect, f: &Find) {
    let field = Rect::new(bar.x, bar.y, button.x - 6 - bar.x, bar.h);
    let c = on_screen(pct, close);
    gfx::fill_round(frame, c.x, c.y, c.w, c.h, screen(pct, RADIUS_BUTTON), BUTTON());
    let size = screen(pct, 14);
    icons.draw(frame, Icon::Close, c.x + (c.w - size) / 2, c.y + (c.h - size) / 2, size, DIM());
    let s = on_screen(pct, field);
    gfx::panel(frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), PANEL(), ACCENT());
    let b = on_screen(pct, button);
    gfx::fill_round(frame, b.x, b.y, b.w, b.h, screen(pct, RADIUS_BUTTON), ACCENT());
    let mut pen = Pen::new(frame, font, pct);
    let y = bar.y + (bar.h - crate::pen::size()) / 2 - 1;
    let (text, color) = if f.text.is_empty() { ("|".to_string(), TEXT()) } else { (format!("{}|", f.text), TEXT()) };
    // The end of what is typed stays in view when it is longer than the field.
    let room = field.w - 20;
    let shown = if pen.width(&text) > room {
        let skip = text.chars().count().saturating_sub(1);
        (0..skip).map(|n| text.chars().skip(n).collect::<String>()).find(|t| pen.width(t) <= room).unwrap_or_else(|| "|".into())
    } else {
        text
    };
    pen.text(field.x + 10, y, &shown, color, field.x + 10, room);
    let label = "Jump";
    let w = pen.width(label);
    pen.text(button.x + (button.w - w) / 2, y, label, ON_DARK(), button.x, button.w);
}

/// The pictures `--render-shell=<dir>` writes: the default size, the least
/// size, and the least size at 200 %, with nothing playing, and one with a
/// track playing.
pub fn render_all(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let mut font = Font::load("Segoe UI");
    let icons = Icons::new();
    let (idle, sample, tree) = (BarView::idle(), BarView::sample(), FolderTree::default());
    let (pl, view) = (Playlist::new(), PlView::default());
    for (name, (w, h), pct, bar) in [
        ("shell-empty", DEFAULT_SIZE, 100, &idle),
        ("shell-small", MIN_SIZE, 100, &idle),
        ("shell-x2", MIN_SIZE, 200, &idle),
        ("shell-playing", DEFAULT_SIZE, 100, &sample),
    ] {
        let content = Content::new(bar, &tree, &pl, &view);
        render(screen(pct, w), screen(pct, h), pct, &mut font, &icons, &content).save_png(&dir.join(format!("{name}.png")))?;
    }
    // One picture of the player for each theme.
    for theme in crate::theme::names() {
        crate::theme::set(theme);
        let content = Content::new(&sample, &tree, &pl, &view);
        let (w, h) = DEFAULT_SIZE;
        render(w, h, 100, &mut font, &icons, &content).save_png(&dir.join(format!("theme-{}.png", theme.to_lowercase())))?;
    }
    crate::theme::set("Ember");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.w <= outer.x + outer.w && inner.y + inner.h <= outer.y + outer.h
    }

    fn apart(a: Rect, b: Rect) -> bool {
        a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y
    }

    #[test]
    fn each_part_has_its_own_text_size() {
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let (bar, tree) = (BarView::sample(), FolderTree::default());
        let (pl, view) = (Playlist::new(), PlView::default());
        let mut ink = |sizes: (i32, i32, i32), area: Rect| {
            let content = Content { sizes, ..Content::new(&bar, &tree, &pl, &view) };
            let frame = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &icons, &content);
            let mut n = 0;
            for y in area.y..area.y + area.h {
                for x in area.x..area.x + area.w {
                    n += (frame.get(x, y) != Some(WINDOW()) && frame.get(x, y) != Some(PANEL())) as i32;
                }
            }
            n
        };
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        let menu = l.menu;
        let player = Rect::new(l.bar.x + 8, l.bar.y + 8, 200, l.bar.h - 16);
        let columns = Rect::new(l.tree.x + 14, l.tree.y + 8, 100, 24);
        let base = (ink((12, 12, 12), menu), ink((12, 12, 12), player), ink((12, 12, 12), columns));
        assert!(ink((18, 12, 12), menu) > base.0, "a larger menu size makes the menu text bigger");
        assert_eq!(ink((18, 12, 12), player), base.1, "and leaves the player alone");
        assert!(ink((12, 12, 18), player) > base.1, "the player size changes the player's text");
        assert!(ink((12, 18, 12), columns) > base.2, "the window size changes the headings of the columns");
        assert_eq!(ink((12, 12, 18), menu), base.0);
    }

    #[test]
    fn the_navigation_buttons_come_after_the_tools_and_leave_room_for_the_path() {
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        let tools = l.tool_buttons();
        let nav = l.nav_buttons();
        assert!(nav[0].1.x > tools[2].1.x + tools[2].1.w, "after the last tool");
        for pair in nav.windows(2) {
            assert!(pair[0].1.x + pair[0].1.w <= pair[1].1.x);
        }
        let p = l.path_rect();
        assert!(p.x >= nav[2].1.x + nav[2].1.w && p.x + p.w <= l.toolbar.w, "the path fits the toolbar");
        let (x, y) = (nav[1].1.x + 5, nav[1].1.y + 5);
        assert_eq!(l.nav_at(x, y), Some(Nav::Forward));
        assert_eq!(l.nav_at(p.x + 20, p.y + 5), None);
    }

    #[test]
    fn the_window_has_its_own_buttons_flush_right_and_an_empty_stretch_to_drag_it_by() {
        let mut font = Font::load("Segoe UI");
        for (w, h) in [MIN_SIZE, DEFAULT_SIZE, (1920, 1080)] {
            let l = Layout::new(w, h);
            let buttons = l.window_buttons();
            let kinds: Vec<WinBtn> = buttons.iter().map(|b| b.0).collect();
            assert_eq!(kinds, [WinBtn::Minimize, WinBtn::Maximize, WinBtn::Close]);
            assert_eq!(buttons[2].1.x + buttons[2].1.w, w, "close is at the very edge");
            assert!(buttons.iter().all(|(_, r)| inside(*r, l.menu)), "in the top row at {w}");
            let titles = shellmenu::bar_titles(&mut font, 100, l.menu);
            let end = titles.last().map_or(0, |r| r.x + r.w);
            assert!(titles.iter().all(|r| apart(*r, buttons[0].1)), "the menus keep clear of the buttons at {w}");
            let gap = l.drag_area(end);
            assert!(gap.w > 40, "there is room to drag by at {w}: {gap:?}");
            assert!(apart(gap, buttons[0].1) && inside(gap, l.menu));
            assert_eq!(l.window_button_at(buttons[1].1.x + 3, 5), Some(WinBtn::Maximize));
            assert_eq!(l.window_button_at(gap.x + 3, 5), None, "the stretch is no button");
            assert!(gap.x >= end, "and starts after Help");
        }
    }

    #[test]
    fn the_size_is_dragged_by_the_edges_and_corners_and_not_from_inside() {
        let size = (1000, 700);
        assert_eq!(edge_at(size, (0, 300)), Some(Edge::West));
        assert_eq!(edge_at(size, (999, 300)), Some(Edge::East));
        assert_eq!(edge_at(size, (500, 0)), Some(Edge::North));
        assert_eq!(edge_at(size, (500, 699)), Some(Edge::South));
        assert_eq!(edge_at(size, (2, 2)), Some(Edge::NorthWest));
        assert_eq!(edge_at(size, (997, 3)), Some(Edge::NorthEast));
        assert_eq!(edge_at(size, (1, 698)), Some(Edge::SouthWest));
        assert_eq!(edge_at(size, (998, 698)), Some(Edge::SouthEast));
        assert_eq!(edge_at(size, (500, 300)), None);
        assert_eq!(edge_at(size, (EDGE_W, EDGE_W)), None, "just inside the edge is the window");
    }

    #[test]
    fn the_window_buttons_light_up_under_the_mouse_and_maximize_shows_restore_when_maximized() {
        let (bar, tree, pl, view) = (BarView::idle(), FolderTree::default(), Playlist::new(), PlView::default());
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let l = Layout::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        let [(_, min), (_, max), (_, close)] = l.window_buttons();
        let mut draw_it = |hover, maximized| {
            let content = Content { hover, maximized, ..Content::new(&bar, &tree, &pl, &view) };
            render(DEFAULT_SIZE.0, DEFAULT_SIZE.1, 100, &mut font, &icons, &content)
        };
        let calm = draw_it(None, false);
        let on_close = draw_it(Some(WinBtn::Close), false);
        let cell = |f: &Bitmap, r: Rect| f.get(r.x + 8, r.y + 8);
        assert_eq!(cell(&calm, close), Some(WINDOW()), "nothing lit");
        assert_eq!(cell(&on_close, close), Some(0xe5484d), "close goes red");
        assert_eq!(cell(&draw_it(Some(WinBtn::Minimize), false), min), Some(BUTTON()), "the others go grey");
        assert_ne!(calm, draw_it(None, true), "maximized, the middle button is another picture");
        // The red corner is concentric with the window's: both curves have their centre in the same place.
        let (w, centre) = (DEFAULT_SIZE.0, (DEFAULT_SIZE.0 - WINDOW_RADIUS, WINDOW_RADIUS));
        let red = |dx: i32, dy: i32| on_close.get(centre.0 + dx, centre.1 + dy) == Some(0xe5484d);
        assert!(red(6, -6), "a point 8.5 from the centre is inside the red (radius 10)");
        assert!(!red(8, -8), "a point 11.3 from the centre is outside it, between the red and the window's edge");
        assert!(red(0, -9) && !red(0, -11), "straight up, the red ends at 10 from the centre");
        assert_eq!(on_close.get(w - 3, 3), Some(WINDOW()), "and four pixels in from the edge there is plain window");
        let _ = max;
    }

    #[test]
    fn a_maximized_window_has_square_corners_and_a_normal_one_has_round_see_through_ones() {
        let (bar, tree, pl, view) = (BarView::idle(), FolderTree::default(), Playlist::new(), PlView::default());
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let normal = render(400, 300, 100, &mut font, &icons, &Content::new(&bar, &tree, &pl, &view));
        let maxed = render(400, 300, 100, &mut font, &icons, &Content { maximized: true, ..Content::new(&bar, &tree, &pl, &view) });
        let mut buf: Vec<u32> = normal.px.clone();
        crate::gfx::round_corners(&mut buf, 400, 300, WINDOW_RADIUS);
        assert_eq!(buf[0] >> 24, 0, "the very corner is see-through");
        assert_eq!(buf[200] >> 24, 0xff, "the middle of the top edge is solid");
        assert_eq!(buf[150 * 400 + 200] >> 24, 0xff);
        let r = WINDOW_RADIUS as usize;
        let alphas: Vec<u32> = (0..r).flat_map(|y| (0..r).map(move |x| (x, y))).map(|(x, y)| buf[y * 400 + x] >> 24).collect();
        assert!(alphas.iter().any(|&a| a > 0 && a < 0xff), "a pixel on the arc is only partly there");
        assert!(alphas.contains(&0xff) && alphas.contains(&0), "inside the arc solid, outside it nothing");
        let mut square: Vec<u32> = maxed.px.clone();
        crate::gfx::round_corners(&mut square, 400, 300, 0);
        assert!(square.iter().all(|p| p >> 24 == 0xff), "maximized, every pixel is solid");
        assert_ne!(normal, maxed, "the normal window draws its outline");
    }

    #[test]
    fn the_corner_buttons_sit_at_the_right_of_the_toolbar_and_the_path_stops_before_them() {
        for (w, h) in [MIN_SIZE, DEFAULT_SIZE, (1920, 1080)] {
            let l = Layout::new(w, h);
            let all = l.corner_buttons();
            let kinds: Vec<Corner> = all.iter().map(|b| b.0).collect();
            assert_eq!(kinds, [Corner::EqOn, Corner::EqAuto, Corner::EqPresets, Corner::Mode, Corner::Fullscreen]);
            for (i, &(_, r)) in all.iter().enumerate() {
                assert!(inside(r, l.toolbar), "{r:?} is outside the toolbar at {w}");
                for &(_, o) in &all[i + 1..] {
                    assert!(apart(r, o), "{r:?} and {o:?} overlap at {w}");
                }
            }
            let nav_end = l.nav_buttons()[2].1.x + 30;
            assert!(all[0].1.x > nav_end, "the equalizer's buttons keep clear of the navigation at {w}");
            assert_eq!(all[4].1.x + all[4].1.w, l.toolbar.w - GAP, "the full screen button is the last, at the window's edge");
            assert!(l.path_rect().x + l.path_rect().w < all[0].1.x, "the path ends before the buttons");
            assert!(all[2].1.w >= 80, "room for a name");
            // The buttons sit the same distance apart.
            for k in 0..4 {
                assert_eq!(all[k + 1].1.x - (all[k].1.x + all[k].1.w), CORNER_GAP, "button {k} and the next");
            }
            for (c, r) in all {
                assert_eq!(l.corner_at(r.x + 3, r.y + 3), Some(c));
            }
            assert_eq!(l.corner_at(l.path_rect().x + 5, all[0].1.y + 3), None);
        }
    }

    #[test]
    fn the_equalizer_buttons_are_lit_while_on_and_the_preset_button_names_the_preset() {
        let (bar, tree, pl, view) = (BarView::idle(), FolderTree::default(), Playlist::new(), PlView::default());
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let l = Layout::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        let [(_, on), (_, auto), (_, presets), ..] = l.corner_buttons();
        let mut draw_it = |eq: (bool, bool, &str)| {
            let content = Content { eq, ..Content::new(&bar, &tree, &pl, &view) };
            render(DEFAULT_SIZE.0, DEFAULT_SIZE.1, 100, &mut font, &icons, &content)
        };
        let off = draw_it((false, false, "Presets"));
        let lit = draw_it((true, true, "Treble Boost"));
        let corner = |f: &Bitmap, r: Rect| f.get(r.x + 2, r.y + 2);
        assert_eq!(corner(&off, on), Some(BUTTON()), "off: the plain button");
        assert_eq!(corner(&lit, on), Some(ACCENT_SOFT()), "on: lit");
        assert_eq!(corner(&lit, auto), Some(ACCENT_SOFT()), "auto on: lit");
        assert_eq!(corner(&lit, presets), Some(BUTTON()), "the preset button is never lit");
        assert_ne!(off, lit);
        let ink = |f: &Bitmap| {
            (presets.x..presets.x + presets.w - 30)
                .flat_map(|x| (presets.y..presets.y + presets.h).map(move |y| (x, y)))
                .filter(|&(x, y)| f.get(x, y) == Some(TEXT()))
                .count()
        };
        assert!(ink(&lit) > ink(&off), "the longer name has more ink: {} against {}", ink(&lit), ink(&off));
    }

    #[test]
    fn the_mode_button_is_a_moon_in_a_light_theme_and_a_sun_in_a_dark_one_and_the_screen_button_shows_the_way_back() {
        let (bar, tree, pl, view) = (BarView::idle(), FolderTree::default(), Playlist::new(), PlView::default());
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        let (mode, full) = (l.corner_buttons()[3].1, l.corner_buttons()[4].1);
        let mut ink = |theme: &str, fullscreen: bool| {
            crate::theme::set(theme);
            let content = Content { fullscreen, ..Content::new(&bar, &tree, &pl, &view) };
            let f = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &icons, &content);
            let count = |r: Rect| {
                (r.x..r.x + r.w).flat_map(|x| (r.y..r.y + r.h).map(move |y| (x, y))).filter(|&(x, y)| f.get(x, y) == Some(TEXT())).count()
            };
            (count(mode), count(full))
        };
        let (light_mode, windowed) = ink("Ember", false);
        let (dark_mode, _) = ink("Midnight", false);
        let (_, full_screen) = ink("Ember", true);
        crate::theme::set("Ember");
        assert!(light_mode > 10 && dark_mode > 10 && windowed > 10, "all of them are drawn");
        assert_ne!(light_mode, dark_mode, "the moon and the sun are different pictures");
        assert_ne!(windowed, full_screen, "and so are the way in and the way back");
    }

    #[test]
    fn the_mark_drains_from_one_column_while_it_fills_the_other() {
        assert_eq!(tab_fractions(true, 0.0), (1.0, 0.0), "at the start the middle column has it");
        assert_eq!(tab_fractions(true, 1.0), (0.0, 1.0), "at the end the playlist has it");
        assert_eq!(tab_fractions(false, 0.0), (0.0, 1.0));
        assert_eq!(tab_fractions(false, 1.0), (1.0, 0.0));
        let (mid, pl) = tab_fractions(true, 0.4);
        assert!(mid > 0.0 && mid < 1.0 && pl > 0.0 && pl < 1.0, "half way both show a part: {mid} {pl}");
        let mut last = (1.0, 0.0);
        for k in 1..=20 {
            let now = tab_fractions(true, k as f32 / 20.0);
            assert!(now.0 <= last.0 && now.1 >= last.1, "it only drains and fills");
            last = now;
        }
    }

    #[test]
    fn half_way_the_playlist_mark_fills_from_its_left_edge() {
        let mut pl = Playlist::new();
        for i in 0..3 {
            pl.push(tr3wave_core::playlist::Entry::new(format!("/m/{i}.mp3")));
        }
        pl.select_only(1);
        let (tree, view, bar) = (FolderTree::default(), PlView::default(), BarView::idle());
        let mut font = Font::load("Segoe UI");
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        let rows = shellplaylist::PlLayout::new(l.playlist_panel()).rows;
        let y = rows.y + ROW_H_PLAYLIST + ROW_H_PLAYLIST / 2;
        let content = Content { focus: Focus::Playlist, tab: Some((0.5, 0.5)), ..Content::new(&bar, &tree, &pl, &view) };
        let frame = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &Icons::new(), &content);
        assert_eq!(frame.get(rows.x + 3, y), Some(ACCENT_SOFT()), "the left end is filled");
        assert_ne!(frame.get(rows.x + rows.w - 4, y), Some(ACCENT_SOFT()), "the right end is not yet");
    }

    #[test]
    fn only_the_column_with_the_keys_shows_its_selected_rows() {
        let mut pl = Playlist::new();
        for i in 0..3 {
            pl.push(tr3wave_core::playlist::Entry::new(format!("/m/{i}.mp3")));
        }
        pl.select_only(1);
        let (tree, view, bar) = (FolderTree::default(), PlView::default(), BarView::idle());
        let mut font = Font::load("Segoe UI");
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        let rows = shellplaylist::PlLayout::new(l.playlist_panel()).rows;
        let (x, y) = (rows.x + rows.w - 4, rows.y + ROW_H_PLAYLIST + ROW_H_PLAYLIST / 2);
        let mut tint = |focus| {
            let content = Content { focus, ..Content::new(&bar, &tree, &pl, &view) };
            render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &Icons::new(), &content).get(x, y)
        };
        assert_eq!(tint(Focus::Playlist), Some(ACCENT_SOFT()), "shown when the playlist has the keys");
        assert_ne!(tint(Focus::Library), Some(ACCENT_SOFT()), "kept but not shown when the other column has them");
    }

    #[test]
    fn carried_rows_show_a_note_at_the_pointer_and_what_letting_go_does() {
        let (tree, pl, view, bar) = (FolderTree::default(), Playlist::new(), PlView::default(), BarView::sample());
        let mut font = Font::load("Segoe UI");
        let mut draw = |ghost, pct| {
            let content = Content { ghost, ..Content::new(&bar, &tree, &pl, &view) };
            render(1000, 600, pct, &mut font, &Icons::new(), &content)
        };
        let plain = draw(None, 100);
        let differs = |a: &Bitmap, b: &Bitmap| {
            (0..a.w).flat_map(|x| (0..a.h).map(move |y| (x, y))).filter(|&(x, y)| a.get(x, y) != b.get(x, y)).count()
        };
        let bare = draw(Some(Ghost { at: (300, 200), text: None, ok: true }), 100);
        let add = draw(Some(Ghost { at: (300, 200), text: Some("Add track to m3u".into()), ok: true }), 100);
        let no = draw(Some(Ghost { at: (300, 200), text: Some("Can't add to this file".into()), ok: false }), 100);
        assert!(differs(&plain, &bare) > 100, "a note is drawn");
        assert!(differs(&plain, &add) > differs(&plain, &bare) + 300, "with words beside it");
        assert!(differs(&add, &no) > 200, "and another look when it cannot be done");
        let edge = draw(Some(Ghost { at: (995, 595), text: Some("Add track to m3u".into()), ok: true }), 200);
        assert!(differs(&draw(None, 200), &edge) > 100, "kept inside the window at the corner too");
        if std::env::var_os("TR3WAVE_SHOW").is_some() {
            let _ = add.save_png(std::path::Path::new("C:/Users/thund/AppData/Local/Temp/ghost-add.png"));
            let _ = no.save_png(std::path::Path::new("C:/Users/thund/AppData/Local/Temp/ghost-no.png"));
        }
    }

    #[test]
    fn a_notice_is_drawn_in_the_accent_colour_where_the_path_is() {
        let (tree, pl, view, bar) = (FolderTree::default(), Playlist::new(), PlView::default(), BarView::sample());
        let mut font = Font::load("Segoe UI");
        let l = Layout::new(1000, 600);
        let mut draw = |notice| {
            let content = Content { path: "Shuffle enabled", notice, ..Content::new(&bar, &tree, &pl, &view) };
            render(1000, 600, 100, &mut font, &Icons::new(), &content)
        };
        let (path, notice) = (draw(false), draw(true));
        // Where the path is (the toolbar between the arrows and the equalizer buttons).
        let r = l.toolbar;
        let differs = (r.x + 300..r.x + 700)
            .flat_map(|x| (r.y..r.y + r.h).map(move |y| (x, y)))
            .filter(|&(x, y)| path.get(x, y) != notice.get(x, y))
            .count();
        assert!(differs > 20, "the notice has its own colour where the path is: {differs}");
    }

    #[test]
    fn the_visualizer_is_drawn_behind_the_player_bar_and_only_when_it_is_on() {
        use crate::visualizer::{Frame, Look, Ring, BANDS, RINGS};
        let (tree, pl, view, bar) = (FolderTree::default(), Playlist::new(), PlView::default(), BarView::sample());
        let mut font = Font::load("Segoe UI");
        let mut rings = [Ring::default(); RINGS];
        rings[0] = Ring { age: 0.2, power: 1.0 };
        rings[1] = Ring { age: 0.5, power: 0.8 };
        let loud = Frame { bands: std::array::from_fn(|i| 0.9 - 0.7 * (i as f32 / BANDS as f32)), bass: 0.9, beat: 0.8, flow: 0.35, rings };
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        let on = Look { glow: true, bottom: true, rings: true, flow: true, strength: 1.2, bass: 1.5 };
        let mut draw = |vis| {
            crate::theme::set("tr3wave");
            let content = Content { vis, ..Content::new(&bar, &tree, &pl, &view) };
            let f = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &Icons::new(), &content);
            crate::theme::set("Ember");
            f
        };
        let (with, without) = (draw(Some((&loud, on))), draw(None));
        let r = l.bar;
        let differs = (r.x..r.x + r.w)
            .flat_map(|x| (r.y..r.y + r.h).map(move |y| (x, y)))
            .filter(|&(x, y)| with.get(x, y) != without.get(x, y))
            .count();
        assert!(differs > 3000, "the bar is painted: {differs} pixels");
        let outside =
            (0..MIN_SIZE.0).flat_map(|x| (0..r.y - 2).map(move |y| (x, y))).filter(|&(x, y)| with.get(x, y) != without.get(x, y)).count();
        assert_eq!(outside, 0, "and nothing outside it");
        #[cfg(windows)]
        crate::gfx::tests::check("shell-visualizer.png", &with);
    }

    #[test]
    fn the_tr3wave_theme_paints_every_accent_shape_in_a_gradient() {
        let mut b = Bitmap::new(60, 20, 0xffffff);
        crate::theme::set("tr3wave");
        crate::gfx::fill_round(&mut b, 0, 0, 60, 20, 4, ACCENT());
        let (left, right) = (b.get(6, 10).unwrap(), b.get(53, 10).unwrap());
        assert_ne!(left, right, "from orange to pink across the shape");
        assert!(left >> 16 & 0xff > 0xf5, "the orange end is nearly full red");
        assert!(left >> 8 & 0xff > right >> 8 & 0xff, "and more green than the pink end");
        crate::theme::set("Ember");
        crate::gfx::fill_round(&mut b, 0, 0, 60, 20, 4, ACCENT());
        assert_eq!(b.get(6, 10), b.get(53, 10), "a theme without a gradient stays one colour");

        crate::theme::set("tr3wave");
        let (tree, pl, view) = (FolderTree::default(), Playlist::new(), PlView::default());
        let bar = BarView::sample();
        let mut font = Font::load("Segoe UI");
        let frame = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &Icons::new(), &Content::new(&bar, &tree, &pl, &view));
        crate::theme::set("Ember");
        #[cfg(windows)]
        crate::gfx::tests::check("shell-tr3wave.png", &frame);
    }

    #[test]
    fn the_borders_between_the_columns_can_be_found_and_dragged() {
        let l = Layout::new(1100, 700);
        let (x, y) = (l.tree.x + l.tree.w + GAP / 2, l.tree.y + 100);
        assert_eq!(l.splitter_at(x, y), Some(0));
        assert_eq!(l.splitter_at(l.contents.x + l.contents.w + GAP / 2, y), Some(1));
        assert_eq!(l.splitter_at(l.tree.x + 40, y), None, "inside a column is no border");
        assert_eq!(l.splitter_at(x, l.bar.y + 10), None, "nor is the player bar");
        // Dragging the first border 100 to the right makes the folder column 100 wider.
        let (t, c) = l.dragged(0, x + 100);
        assert_eq!((t, c), (l.tree.w + 100, l.contents.w));
        let wide = Layout::with_cols(1100, 700, (t, c));
        assert_eq!((wide.tree.w, wide.contents.w), (t, c));
        assert_eq!(wide.playlist.x + wide.playlist.w, l.playlist.x + l.playlist.w, "the playlist keeps the right edge");
        // Dragged too far, the playlist keeps its least width and the columns their least.
        let squeezed = Layout::with_cols(1100, 700, (5000, 5000));
        assert!(squeezed.playlist.w >= 240 && squeezed.contents.w >= 200);
        let thin = Layout::with_cols(1100, 700, (10, 10));
        assert!(thin.tree.w >= 120 && thin.contents.w >= 200);
    }

    #[test]
    fn the_parts_fit_the_window_and_do_not_overlap() {
        for (w, h) in [MIN_SIZE, DEFAULT_SIZE, (1920, 1080), (2560, 1440)] {
            let l = Layout::new(w, h);
            let window = Rect::new(0, 0, w, h);
            let parts = [l.menu, l.toolbar, l.tree, l.contents, l.playlist, l.bar];
            for (i, &a) in parts.iter().enumerate() {
                assert!(inside(a, window), "{a:?} is outside {w}x{h}");
                assert!(a.w > 0 && a.h > 0, "{a:?} is empty at {w}x{h}");
                for &b in &parts[i + 1..] {
                    assert!(apart(a, b), "{a:?} and {b:?} overlap at {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn the_toolbar_buttons_fit_the_toolbar_and_a_click_finds_them() {
        for (w, h) in [MIN_SIZE, DEFAULT_SIZE] {
            let l = Layout::new(w, h);
            let buttons = l.tool_buttons();
            for (i, &(_, r)) in buttons.iter().enumerate() {
                assert!(inside(r, l.toolbar), "{r:?} is outside the toolbar");
                for &(_, o) in &buttons[i + 1..] {
                    assert!(apart(r, o), "{r:?} and {o:?} overlap");
                }
            }
            for (tool, r) in buttons {
                assert_eq!(l.tool_at(r.x + r.w / 2, r.y + r.h / 2), Some(tool));
            }
            assert_eq!(l.tool_at(w - 5, l.toolbar.y + 5), None);
        }
    }

    #[test]
    fn the_columns_share_the_width_and_the_playlist_gets_the_rest() {
        let l = Layout::new(1100, 700);
        assert_eq!(l.tree.x, GAP);
        assert_eq!(l.contents.x, l.tree.x + l.tree.w + GAP);
        assert_eq!(l.playlist.x, l.contents.x + l.contents.w + GAP);
        assert_eq!(l.playlist.x + l.playlist.w, l.bar.x + l.bar.w, "the last column ends where the player bar does");
        assert_eq!(l.tree.x, l.bar.x, "and the first begins where it does");
        let wide = Layout::new(2560, 1440);
        assert!(wide.playlist.w > l.playlist.w, "a wider window widens the playlist");
        assert_eq!((wide.tree.w, wide.contents.w), (260, 380), "the others stop growing");
    }

    #[test]
    fn a_window_below_the_least_size_gets_the_least_size_layout() {
        assert_eq!(Layout::new(100, 100), Layout::new(MIN_SIZE.0, MIN_SIZE.1));
    }

    #[test]
    fn the_frame_is_drawn_at_every_scale() {
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        for pct in [100, 150, 200, 300] {
            let (bar, tree) = (BarView::idle(), FolderTree::default());
            let (pl, view) = (Playlist::new(), PlView::default());
            let content = Content::new(&bar, &tree, &pl, &view);
            let frame = render(screen(pct, MIN_SIZE.0), screen(pct, MIN_SIZE.1), pct, &mut font, &icons, &content);
            assert_eq!((frame.w, frame.h), (screen(pct, MIN_SIZE.0), screen(pct, MIN_SIZE.1)));
            assert_eq!(frame.get(0, 0), Some(WINDOW()), "the window colour in the corner at {pct} %");
            let l = on_screen(pct, Layout::new(MIN_SIZE.0, MIN_SIZE.1).playlist);
            assert_eq!(frame.get(l.x + l.w / 2, l.y + l.h / 2), Some(PANEL()), "the playlist panel at {pct} %");
        }
    }

    #[test]
    fn render_all_writes_the_pictures() {
        let dir = std::env::temp_dir().join(format!("tr3wave-shell-render-{}", std::process::id()));
        render_all(&dir).unwrap();
        for n in ["shell-empty.png", "shell-small.png", "shell-x2.png", "shell-playing.png"] {
            assert!(dir.join(n).is_file(), "{n}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A music folder of this test's own, with folders and files in it, and
    /// a tree that has it and a second folder added.
    fn music_tree(test: &str) -> (std::path::PathBuf, FolderTree) {
        let base = std::env::temp_dir().join(format!("tr3wave-shell-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let music = base.join("Musik");
        for dir in ["Elektroniskt", "Indie/Nordiskt", "Jazz"] {
            std::fs::create_dir_all(music.join(dir)).unwrap();
        }
        for file in ["Indie/Nordiskt/Tidvatten.mp3", "Indie/Nordiskt/Ebb.mp3", "Kustväg 9.mp3", "Saltstänk.mp3"] {
            std::fs::write(music.join(file), b"").unwrap();
        }
        std::fs::create_dir_all(base.join("Ljudböcker")).unwrap();
        let lines = [format!("folder|0||{}", music.display()), format!("folder|0||{}", base.join("Ljudböcker").display())];
        (base, FolderTree::from_lines(&lines))
    }

    /// A click `dx`, `dy` from the top-left of the left list or of the right list's rows.
    fn click(tree: &mut FolderTree, right: bool, row: i32, double: bool) {
        let l = Layout::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        let at = l.tree_place();
        let (area, header) = if right { (l.contents, ROW_H) } else { (l.tree, 0) };
        let (x, y) = (area.x + 30, area.y + 44 + header + row * ROW_H + ROW_H / 2);
        tree.press(at, x, y, false, false, double);
    }

    #[test]
    fn a_click_in_the_left_list_shows_the_folder_in_the_middle() {
        let (base, mut tree) = music_tree("click");
        click(&mut tree, false, 0, false);
        assert_eq!(tree.summary(), ("Musik".to_string(), "3 folders · 2 files".to_string()));
        click(&mut tree, false, 1, false);
        assert_eq!(tree.summary(), ("Ljudböcker".to_string(), "empty".to_string()));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_double_click_goes_into_a_folder_and_the_first_row_goes_back() {
        let (base, mut tree) = music_tree("into");
        click(&mut tree, false, 0, false);
        click(&mut tree, true, 1, true); // Indie, after Elektroniskt
        assert_eq!(tree.summary().0, "Indie");
        click(&mut tree, true, 1, true); // ".." is the first row, Nordiskt the second
        assert_eq!(tree.summary(), ("Nordiskt".to_string(), "2 files".to_string()));
        click(&mut tree, true, 0, true);
        assert_eq!(tree.summary().0, "Indie", "the row `..` goes back up");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn the_lists_are_drawn_with_the_folders_in_them() {
        // At the least size the date column is left out, which keeps the pictures the same from one run to the next.
        let (base, mut tree) = music_tree("draw");
        click(&mut tree, false, 0, false);
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let bar = BarView::idle();
        let (pl, view) = (Playlist::new(), PlView::default());
        let content = Content::new(&bar, &tree, &pl, &view);
        let frame = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &icons, &content);
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        // The picked folder is a dark pill, the folder column's first row.
        assert_eq!(frame.get(l.tree.x + 100, l.tree.y + 44 + ROW_H / 2), Some(PICKED()));
        // Nothing is picked in the middle: its first row is on the panel.
        assert_eq!(frame.get(l.contents.x + 150, l.contents.y + 44 + ROW_H + ROW_H / 2), Some(PANEL()));
        #[cfg(windows)]
        crate::gfx::tests::check("shell-tree.png", &frame);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_picked_file_is_marked_in_the_middle_and_a_playing_one_in_the_accent() {
        let (base, mut tree) = music_tree("marks");
        click(&mut tree, false, 0, false);
        click(&mut tree, true, 3, false); // the first file, after three folders
        let playing = base.join("Musik").join("Saltstänk.mp3");
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let bar = BarView::sample();
        let playing_path = playing.to_string_lossy().into_owned();
        let (pl, view) = (Playlist::new(), PlView::default());
        let content = Content { playing: Some(&playing_path), ..Content::new(&bar, &tree, &pl, &view) };
        let frame = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &icons, &content);
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        assert_eq!(frame.get(l.contents.x + 150, l.contents.y + 44 + ROW_H + 3 * ROW_H + 3), Some(ACCENT_SOFT()), "the picked row");
        #[cfg(windows)]
        crate::gfx::tests::check("shell-tree-picked.png", &frame);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn the_playlist_column_shows_the_rows_the_current_track_and_the_selection() {
        let mut pl = Playlist::new();
        for (i, name) in ["Första ljuset", "Tidvatten", "Kustväg 9", "Saltstänk", "Hamnen sover", "Vinterfyr"].iter().enumerate() {
            let mut e = tr3wave_core::playlist::Entry::new(format!("/musik/{name}.mp3"));
            e.display = name.to_string();
            e.length_ms = Some(180_000 + i as u64 * 17_000);
            pl.push(e);
        }
        pl.set_current(Some(1));
        let mut view = PlView::default();
        view.click(&mut pl, 3, false, false, false);
        let (tree, bar) = (FolderTree::default(), BarView::sample());
        let content = Content { is_playing: true, focus: Focus::Playlist, drop_at: Some(4), ..Content::new(&bar, &tree, &pl, &view) };
        let mut font = Font::load("Segoe UI");
        let frame = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &Icons::new(), &content);
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        let row = |k: i32| (l.playlist.x + 120, l.playlist.y + HEAD_H + shellplaylist::COLUMNS_H + k * ROW_H + 8);
        let at = |k: i32| frame.get(row(k).0, row(k).1);
        assert_eq!(at(3), Some(ACCENT_SOFT()), "the selected row");
        assert_eq!(at(0), Some(PANEL()), "a plain row");
        assert_eq!(shellplaylist::summary(&pl), "6 tracks · 22:15");
        #[cfg(windows)]
        crate::gfx::tests::check("shell-playlist.png", &frame);
    }

    #[test]
    fn an_open_menu_is_drawn_on_top_with_its_name_lit() {
        let model = crate::model::Model::for_tests();
        let mut font = Font::load("Segoe UI");
        let icons = Icons::new();
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1);
        let titles = shellmenu::bar_titles(&mut font, 100, l.menu);
        let mut open = OpenMenu::open(3, shellmenu::items(&model, 3), titles[3], &mut font, 100, MIN_SIZE);
        // The pointer is over "Next track", and so over a submenu's neighbour.
        let level = open.levels[0].clone();
        open.hover(level.rect.x + 30, level.rect.y + 6 + 26 * 4 + 13, &mut font, 100, MIN_SIZE);
        let (bar, tree, pl, view) = (BarView::idle(), FolderTree::default(), Playlist::new(), PlView::default());
        let content = Content { menu: Some(&open), ..Content::new(&bar, &tree, &pl, &view) };
        let frame = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &icons, &content);
        let title = titles[3];
        assert_eq!(frame.get(title.x + 4, title.y + title.h / 2), Some(ACCENT_SOFT()), "the name of the open menu is lit");
        let other = titles[0];
        assert_eq!(frame.get(other.x + 4, other.y + other.h / 2), Some(WINDOW()), "and the others are not");
        assert_eq!(
            frame.get(level.rect.x + level.rect.w / 2, level.rect.y + level.rect.h - 3),
            Some(PANEL()),
            "the menu's panel covers what is under it"
        );
        assert_eq!(frame.get(level.rect.x + 8, level.rect.y + 6 + 26 * 4 + 13), Some(ACCENT_SOFT()), "the item under the pointer is lit");
        #[cfg(windows)]
        crate::gfx::tests::check("shell-menu.png", &frame);
    }

    /// Text is set with a font of the system, so the pictures are compared
    /// only where they were made: on Windows, with Segoe UI.
    #[cfg(windows)]
    #[test]
    fn the_empty_frame_matches_the_committed_pictures() {
        let dir = std::env::temp_dir().join(format!("tr3wave-shell-golden-{}", std::process::id()));
        render_all(&dir).unwrap();
        for n in ["shell-empty.png", "shell-small.png", "shell-x2.png", "shell-playing.png"] {
            crate::gfx::tests::check(n, &Bitmap::decode(&std::fs::read(dir.join(n)).unwrap()).unwrap());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_search_bar_takes_the_foot_of_its_column_and_is_drawn_there() {
        use crate::find::{Col, Find};
        let plain = Layout::new(1100, 700);
        assert!(plain.find_bar().is_none());
        for col in [Col::Tree, Col::Contents, Col::Playlist] {
            let l = Layout::new(1100, 700).with_find(Some(col));
            let (bar, button) = (l.find_bar().unwrap(), l.find_button().unwrap());
            let panel = match col {
                Col::Tree => l.tree,
                Col::Contents => l.contents,
                Col::Playlist => l.playlist,
            };
            assert!(inside(bar, panel) && inside(button, bar), "{col:?}: the bar and its button are in the column");
        }
        // The rows of the column stop above the bar; the other columns keep theirs.
        let l = Layout::new(1100, 700).with_find(Some(Col::Playlist));
        let rows = shellplaylist::PlLayout::new(l.playlist_panel()).rows;
        assert!(rows.y + rows.h + 8 <= l.find_bar().unwrap().y, "the last row is clear of the bar");
        assert_eq!(l.playlist_panel().y, l.playlist.y);
        let (with, without) = (l.tree_place().panes.unwrap(), plain.tree_place().panes.unwrap());
        assert_eq!((with.0.h, with.1.h), (without.0.h, without.1.h), "the folder columns are not searched");
        let tree = Layout::new(1100, 700).with_find(Some(Col::Tree)).tree_place().panes.unwrap();
        assert!(tree.0.h < without.0.h && tree.1.h == without.1.h, "only the searched list is shorter");

        // Drawn: the playlist shows the matches, with the bar under them.
        let mut pl = Playlist::new();
        for (i, t) in
            ["Air - Night Hunter", "Air - Sing Sang Sung", "Norrsken - Tidvatten", "Havsbris", "Air - Sexy Boy"].iter().enumerate()
        {
            let mut e = tr3wave_core::playlist::Entry::new(format!("/m/{i}.mp3"));
            e.display = (*t).into();
            e.length_ms = Some(200_000);
            pl.push(e);
        }
        let mut view = PlView::default();
        view.set_find(&pl, "air");
        let find = Find { col: Col::Playlist, text: "air".into() };
        let (tree, bar) = (FolderTree::default(), BarView::sample());
        let content = Content { focus: Focus::Playlist, find: Some(&find), ..Content::new(&bar, &tree, &pl, &view) };
        let mut font = Font::load("Segoe UI");
        let frame = render(MIN_SIZE.0, MIN_SIZE.1, 100, &mut font, &Icons::new(), &content);
        let l = Layout::new(MIN_SIZE.0, MIN_SIZE.1).with_find(Some(Col::Playlist));
        let button = l.find_button().unwrap();
        assert_eq!(frame.get(button.x + 3, button.y + 3), Some(ACCENT()), "the Jump button is the accent colour");
        #[cfg(windows)]
        crate::gfx::tests::check("shell-find.png", &frame);
    }

    #[test]
    fn the_toolbar_buttons_have_the_same_space_on_both_sides_of_what_they_say() {
        let mut font = Font::load("Segoe UI");
        let w = tool_widths(&mut font, 100, 12);
        let mut words = |i: usize| crate::pen::text_width(&mut font, TOOL_WORDS[i].0, 100);
        crate::pen::set_size(12);
        for (i, &(_, icon)) in TOOL_WORDS.iter().enumerate() {
            let picture = if icon { TOOL_ICON + TOOL_GAP } else { 0 };
            assert_eq!(w[i], 2 * TOOL_PAD + picture + words(i), "button {i}: the same margin left and right");
        }
        assert!(w[1] > w[0] && w[1] > w[2], "the longest words, the widest button");
    }

    /// Draws the picture of the player for the README, in the tr3wave theme, with generic music:
    /// `cargo test -p tr3wave make_the_screenshot -- --ignored`.
    #[test]
    #[ignore = "writes assets/screenshot/tr3wave.png"]
    fn make_the_screenshot() {
        use std::time::{Duration, SystemTime};
        let base = std::env::temp_dir().join(format!("tr3wave-screenshot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let date = |n: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(1_514_764_800 + n * 86_400 * 83);
        let make = |path: std::path::PathBuf, n: u64| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::File::create(&path).unwrap().set_modified(date(n)).unwrap();
            path
        };
        let music = base.join("Music");
        let albums: [(&str, &str, &[&str]); 6] = [
            ("Aurora Lane - Night Drive", "Aurora Lane", &["Neon Highway", "Rear View", "Night Drive", "Glass City", "Afterglow"]),
            ("Blue Harbor - Tidewater", "Blue Harbor", &["Low Tide", "Salt and Rope", "Harbor Lights", "Driftwood"]),
            ("Golden Hour - Sunday Drive", "Golden Hour", &["Open Windows", "Sunday Drive", "Gravel Road", "Long Way Home"]),
            ("Lo-Fi Study Beats", "Various Artists", &["Rainy Window", "Coffee Break", "Paper Planes", "Late Notes"]),
            ("Neon Valley - Midnight Run", "Neon Valley", &["Midnight Run", "Pulse", "Signal", "Run Away", "Static Dreams"]),
            ("The Paper Moons - Hello Again", "The Paper Moons", &["Hello Again", "Small Talk", "Paper Moon", "Last Train"]),
        ];
        let mut pl = Playlist::new();
        let mut n = 1;
        let mut files = Vec::new();
        for (k, (dir, artist, songs)) in albums.iter().enumerate() {
            for (i, song) in songs.iter().enumerate() {
                let path = make(music.join(dir).join(format!("{:02} {song}.mp3", i + 1)), n);
                n += 1;
                files.push((path, format!("{artist} - {song}"), 150_000 + ((k * 7 + i * 13) % 11) as u64 * 21_000));
            }
        }
        for (name, k) in [("Aurora Lane - Hello Stranger", 3), ("Blue Harbor - Anchor", 9), ("Neon Valley - Afterhours", 14)] {
            make(music.join(format!("{name}.mp3")), k);
        }
        for dir in ["Podcasts/Weekly Mix", "Podcasts/Morning Show", "Audiobooks/Short Stories", "Workout/Cardio", "Downloads/New"] {
            make(base.join(dir).join("track.mp3"), 5);
        }
        // The playlist: a mix of the songs, one playing.
        for &i in &[0, 5, 9, 14, 18, 2, 12, 20, 7, 16, 3, 11, 19, 8] {
            let (path, shown, len) = &files[i % files.len()];
            let mut e = tr3wave_core::playlist::Entry::new(path.to_string_lossy().into_owned());
            e.display = shown.clone();
            e.length_ms = Some(*len);
            pl.push(e);
        }
        // The playing track is the one the bar names.
        let now = pl.entries().iter().position(|e| e.display == "Aurora Lane - Glass City").unwrap();
        pl.set_current(Some(now));
        pl.select_only(now);
        let playing = pl.entry(now).unwrap().location.clone();
        let lines: Vec<String> = ["Music", "Podcasts", "Audiobooks", "Workout", "Downloads"]
            .iter()
            .map(|d| format!("folder|0||{}", base.join(d).display()))
            .collect();
        // The folders were made just now: give them dates of their own.
        let mut dirs = vec![music.clone()];
        dirs.extend(albums.iter().map(|a| music.join(a.0)));
        for d in ["Podcasts", "Audiobooks", "Workout", "Downloads"] {
            dirs.push(base.join(d));
        }
        for (k, d) in dirs.iter().enumerate() {
            let mut options = std::fs::OpenOptions::new();
            options.write(true);
            #[cfg(windows)]
            std::os::windows::fs::OpenOptionsExt::custom_flags(&mut options, 0x0200_0000); // a folder can be opened
            if let Ok(f) = options.open(d) {
                let _ = f.set_modified(date(20 + k as u64 * 3));
            }
        }
        let mut tree = FolderTree::from_lines(&lines);
        click(&mut tree, false, 0, false);
        tree.key(Layout::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1).tree_place(), crate::widgets::Key::Right, false);
        click(&mut tree, true, 6, false);
        let bar = BarView {
            title: "Glass City".into(),
            detail: "Aurora Lane".into(),
            state: tr3wave_audio::PlayState::Playing,
            pos_ms: 112_000,
            len_ms: Some(218_000),
            volume: 200,
            shuffle: false,
            repeat: true,
            bookmarked: true,
        };
        let view = PlView::default();
        crate::theme::set("tr3wave");
        let mut font = Font::load("JetBrains Mono");
        let content = Content { playing: Some(&playing), is_playing: true, ..Content::new(&bar, &tree, &pl, &view) };
        let frame = render(1280, 760, 100, &mut font, &Icons::new(), &content);
        crate::theme::set("Ember");
        let mut rgb = Vec::with_capacity((frame.w * frame.h * 3) as usize);
        for y in 0..frame.h {
            for x in 0..frame.w {
                let p = frame.get(x, y).unwrap();
                rgb.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
        }
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/screenshot");
        std::fs::create_dir_all(&out).unwrap();
        image::save_buffer(out.join("tr3wave.png"), &rgb, frame.w as u32, frame.h as u32, image::ColorType::Rgb8).unwrap();
        let _ = std::fs::remove_dir_all(base);
    }
}
