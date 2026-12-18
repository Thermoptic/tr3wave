//! The media library window's content, laid out as Winamp's: the views on
//! the left; on the right a search field, the artists and the albums side
//! by side, the track table under them, and a row of buttons. Picking an
//! artist narrows the albums and the table, picking an album narrows the
//! table further. A skin gives the window's frame and the rectangle for
//! all this; the player lays it out there and draws it in the playlist's
//! font and colours, so it fits any skin.
//!
//! Terms:
//! - *view*: a row of the left list: all music, the newest tracks, or one
//!   folder of the library.
//! - *pane*: the list of artists or the list of albums; its first row is
//!   all of them.
//! - *shown*: the tracks in the table, after view, panes and search.
//! - *picked*: the selected tracks, or all the shown ones when none is.

use crate::model::{AddMode, AppEvent, Model, UiReq};
use crate::widgets::Key;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tr3wave_audio::source::{Context, Sources};
use tr3wave_core::library::{Filter, Group, GroupRow, Library, Sort, Track};
use tr3wave_core::replaygain::Stamp;
use tr3wave_core::Command;
use tr3wave_draw::Rect;

/// A row of the views list.
#[derive(Debug, Clone, PartialEq, Eq)]
enum View {
    All,
    /// The newest tracks first, without the panes.
    Recent,
    /// An empty row above the folders.
    Space,
    Folder(String),
}

/// The lists of the window, in the order Tab goes through them; also
/// where each keeps its scroll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum List {
    Views,
    Artists,
    Albums,
    Tracks,
}

const LISTS: [List; 4] = [List::Views, List::Artists, List::Albums, List::Tracks];

/// A column of the track table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Artist,
    Title,
    Album,
    Time,
    Genre,
    Year,
}

impl Column {
    fn sort(self) -> Sort {
        match self {
            Column::Artist => Sort::Artist,
            Column::Title => Sort::Title,
            Column::Album => Sort::Album,
            Column::Time => Sort::Length,
            Column::Genre => Sort::Genre,
            Column::Year => Sort::Year,
        }
    }
}

/// How wide a column is: a share of what the fixed ones leave, or a
/// number of times the text height.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Width {
    Share(i32),
    Px(i32),
}

/// The table's columns, each with its width and the width of the table,
/// in text heights, from which it is shown.
const TABLE: [(Column, Width, i32); 6] = [
    (Column::Artist, Width::Share(2), 0),
    (Column::Title, Width::Share(3), 0),
    (Column::Album, Width::Share(2), 24),
    (Column::Time, Width::Px(4), 0),
    (Column::Genre, Width::Share(1), 44),
    (Column::Year, Width::Px(3), 34),
];

/// Places `cols` across `area`, left to right.
pub(crate) fn lay<T: Copy>(cols: &[(T, Width)], area: Rect, px: i32) -> Vec<(T, i32, i32)> {
    let fixed: i32 = cols.iter().map(|c| if let Width::Px(n) = c.1 { n * px } else { 0 }).sum();
    let shares: i32 = cols.iter().map(|c| if let Width::Share(n) = c.1 { n } else { 0 }).sum::<i32>().max(1);
    let room = (area.w - fixed).max(0);
    let (mut x, mut used, mut out) = (area.x, 0, Vec::new());
    for &(col, width) in cols {
        let end = match width {
            Width::Share(n) => {
                used += n;
                // Rounded as a running total, so the shares add up to `room`.
                x + room * used / shares - room * (used - n) / shares
            }
            Width::Px(n) => x + n * px,
        }
        .min(area.x + area.w);
        out.push((col, x, end - x));
        x = end;
    }
    out
}

/// Where the library is drawn: the skin's rectangle, the text height, and
/// the size of the skin's scroll thumb, when it gives one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub r: Rect,
    pub px: i32,
    /// Pixels between the lines of text.
    pub gap: i32,
    pub thumb: Option<(i32, i32)>,
    /// The one-window player gives the two lists their own rectangles: the
    /// rows of the left list, and the right list from its header down. `r`
    /// is then unused by the layout.
    pub panes: Option<(Rect, Rect)>,
}

/// How wide a list's scroll bar is when the skin gives no thumb.
const OWN_BAR: i32 = 6;

/// A list with a header row above its rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Table {
    pub(crate) header: Rect,
    pub(crate) rows: Rect,
}

/// Where the parts are in the skin's rectangle, in skin pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Parts {
    pub(crate) views: Rect,
    pub(crate) search: Rect,
    /// The artists and the albums, when the view has them.
    pub(crate) panes: Option<[Table; 2]>,
    pub(crate) table: Table,
    pub(crate) row_h: i32,
    /// The width of each list's scroll bar, right of its rows, and the
    /// length of the skin's thumb.
    pub(crate) bar_w: i32,
    pub(crate) thumb_h: Option<i32>,
}

pub(crate) const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}

impl Parts {
    /// Lays the parts out for `at`; `panes` leaves room for the artists and
    /// the albums above the table. Each list keeps the right of its room
    /// for its scroll bar.
    pub(crate) fn new(at: Place, panes: bool) -> Parts {
        let Place { r, px, gap, .. } = at;
        let bar_w = at.thumb.map_or(OWN_BAR, |t| t.0);
        let row_h = px + gap;
        if let Some((left, right)) = at.panes {
            let head = row_h.min(right.h.max(0));
            let table = Table {
                header: rect(right.x, right.y, right.w, head),
                rows: rect(right.x, right.y + head, (right.w - bar_w).max(0), (right.h - head).max(0)),
            };
            return Parts {
                views: rect(left.x, left.y, (left.w - bar_w).max(0), left.h.max(0)),
                search: rect(right.x, right.y, right.w, 0),
                panes: None,
                table,
                row_h,
                bar_w,
                thumb_h: None,
            };
        }
        // The lists go down to the frame: the state is in the skin's small display.
        let body_h = r.h.max(0);
        let views_w = (r.w * 3 / 10).clamp(60, 120).min(r.w);
        let (x, w) = (r.x + views_w + 3, (r.w - views_w - 3).max(0));
        let search_h = row_h + 3;
        let (list_y, list_h) = (r.y + search_h + 2, (body_h - search_h - 2).max(0));
        let table = |x: i32, y: i32, w: i32, h: i32| {
            let head = row_h.min(h.max(0));
            Table { header: rect(x, y, w, head), rows: rect(x, y + head, (w - bar_w).max(0), (h - head).max(0)) }
        };
        let panes_h = if panes { list_h * 2 / 5 } else { 0 };
        let half = ((w - 3) / 2).max(0);
        let ty = list_y + if panes { panes_h + 3 } else { 0 };
        Parts {
            views: rect(r.x, r.y, (views_w - bar_w).max(0), body_h),
            search: rect(x, r.y, w, search_h),
            panes: panes.then(|| [table(x, list_y, half, panes_h), table(x + half + 3, list_y, (w - half - 3).max(0), panes_h)]),
            table: table(x, ty, w, list_y + list_h - ty),
            row_h,
            bar_w,
            thumb_h: at.thumb.map(|t| t.1),
        }
    }

    /// The scroll bar of a list, right of its rows.
    pub(crate) fn bar(&self, list: List) -> Option<Rect> {
        self.rows(list).map(|r| rect(r.x + r.w, r.y, self.bar_w, r.h))
    }

