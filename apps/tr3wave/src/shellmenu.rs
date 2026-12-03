//! The menu bar of the one-window player and its drop-down menus.
//!
//! The menus are drawn inside the window, on top of the rest, not in
//! windows of their own. What they hold is the player's own menu lists
//! ([`MenuItem`], [`MenuAction`]); this file lays them out, draws them in the
//! light look, and finds the item under the mouse.

use crate::font::Font;
use crate::gfx::{self, Icon, Icons};
use crate::menu::{MenuAction, MenuItem};
use crate::model::Model;
use crate::pen::{screen, text_width, Pen};
use crate::theme::*;
use crate::widgets::Rect;
use tr3wave_core::Command;
use tr3wave_draw::Bitmap;

/// The names on the bar, in order.
pub const TITLES: [&str; 6] = ["File", "Edit", "View", "Playback", "Tools", "Help"];

const ITEM_H: i32 = 26;
const SEP_H: i32 = 9;
const PAD: i32 = 6;
/// The height of the bar, which `shell.rs` lays out.
const BAR_H: i32 = 34;
/// The room the logo takes before the first name on the bar.
pub const LOGO_W: i32 = 26;

/// The commands of each menu, written as the player's own lists.
pub fn items(model: &Model, which: usize) -> Vec<MenuItem> {
    use Command as C;
    let s = model.settings();
    let mut items = match which {
        0 => vec![
            MenuItem::cmd("Add folder to the library", "", C::LibraryAddFolder),
            MenuItem::cmd("Open file(s)", "", C::OpenFile),
            MenuItem::cmd("Open folder", "", C::OpenFolder),
            MenuItem::cmd("Open URL", "", C::OpenUrl),
            MenuItem::sep(),
            MenuItem::cmd("Load playlist", "", C::PlaylistOpen),
            MenuItem::cmd("Save playlist", "", C::PlaylistSave),
            MenuItem::sep(),
            MenuItem::cmd("Preferences", "", C::Preferences),
            MenuItem::sep(),
            MenuItem::cmd("Exit", "", C::Exit),
        ],
        1 => vec![
            MenuItem::cmd("Select all", "", C::SelectAll),
            MenuItem::cmd("Select none", "", C::SelectNone),
            MenuItem::cmd("Invert selection", "", C::InvertSelection),
            MenuItem::sep(),
            MenuItem::cmd("Remove selected", "", C::PlRemoveSelected),
            MenuItem::cmd("Crop to selected", "", C::PlCropSelected),
            MenuItem::cmd("Clear playlist", "", C::ClearPlaylist),
            MenuItem::sep(),
            MenuItem::sub("Sort playlist", model.sort_menu()),
            MenuItem::cmd("Reverse order", "", C::ReverseList),
            MenuItem::cmd("Randomize order", "", C::RandomizeList),
            MenuItem::sep(),
            MenuItem::cmd("File info", "", C::FileInfo),
            MenuItem::sep(),
            MenuItem::sub("Bookmarks", model.bookmarks_menu()),
        ],
        2 => {
            let mut v = vec![
                MenuItem::cmd("Rescan the folder on screen", "", C::LibraryRescan),
                MenuItem::cmd("Jump to file", "", C::LibraryJump),
                MenuItem::cmd("Filter the folder", "", C::LibraryFilter),
                MenuItem::cmd("Folders and groups", "", C::LibraryEditFolders),
                MenuItem::cmd("Remove folder from the list", "", C::LibraryRemoveFolder),
                MenuItem::sep(),
            ];
            v.push(MenuItem::cmd("Fullscreen", "", C::ToggleFullscreen).checked(model.fullscreen));
            v.push(MenuItem::cmd("Always on top", "", C::ToggleAlwaysOnTop).checked(s.aot));
            v
        }
        3 => vec![
            MenuItem::cmd("Play", "", C::Play),
            MenuItem::cmd("Pause", "", C::Pause),
            MenuItem::cmd("Stop", "", C::Stop),
            MenuItem::cmd("Previous track", "", C::Previous),
            MenuItem::cmd("Next track", "", C::Next),
            MenuItem::sep(),
            MenuItem::cmd("Rewind 5 seconds", "", C::Back5s),
            MenuItem::cmd("Forward 5 seconds", "", C::Fwd5s),
            MenuItem::cmd("Jump to time", "", C::JumpToTime),
            MenuItem::sep(),
            MenuItem::cmd("Repeat", "", C::ToggleRepeat).checked(s.repeat),
            MenuItem::cmd("Shuffle", "", C::ToggleShuffle).checked(s.shuffle),
            MenuItem::cmd("Stop after current track", "", C::StopAfterCurrent),
            MenuItem::sep(),
            MenuItem::sub("Equalizer presets", model.eq_presets_menu()),
        ]
        .into_iter()
        .chain(model.sound_menu())
        .collect(),
        4 => vec![
            MenuItem::cmd("Preferences", "", C::Preferences),
            MenuItem::cmd("Play history", "", C::History),
            MenuItem::sep(),
            MenuItem::cmd("Copy playlist to clipboard", "", C::PlCopyToClipboard),
            MenuItem::cmd("Copy playlist to device", "", C::PlCopyToDevice),
        ],
        _ => vec![MenuItem::cmd("About", "", C::About)],
    };
    model.keymap.relabel(&mut items);
    items
}

