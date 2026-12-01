//! The playlist column of the one-window player: which rows show, what a
//! click or a key does to the selection, and how the rows are drawn.
//!
//! The playlist itself is the model's (`tr3wave_core::playlist::Playlist`);
//! this file only holds what the view needs on top of it (the scroll and the
//! row a Shift range starts from) and turns input into changes of the
//! selection or into an [`Act`] the window passes to the model.

use crate::font::Font;
use crate::gfx::{self, Icon, Icons};
use crate::model::PlSort;
use crate::pen::{screen, text_width, Pen};
use crate::theme::*;
use crate::widgets::{Key, Rect};
use tr3wave_core::playlist::Playlist;
use tr3wave_core::text::format_duration_ms;
use tr3wave_draw::Bitmap;

/// One piece of text to draw: where, what, the colour, the clip, and whether it ends at the right.
type Text = (i32, i32, String, u32, (i32, i32), bool);

/// The height of the column's heading, above its rows.
pub const HEAD_H: i32 = 44;
/// The height of the row of column names (Name, Time, Modified), between the heading and the rows.
pub const COLUMNS_H: i32 = ROW_H_PLAYLIST;
/// The width of the scroll bar, right of the rows.
const BAR_W: i32 = 6;

/// What the view keeps besides the playlist.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PlView {
    /// The first row on screen.
    pub scroll: usize,
    /// The row a Shift range starts from.
    pub anchor: usize,
    /// When each file was last changed, as the Modified column writes it, found the
    /// first time a row shows. Streams have none.
    dates: std::cell::RefCell<std::collections::HashMap<String, String>>,
    /// What the list was last ordered by, and whether it is the way down: shown as an arrow in the heading.
    pub sort: Option<(PlSort, bool)>,
    /// The search bar (J) is open: the places in the playlist of the rows that match, which are the only rows shown.
    pub find: Option<Vec<usize>>,
    /// The match that is picked, by its place among the matches.
    pub find_sel: usize,
}

/// Where the columns of a row are, for rows `rows` wide and text `size` pixels big: each is the
/// left edge and width of its cell, in dialog pixels. The date is left out when there is no room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlColumns {
    pub name: (i32, i32),
    pub time: (i32, i32),
    pub modified: Option<(i32, i32)>,
}

impl PlColumns {
    pub fn new(rows: Rect, size: i32) -> PlColumns {
        let end = rows.x + rows.w;
        // A date is ten characters, the time five or seven: room for them in a typeface of one width, and more.
        let date_w = if rows.w >= size * 22 { size * 8 } else { 0 };
        let (time_w, name_x) = (size * 5, rows.x + 40);
        let time_x = end - date_w - 8 - time_w;
        PlColumns {
            name: (name_x, (time_x - 8 - name_x).max(0)),
            time: (time_x, time_w),
            modified: (date_w > 0).then_some((end - date_w, date_w - 8)),
        }
    }
}

/// Where the rows are, in dialog pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlLayout {
    /// The row of column names.
    pub columns: Rect,
    pub rows: Rect,
    pub bar: Rect,
}

impl PlLayout {
    pub fn new(panel: Rect) -> PlLayout {
        let top = HEAD_H + COLUMNS_H;
        let rows = Rect::new(panel.x + 8, panel.y + top, (panel.w - 16 - BAR_W).max(0), (panel.h - top - 8).max(0));
        let columns = Rect::new(rows.x, panel.y + HEAD_H, rows.w + BAR_W, COLUMNS_H);
        PlLayout { columns, rows, bar: Rect::new(rows.x + rows.w, rows.y, BAR_W, rows.h) }
    }

    /// How many whole rows fit; at least one.
    pub fn page(&self) -> usize {
        (self.rows.h / ROW_H_PLAYLIST).max(1) as usize
    }
}

/// What the window has to do after an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    None,
    /// Play this row.
    Play(usize),
    /// Take the selected rows out of the playlist.
    Remove,
    /// Move the selected rows one row up (-1) or down (1).
    Move(isize),
}