    /// The rows of a list.
    pub(crate) fn rows(&self, list: List) -> Option<Rect> {
        match list {
            List::Views => Some(self.views),
            List::Artists => self.panes.map(|p| p[0].rows),
            List::Albums => self.panes.map(|p| p[1].rows),
            List::Tracks => Some(self.table.rows),
        }
    }

    /// How many whole rows a list shows; at least one.
    pub(crate) fn page(&self, list: Rect) -> usize {
        (list.h / self.row_h).max(1) as usize
    }

    /// The row of `list` at height `y`, before scrolling.
    pub(crate) fn row(&self, list: Rect, y: i32) -> usize {
        ((y - list.y).max(0) / self.row_h) as usize
    }
}

/// A scan of the folders under way.
#[derive(Debug)]
pub struct Scan {
    id: u64,
    /// Files looked at so far.
    done: usize,
    /// Set to stop it.
    cancel: Arc<AtomicBool>,
}

/// What a scan running on its own thread reports; the number names the scan.
#[derive(Debug)]
pub enum LibEvent {
    Progress(u64, usize),
    /// What one folder holds now.
    Folder(u64, String, Vec<Track>),
    Done(u64),
}

/// A plain press on a table row: it carries the picked tracks once the
/// mouse moves far enough, else it is a click on `row`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Carry {
    Pressed { x: i32, y: i32, row: usize },
    Moving,
}

/// How far the mouse goes before a press carries.
pub(crate) const CARRY_SLACK: i32 = 4;

/// What the window layer has to do after an input.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reaction {
    /// Keep sending the mouse here until the button goes up.
    pub capture: bool,
    pub run: Option<Command>,
}

impl Reaction {
    fn run(c: Command) -> Reaction {
        Reaction { capture: false, run: Some(c) }
    }
}

pub struct LibraryPane {
    pub lib: Library,
    view: View,
    /// The artist and the album picked in the panes; all when none.
    artist: Option<String>,
    album: Option<String>,
    query: String,
    sort: (Sort, bool),
    /// What the panes list.
    artists: Vec<GroupRow>,
    albums: Vec<GroupRow>,
    /// The table's tracks, as places in `lib.tracks`.
    shown: Vec<usize>,
    selected: Vec<bool>,
    /// The table row the keys move from, and where a Shift range starts.
    cursor: usize,
    anchor: usize,
    /// First visible row of each list, by `List`.
    scroll: [usize; 4],
    /// The list the arrow keys move in.
    focus: List,
    /// The list whose thumb the mouse holds, and how far below the
    /// thumb's top it does.
    dragging: Option<(List, i32)>,
    /// The picked tracks held by the mouse, to be let go over the playlist.
    carry: Option<Carry>,
    pub scan: Option<Scan>,
    scans: u64,
    /// The other kind of library: the folders and the names of the files.
    pub tree: crate::foldertree::FolderTree,
    /// Whether the folder tree is the library on screen.
    pub tree_mode: bool,
}

/// The last part of a folder's path, which names it in the views.
fn folder_label(folder: &str) -> String {
    std::path::Path::new(folder).file_name().map_or_else(|| folder.to_string(), |n| n.to_string_lossy().into_owned())
}

impl LibraryPane {
    pub fn new(lib: Library) -> LibraryPane {
        let mut p = LibraryPane {
            lib,
            view: View::All,
            artist: None,
            album: None,
            query: String::new(),
            sort: (Sort::Artist, false),
            artists: Vec::new(),
            albums: Vec::new(),
            shown: Vec::new(),
            selected: Vec::new(),
            cursor: 0,
            anchor: 0,
            scroll: [0; 4],
            focus: List::Tracks,
            dragging: None,
            carry: None,
            scan: None,
            scans: 0,
            tree: Default::default(),
            tree_mode: false,
        };
        p.refresh();
        p
    }

    /// What the window is like, to come back to it (see `FolderTree::state`
    /// for the folder tree): the library's view, the artist, album and
    /// search, the order and where the lists are scrolled.
    pub fn state(&self) -> Vec<(&'static str, String)> {
        let mut v = self.tree.state();
        let view = match &self.view {
            View::Recent => "recent".to_string(),
            View::Folder(f) => format!("folder:{f}"),
            View::All | View::Space => "all".to_string(),
        };
        let sort = match self.sort.0 {
            Sort::Artist => "artist",
            Sort::Title => "title",
            Sort::Album => "album",
            Sort::Length => "length",
            Sort::Year => "year",
            Sort::Genre => "genre",
            Sort::Added => "added",
        };
        v.extend([
            ("ml_view", view),
            ("ml_artist", self.artist.clone().unwrap_or_default()),
            ("ml_album", self.album.clone().unwrap_or_default()),
            ("ml_query", self.query.clone()),
            ("ml_sort", format!("{sort}:{}", if self.sort.1 { "reverse" } else { "forward" })),
            ("ml_scroll", self.scroll.map(|n| n.to_string()).join(",")),
        ]);
        v
    }

    /// Goes back to what `state` wrote, as far as it is still there.
    pub fn restore(&mut self, get: &dyn Fn(&str) -> Option<String>) {
        self.tree.restore(get);
        if let Some(v) = get("ml_view") {
            self.view = match v.as_str() {
                "recent" => View::Recent,
                f if f.starts_with("folder:") => View::Folder(f["folder:".len()..].to_string()),
                _ => View::All,
            };
        }
        self.artist = get("ml_artist").filter(|a| !a.is_empty());
        self.album = get("ml_album").filter(|a| !a.is_empty());
        self.query = get("ml_query").unwrap_or_default();
        if let Some((name, order)) = get("ml_sort").as_deref().and_then(|s| s.split_once(':')).map(|(a, b)| (a.to_string(), b.to_string()))
        {
            let by = match name.as_str() {
                "title" => Sort::Title,
                "album" => Sort::Album,
                "length" => Sort::Length,
                "year" => Sort::Year,
                "genre" => Sort::Genre,
                "added" => Sort::Added,
                _ => Sort::Artist,
            };
            self.sort = (by, order == "reverse");
        }
        // The lists are made from what was restored; a view, artist or album that is
        // gone is dropped by `refresh`.
        self.refresh();
        if let Some(s) = get("ml_scroll") {
            for (slot, n) in self.scroll.iter_mut().zip(s.split(',')) {
                *slot = n.parse().unwrap_or(0);
            }
        }
    }

    fn views(&self) -> Vec<View> {
        let folders = self.lib.folders.iter().map(|f| View::Folder(f.clone()));
        [View::All, View::Recent].into_iter().chain((!self.lib.folders.is_empty()).then_some(View::Space)).chain(folders).collect()
    }
    fn has_panes(&self) -> bool {
        self.view != View::Recent
    }

    fn parts(&self, at: Place) -> Parts {
        Parts::new(at, self.has_panes())
    }

    /// Finds the panes' rows and the table's tracks again, after the
    /// library, the view, a pick, the search or the order changed. A pick
    /// that is no longer there goes; so does the selection: its rows are
    /// other tracks now.
    fn refresh(&mut self) {
        if !self.views().contains(&self.view) {
            self.view = View::All;
        }
        let folder = match &self.view {
            View::Folder(f) => Some(f.as_str()),
            _ => None,
        };
        let within = Filter { folder, query: &self.query, ..Filter::default() };
        let keep = |pick: &mut Option<String>, rows: &[GroupRow]| {
            if pick.as_ref().is_some_and(|p| !rows.iter().any(|g| &g.name == p)) {
                *pick = None;
            }
        };
        if self.view == View::Recent {
            (self.artists, self.albums, self.artist, self.album) = (Vec::new(), Vec::new(), None, None);
        } else {
            self.artists = self.lib.groups(Group::Artist, &within);
            keep(&mut self.artist, &self.artists);
            self.albums = self.lib.groups(Group::Album, &Filter { artist: self.artist.as_deref(), ..within.clone() });
            keep(&mut self.album, &self.albums);
        }
        let (sort, reverse) = if self.view == View::Recent { (Sort::Added, false) } else { self.sort };
        let filter = Filter { artist: self.artist.as_deref(), album: self.album.as_deref(), ..within };
        self.shown = self.lib.find(&filter, sort, reverse);
        self.selected = vec![false; self.shown.len()];
        (self.cursor, self.anchor) = (0, 0);
        self.scroll[List::Tracks as usize] = 0;
    }