/// The menu of a right click on the playlist; `on_row` when it was on a track.
pub fn playlist_menu(model: &Model, on_row: bool) -> Vec<MenuItem> {
    use Command as C;
    let mut items = if on_row {
        model.playlist_row_menu()
    } else {
        vec![
            MenuItem::cmd("Save Quick Playlist", "", C::PlSaveQuick),
            MenuItem::cmd("Copy playlist to clipboard", "", C::PlCopyToClipboard),
            MenuItem::cmd("Copy playlist to device", "", C::PlCopyToDevice),
            MenuItem::cmd("Clear the playlist", "", C::ClearPlaylist),
            // Grey until the playlist has been emptied: then it brings the tracks back.
            if model.can_undo_clear() {
                MenuItem::cmd("Undo Clear the playlist", "", C::UndoClearPlaylist)
            } else {
                MenuItem::label("Undo Clear the playlist")
            },
            MenuItem::sep(),
            MenuItem::sub("Sort", model.sort_menu()),
        ]
    };
    model.keymap.relabel(&mut items);
    items
}

/// The menu of a right click on the folder columns.
pub fn library_menu(model: &Model) -> Vec<MenuItem> {
    let mut items = model.library_menu();
    model.keymap.relabel(&mut items);
    items
}

/// Where the names on the bar are, for a bar `menu` wide: a rectangle for each.
pub fn bar_titles(font: &mut Font, pct: i32, menu: Rect) -> Vec<Rect> {
    let mut x = GAP + LOGO_W;
    TITLES
        .iter()
        .map(|t| {
            let w = text_width(font, t, pct) + 20;
            let r = Rect::new(x, menu.y + 2, w, BAR_H - 4);
            x += w + 2;
            r
        })
        .collect()
}

/// One open list of items: a menu, or a submenu of one.
#[derive(Debug, Clone)]
pub struct Level {
    pub items: Vec<MenuItem>,
    /// Where it is in the window, in dialog pixels.
    pub rect: Rect,
    /// The top and height of each item, from the top of the window.
    rows: Vec<(i32, i32)>,
    pub hover: Option<usize>,
    /// How far the items are scrolled up, in pixels, and how far they can be: a menu taller
    /// than the window shows only what fits, and the wheel moves it.
    offset: i32,
    max_offset: i32,
}