impl PlView {
    /// How many rows the list shows: all of the playlist's `len`, or the matches of an open search.
    pub fn rows(&self, len: usize) -> usize {
        self.find.as_ref().map_or(len, Vec::len)
    }

    /// The place in the playlist of shown row `k`.
    fn place(&self, k: usize) -> usize {
        self.find.as_ref().and_then(|h| h.get(k).copied()).unwrap_or(k)
    }

    /// Opens the search, or changes what it looks for: the rows whose title has every word of `text`, the first picked.
    pub fn set_find(&mut self, pl: &Playlist, text: &str) {
        let hits = (0..pl.len()).filter(|&n| pl.entry(n).is_some_and(|e| crate::find::words_match(&e.display, text))).collect();
        self.find = Some(hits);
        (self.find_sel, self.scroll) = (0, 0);
    }

    /// Closes the search: every row is shown again.
    pub fn clear_find(&mut self) {
        self.find = None;
        self.find_sel = 0;
    }

    /// The row in the playlist that the search has picked.
    pub fn find_target(&self) -> Option<usize> {
        self.find.as_ref()?.get(self.find_sel).copied()
    }

    /// Picks the match that is the playlist's row `n`.
    pub fn find_pick(&mut self, n: usize) {
        if let Some(k) = self.find.as_ref().and_then(|h| h.iter().position(|&m| m == n)) {
            self.find_sel = k;
        }
    }

    /// A key that moves the pick among the matches.
    pub fn find_move(&mut self, key: Key, page: usize) {
        let len = self.rows(0);
        if len == 0 {
            return;
        }
        self.find_sel = match key {
            Key::Up => self.find_sel.saturating_sub(1),
            Key::Down => self.find_sel + 1,
            Key::PageUp => self.find_sel.saturating_sub(page),
            Key::PageDown => self.find_sel + page,
            Key::Home => 0,
            _ => len - 1,
        }
        .min(len - 1);
        let row = self.find_sel;
        if row < self.scroll {
            self.scroll = row;
        } else if row >= self.scroll + page {
            self.scroll = row + 1 - page;
        }
        self.clamp(0, page);
    }

    /// Keeps `scroll` within the playlist.
    pub fn clamp(&mut self, len: usize, page: usize) {
        self.scroll = self.scroll.min(self.rows(len).saturating_sub(page));
    }

    /// Scrolls so that `row` is on screen.
    pub fn show(&mut self, row: usize, len: usize, page: usize) {
        if self.find.is_some() {
            return;
        }
        if row < self.scroll {
            self.scroll = row;
        } else if row >= self.scroll + page {
            self.scroll = row + 1 - page;
        }
        self.clamp(len, page);
    }

    /// The wheel: `steps` notches up (positive) or down, three rows each.
    pub fn wheel(&mut self, steps: i32, len: usize, page: usize) {
        self.scroll = self.scroll.saturating_add_signed(-steps as isize * 3);
        self.clamp(len, page);
    }

    /// The row at a point, if there is one.
    pub fn row_at(&self, l: &PlLayout, len: usize, x: i32, y: i32) -> Option<usize> {
        if !l.rows.contains(x, y) {
            return None;
        }
        let k = self.scroll + ((y - l.rows.y) / ROW_H_PLAYLIST) as usize;
        (k < self.rows(len)).then(|| self.place(k))
    }

    /// When the file at `location` was last changed, written as in the folder list; nothing for a stream or a missing file.
    fn modified(&self, location: &str) -> String {
        let mut dates = self.dates.borrow_mut();
        if dates.len() > 4096 {
            dates.clear();
        }
        dates
            .entry(location.to_string())
            .or_insert_with(|| {
                if location.contains("://") {
                    return String::new();
                }
                std::fs::metadata(location).and_then(|m| m.modified()).map(crate::foldertree::date_text).unwrap_or_default()
            })
            .clone()
    }