    /// The paths of the picked tracks, in table order.
    pub fn picked(&self) -> Vec<String> {
        if self.tree_mode {
            return self.tree.picked();
        }
        let all = !self.selected.contains(&true);
        let rows = self.shown.iter().zip(&self.selected).filter(|(_, &on)| all || on);
        rows.map(|(&i, _)| self.lib.tracks[i].path.clone()).collect()
    }

    /// The folder of the view on screen, when it shows one.
    pub fn folder(&self) -> Option<&str> {
        if self.tree_mode {
            return self.tree.folder();
        }
        match &self.view {
            View::Folder(f) => Some(f),
            _ => None,
        }
    }

    // --- the panes ------------------------------------------------------------

    fn pane(&self, list: List) -> (&[GroupRow], Option<&String>) {
        match list {
            List::Artists => (&self.artists, self.artist.as_ref()),
            _ => (&self.albums, self.album.as_ref()),
        }
    }

    /// The row of a pane its pick is on; 0 is all of them.
    fn picked_row(&self, list: List) -> usize {
        let (rows, pick) = self.pane(list);
        pick.and_then(|name| rows.iter().position(|g| &g.name == name)).map_or(0, |i| i + 1)
    }

    /// Picks row `n` of a pane; row 0 is all of them. A new artist shows
    /// all their albums.
    fn pick(&mut self, list: List, n: usize) {
        self.focus = list;
        let name = n.checked_sub(1).and_then(|i| self.pane(list).0.get(i)).map(|g| g.name.clone());
        if list == List::Artists {
            if self.artist != name {
                self.album = None;
                self.scroll[List::Albums as usize] = 0;
            }
            self.artist = name;
        } else {
            self.album = name;
        }
        self.refresh();
    }

    /// The rows a list has.
    fn len(&self, list: List) -> usize {
        match list {
            List::Views => self.views().len(),
            List::Artists => self.artists.len() + 1,
            List::Albums => self.albums.len() + 1,
            List::Tracks => self.shown.len(),
        }
    }

    // --- scrolling ----------------------------------------------------------

    /// The first visible row of `list` and how many it shows.
    fn window(&self, p: &Parts, list: List) -> (usize, usize) {
        let page = p.rows(list).map_or(1, |r| p.page(r));
        (self.scroll[list as usize].min(self.len(list).saturating_sub(page)), page)
    }

    /// Where the thumb of `list`'s bar is: the skin's thumb always, at
    /// the top when all rows show; the player's own, as long as the share
    /// of the rows in sight, only when some are out of it.
    fn thumb(&self, p: &Parts, list: List) -> Option<Rect> {
        let bar = p.bar(list)?;
        let (scroll, page) = self.window(p, list);
        let len = self.len(list);
        let h = match p.thumb_h {
            Some(h) => h,
            None if len > page => (bar.h * page as i32 / len as i32).max(8),
            None => return None,
        }
        .min(bar.h);
        let y = bar.y + if len > page { (bar.h - h) * scroll as i32 / (len - page) as i32 } else { 0 };
        Some(rect(bar.x, y, bar.w, h))
    }

    /// Scrolls `list` so its thumb's top is at `top`.
    fn scroll_thumb_to(&mut self, p: &Parts, list: List, top: i32) {
        let (Some(bar), Some(thumb)) = (p.bar(list), self.thumb(p, list)) else { return };
        let max = self.len(list).saturating_sub(self.window(p, list).1);
        let track = (bar.h - thumb.h).max(1);
        let t = (top - bar.y).clamp(0, track) as usize;
        self.scroll[list as usize] = (2 * t * max + track as usize) / (2 * track as usize);
    }

    fn show_row(&mut self, p: &Parts, list: List, row: usize) {
        let (scroll, page) = self.window(p, list);
        self.scroll[list as usize] = if row < scroll {
            row
        } else if row >= scroll + page {
            row + 1 - page
        } else {
            scroll
        };
    }

    /// The row of `list` under `x`, `y`, if there is one.
    fn row_at(&self, p: &Parts, list: List, x: i32, y: i32) -> Option<usize> {
        let rows = p.rows(list).filter(|r| r.contains(x, y))?;
        let n = self.window(p, list).0 + p.row(rows, y);
        (n < self.len(list)).then_some(n)
    }

    // --- columns --------------------------------------------------------------

    /// The table's columns with their place across `rows`; the narrow
    /// table leaves some out.
    fn columns(rows: Rect, px: i32) -> Vec<(Column, i32, i32)> {
        let fits: Vec<(Column, Width)> = TABLE.iter().filter(|c| rows.w >= c.2 * px).map(|c| (c.0, c.1)).collect();
        lay(&fits, rows, px)
    }
    #[cfg(test)]
    /// The text of a pane's row `n` in each column.
    fn pane_row(&self, list: List, n: usize) -> [String; 3] {
        let rows = self.pane(list).0;
        let Some(g) = n.checked_sub(1).map(|i| &rows[i]) else {
            let (what, albums) = if list == List::Artists {
                ("artists", rows.iter().map(|g| g.albums).sum::<usize>().to_string())
            } else {
                ("albums", String::new())
            };
            return [format!("All ({} {what})", rows.len()), albums, rows.iter().map(|g| g.tracks).sum::<usize>().to_string()];
        };
        let name = match (g.name.is_empty(), list) {
            (false, _) => g.name.clone(),
            (true, List::Artists) => "(no artist)".into(),
            (true, _) => "(no album)".into(),
        };
        let second = if list == List::Artists { g.albums.to_string() } else { g.year.clone() };
        [name, second, g.tracks.to_string()]
    }

    // --- mouse ----------------------------------------------------------------

    /// The right button went down: the menu is for the row under it.
    pub fn press_right(&mut self, at: Place, x: i32, y: i32) {
        if self.tree_mode {
            return self.tree.press_right(at, x, y);
        }
        let p = self.parts(at);
        if let Some(n) = self.row_at(&p, List::Tracks, x, y).filter(|&n| !self.selected[n]) {
            self.select_only(n);
        }
    }

    fn select_only(&mut self, n: usize) {
        self.selected.fill(false);
        self.selected[n] = true;
        (self.cursor, self.anchor) = (n, n);
    }

    fn select_range(&mut self, to: usize) {
        let (a, b) = (self.anchor.min(to), self.anchor.max(to));
        for (i, on) in self.selected.iter_mut().enumerate() {
            *on = i >= a && i <= b;
        }
        self.cursor = to;
    }