impl Level {
    /// Lays `items` out with their top-left corner at `(x, y)`, moved so the
    /// menu stays inside a window `win` big.
    pub fn new(items: Vec<MenuItem>, (x, y): (i32, i32), font: &mut Font, pct: i32, win: (i32, i32)) -> Level {
        let (mut label_w, mut accel_w) = (0, 0);
        for it in items.iter().filter(|i| !i.separator) {
            label_w = label_w.max(text_width(font, &it.label, pct));
            accel_w = accel_w.max(text_width(font, &it.accel, pct));
        }
        let w = (30 + label_w + if accel_w > 0 { 36 + accel_w } else { 0 } + 30).max(190);
        let natural: i32 = PAD * 2 + items.iter().map(|i| if i.separator { SEP_H } else { ITEM_H }).sum::<i32>();
        // Too tall for the window: whole rows that fit, the rest reached with the wheel.
        let room = (win.1 - 12).max(PAD * 2 + ITEM_H);
        let h = if natural > room { PAD * 2 + (room - PAD * 2) / ITEM_H * ITEM_H } else { natural };
        let max_offset = natural - h;
        let (x, y) = (x.min(win.0 - w - 4).max(4), y.min(win.1 - h - 4).max(4));
        let mut top = y + PAD;
        let mut rows: Vec<(i32, i32)> = items
            .iter()
            .map(|i| {
                let row_h = if i.separator { SEP_H } else { ITEM_H };
                let r = (top, row_h);
                top += row_h;
                r
            })
            .collect();
        // Open at the item that is ticked, when it is out of sight.
        let visible = h - PAD * 2;
        let offset = items
            .iter()
            .position(|i| i.checked)
            .map_or(0, |c| {
                let bottom = rows[c].0 + rows[c].1 - (y + PAD);
                ((bottom - visible).max(0) + ITEM_H - 1) / ITEM_H * ITEM_H
            })
            .min(max_offset);
        for r in &mut rows {
            r.0 -= offset;
        }
        Level { items, rect: Rect::new(x, y, w, h), rows, hover: None, offset, max_offset }
    }

    /// Whether item `i` is in sight: all of it between the menu's edges.
    fn shown(&self, i: usize) -> bool {
        let (top, h) = self.rows[i];
        top >= self.rect.y + PAD && top + h <= self.rect.y + self.rect.h - PAD
    }

    /// Scrolls by `rows` items (positive: up, towards the first); a menu that fits does not move.
    pub fn scroll(&mut self, rows: i32) {
        let to = (self.offset - rows * ITEM_H).clamp(0, self.max_offset);
        let moved = to - self.offset;
        for r in &mut self.rows {
            r.0 -= moved;
        }
        self.offset = to;
        self.hover = None;
    }

    /// The enabled item under a point.
    pub fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.rect.contains(x, y) {
            return None;
        }
        self.rows.iter().position(|&(top, h)| y >= top && y < top + h).filter(|&i| self.items[i].enabled() && self.shown(i))
    }
}

/// What a click did to an open menu.
#[derive(Debug, Clone)]
pub enum Click {
    /// Outside every level: the menu closes.
    Outside,
    /// An item was chosen: run it, and the menu closes.
    Action(MenuAction),
    /// Inside, on nothing to run (a separator, a submenu): the menu stays open.
    Inside,
}

/// A menu that is open: which name on the bar it hangs from, and its levels,
/// the last one the innermost submenu.
#[derive(Debug, Clone)]
pub struct OpenMenu {
    /// The name on the bar it hangs from; `None` for a menu opened by a right click.
    pub bar: Option<usize>,
    pub levels: Vec<Level>,
}

impl OpenMenu {
    pub fn open(bar: usize, items: Vec<MenuItem>, title: Rect, font: &mut Font, pct: i32, win: (i32, i32)) -> OpenMenu {
        OpenMenu { bar: Some(bar), levels: vec![Level::new(items, (title.x, title.y + title.h + 2), font, pct, win)] }
    }

