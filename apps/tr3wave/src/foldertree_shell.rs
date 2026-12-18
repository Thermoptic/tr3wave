//! The folder tree as the one-window player draws it: rounded rows, vector
//! icons, thin scroll bars. It is a child module of `foldertree`, so it reads
//! the tree's state directly; the input handling (`press`, `key`, `wheel`)
//! stays there.
//!
//! The two lists are given their own rectangles through [`Place::panes`]; all
//! sizes are in dialog pixels and are scaled by `pct` when drawn.

use super::*;
use crate::font::Font;
use crate::gfx::{self, Icon, Icons};
use crate::pen::{screen, text_width, Pen as TextPen};
use crate::theme::*;
use tr3wave_draw::bitmap::mix;
use tr3wave_draw::Bitmap;

/// One piece of text to draw once the shapes are in place.
struct Text {
    x: i32,
    y: i32,
    text: String,
    color: u32,
    clip: (i32, i32),
    /// Right-aligned in the clip, as the date is.
    right: bool,
}

/// `r` in screen pixels at `pct` percent.
fn on_screen(pct: i32, r: Rect) -> Rect {
    let (x, y) = (screen(pct, r.x), screen(pct, r.y));
    rect(x, y, screen(pct, r.x + r.w) - x, screen(pct, r.y + r.h) - y)
}

/// The icon `size` dialog pixels square, centred in the height of `row`, `x` from its left.
#[allow(clippy::too_many_arguments)]
fn icon_at(frame: &mut Bitmap, icons: &Icons, pct: i32, icon: Icon, x: i32, row: Rect, size: i32, color: u32) {
    let s = on_screen(pct, rect(x, row.y + (row.h - size) / 2, size, size));
    icons.draw(frame, icon, s.x, s.y, s.w, color);
}

impl FolderTree {
    /// What the right list says about itself: the name of the folder on
    /// screen, and how much is in it.
    pub fn summary(&self) -> (String, String) {
        if self.showing_bookmarks() {
            return ("Bookmarks".into(), String::new());
        }
        if self.showing_history() {
            return ("History".into(), String::new());
        }
        let Some(dir) = &self.dir else { return (String::new(), String::new()) };
        let name = dir.file_name().map_or_else(|| dir.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
        let folders = self.entries.iter().filter(|e| e.dir && !e.up).count();
        let files = self.entries.iter().filter(|e| !e.dir).count();
        let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let what = match (folders, files) {
            (0, 0) => "empty".to_string(),
            (0, f) => plural(f, "file", "files"),
            (d, 0) => plural(d, "folder", "folders"),
            (d, f) => format!("{} · {}", plural(d, "folder", "folders"), plural(f, "file", "files")),
        };
        (name, what)
    }

    /// Draws both lists into the frame, in the places `at.panes` gives.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_shell(&self, frame: &mut Bitmap, font: &mut Font, icons: &Icons, pct: i32, at: Place, playing: Option<&str>, shown: f32) {
        let p = Parts::new(at, false);
        let mut texts: Vec<Text> = Vec::new();
        let text_y = |row: Rect| row.y + (row.h - crate::pen::size()) / 2 - 1;

        // The folders and groups added.
        let (scroll, page) = self.window(&p, List::Views);
        let rows = self.left_rows();
        let current = self.current_row(&rows);
        for (n, lrow) in rows.iter().enumerate().skip(scroll).take(page) {
            let row = rect(p.views.x, p.views.y + (n - scroll) as i32 * p.row_h, p.views.w, p.row_h);
            let on = current == Some(n);
            if on {
                let s = on_screen(pct, rect(row.x, row.y + 1, row.w, row.h - 2));
                gfx::fill_round(frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), PICKED());
            }
            let (ink, label_ink) = if on { (ON_DARK(), ON_DARK()) } else { (DIM(), TEXT()) };
            let indent = self.row_indent(lrow);
            let (name, icon, group) = match lrow {
                LeftRow::Item(i) => {
                    let item = &self.items[*i];
                    let icon = match item {
                        Item::Group { open: true, .. } => Icon::ChevronDown,
                        Item::Group { .. } => Icon::ChevronRight,
                        Item::Folder { .. } => Icon::Folder,
                    };
                    (item.label(), icon, matches!(item, Item::Group { .. }))
                }
                LeftRow::Sub { path, .. } => (label(path), Icon::Folder, false),
            };
            let tx = if group {
                icon_at(frame, icons, pct, icon, row.x + 8 + indent, row, 16, ink);
                row.x + 8 + indent + 22
            } else {
                // An arrow that opens the folder out or folds it in, then the folder.
                if self.row_has_kids(lrow) {
                    let arrow = if self.row_is_open(lrow) { Icon::ChevronDown } else { Icon::ChevronRight };
                    icon_at(frame, icons, pct, arrow, row.x + 4 + indent, row, 12, ink);
                }
                icon_at(frame, icons, pct, icon, row.x + 20 + indent, row, 16, ink);
                row.x + 20 + indent + 22
            };
            texts.push(Text {
                x: tx,
                y: text_y(row),
                text: name,
                color: label_ink,
                clip: (tx, (row.x + row.w - 6 - tx).max(0)),
                right: false,
            });
        }
        if self.items.is_empty() {
            let row = rect(p.views.x, p.views.y, p.views.w, p.row_h);
            texts.push(Text {
                x: row.x + 8,
                y: text_y(row),
                text: "Add a folder with +".into(),
                color: DIM(),
                clip: (row.x, row.w),
                right: false,
            });
        }