    /// The left button went down at `x`, `y`.
    #[allow(clippy::too_many_arguments)]
    pub fn press(&mut self, at: Place, x: i32, y: i32, shift: bool, ctrl: bool, double: bool) -> Reaction {
        if self.tree_mode {
            return self.tree.press(at, x, y, shift, ctrl, double);
        }
        self.carry = None;
        let p = self.parts(at);
        if let Some(list) = LISTS.into_iter().find(|&l| p.bar(l).is_some_and(|b| b.contains(x, y))) {
            return self.press_bar(&p, list, y);
        }
        if let Some(n) = self.row_at(&p, List::Views, x, y) {
            let v = self.views()[n].clone();
            if v != View::Space && v != self.view {
                (self.view, self.artist, self.album) = (v, None, None);
                self.scroll[List::Artists as usize] = 0;
                self.scroll[List::Albums as usize] = 0;
                self.focus = if self.has_panes() { List::Artists } else { List::Tracks };
                self.refresh();
            }
            return Reaction::default();
        }
        for list in [List::Artists, List::Albums] {
            if let Some(n) = self.row_at(&p, list, x, y) {
                self.pick(list, n);
                return if double { Reaction::run(Command::LibraryOpen) } else { Reaction::default() };
            }
        }
        self.press_table(&p, at.px, (x, y), shift, ctrl, double)
    }

    /// A press on a list's scroll bar takes hold of its thumb, which comes
    /// under the mouse when it was not.
    fn press_bar(&mut self, p: &Parts, list: List, y: i32) -> Reaction {
        let Some(t) = self.thumb(p, list) else { return Reaction::default() };
        let grab = if y >= t.y && y < t.y + t.h { y - t.y } else { t.h / 2 };
        self.dragging = Some((list, grab));
        self.scroll_thumb_to(p, list, y - grab);
        Reaction { capture: true, run: None }
    }

    /// The mouse moved to `x`, `y` with the button down: a held thumb
    /// follows it, held rows start being carried. True when that changed
    /// what the window shows.
    pub fn drag(&mut self, at: Place, x: i32, y: i32) -> bool {
        if self.tree_mode {
            return self.tree.drag(at, x, y);
        }
        if let Some((list, grab)) = self.dragging {
            self.scroll_thumb_to(&self.parts(at), list, y - grab);
            return true;
        }
        let Some(Carry::Pressed { x: px, y: py, .. }) = self.carry else { return false };
        let moved = (x - px).abs().max((y - py).abs()) >= CARRY_SLACK;
        if moved {
            self.carry = Some(Carry::Moving);
        }
        moved
    }

    /// Whether the picked tracks are being carried by the mouse.
    pub fn carrying(&self) -> bool {
        if self.tree_mode {
            return self.tree.carrying();
        }
        self.carry == Some(Carry::Moving)
    }

    /// True once after the picked tracks were carried out by the mouse,
    /// for the window layer to put them where they were let go.
    pub fn take_carried(&mut self) -> bool {
        if self.tree_mode {
            return self.tree.take_carried();
        }
        let moving = self.carry == Some(Carry::Moving);
        if moving {
            self.carry = None;
        }
        moving
    }

    /// A press in the table: its header sorts, its rows select.
    fn press_table(&mut self, p: &Parts, px: i32, (x, y): (i32, i32), shift: bool, ctrl: bool, double: bool) -> Reaction {
        if p.table.header.contains(x, y) && self.view != View::Recent {
            if let Some(&(col, ..)) = Self::columns(p.table.rows, px).iter().find(|&&(_, cx, cw)| x >= cx && x < cx + cw) {
                self.sort = if self.sort.0 == col.sort() { (self.sort.0, !self.sort.1) } else { (col.sort(), false) };
                self.refresh();
            }
            return Reaction::default();
        }
        let Some(n) = self.row_at(p, List::Tracks, x, y) else {
            if p.table.rows.contains(x, y) {
                self.selected.fill(false);
            }
            return Reaction::default();
        };
        self.focus = List::Tracks;
        match (double, shift, ctrl) {
            (true, ..) => {
                self.select_only(n);
                return Reaction::run(Command::LibraryOpen);
            }
            (_, true, _) => self.select_range(n),
            (_, _, true) => {
                self.selected[n] = !self.selected[n];
                (self.cursor, self.anchor) = (n, n);
            }
            _ => {
                // A row already picked keeps the others until the button
                // goes up without carrying them.
                if !self.selected[n] {
                    self.select_only(n);
                }
                self.carry = Some(Carry::Pressed { x, y, row: n });
                return Reaction { capture: true, run: None };
            }
        }
        Reaction::default()
    }

    /// The left button went up: a row clicked without carrying is the only one picked.
    pub fn release(&mut self, at: Place, x: i32, y: i32) -> Option<Command> {
        if self.tree_mode {
            return self.tree.release(at, x, y);
        }
        self.dragging = None;
        if let Some(Carry::Pressed { row, .. }) = self.carry.take() {
            self.select_only(row);
        }
        None
    }

    /// Scrolls the list under the mouse by `steps` wheel notches (up is
    /// positive); the table when it is over none.
    pub fn wheel(&mut self, at: Place, x: i32, y: i32, steps: i32) {
        if self.tree_mode {
            return self.tree.wheel(at, x, y, steps);
        }
        let p = self.parts(at);
        let over = |l: List| [p.rows(l), p.bar(l)].into_iter().flatten().any(|r| r.contains(x, y));
        let under = [List::Views, List::Artists, List::Albums].into_iter().find(|&l| over(l));
        let list = under.unwrap_or(List::Tracks);
        let (scroll, page) = self.window(&p, list);
        let max = self.len(list).saturating_sub(page);
        self.scroll[list as usize] = scroll.saturating_add_signed(-steps as isize * 3).min(max);
    }

    // --- keys -----------------------------------------------------------------

    /// A key while the window has the keyboard: letters go to the search,
    /// Tab goes to the next list (`shift`: the one before), the arrows move
    /// in the list with the focus, Enter plays (`shift`: enqueues). False
    /// for a key the pane has no use for.
    pub fn key(&mut self, at: Place, key: Key, shift: bool) -> (bool, Option<Command>) {
        if self.tree_mode {
            return self.tree.key(at, key, shift);
        }
        let p = self.parts(at);
        match key {
            Key::Char(c) if !c.is_control() => {
                self.query.push(c);
                self.refresh();
            }
            Key::Backspace if !self.query.is_empty() => {
                self.query.pop();
                self.refresh();
            }
            Key::Escape if !self.query.is_empty() => {
                self.query.clear();
                self.refresh();
            }
            Key::Enter => return (true, Some(if shift { Command::LibraryOpenOther } else { Command::LibraryOpen })),
            Key::Tab if self.has_panes() => {
                let order = [List::Artists, List::Albums, List::Tracks];
                let at = order.iter().position(|&l| l == self.focus).unwrap_or(2);
                self.focus = order[(at + if shift { 2 } else { 1 }) % 3];
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End => self.navigate(&p, key, shift),
            _ => return (false, None),
        }
        (true, None)
    }

    fn navigate(&mut self, p: &Parts, key: Key, shift: bool) {
        let list = if self.has_panes() { self.focus } else { List::Tracks };
        let (len, page) = (self.len(list), self.window(p, list).1);
        if len == 0 {
            return;
        }
        let cur = if list == List::Tracks { self.cursor } else { self.picked_row(list) };
        let to = match key {
            Key::Up => cur.saturating_sub(1),
            Key::Down => cur + 1,
            Key::PageUp => cur.saturating_sub(page),
            Key::PageDown => cur + page,
            Key::Home => 0,
            _ => len - 1,
        }
        .min(len - 1);
        match list {
            List::Tracks if shift => self.select_range(to),
            List::Tracks => self.select_only(to),
            _ => self.pick(list, to),
        }
        self.show_row(p, list, to);
    }

    pub fn select_all(&mut self) {
        if self.tree_mode {
            return self.tree.select_all();
        }
        self.selected.fill(true);
    }
}

// --- the library in the player ------------------------------------------------

/// Looks through `folders` for audio files. A file that is as `known` has
/// it keeps what was read from it before; the tags of the others are read.
fn scan(
    id: u64,
    folders: Vec<String>,
    known: HashMap<String, Track>,
    sources: &Sources,
    cx: &Context,
    stop: &AtomicBool,
    report: &dyn Fn(LibEvent) -> bool,
) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut done = 0;
    for folder in folders {
        let files = match sources.of(&folder).expand(&folder, cx) {
            Ok(Some(items)) => items,
            Ok(None) => Vec::new(),
            Err(e) => {
                log::warn!("library: cannot read {folder}: {e}");
                // What the library had there stays until the folder reads again.
                continue;
            }
        };
        let mut found = Vec::with_capacity(files.len());
        for item in files {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let path = item.location;
            let Some(stamp) = Stamp::of(std::path::Path::new(&path)) else { continue };
            let track = match known.get(&path) {
                Some(old) if old.stamp == stamp => old.clone(),
                old => {
                    let meta = sources.of(&path).describe(&path).and_then(Result::ok).unwrap_or_default();
                    Track::new(path, stamp, old.map_or(now, |o| o.added), &meta)
                }
            };
            found.push(track);
            done += 1;
            if done % 20 == 0 && !report(LibEvent::Progress(id, done)) {
                return;
            }
        }
        if !report(LibEvent::Folder(id, folder, found)) {
            return;
        }
    }
    report(LibEvent::Done(id));
}