    /// A menu opened where the mouse was right-clicked.
    pub fn popup(items: Vec<MenuItem>, at: (i32, i32), font: &mut Font, pct: i32, win: (i32, i32)) -> OpenMenu {
        OpenMenu { bar: None, levels: vec![Level::new(items, at, font, pct, win)] }
    }

    /// The mouse moved: the item under it lights up, and a submenu opens, or
    /// the ones open deeper close.
    pub fn hover(&mut self, x: i32, y: i32, font: &mut Font, pct: i32, win: (i32, i32)) {
        let Some(depth) = self.levels.iter().rposition(|l| l.rect.contains(x, y)) else { return };
        let row = self.levels[depth].row_at(x, y);
        self.levels[depth].hover = row;
        let Some(row) = row else { return };
        let sub = self.levels[depth].items[row].sub.clone();
        if sub.is_empty() {
            self.levels.truncate(depth + 1);
        } else if self.levels.len() == depth + 1 || self.levels[depth + 1].items.len() != sub.len() {
            self.levels.truncate(depth + 1);
            let l = &self.levels[depth];
            let top = l.rows[row].0 - PAD;
            let at = (l.rect.x + l.rect.w - 4, top + PAD);
            self.levels.push(Level::new(sub, at, font, pct, win));
        }
    }

    /// The wheel over a level of the menu: `steps` notches up (positive) or down, three items each.
    pub fn wheel(&mut self, x: i32, y: i32, steps: i32) {
        if let Some(level) = self.levels.iter_mut().rev().find(|l| l.rect.contains(x, y)) {
            level.scroll(steps * 3);
        }
    }

    /// A press at a point.
    pub fn click(&self, x: i32, y: i32) -> Click {
        let Some(depth) = self.levels.iter().rposition(|l| l.rect.contains(x, y)) else { return Click::Outside };
        match self.levels[depth].row_at(x, y).map(|i| &self.levels[depth].items[i]) {
            Some(item) => match &item.action {
                Some(a) => Click::Action(a.clone()),
                None => Click::Inside,
            },
            None => Click::Inside,
        }
    }