        // The right list: the header, then the rows.
        let t = p.table;
        let cols = Self::columns(t.rows, at.px);
        for &(by, x, w) in &cols {
            let label = if by == SortBy::Name { "Name" } else { "Modified" };
            let right = by == SortBy::Date;
            let (tx, tw) = if right { (x, w - 8) } else { (x + 8, w - 8) };
            texts.push(Text { x: tx, y: text_y(t.header), text: label.into(), color: DIM(), clip: (tx, tw), right });
            // An arrow after the name of the column the list is ordered by.
            if let Some((_, reverse)) = self.sort.filter(|s| s.0 == by) {
                let up = reverse == (by == SortBy::Date);
                let ax = if right { x + w - 8 - text_width(font, label, pct) - 16 } else { x + 8 + text_width(font, label, pct) + 3 };
                icon_at(frame, icons, pct, if up { Icon::ChevronUp } else { Icon::ChevronDown }, ax, t.header, 12, DIM());
            }
        }
        let rule = on_screen(pct, rect(t.header.x, t.header.y + t.header.h - 1, t.header.w + p.bar_w, 1));
        frame.fill(rule.x, rule.y, rule.w, rule.h.max(1), BORDER());

        let note = |texts: &mut Vec<Text>, n: i32, what: &str| {
            let row = rect(t.rows.x, t.rows.y + n * p.row_h, t.rows.w, p.row_h);
            texts.push(Text { x: row.x + 8, y: text_y(row), text: what.into(), color: DIM(), clip: (row.x, row.w), right: false });
        };
        if !self.has_folders() {
            note(&mut texts, 0, "No folder is added.");
        } else if self.unreadable {
            note(&mut texts, 0, "The folder cannot be read.");
        } else if self.entries.is_empty() {
            note(&mut texts, 0, "This folder is empty.");
        }
        let (scroll, page) = self.window(&p, List::Tracks);
        for n in scroll..self.entries.len().min(scroll + page) {
            let e = &self.entries[n];
            let row = rect(t.rows.x, t.rows.y + (n - scroll) as i32 * p.row_h, t.rows.w, p.row_h);
            // The column that has not the keys keeps its mark but does not show it.
            if self.selected[n] && shown > 0.0 {
                let mut s = on_screen(pct, rect(row.x, row.y + 1, row.w, row.h - 2));
                // While the mark moves to the other column it drains towards the right edge.
                let kept = ((s.w as f32 * shown.min(1.0)).round() as i32).max(1);
                s.x += s.w - kept;
                s.w = kept;
                // A soft tint, no edge.
                gfx::fill_round(frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), ACCENT_SOFT());
            }
            // The playlist file that carried playlist rows would be added to: an outline round the row.
            if self.drop_row == Some(n) {
                let s = on_screen(pct, rect(row.x, row.y + 1, row.w, row.h - 2));
                gfx::fill_round(frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), ACCENT_SOFT());
                gfx::stroke_round(frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), screen(pct, 2).max(1), ACCENT());
            }
            let now = playing == Some(e.path.as_str());
            let (icon, ink) = if e.up {
                (Icon::ChevronUp, DIM())
            } else if e.dir {
                (Icon::Folder, mix(ACCENT(), PANEL(), 0.3))
            } else if is_list(e) {
                (Icon::Note, DIM())
            } else if self.is_bookmark(&e.path) {
                // A track that is a bookmark has a full heart, as the player bar's heart is when it plays.
                (Icon::HeartFill, ACCENT())
            } else {
                (Icon::Note, ACCENT())
            };
            // The heart's shape sits a little further left in its square than the note's: 2 pixels right of it.
            let nudge = if icon == Icon::HeartFill { 2 } else { 0 };
            icon_at(frame, icons, pct, icon, row.x + 8 + nudge, row, 18, ink);
            let name_x = row.x + 8 + 18 + 8;
            let date_w = cols.iter().find(|c| c.0 == SortBy::Date).map_or(0, |c| c.2);
            let mut name_w = (row.w - (name_x - row.x) - date_w - 6).max(0);
            // The name goes on as far as the date begins, not to the edge of the column the date is in.
            if let (Some(&(_, dx, dw)), Some(m)) = (cols.iter().find(|c| c.0 == SortBy::Date), e.modified) {
                let date_left = dx + dw - 8 - text_width(font, &date_text(m), pct);
                name_w = name_w.max(date_left - 12 - name_x);
            }
            let shown = if e.up {
                ".."
            } else if self.hide_ext {
                &e.name
            } else {
                &e.file
            };
            texts.push(Text {
                x: name_x,
                y: text_y(row),
                text: shown.to_string(),
                color: if now { ACCENT() } else { TEXT() },
                clip: (name_x, name_w),
                right: false,
            });
            if let (Some(&(_, dx, dw)), Some(m)) = (cols.iter().find(|c| c.0 == SortBy::Date), e.modified) {
                texts.push(Text { x: dx, y: text_y(row), text: date_text(m), color: DIM(), clip: (dx, dw - 8), right: true });
            }
        }

        // The filter, at the right of the middle column's heading.
        if self.filtering || !self.filter.is_empty() {
            let right = t.rows.x + t.rows.w + p.bar_w;
            // What the heading says takes about 150 of the width; the filter has the rest.
            let w = (right - t.rows.x - 150).clamp(0, 160);
            let pill = rect(right - w, at.r.y + 8, w, 28);
            if w >= 70 {
                let s = on_screen(pct, pill);
                let edge = if self.filtering { ACCENT() } else { BORDER() };
                gfx::panel(frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), PANEL(), edge);
                let (text, color) = match (self.filter.is_empty(), self.filtering) {
                    (true, _) => ("Type to filter".to_string(), DIM()),
                    (false, true) => (format!("{}|", self.filter), TEXT()),
                    (false, false) => (self.filter.clone(), TEXT()),
                };
                texts.push(Text { x: pill.x + 10, y: text_y(pill), text, color, clip: (pill.x + 10, pill.w - 20), right: false });
            }
        }

        // Thin scroll bars, when a list is longer than it is tall.
        for list in [List::Views, List::Tracks] {
            let (Some(bar), Some(thumb)) = (p.bar(list), self.thumb(&p, list)) else { continue };
            let s = on_screen(pct, rect(bar.x + 1, thumb.y, bar.w - 2, thumb.h));
            let held = self.dragging.is_some_and(|d| d.0 == list);
            gfx::fill_round(frame, s.x, s.y, s.w, s.h, s.w / 2, if held { DIM() } else { SCROLL() });
        }

        let mut pen = TextPen::new(frame, font, pct);
        for t in texts {
            let x = if t.right { t.clip.0 + t.clip.1 - pen.width(&t.text) } else { t.x };
            let shown = pen.fit(&t.text, t.clip.1);
            let x = if t.right { t.clip.0 + t.clip.1 - pen.width(&shown) } else { x };
            pen.text(x, t.y, &shown, t.color, t.clip.0, t.clip.1);
        }
    }
}