    /// The heading under a point, if any: the name, the time or the date.
    pub fn heading_at(&self, l: &PlLayout, size: i32, x: i32, y: i32) -> Option<PlSort> {
        if !l.columns.contains(x, y) {
            return None;
        }
        let c = PlColumns::new(l.rows, size);
        Some(match c.modified {
            Some((dx, _)) if x >= dx => PlSort::Modified,
            _ if x >= c.time.0 - 8 => PlSort::Time,
            _ => PlSort::Name,
        })
    }

    /// A press on a heading: the list is ordered by it, and a second press turns the order round.
    /// The date starts with the newest.
    pub fn sort_click(&mut self, by: PlSort) -> (PlSort, bool) {
        let next = match self.sort {
            Some((b, reverse)) if b == by => (by, !reverse),
            _ => (by, by == PlSort::Modified),
        };
        self.sort = Some(next);
        next
    }

    /// Rows are carried and the mouse is at `y`: the list scrolls a row at a time when `y` is above or below the rows.
    pub fn edge_scroll(&mut self, l: &PlLayout, len: usize, y: i32) {
        if y < l.rows.y {
            self.scroll = self.scroll.saturating_sub(1);
        } else if y >= l.rows.y + l.rows.h {
            self.scroll += 1;
        }
        self.clamp(len, l.page());
    }

    /// Where rows let go at `y` would stand: in front of the row whose boundary is nearest, `len` for the end.
    pub fn drop_index(&self, l: &PlLayout, len: usize, y: i32) -> usize {
        let page = l.page();
        let at = if y < l.rows.y {
            self.scroll
        } else if y >= l.rows.y + l.rows.h {
            self.scroll + page
        } else {
            self.scroll + ((y - l.rows.y + ROW_H_PLAYLIST / 2) / ROW_H_PLAYLIST) as usize
        };
        at.min(len)
    }

    /// A press on row `n`: it selects, Shift extends from the anchor, Ctrl toggles.
    /// A double click plays the row.
    pub fn click(&mut self, pl: &mut Playlist, n: usize, shift: bool, ctrl: bool, double: bool) -> Act {
        if double {
            pl.select_only(n);
            self.anchor = n;
            return Act::Play(n);
        }
        match (shift, ctrl) {
            (true, _) => pl.select_range(self.anchor.min(pl.len().saturating_sub(1)), n),
            (_, true) => {
                pl.toggle_selected(n);
                self.anchor = n;
            }
            _ => {
                pl.select_only(n);
                self.anchor = n;
            }
        }
        pl.cursor = n;
        Act::None
    }

    /// A key while the playlist has the focus. Up and down move the cursor
    /// (Shift extends, Ctrl moves the selected rows), Enter plays, Delete removes.
    pub fn key(&mut self, pl: &mut Playlist, page: usize, key: Key, shift: bool, ctrl: bool) -> Act {
        let len = pl.len();
        if len == 0 {
            return Act::None;
        }
        let cur = pl.cursor.min(len - 1);
        let to = match key {
            Key::Enter => return Act::Play(cur),
            Key::Delete => return Act::Remove,
            Key::Up if ctrl => return Act::Move(-1),
            Key::Down if ctrl => return Act::Move(1),
            Key::Up => cur.saturating_sub(1),
            Key::Down => cur + 1,
            Key::PageUp => cur.saturating_sub(page),
            Key::PageDown => cur + page,
            Key::Home => 0,
            Key::End => len - 1,
            _ => return Act::None,
        }
        .min(len - 1);
        if shift {
            pl.select_range(self.anchor.min(len - 1), to);
        } else {
            pl.select_only(to);
            self.anchor = to;
        }
        pl.cursor = to;
        self.show(to, len, page);
        Act::None
    }
}

/// `r` in screen pixels at `pct` percent.
fn on_screen(pct: i32, r: Rect) -> Rect {
    let (x, y) = (screen(pct, r.x), screen(pct, r.y));
    Rect::new(x, y, screen(pct, r.x + r.w) - x, screen(pct, r.y + r.h) - y)
}