/// Where files dropped on the window land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropZone {
    /// The folder list (ROOTWIN).
    Folders,
    /// The playlist, at a row, or last.
    Playlist(Option<usize>),
}

/// Whether a dropped file is one to play: a track, a playlist or a CUE sheet.
fn droppable_file(p: &std::path::Path) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let text = p.to_string_lossy();
    tr3wave_core::audio_extensions().any(|e| e == ext) || tr3wave_core::plformats::is_playlist(&text) || tr3wave_core::cue::is_cue(&text)
}

impl Model {
    /// Looks through the library's folders again, in the background; a
    /// scan under way is given up for the new one.
    pub fn library_rescan(&mut self) {
        if self.library.tree_mode {
            // The folder tree has nothing to scan: it reads the folder on screen again.
            return self.library.tree.reload();
        }
        let pane = &mut self.library;
        if let Some(old) = pane.scan.take() {
            old.cancel.store(true, Ordering::Relaxed);
        }
        if pane.lib.folders.is_empty() {
            return;
        }
        pane.scans += 1;
        let (id, cancel) = (pane.scans, Arc::new(AtomicBool::new(false)));
        let folders = pane.lib.folders.clone();
        let known: HashMap<String, Track> = pane.lib.tracks.iter().map(|t| (t.path.clone(), t.clone())).collect();
        let (events, sources, cx, stop) = (self.events.clone(), self.sources.clone(), self.source_context(), cancel.clone());
        let spawned = std::thread::Builder::new()
            .name("tr3wave-library".into())
            .spawn(move || scan(id, folders, known, &sources, &cx, &stop, &|ev| events.send(AppEvent::Library(ev))));
        match spawned {
            Ok(_) => self.library.scan = Some(Scan { id, done: 0, cancel }),
            Err(e) => log::warn!("cannot start a library scan: {e}"),
        }
    }

    pub fn on_library(&mut self, ev: LibEvent) {
        let pane = &mut self.library;
        let (LibEvent::Progress(id, _) | LibEvent::Folder(id, ..) | LibEvent::Done(id)) = &ev;
        if pane.scan.as_ref().is_none_or(|s| s.id != *id) {
            return;
        }
        match ev {
            LibEvent::Progress(_, done) => pane.scan.as_mut().unwrap().done = done,
            LibEvent::Folder(_, folder, found) => {
                if pane.lib.folders.contains(&folder)
                    && pane.lib.tracks.iter().filter(|t| tr3wave_core::library::is_under(&t.path, &folder)).ne(&found)
                {
                    pane.lib.replace_folder(&folder, found);
                    pane.refresh();
                }
            }
            LibEvent::Done(_) => {
                pane.scan = None;
                self.save_library();
            }
        }
    }

    /// Writes the folder tree into the settings; `save_tree` writes the file too.
    pub fn sync_tree(&mut self) {
        let lines = self.library.tree.lines();
        self.config.set_folder_tree(&lines);
    }

    fn save_tree(&mut self) {
        self.sync_tree();
        if let Err(e) = self.config.save() {
            log::warn!("cannot save the folder tree: {e}");
        }
    }

    /// The Folder and Group Editor was closed with OK: `items` is the new tree.
    pub fn library_set_tree(&mut self, items: Vec<crate::foldertree::Item>) {
        self.library.tree.set_items(items);
        self.save_tree();
        self.ui.push(UiReq::Layout);
        self.pl_dirty += 1;
    }

    /// Chooses which library the window shows: the tags (false) or the folder tree.
    #[cfg(test)]
    pub fn set_library_type(&mut self, tree: bool) {
        self.settings_mut().ml_foldertree = tree;
        self.library.tree_mode = tree;
        self.ui.push(UiReq::Layout);
        self.pl_dirty += 1;
    }

    fn save_library(&self) {
        if let Err(e) = self.library.lib.save(&self.paths.library_file()) {
            log::warn!("cannot save the library: {e}");
        }
    }

    pub fn library_menu(&self) -> Vec<crate::menu::MenuItem> {
        use crate::menu::MenuItem;
        // In the one-window player Enter plays and Shift+Enter adds (see `open_command`).
        let mut items = vec![
            MenuItem::cmd("Play", "Enter", Command::LibraryPlay),
            MenuItem::cmd("Add to the playlist", "Shift+Enter", Command::LibraryEnqueue),
            MenuItem::sep(),
            MenuItem::cmd("Add folder", "", Command::LibraryAddFolder),
        ];
        if self.library.tree_mode {
            items.push(MenuItem::cmd("Jump to file", "J", Command::LibraryJump));
            items.push(MenuItem::cmd("Folders and groups", "", Command::LibraryEditFolders));
        }
        if self.library.tree_mode && self.library.tree.on_files() {
            items.push(MenuItem::sep());
            items.push(MenuItem::cmd("Show in the file manager", "", Command::LibraryReveal));
            items.push(MenuItem::cmd("Copy as files", "", Command::LibraryCopyFiles));
        }
        // The Bookmarks folder lists the bookmarks: a track picked there can be taken out of them.
        if self.library.tree_mode && self.library.tree.on_files() && self.library.tree.showing_bookmarks() {
            items.push(MenuItem::cmd("Remove from Bookmarks", "", Command::LibraryRemoveBookmark));
        }
        // In the folder tree only the left column removes a folder: a right click on a track does not.
        let removable = !self.library.tree_mode || self.library.tree.left_has_focus();
        if let Some(folder) = self.library.folder().filter(|_| removable) {
            let what = if self.library.tree_mode { "from the list" } else { "from the library" };
            let name = if crate::foldertree::is_bookmarks(folder) {
                "Bookmarks".to_string()
            } else if crate::foldertree::is_history(folder) {
                "History".to_string()
            } else {
                folder_label(folder)
            };
            items.push(MenuItem::cmd(&format!("Remove “{name}” {what}"), "", Command::LibraryRemoveFolder));
        }
        items
    }