    pub fn draw(&self, frame: &mut Bitmap, font: &mut Font, icons: &Icons, pct: i32) {
        let on_screen = |r: Rect| {
            let (x, y) = (screen(pct, r.x), screen(pct, r.y));
            Rect::new(x, y, screen(pct, r.x + r.w) - x, screen(pct, r.y + r.h) - y)
        };
        for level in &self.levels {
            // A soft edge under the menu, then the menu.
            let r = on_screen(level.rect);
            let shadow = screen(pct, 3);
            gfx::fill_round(
                frame,
                r.x + shadow / 2,
                r.y + shadow,
                r.w,
                r.h,
                screen(pct, RADIUS_PANEL),
                tr3wave_draw::bitmap::mix(WINDOW(), TEXT(), 0.12),
            );
            gfx::panel(frame, r.x, r.y, r.w, r.h, screen(pct, RADIUS_PANEL), PANEL(), BORDER());
            let mut texts: Vec<(i32, i32, String, u32, bool, i32)> = Vec::new();
            for (i, item) in level.items.iter().enumerate() {
                let (top, h) = level.rows[i];
                if !level.shown(i) {
                    continue;
                }
                if item.separator {
                    let s = on_screen(Rect::new(level.rect.x + 10, top + h / 2, level.rect.w - 20, 1));
                    frame.fill(s.x, s.y, s.w, s.h.max(1), BORDER());
                    continue;
                }
                if level.hover == Some(i) && item.enabled() {
                    let s = on_screen(Rect::new(level.rect.x + 4, top, level.rect.w - 8, h));
                    gfx::fill_round(frame, s.x, s.y, s.w, s.h, screen(pct, RADIUS_BUTTON), ACCENT_SOFT());
                }
                let ink = if item.enabled() { TEXT() } else { DIM() };
                let ty = top + (h - crate::pen::size()) / 2 - 1;
                if item.checked {
                    let d = screen(pct, 7);
                    let s = on_screen(Rect::new(level.rect.x + 13, top + h / 2 - 3, 7, 7));
                    gfx::disc(frame, s.x, s.y, d, ACCENT());
                }
                texts.push((level.rect.x + 30, ty, item.label.clone(), ink, false, 0));
                if !item.accel.is_empty() {
                    texts.push((level.rect.x + level.rect.w - 16, ty, item.accel.clone(), DIM(), true, 0));
                }
                if !item.sub.is_empty() {
                    let s = on_screen(Rect::new(level.rect.x + level.rect.w - 22, top + (h - 12) / 2, 12, 12));
                    icons.draw(frame, Icon::ChevronRight, s.x, s.y, s.w, ink);
                }
            }
            if level.max_offset > 0 {
                // A thin thumb at the right edge shows there is more, and where.
                let (track_y, track_h) = (level.rect.y + PAD, level.rect.h - PAD * 2);
                let total = track_h + level.max_offset;
                let thumb_h = (track_h * track_h / total).max(12);
                let thumb_y = track_y + (track_h - thumb_h) * level.offset / level.max_offset;
                let s = on_screen(Rect::new(level.rect.x + level.rect.w - 7, thumb_y, 3, thumb_h));
                gfx::fill_round(frame, s.x, s.y, s.w, s.h, s.w / 2, SCROLL());
            }
            let mut pen = Pen::new(frame, font, pct);
            for (x, y, text, ink, right, _) in texts {
                let x = if right { x - pen.width(&text) } else { x };
                pen.text(x, y, &text, ink, level.rect.x, level.rect.w);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;

    const WIN: (i32, i32) = (1100, 700);

    fn font() -> Font {
        Font::load("Segoe UI")
    }

    fn some_items() -> Vec<MenuItem> {
        vec![
            MenuItem::cmd("Play", "X", Command::Play),
            MenuItem::sep(),
            MenuItem::sub("More", vec![MenuItem::cmd("Stop", "", Command::Stop), MenuItem::cmd("Next", "", Command::Next)]),
            MenuItem::label("A heading"),
        ]
    }

    #[test]
    fn every_menu_has_items_with_actions_and_no_duplicate_titles() {
        let model = Model::for_tests();
        for (i, title) in TITLES.iter().enumerate() {
            let items = items(&model, i);
            assert!(items.iter().any(|m| m.enabled()), "{title} is empty");
        }
        let mut sorted = TITLES.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), TITLES.len());
    }

    #[test]
    fn a_menu_taller_than_the_window_shows_what_fits_and_the_wheel_moves_it() {
        let mut f = font();
        let list = |tick: Option<usize>| -> Vec<MenuItem> {
            (0..40).map(|i| MenuItem::action(&format!("Preset {i}"), "", MenuAction::EqPreset(i, false)).checked(tick == Some(i))).collect()
        };
        let win = (800, 300);
        let mut menu = OpenMenu::popup(list(None), (700, 100), &mut f, 100, win);
        let r = menu.levels[0].rect;
        assert!(r.y >= 0 && r.y + r.h <= win.1 && r.x + r.w <= win.0, "inside the window: {r:?}");
        let shown = |m: &OpenMenu| (0..40).filter(|&i| m.levels[0].shown(i)).collect::<Vec<_>>();
        let first = shown(&menu);
        assert_eq!(first[0], 0);
        assert!(first.len() < 40 && first.len() >= 5, "only what fits: {}", first.len());
        let at = |m: &OpenMenu, i: usize| (m.levels[0].rect.x + 20, m.levels[0].rows[i].0 + 3);
        let (x, y) = at(&menu, 0);
        assert!(matches!(menu.click(x, y), Click::Action(MenuAction::EqPreset(0, false))));
        menu.wheel(x, y, -2);
        assert!(shown(&menu)[0] > 0, "scrolled down");
        menu.wheel(x, y, -50);
        let last = *shown(&menu).last().unwrap();
        assert_eq!(last, 39, "to the end and no further");
        let (x, y) = at(&menu, last);
        assert!(matches!(menu.click(x, y), Click::Action(MenuAction::EqPreset(39, false))), "the last one can be chosen");
        menu.wheel(x, y, 100);
        assert_eq!(shown(&menu)[0], 0, "and back to the first");
        // A ticked item far down is in sight when the menu opens.
        let menu = OpenMenu::popup(list(Some(30)), (700, 100), &mut f, 100, win);
        assert!(menu.levels[0].shown(30), "the ticked preset shows at once");
        // A short menu does not scroll.
        let mut short = OpenMenu::popup(vec![MenuItem::cmd("A", "", Command::Play)], (10, 10), &mut f, 100, win);
        let before = short.levels[0].rows.clone();
        short.wheel(20, 20, -5);
        assert_eq!(short.levels[0].rows, before);
    }

    #[test]
    fn view_has_fullscreen_with_its_key_and_a_tick_while_it_is_on() {
        let mut model = Model::for_tests();
        let view = |m: &Model| items(m, 2).into_iter().find(|i| i.label == "Fullscreen");
        let item = view(&model).expect("View > Fullscreen");
        assert_eq!(item.accel, "F11");
        assert!(!item.checked);
        model.exec(tr3wave_core::Command::ToggleFullscreen);
        assert!(model.fullscreen && view(&model).unwrap().checked, "ticked while the window fills the screen");
        assert!(model.ui.iter().any(|r| matches!(r, crate::model::UiReq::Fullscreen)), "the window is asked to change");
        model.exec(tr3wave_core::Command::ToggleFullscreen);
        assert!(!model.fullscreen && !view(&model).unwrap().checked);
    }

    #[test]
    fn a_right_click_menu_hangs_from_no_name_and_keeps_inside_the_window() {
        let mut f = font();
        let model = Model::for_tests();
        let items = playlist_menu(&model, true);
        assert!(items.iter().any(|i| i.label == "Remove item(s)"));
        let empty = playlist_menu(&model, false);
        assert!(empty.iter().any(|i| i.label == "Clear the playlist") && empty.len() < items.len());
        let copy = |v: &[MenuItem]| {
            v.iter()
                .any(|i| i.label == "Copy playlist to clipboard" && matches!(i.action, Some(MenuAction::Cmd(Command::PlCopyToClipboard))))
        };
        assert!(copy(&empty), "a right click on an empty place offers to copy the playlist");
        assert!(copy(&items), "and so does a right click on a track");
        assert!(copy(&super::items(&model, 4)), "and so does Tools");
        let lib = library_menu(&model);
        assert!(lib.iter().any(|i| i.label == "Play") && lib.iter().any(|i| i.label == "Add folder"));
        let m = OpenMenu::popup(items, (1095, 695), &mut f, 100, WIN);
        let r = m.levels[0].rect;
        assert!(m.bar.is_none() && r.x + r.w <= WIN.0 && r.y + r.h <= WIN.1, "{r:?}");
    }

    #[test]
    fn the_playback_menu_shows_which_switches_are_on() {
        let mut model = Model::for_tests();
        model.settings_mut().shuffle = true;
        model.settings_mut().repeat = false;
        let items = items(&model, 3);
        let find = |label: &str| items.iter().find(|i| i.label == label).unwrap().checked;
        assert!(find("Shuffle"));
        assert!(!find("Repeat"));
    }

    #[test]
    fn a_menu_keeps_inside_the_window_and_finds_the_row_under_a_point() {
        let mut f = font();
        let near_corner = Level::new(some_items(), (1090, 690), &mut f, 100, WIN);
        let r = near_corner.rect;
        assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= WIN.0 && r.y + r.h <= WIN.1, "{r:?}");
        let level = Level::new(some_items(), (100, 100), &mut f, 100, WIN);
        let (top0, h0) = level.rows[0];
        assert_eq!(level.row_at(level.rect.x + 20, top0 + h0 / 2), Some(0));
        let (top1, h1) = level.rows[1];
        assert_eq!(level.row_at(level.rect.x + 20, top1 + h1 / 2), None, "a separator is nothing to pick");
        let (top3, h3) = level.rows[3];
        assert_eq!(level.row_at(level.rect.x + 20, top3 + h3 / 2), None, "nor is a heading");
        assert_eq!(level.row_at(level.rect.x - 5, top0 + 3), None, "outside the menu");
    }