/// What the heading says about the playlist: how many tracks, how long.
pub fn summary(pl: &Playlist) -> String {
    let n = pl.len();
    if n == 0 {
        return String::new();
    }
    let (_, total, unknown) = pl.durations();
    let tracks = if n == 1 { "1 track".to_string() } else { format!("{n} tracks") };
    format!("{tracks} · {}{}", format_duration_ms(total), if unknown { "+" } else { "" })
}

/// Draws the rows of the column whose panel is `panel` (dialog pixels).
/// `playing`: the current track is playing, not just selected.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    frame: &mut Bitmap,
    font: &mut Font,
    icons: &Icons,
    pct: i32,
    panel: Rect,
    pl: &Playlist,
    view: &PlView,
    playing: bool,
    drop_at: Option<usize>,
    reveal: f32,
) {
    let l = PlLayout::new(panel);
    let page = l.page();
    let shown = view.rows(pl.len());
    let scroll = view.scroll.min(shown.saturating_sub(page));
    let mut texts: Vec<Text> = Vec::new();
    let text_y = |row: Rect| row.y + (row.h - crate::pen::size()) / 2 - 1;
    // The columns: the number, the name, the time and (when there is room) when the file was changed.
    let cols = PlColumns::new(l.rows, crate::pen::size());
    let (title_x, title_w) = cols.name;
    let (time_x, time_w) = cols.time;
    let mut headings = vec![(PlSort::Name, "Name", cols.name, false), (PlSort::Time, "Time", cols.time, true)];
    if let Some(m) = cols.modified {
        headings.push((PlSort::Modified, "Modified", m, true));
    }
    for (by, label, (x, w), right) in headings {
        texts.push((x, text_y(l.columns), label.into(), DIM(), (x, w), right));
        // An arrow beside the name of the column the list was ordered by: up for the way up.
        if let (Some((sorted, reverse)), false) = (view.sort, pl.is_empty()) {
            if sorted == by {
                let width = text_width(font, label, pct);
                let ax = if right { x + w - width - 16 } else { x + width + 3 };
                let icon = if reverse { Icon::ChevronDown } else { Icon::ChevronUp };
                let s = on_screen(pct, Rect::new(ax, l.columns.y + (l.columns.h - 12) / 2, 12, 12));
                icons.draw(frame, icon, s.x, s.y, s.w, DIM());
            }
        }
    }
    let rule = on_screen(pct, Rect::new(l.columns.x, l.columns.y + l.columns.h - 1, l.columns.w, 1));
    frame.fill(rule.x, rule.y, rule.w, rule.h.max(1), BORDER());
    for (k, i) in (scroll..shown.min(scroll + page)).enumerate() {
        let n = view.place(i);
        let Some(e) = pl.entry(n) else { continue };
        let row = Rect::new(l.rows.x, l.rows.y + k as i32 * ROW_H_PLAYLIST, l.rows.w, ROW_H_PLAYLIST);
        let pill = on_screen(pct, Rect::new(row.x, row.y + 1, row.w, row.h - 2));
        // While searching, the tint marks the pick; else the rows selected.
        let marked = if view.find.is_some() { view.find_target() == Some(n) } else { e.selected && reveal > 0.0 };
        if marked {
            // A soft tint, no edge.
            // While the mark moves in from the other column it fills from the left edge.
            let kept = if view.find.is_some() { pill.w } else { ((pill.w as f32 * reveal.min(1.0)).round() as i32).max(1) };
            gfx::fill_round(frame, pill.x, pill.y, kept, pill.h, screen(pct, RADIUS_BUTTON), ACCENT_SOFT());
        }
        let now = pl.current() == Some(n);
        let ink = if now { ACCENT() } else { TEXT() };
        // The number, or a small speaker on the track that plays.
        if now {
            let s = on_screen(pct, Rect::new(row.x + 8, row.y + (row.h - 16) / 2, 16, 16));
            icons.draw(frame, if playing { Icon::Volume } else { Icon::Note }, s.x, s.y, s.w, ACCENT());
        } else {
            texts.push((row.x + 8, text_y(row), format!("{:02}", n + 1), DIM(), (row.x + 8, 24), false));
        }
        let length = e.length_ms.map(format_duration_ms).unwrap_or_default();
        // The name goes on as far as the time begins, not to the edge of the column the time is in.
        let name_w = if length.is_empty() {
            time_x + time_w - title_x
        } else {
            (time_x + time_w - text_width(font, &length, pct) - 12 - title_x).max(title_w)
        };
        texts.push((title_x, text_y(row), e.display.clone(), ink, (title_x, name_w), false));
        texts.push((time_x, text_y(row), length, DIM(), (time_x, time_w), true));
        if let Some((dx, dw)) = cols.modified {
            texts.push((dx, text_y(row), view.modified(&e.location), DIM(), (dx, dw), true));
        }
    }
    if pl.is_empty() || shown == 0 {
        let row = Rect::new(l.rows.x, l.rows.y, l.rows.w, ROW_H_PLAYLIST);
        let note = if pl.is_empty() { "Double-click a file or a folder to play it." } else { "Nothing matches." };
        texts.push((row.x + 8, text_y(row), note.into(), DIM(), (row.x, row.w), false));
    }
    // Where tracks carried here would go: a line between two rows.
    if let Some(at) = drop_at.filter(|&at| at >= scroll && at <= scroll + page) {
        let y = l.rows.y + (at - scroll) as i32 * ROW_H_PLAYLIST;
        let s = on_screen(pct, Rect::new(l.rows.x + 4, y - 1, l.rows.w - 8, 2));
        gfx::fill_round(frame, s.x, s.y, s.w, s.h.max(2), s.h.max(2) / 2, ACCENT());
    }
    if shown > page {
        let h = (l.bar.h * page as i32 / shown as i32).max(16).min(l.bar.h);
        let y = l.bar.y + (l.bar.h - h) * scroll as i32 / (shown - page) as i32;
        let s = on_screen(pct, Rect::new(l.bar.x + 1, y, l.bar.w - 2, h));
        gfx::fill_round(frame, s.x, s.y, s.w, s.h, s.w / 2, SCROLL());
    }
    let mut pen = Pen::new(frame, font, pct);
    for (x, y, text, color, clip, right) in texts {
        let shown = pen.fit(&text, clip.1);
        let x = if right { clip.0 + clip.1 - pen.width(&shown) } else { x };
        pen.text(x, y, &shown, color, clip.0, clip.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tr3wave_core::playlist::Entry;

    fn list(n: usize) -> Playlist {
        let mut pl = Playlist::new();
        for i in 0..n {
            let mut e = Entry::new(format!("/music/track{i}.mp3"));
            e.display = format!("Track {i}");
            e.length_ms = Some(60_000 + i as u64 * 1000);
            pl.push(e);
        }
        pl
    }

    fn selected(pl: &Playlist) -> Vec<usize> {
        pl.selected_indices()
    }

    fn layout() -> PlLayout {
        PlLayout::new(Rect::new(500, 70, 560, 530))
    }

    #[test]
    fn the_time_and_the_date_have_room_in_a_wide_typeface_at_every_text_size_and_apart_from_each_other() {
        let mut font = Font::load("JetBrains Mono");
        for size in 9..=22 {
            let c = PlColumns::new(Rect::new(0, 0, 640, 300), size);
            let date = c.modified.expect("room for the date in a wide list");
            let (date_w, time_w) = (font.width("2026-11-18", size as u32), font.width("1:02:03", size as u32));
            assert!(date_w <= date.1, "size {size}: the date is {date_w} wide in a cell {} wide", date.1);
            assert!(time_w <= c.time.1, "size {size}: the time is {time_w} wide in a cell {} wide", c.time.1);
            // What sits between the end of the time and the start of the date.
            let gap = (date.0 + date.1 - date_w) - (c.time.0 + c.time.1);
            assert!(gap >= 16, "size {size}: only {gap} pixels between Time and Modified");
            assert!(c.name.1 > 100, "and the name keeps its room");
        }
        assert!(PlColumns::new(Rect::new(0, 0, 200, 300), 12).modified.is_none(), "a narrow list leaves the date out");
    }

    #[test]
    fn a_press_on_a_heading_orders_the_list_and_a_second_press_turns_the_order_round() {
        let l = layout();
        let mut v = PlView::default();
        let (c, y) = (PlColumns::new(l.rows, 12), l.columns.y + 5);
        assert_eq!(v.heading_at(&l, 12, c.name.0 + 5, y), Some(PlSort::Name));
        assert_eq!(v.heading_at(&l, 12, c.time.0 + 5, y), Some(PlSort::Time));
        assert_eq!(v.heading_at(&l, 12, c.modified.unwrap().0 + 5, y), Some(PlSort::Modified));
        assert_eq!(v.heading_at(&l, 12, c.name.0 + 5, l.rows.y + 5), None, "a row is no heading");
        assert_eq!(v.sort_click(PlSort::Name), (PlSort::Name, false), "A to Z first");
        assert_eq!(v.sort_click(PlSort::Name), (PlSort::Name, true), "then Z to A");
        assert_eq!(v.sort_click(PlSort::Name), (PlSort::Name, false), "and round again");
        assert_eq!(v.sort_click(PlSort::Time), (PlSort::Time, false), "another column starts afresh");
        assert_eq!(v.sort_click(PlSort::Modified), (PlSort::Modified, true), "the date starts with the newest");
    }

    #[test]
    fn an_arrow_marks_the_heading_the_list_is_ordered_by() {
        let (pl, icons) = (list(5), Icons::new());
        let mut font = Font::load("Segoe UI");
        let panel = Rect::new(0, 0, 560, 400);
        let l = PlLayout::new(panel);
        let mut draw_it = |sort| {
            let mut f = Bitmap::new(560, 400, PANEL());
            let view = PlView { sort, ..PlView::default() };
            draw(&mut f, &mut font, &icons, 100, panel, &pl, &view, false, None, 1.0);
            f
        };
        let plain = draw_it(None);
        for by in [PlSort::Name, PlSort::Time, PlSort::Modified] {
            let up = draw_it(Some((by, false)));
            let down = draw_it(Some((by, true)));
            assert_ne!(plain, up, "{by:?}: an arrow");
            assert_ne!(up, down, "{by:?}: up and down are not the same");
        }
        let _ = l;
    }

    #[test]
    fn the_modified_column_has_the_date_of_a_file_and_nothing_for_a_stream_or_a_missing_file() {
        let file = std::env::temp_dir().join(format!("tr3wave-modified-{}.mp3", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let v = PlView::default();
        let date = v.modified(&file.to_string_lossy());
        assert!(date.len() == 10 && date.starts_with("20") && date.as_bytes()[4] == b'-', "a day, no time: {date:?}");
        assert_eq!(v.modified("http://radio:8000/live"), "", "a stream has no date");
        assert_eq!(v.modified("/no/such/file.mp3"), "");
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_click_selects_one_row_and_shift_and_ctrl_extend_it() {
        let (mut pl, mut v) = (list(10), PlView::default());
        assert_eq!(v.click(&mut pl, 2, false, false, false), Act::None);
        assert_eq!(selected(&pl), [2]);
        v.click(&mut pl, 5, true, false, false);
        assert_eq!(selected(&pl), [2, 3, 4, 5], "Shift extends from the row first clicked");
        v.click(&mut pl, 8, false, true, false);
        assert_eq!(selected(&pl), [2, 3, 4, 5, 8], "Ctrl adds one");
        v.click(&mut pl, 3, false, true, false);
        assert_eq!(selected(&pl), [2, 4, 5, 8], "and takes one off again");
        v.click(&mut pl, 0, false, false, false);
        assert_eq!(selected(&pl), [0]);
    }

    #[test]
    fn rows_carried_are_let_go_at_the_nearest_boundary_and_the_list_scrolls_at_the_edges() {
        let l = PlLayout::new(Rect::new(0, 0, 300, 400));
        let mut v = PlView::default();
        assert_eq!(v.drop_index(&l, 50, l.rows.y + 1), 0, "the top of the first row");
        assert_eq!(v.drop_index(&l, 50, l.rows.y + ROW_H_PLAYLIST / 2 + 1), 1, "past the middle of a row: after it");
        assert_eq!(v.drop_index(&l, 50, l.rows.y + 3 * ROW_H_PLAYLIST + 2), 3);
        assert_eq!(v.drop_index(&l, 4, l.rows.y + 20 * ROW_H_PLAYLIST), 4, "below the last row: the end");
        v.scroll = 10;
        assert_eq!(v.drop_index(&l, 50, l.rows.y + 1), 10, "the scrolled list counts from its top row");
        v.edge_scroll(&l, 50, l.rows.y - 5);
        assert_eq!(v.scroll, 9);
        v.edge_scroll(&l, 50, l.rows.y + l.rows.h + 5);
        v.edge_scroll(&l, 50, l.rows.y + l.rows.h + 5);
        assert_eq!(v.scroll, 11);
    }

    #[test]
    fn a_double_click_plays_the_row() {
        let (mut pl, mut v) = (list(4), PlView::default());
        assert_eq!(v.click(&mut pl, 3, false, false, true), Act::Play(3));
        assert_eq!(selected(&pl), [3]);
    }

    #[test]
    fn the_keys_move_the_cursor_and_ask_for_what_the_window_must_do() {
        let (mut pl, mut v) = (list(30), PlView::default());
        v.click(&mut pl, 0, false, false, false);
        v.key(&mut pl, 10, Key::Down, false, false);
        assert_eq!((selected(&pl), pl.cursor), (vec![1], 1));
        v.key(&mut pl, 10, Key::Down, true, false);
        v.key(&mut pl, 10, Key::Down, true, false);
        assert_eq!(selected(&pl), [1, 2, 3], "Shift+Down extends");
        v.key(&mut pl, 10, Key::End, false, false);
        assert_eq!((selected(&pl), pl.cursor), (vec![29], 29));
        assert_eq!(v.scroll, 20, "the cursor is brought into view");
        v.key(&mut pl, 10, Key::Home, false, false);
        assert_eq!((pl.cursor, v.scroll), (0, 0));
        assert_eq!(v.key(&mut pl, 10, Key::Enter, false, false), Act::Play(0));
        assert_eq!(v.key(&mut pl, 10, Key::Delete, false, false), Act::Remove);
        assert_eq!(v.key(&mut pl, 10, Key::Down, false, true), Act::Move(1));
        assert_eq!(v.key(&mut pl, 10, Key::Up, false, true), Act::Move(-1));
        v.key(&mut pl, 10, Key::Up, false, false);
        assert_eq!(pl.cursor, 0, "Up at the top stays");
    }

    #[test]
    fn keys_on_an_empty_playlist_do_nothing() {
        let (mut pl, mut v) = (list(0), PlView::default());
        for key in [Key::Down, Key::Enter, Key::Delete, Key::End] {
            assert_eq!(v.key(&mut pl, 10, key, false, false), Act::None);
        }
    }

    #[test]
    fn the_wheel_scrolls_three_rows_and_stops_at_both_ends() {
        let mut v = PlView::default();
        v.wheel(-1, 30, 10);
        assert_eq!(v.scroll, 3);
        v.wheel(-100, 30, 10);
        assert_eq!(v.scroll, 20, "no further than the last page");
        v.wheel(100, 30, 10);
        assert_eq!(v.scroll, 0);
        v.wheel(-5, 4, 10);
        assert_eq!(v.scroll, 0, "a short list does not scroll");
    }

    #[test]
    fn a_point_finds_its_row_after_the_scroll() {
        let l = layout();
        let mut v = PlView::default();
        let y = |k: i32| l.rows.y + k * ROW_H_PLAYLIST + 5;
        assert_eq!(v.row_at(&l, 10, l.rows.x + 20, y(0)), Some(0));
        assert_eq!(v.row_at(&l, 10, l.rows.x + 20, y(3)), Some(3));
        assert_eq!(v.row_at(&l, 3, l.rows.x + 20, y(3)), None, "below the last row");
        v.scroll = 4;
        assert_eq!(v.row_at(&l, 10, l.rows.x + 20, y(1)), Some(5));
        assert_eq!(v.row_at(&l, 10, l.rows.x - 3, y(0)), None, "left of the rows");
        assert_eq!(v.row_at(&l, 10, l.rows.x + 20, l.rows.y - 3), None, "in the heading");
    }

    #[test]
    fn the_summary_counts_tracks_and_time() {
        assert_eq!(summary(&list(0)), "");
        assert_eq!(summary(&list(1)), "1 track · 1:00");
        assert_eq!(summary(&list(3)), "3 tracks · 3:03");
        let mut pl = list(2);
        pl.push(Entry::new("/music/unknown.mp3"));
        assert!(summary(&pl).ends_with('+'), "a length is missing: {}", summary(&pl));
    }

    #[test]
    fn a_search_shows_only_the_matches_and_a_press_finds_the_row_in_the_playlist() {
        let pl = list(12);
        let mut view = PlView::default();
        view.set_find(&pl, "track 1");
        assert_eq!(view.rows(pl.len()), 3, "Track 1, Track 10 and Track 11");
        assert_eq!(view.find_target(), Some(1), "the first match is the pick");
        view.find_move(Key::Down, 10);
        assert_eq!(view.find_target(), Some(10));
        view.find_move(Key::End, 10);
        assert_eq!(view.find_target(), Some(11));
        view.find_move(Key::Down, 10);
        assert_eq!(view.find_target(), Some(11), "stops at the last match");
        let l = layout();
        let at = |k: i32| view.row_at(&l, pl.len(), l.rows.x + 5, l.rows.y + k * ROW_H_PLAYLIST + 2);
        assert_eq!(
            (at(0), at(1), at(2), at(3)),
            (Some(1), Some(10), Some(11), None),
            "the rows shown are the matches, found in the playlist"
        );
        view.find_pick(10);
        assert_eq!(view.find_target(), Some(10));
        view.set_find(&pl, "zzz");
        assert_eq!((view.rows(pl.len()), view.find_target()), (0, None), "nothing matches");
        view.clear_find();
        assert_eq!(view.rows(pl.len()), 12, "the whole list is back");
        assert_eq!(view.row_at(&l, pl.len(), l.rows.x + 5, l.rows.y + 2), Some(0));
    }

    #[test]
    fn a_long_name_goes_on_until_the_time_begins() {
        let mut font = Font::load("JetBrains Mono");
        let icons = Icons::new();
        let panel = Rect::new(0, 0, 560, 400);
        let l = PlLayout::new(panel);
        let mut pl = Playlist::new();
        let mut e = Entry::new("/music/long.mp3".to_string());
        e.display = "W".repeat(200);
        e.length_ms = Some(253_000);
        pl.push(e);
        let mut f = Bitmap::new(560, 400, PANEL());
        draw(&mut f, &mut font, &icons, 100, panel, &pl, &PlView::default(), false, None, 1.0);
        let cols = PlColumns::new(l.rows, crate::pen::size());
        let (title_x, title_w) = cols.name;
        let row = l.rows.y + ROW_H_PLAYLIST / 2;
        // The old edge of the name column and the start of the time: the name reaches past the first.
        let (old_end, time_text) = (title_x + title_w, cols.time.0 + cols.time.1 - font.width("4:13", crate::pen::size() as u32));
        let ink = |from: i32, to: i32| (from..to).any(|x| (row - 5..row + 5).any(|y| f.get(x, y).is_some_and(|p| p != PANEL())));
        assert!(ink(old_end + 2, old_end + 14), "the name goes on past where the column ends");
        assert!(!ink(time_text - 11, time_text - 1), "and stops a little before the time");
    }
}