    pub fn library_add_folder(&mut self, folder: &str) {
        if self.library.tree_mode {
            if !self.library.tree.add_root(folder) {
                self.flash("LIBRARY: THE FOLDER IS THERE ALREADY");
            }
            return self.save_tree();
        }
        if !self.library.lib.add_folder(folder) {
            return self.flash("LIBRARY: THE FOLDER IS THERE ALREADY");
        }
        self.library.refresh();
        self.save_library();
        self.library_rescan();
    }

    /// Takes the folder on screen out of the library; its files stay.
    pub fn library_remove_folder(&mut self) {
        if self.library.tree_mode {
            self.library.tree.remove_root();
            return self.save_tree();
        }
        let Some(folder) = self.library.folder().map(str::to_string) else { return };
        self.library.lib.remove_folder(&folder);
        self.library.refresh();
        self.save_library();
        // A scan under way would bring the folder's tracks back.
        if self.library.scan.is_some() {
            self.library_rescan();
        }
    }

    /// Files and folders dropped on the window from another program. On the folder list a folder becomes one of
    /// the folders for good (the other files go to the playlist); anywhere else everything goes to the playlist, a
    /// folder as all the tracks in it, since the playlist holds tracks only: at the row it was dropped on, or last.
    pub fn drop_paths(&mut self, paths: Vec<std::path::PathBuf>, zone: DropZone) {
        if let Some((locations, mode)) = self.plan_drop(paths, zone) {
            self.add(locations, mode);
        }
    }

    /// Takes the folders of a drop into the library and says what is left for the playlist, and where.
    fn plan_drop(&mut self, paths: Vec<std::path::PathBuf>, zone: DropZone) -> Option<(Vec<String>, AddMode)> {
        let mut locations = Vec::new();
        let mut added_folder = false;
        for p in paths {
            let text = p.to_string_lossy().into_owned();
            if p.is_dir() && zone == DropZone::Folders {
                self.library_add_folder(&text);
                added_folder = true;
            } else if p.is_dir() || droppable_file(&p) {
                locations.push(text);
            }
        }
        if locations.is_empty() {
            if !added_folder {
                self.flash("NOTHING TO ADD");
            }
            return None;
        }
        let mode = match zone {
            DropZone::Playlist(Some(at)) => AddMode::Insert(at.min(self.playlist.len())),
            _ => AddMode::Append,
        };
        Some((locations, mode))
    }

    /// Plays the picked tracks in place of the playlist, or adds them to it.
    pub fn library_play(&mut self, mode: AddMode) {
        let picked = self.library.picked();
        if !picked.is_empty() {
            self.add(picked, mode);
        }
    }