    #[test]
    fn hovering_a_submenu_item_opens_it_and_another_item_closes_it() {
        let mut f = font();
        let title = Rect::new(8, 2, 40, 26);
        let mut m = OpenMenu::open(0, some_items(), title, &mut f, 100, WIN);
        let l = m.levels[0].clone();
        let (more_top, more_h) = l.rows[2];
        m.hover(l.rect.x + 20, more_top + more_h / 2, &mut f, 100, WIN);
        assert_eq!(m.levels.len(), 2, "the submenu opened");
        let (sub_x, sub_y) = (m.levels[1].rect.x + 20, m.levels[1].rows[1].0 + 5);
        m.hover(sub_x, sub_y, &mut f, 100, WIN);
        assert_eq!(m.levels.len(), 2, "moving inside the submenu keeps it");
        assert_eq!(m.levels[1].hover, Some(1));
        let (play_top, play_h) = l.rows[0];
        m.hover(l.rect.x + 20, play_top + play_h / 2, &mut f, 100, WIN);
        assert_eq!(m.levels.len(), 1, "another item of the first menu closes it");
    }

    #[test]
    fn a_click_runs_an_item_or_closes_the_menu_or_does_nothing() {
        let mut f = font();
        let m = OpenMenu::open(0, some_items(), Rect::new(8, 2, 40, 26), &mut f, 100, WIN);
        let l = &m.levels[0];
        let at = |i: usize| (l.rect.x + 20, l.rows[i].0 + l.rows[i].1 / 2);
        assert!(matches!(m.click(at(0).0, at(0).1), Click::Action(MenuAction::Cmd(Command::Play))));
        assert!(matches!(m.click(at(1).0, at(1).1), Click::Inside), "a separator");
        assert!(matches!(m.click(at(2).0, at(2).1), Click::Inside), "a submenu opens on hover, not on a click");
        assert!(matches!(m.click(900, 600), Click::Outside));
    }

    #[test]
    fn the_names_on_the_bar_do_not_overlap() {
        let mut f = font();
        let titles = bar_titles(&mut f, 100, Rect::new(0, 0, 1100, BAR_H));
        assert_eq!(titles.len(), TITLES.len());
        for pair in titles.windows(2) {
            assert!(pair[0].x + pair[0].w <= pair[1].x, "{:?} and {:?}", pair[0], pair[1]);
        }
    }

    #[test]
    fn the_right_click_menu_of_the_playlist_offers_undo_clear_only_after_it_was_emptied() {
        use tr3wave_core::Command;
        let mut m = Model::for_tests();
        let undo =
            |m: &Model| playlist_menu(m, false).into_iter().find(|i| i.label == "Undo Clear the playlist").expect("always in the menu");
        assert!(!undo(&m).enabled(), "nothing was emptied: grey");
        m.on_expanded(
            vec![tr3wave_core::plformats::Item { location: "/music/a.mp3".into(), title: Some("A".into()), length_ms: None }],
            crate::model::AddMode::Append,
        );
        assert!(!undo(&m).enabled(), "a playlist with tracks: grey");
        m.exec(Command::ClearPlaylist);
        assert!(undo(&m).enabled(), "emptied: it can be chosen");
    }
}