    /// What Enter and a double click run (`other`: Shift+Enter): Play, or
    /// Enqueue when that is the default.
    pub fn library_open(&self, other: bool) -> Command {
        if self.settings().enqueue_default != other {
            Command::LibraryEnqueue
        } else {
            Command::LibraryPlay
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rect = rect(0, 0, 400, 300);
    const PX: i32 = 10;
    /// With the classic skin's thumb, 8 by 18.
    const AT: Place = Place { r: R, px: PX, gap: 3, thumb: Some((8, 18)), panes: None };

    fn track(path: &str, artist: &str, album: &str, title: &str) -> Track {
        Track { path: path.into(), artist: artist.into(), album: album.into(), title: title.into(), ..Track::default() }
    }

    fn pane() -> LibraryPane {
        LibraryPane::new(Library {
            folders: vec!["/music".into(), "/more".into()],
            tracks: vec![
                track("/music/1.mp3", "Alpha", "First", "One"),
                track("/music/2.mp3", "Alpha", "First", "Two"),
                track("/music/3.mp3", "Beta", "Second", "Three"),
                track("/more/4.mp3", "Gamma", "Third", "Four"),
            ],
        })
    }

    fn titles(p: &LibraryPane) -> Vec<&str> {
        p.shown.iter().map(|&i| p.lib.tracks[i].title.as_str()).collect()
    }

    fn click(p: &mut LibraryPane, at: Rect, row: i32) -> Reaction {
        p.press(AT, at.x + 5, at.y + row * (PX + 3) + 2, false, false, false)
    }

    fn type_text(p: &mut LibraryPane, text: &str) {
        for c in text.chars() {
            p.key(AT, Key::Char(c), false);
        }
    }

    #[test]
    fn the_parts_fill_the_rectangle_without_overlap() {
        let p = Parts::new(AT, true);
        let [artists, albums] = p.panes.unwrap();
        assert!(p.views.x + p.views.w < p.search.x && p.search.y + p.search.h < artists.header.y);
        assert!(artists.rows.x + artists.rows.w < albums.rows.x && albums.rows.y == artists.rows.y, "side by side");
        assert!(artists.rows.y + artists.rows.h < p.table.header.y, "the table under them");
        for list in [List::Views, List::Artists, List::Albums, List::Tracks] {
            let (rows, bar) = (p.rows(list).unwrap(), p.bar(list).unwrap());
            assert_eq!((bar.x, bar.y, bar.w, bar.h), (rows.x + rows.w, rows.y, 8, rows.h), "{list:?}: a bar of its own at its right");
        }
        let bar = |list| p.bar(list).map(|b| b.x + b.w);
        assert_eq!((bar(List::Albums), bar(List::Tracks)), (Some(R.w), Some(R.w)));
        assert!(bar(List::Views).unwrap() < p.search.x && bar(List::Artists).unwrap() < albums.rows.x);
        assert_eq!(p.table.rows.y + p.table.rows.h, R.h, "the lists go down to the frame");
        assert_eq!(Parts::new(AT, false).table.header.y, artists.header.y, "without the panes the table takes their room");
        let small = Parts::new(Place { r: rect(0, 0, 20, 10), ..AT }, true);
        assert!(small.table.rows.w >= 0 && small.table.rows.h >= 0 && small.views.h >= 0, "too small a window draws nothing wrong");
    }

    #[test]
    fn columns_share_the_width_and_the_narrow_table_drops_some() {
        let wide = LibraryPane::columns(rect(10, 0, 500, 100), PX);
        assert_eq!(wide.iter().map(|c| c.0).collect::<Vec<_>>(), TABLE.map(|c| c.0));
        assert_eq!((wide[0].1, wide.last().map(|c| c.1 + c.2)), (10, Some(510)), "edge to edge");
        assert!(wide.windows(2).all(|w| w[0].1 + w[0].2 == w[1].1), "no gaps");
        let narrow = LibraryPane::columns(rect(0, 0, 200, 100), PX);
        assert_eq!(narrow.iter().map(|c| c.0).collect::<Vec<_>>(), [Column::Artist, Column::Title, Column::Time]);
    }

    #[test]
    fn typing_searches_and_escape_clears() {
        let mut p = pane();
        type_text(&mut p, "alpha");
        assert_eq!((titles(&p), p.artists.len()), (vec!["One", "Two"], 1), "the panes follow the search");
        p.key(AT, Key::Backspace, false);
        assert_eq!(p.query, "alph");
        p.key(AT, Key::Escape, false);
        assert_eq!(titles(&p).len(), 4);
        assert_eq!(p.key(AT, Key::Escape, false), (false, None), "Escape is left to the window when there is no search");
    }

    #[test]
    fn an_artist_narrows_the_albums_and_an_album_the_tracks() {
        let mut p = pane();
        p.lib.tracks.push(track("/music/5.mp3", "Alpha", "Other", "Five"));
        p.refresh();
        let [artists, albums] = p.parts(AT).panes.unwrap();
        assert_eq!(p.pane_row(List::Artists, 0)[0], "All (3 artists)");
        assert_eq!(p.pane_row(List::Albums, 0)[0], "All (4 albums)");
        click(&mut p, artists.rows, 1);
        assert_eq!(p.pane_row(List::Albums, 0)[0], "All (2 albums)", "Alpha's albums only");
        assert_eq!(p.pane_row(List::Artists, 1), ["Alpha", "2", "3"]);
        assert_eq!(titles(&p), ["One", "Two", "Five"]);
        click(&mut p, albums.rows, 1);
        assert_eq!(titles(&p), ["One", "Two"]);
        click(&mut p, artists.rows, 2);
        assert_eq!((p.album.as_deref(), titles(&p)), (None, vec!["Three"]), "a new artist shows all their albums");
        click(&mut p, artists.rows, 0);
        assert_eq!(titles(&p).len(), 5, "the first row is all of them");
        let play = p.press(AT, albums.rows.x + 5, albums.rows.y + 2 * (PX + 3) + 2, false, false, true);
        assert_eq!((play.run, p.picked().len()), (Some(Command::LibraryOpen), 1), "a double click opens the album");
    }

    #[test]
    fn tab_goes_through_the_lists_and_the_arrows_pick_in_a_pane() {
        let mut p = pane();
        p.key(AT, Key::Tab, false);
        assert_eq!(p.focus, List::Artists);
        p.key(AT, Key::Down, false);
        p.key(AT, Key::Down, false);
        assert_eq!((p.artist.as_deref(), titles(&p)), (Some("Beta"), vec!["Three"]));
        p.key(AT, Key::Tab, false);
        p.key(AT, Key::Down, false);
        assert_eq!(p.album.as_deref(), Some("Second"));
        p.key(AT, Key::Tab, true);
        assert_eq!(p.focus, List::Artists, "Shift+Tab goes back");
    }

    #[test]
    fn a_folder_is_a_view_of_its_tracks() {
        let mut p = pane();
        let parts = p.parts(AT);
        click(&mut p, parts.views, 2);
        assert_eq!(p.view, View::All, "the empty row above the folders is no view");
        click(&mut p, parts.views, 4);
        assert_eq!((p.folder(), titles(&p), p.artists.len()), (Some("/more"), vec!["Four"], 1));
        p.lib.remove_folder("/more");
        p.refresh();
        assert_eq!(p.view, View::All, "the folder's view goes with it");
        click(&mut p, parts.views, 1);
        assert_eq!((p.view.clone(), p.parts(AT).panes), (View::Recent, None), "the newest come without the panes");
    }

    #[test]
    fn rows_select_as_in_the_playlist_and_what_is_picked_plays() {
        let mut p = pane();
        let rows = p.parts(AT).table.rows;
        let at = |row: i32| (rows.x + 5, rows.y + row * (PX + 3) + 2);
        assert_eq!(p.picked().len(), 4, "nothing selected: all the shown");
        click(&mut p, rows, 0);
        assert_eq!(p.picked(), ["/music/1.mp3"]);
        p.press(AT, at(2).0, at(2).1, true, false, false);
        assert_eq!(p.picked().len(), 3, "Shift takes the range");
        p.press(AT, at(1).0, at(1).1, false, true, false);
        assert_eq!(p.picked().len(), 2, "Ctrl takes one out");
        let double = p.press(AT, at(3).0, at(3).1, false, false, true);
        assert_eq!((double.run, p.picked()), (Some(Command::LibraryOpen), vec!["/more/4.mp3".to_string()]));
        assert_eq!(p.key(AT, Key::Enter, false), (true, Some(Command::LibraryOpen)));
        assert_eq!(p.key(AT, Key::Enter, true), (true, Some(Command::LibraryOpenOther)));
    }

    #[test]
    fn picked_rows_are_carried_once_the_mouse_moves_with_them() {
        let mut p = pane();
        let rows = p.parts(AT).table.rows;
        let (x, y) = (rows.x + 5, rows.y + 2);
        click(&mut p, rows, 0);
        p.press(AT, x, y + PX + 3, true, false, false);
        assert!(p.press(AT, x, y, false, false, false).capture, "a press on a row keeps the mouse");
        assert!(!p.drag(AT, x + 2, y + 2), "a shaky click carries nothing");
        assert!(!p.carrying());
        assert!(p.drag(AT, x, y + 40));
        assert!(p.carrying());
        assert!(p.take_carried() && !p.take_carried() && !p.carrying(), "taken once");
        p.release(AT, x, y + 40);
        assert_eq!(p.picked().len(), 2, "the selection goes along whole");
        p.press(AT, x, y, false, false, false);
        p.release(AT, x, y);
        assert!(!p.take_carried());
        assert_eq!(p.picked(), ["/music/1.mp3"], "a click without moving picks the one row");
    }

    #[test]
    fn the_header_sorts_and_a_second_click_turns_the_order() {
        let mut p = pane();
        let t = p.parts(AT).table;
        let title_x = LibraryPane::columns(t.rows, PX).iter().find(|c| c.0 == Column::Title).unwrap().1;
        p.press(AT, title_x + 3, t.header.y + 2, false, false, false);
        assert_eq!(titles(&p), ["Four", "One", "Three", "Two"]);
        p.press(AT, title_x + 3, t.header.y + 2, false, false, false);
        assert_eq!(titles(&p), ["Two", "Three", "One", "Four"]);
    }

    #[test]
    fn the_library_comes_back_as_it_was_left() {
        let mut p = pane();
        p.view = View::Folder("/more".into());
        p.query = "gam".into();
        p.sort = (Sort::Title, true);
        p.refresh();
        p.scroll = [0, 0, 0, 7];
        let saved = p.state();
        let get = |k: &str| saved.iter().find(|s| s.0 == k).map(|s| s.1.clone());
        let mut back = pane();
        back.restore(&get);
        assert_eq!((back.view.clone(), back.query.as_str(), back.sort), (View::Folder("/more".into()), "gam", (Sort::Title, true)));
        assert_eq!(titles(&back), titles(&p));
        assert_eq!(back.scroll[3], 7);
        // A view of a folder that is gone is dropped.
        let mut gone = pane();
        gone.lib.folders = vec!["/music".into()];
        gone.restore(&get);
        assert_eq!(gone.view, View::All);
    }

    #[test]
    fn the_arrows_move_and_keep_the_row_in_sight() {
        let mut p = pane();
        p.lib.tracks = (0..100).map(|i| track(&format!("/music/{i:03}.mp3"), "A", "B", &format!("{i:03}"))).collect();
        p.refresh();
        p.key(AT, Key::End, false);
        let parts = p.parts(AT);
        let (scroll, page) = p.window(&parts, List::Tracks);
        assert_eq!((p.cursor, scroll), (99, 100 - page));
        p.key(AT, Key::Home, true);
        assert_eq!(p.picked().len(), 100, "Shift+Home takes all above");
        let rows = p.parts(AT).table.rows;
        p.wheel(AT, rows.x + 5, rows.y + 5, -2);
        assert_eq!(p.window(&parts, List::Tracks).0, 6, "three rows a notch");
    }

    #[test]
    fn each_list_scrolls_by_its_own_bar() {
        let mut p = pane();
        p.lib.tracks = (0..100).map(|i| track(&format!("/music/{i:03}.mp3"), &format!("Artist {i:03}"), "B", "T")).collect();
        p.refresh();
        let parts = p.parts(AT);
        let bar = parts.bar(List::Artists).unwrap();
        let thumb = p.thumb(&parts, List::Artists).unwrap();
        assert_eq!((thumb.y, thumb.h), (bar.y, 18), "at the top, as long as the skin's thumb");
        assert!(p.press(AT, bar.x + 2, thumb.y + 5, false, false, false).capture, "the thumb is held");
        assert!(p.drag(AT, bar.x, bar.y + bar.h + 50), "dragged past the end");
        let (scroll, page) = p.window(&parts, List::Artists);
        assert_eq!(scroll, 101 - page, "the last artist in sight");
        assert_eq!((p.scroll[List::Tracks as usize], p.scroll[List::Views as usize]), (0, 0), "the other lists stay");
        assert_eq!(p.artist, None, "scrolling picks nothing");
        p.release(AT, 0, 0);
        assert!(!p.drag(AT, bar.x, bar.y), "let go");

        let table = parts.bar(List::Tracks).unwrap();
        p.press(AT, table.x + 2, table.y + table.h / 2, false, false, false);
        let (scroll, page) = p.window(&parts, List::Tracks);
        assert!((scroll as i32 - (100 - page as i32) / 2).abs() <= 1, "a press on the bar brings the thumb there: {scroll}");
        let own = Place { thumb: None, ..AT };
        let thumb = p.thumb(&p.parts(own), List::Tracks).unwrap();
        assert_eq!(thumb.h, table.h * page as i32 / 100, "the player's own thumb is as long as the share in sight");
        p.lib.tracks.truncate(3);
        p.refresh();
        assert_eq!(p.thumb(&p.parts(own), List::Tracks), None, "and is gone when all rows show");
    }

    #[test]
    fn the_status_counts_the_tracks_and_their_time() {
        let mut p = pane();
        p.lib.tracks[0].length_ms = Some(3_600_000);
        p.lib.tracks[3].length_ms = Some(61_000);
        p.refresh();
    }

    #[test]
    fn a_scan_keeps_unchanged_files_and_reads_the_new() {
        let dir = std::env::temp_dir().join(format!("tr3wave-libscan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["old.mp3", "new.mp3", "notes.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let folder = dir.to_string_lossy().into_owned();
        let old_path = dir.join("old.mp3").to_string_lossy().into_owned();
        let stamp = Stamp::of(&dir.join("old.mp3")).unwrap();
        let old = Track { stamp, added: 7, ..track(&old_path, "Kept", "", "As it was") };
        let known = HashMap::from([(old_path.clone(), old.clone())]);
        let m = Model::for_tests();
        let events = std::cell::RefCell::new(Vec::new());
        scan(1, vec![folder.clone()], known, &m.sources, &m.source_context(), &AtomicBool::new(false), &|ev| {
            events.borrow_mut().push(ev);
            true
        });
        let events = events.into_inner();
        let [LibEvent::Folder(1, f, found), LibEvent::Done(1)] = events.as_slice() else { panic!("{events:?}") };
        assert_eq!(f, &folder);
        let mut names: Vec<(&str, &str)> = found.iter().map(|t| (t.title.as_str(), t.artist.as_str())).collect();
        names.sort();
        assert_eq!(names, [("As it was", "Kept"), ("new", "")], "the text file is no track; the new one shows its name");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_scan_result_fills_the_library_and_is_saved() {
        let mut m = Model::for_tests();
        m.library.lib.add_folder("/music");
        m.library.scan = Some(Scan { id: 3, done: 0, cancel: Arc::new(AtomicBool::new(false)) });
        m.on_library(LibEvent::Folder(2, "/music".into(), vec![track("/music/x.mp3", "", "", "Stale")]));
        assert!(m.library.lib.tracks.is_empty(), "an older scan's news is dropped");
        m.on_library(LibEvent::Progress(3, 40));
        m.on_library(LibEvent::Folder(3, "/music".into(), vec![track("/music/a.mp3", "A", "", "Song")]));
        m.on_library(LibEvent::Done(3));
        assert_eq!(titles(&m.library), vec!["Song"]);
        assert_eq!(Library::load(&m.paths.library_file()), m.library.lib);
        m.library.view = View::Folder("/music".into());
        assert!(m.library_menu().len() > 4, "a folder's view offers to remove it");
        m.library_remove_folder();
        assert!(m.library.lib.folders.is_empty() && m.library.lib.tracks.is_empty());
    }

    #[test]
    fn the_menu_tells_that_enter_plays_and_shift_enter_adds() {
        let m = Model::for_tests();
        let keys = m.library_menu().into_iter().take(2).map(|i| (i.label, i.accel)).collect::<Vec<_>>();
        assert_eq!(keys, [("Play".to_string(), "Enter".to_string()), ("Add to the playlist".to_string(), "Shift+Enter".to_string())]);
    }

    #[test]
    fn files_dropped_on_the_window_go_where_they_were_dropped_and_a_folder_in_the_playlist_is_its_tracks() {
        use crate::foldertree::Item;
        let dir = std::env::temp_dir().join(format!("tr3wave-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let album = dir.join("album");
        std::fs::create_dir_all(album.join("sub")).unwrap();
        for f in ["album/a.mp3", "album/b.flac", "album/notes.txt", "album/sub/c.ogg", "loose.mp3", "readme.txt"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let (album_s, loose_s) = (album.to_string_lossy().into_owned(), dir.join("loose.mp3").to_string_lossy().into_owned());
        let mut m = Model::for_tests();
        m.set_library_type(true);

        // On the folder list a folder is kept for good; a track goes to the playlist, a text file nowhere.
        let (locations, mode) = m.plan_drop(vec![album.clone(), dir.join("loose.mp3"), dir.join("readme.txt")], DropZone::Folders).unwrap();
        assert!(
            m.library.tree.items.iter().any(|i| matches!(i, Item::Folder { path, .. } if *path == album_s)),
            "the folder is one of the folders"
        );
        assert_eq!((locations, mode), (vec![loose_s], AddMode::Append));
        // Only a folder, on the folder list: nothing is left for the playlist.
        let other = dir.join("album2");
        std::fs::create_dir_all(&other).unwrap();
        assert!(m.plan_drop(vec![other], DropZone::Folders).is_none());

        // On the playlist a folder is not added as a folder: its tracks are, at the row it was dropped on.
        let (locations, mode) = m.plan_drop(vec![album.clone(), dir.join("readme.txt")], DropZone::Playlist(Some(7))).unwrap();
        assert_eq!((locations.clone(), mode), (vec![album_s], AddMode::Insert(0)), "a row past the end is the end");
        m.add_now(locations, mode);
        let names: Vec<String> =
            m.playlist.entries().iter().map(|e| e.location.rsplit(['/', '\\']).next().unwrap_or("").to_string()).collect();
        for want in ["a.mp3", "b.flac"] {
            assert!(names.iter().any(|n| n == want), "{want} in {names:?}");
        }
        assert!(!names.iter().any(|n| n.ends_with(".txt") || n == "album"), "only tracks: {names:?}");

        // Nothing to take: nothing to add.
        assert!(m.plan_drop(vec![dir.join("readme.txt")], DropZone::Playlist(None)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
