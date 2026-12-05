//! A tiny set of controls for tr3wave's own dialogs: labels, text fields,
//! lists, buttons, check boxes, group frames and a list of pages. A
//! [`Form`] holds them,
//! turns mouse and keys into [`Event`]s and draws itself in the colours of
//! the pop-up menus. Coordinates are dialog pixels, as at ×1; a [`Pen`]
//! draws them at the size of the skin's windows.

use crate::pen::Pen;
use crate::theme::{
    ACCENT, ACCENT_DARK, ACCENT_SOFT, BORDER, BUTTON as BUTTON_FACE, DIM, ON_DARK, PANEL, RADIUS_BUTTON, SCROLL, TEXT, WINDOW,
};
use tr3wave_draw::bitmap::mix;
use tr3wave_draw::Bitmap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// The keys a form understands; the window code translates real key events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    Up,
    Down,
    PageUp,
    PageDown,
    Enter,
    Escape,
    Tab,
}

/// One control. `A` names what a button or check box stands for.
#[derive(Debug, Clone)]
pub enum Widget<A> {
    Label {
        text: String,
        dim: bool,
    },
    /// A frame that `rows` equal rows sit in, with a thin line between them.
    Card {
        rows: i32,
    },
    /// What a setting is, and under it in dim text what it does.
    Caption {
        title: String,
        desc: String,
    },
    /// An on/off switch with its caption; the whole row is clicked. `indent`: it belongs to the switch above.
    Switch {
        label: String,
        desc: String,
        checked: bool,
        action: A,
        indent: bool,
    },
    /// A slider with its value, and `unit` after it, at its right.
    Slider {
        value: i64,
        min: i64,
        max: i64,
        step: i64,
        unit: &'static str,
    },
    /// Colour schemes as small pictures in a grid, one picked: each a name and its window, panel and accent colour.
    Gallery {
        items: Vec<(String, [u32; 3])>,
        selected: Option<usize>,
        action: A,
    },
    /// A line of text that stands out: the title of a dialog.
    Heading {
        text: String,
    },
    /// What a rule does to a few examples: each pair is a name before and after, drawn `before → after`.
    Preview {
        lines: Vec<(String, String)>,
    },
    Input {
        text: String,
        cursor: usize,
    },
    /// Rows of text; a tab in a row makes two columns of it.
    List {
        rows: Vec<String>,
        selected: Option<usize>,
        scroll: usize,
    },
    Button {
        label: String,
        action: A,
        default: bool,
    },
    Check {
        label: String,
        checked: bool,
        action: A,
    },
    #[allow(dead_code)] // toolkit: the dialogs use cards now
    Group {
        label: String,
    },
    /// A row of segments, one of them picked: tabs, or a choice of order.
    #[allow(dead_code)] // toolkit: no dialog has tabs now
    Tabs {
        labels: Vec<String>,
        selected: usize,
        action: A,
    },
    /// The pages of the form, one under another; picking one shows the
    /// controls on it.
    Pages {
        labels: Vec<String>,
        selected: usize,
        action: A,
        /// Captions between the pages: (the page it stands in front of, its text).
        groups: Vec<(usize, String)>,
    },
    /// A drop-down list: shows the option picked; a click opens the
    /// options below it. See [`Form::choice`].
    #[allow(dead_code)] // toolkit: no dialog has a drop-down now
    Choice {
        options: Vec<String>,
        selected: usize,
    },
    /// The parts of a name as chips: the ones in use in a row, in the order they are written, which
    /// a drag changes and a click takes away; the others under them, a click on one adds it.
    Chips {
        /// Every part: its words and its colours (background, ink).
        parts: Vec<(String, [u32; 2])>,
        /// The parts in use, by their place in `parts`, in the order they are written.
        on: Vec<usize>,
        action: A,
    },
    /// A picture, or `note` in an empty frame until it arrives.
    Image {
        image: Option<Bitmap>,
        note: String,
    },
}

/// What happened to the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event<A> {
    None,
    /// A button was clicked, or Enter pressed with a default button.
    Clicked(A),
    Toggled(A, bool),
    /// Another segment of a [`Widget::Tabs`] or page of a [`Widget::Pages`] was picked.
    Picked(A, usize),
    /// The text of a field changed.
    Edited,
    /// The chips of a [`Widget::Chips`] were added to, taken away or moved.
    Changed(A),
    /// The list selection moved.
    Selected,
    /// A list row was double-clicked, or Enter pressed without a default button.
    Activated,
    /// Escape.
    Cancel,
}

pub const ROW_H: i32 = 18;
/// The most options an open drop-down shows at once; a longer list scrolls with the pick.
const DROP_ROWS: usize = 10;
/// The width of the scroll bar of a long drop-down.
const DROP_BAR: i32 = 9;
pub const BUTTON: (i32, i32) = (80, 24);
/// The height of one entry of a [`Widget::Pages`].
pub const PAGE_H: i32 = 24;
/// The dialog's own colour.
#[allow(non_snake_case)]
fn BG() -> u32 {
    WINDOW()
}
/// Fields and lists are panels on it.
#[allow(non_snake_case)]
fn FIELD_BG() -> u32 {
    PANEL()
}
/// The corner of the frame round a group.
const RADIUS_PANEL_GROUP: i32 = 8;

pub struct Form<A> {
    pub w: i32,
    pub h: i32,
    controls: Vec<(Rect, Widget<A>)>,
    /// The page each control is on; `None`: on every page.
    pages: Vec<Option<usize>>,
    /// Controls that are put away for now: not drawn, not clicked.
    hidden: Vec<bool>,
    /// Controls that are greyed out and do not react: a check box that cannot be ticked yet.
    disabled: Vec<bool>,
    /// The page shown.
    page: usize,
    focus: Option<usize>,
    /// The button held down by the mouse.
    pressed: Option<usize>,
    /// The drop-down whose options are showing.
    open: Option<usize>,
    /// The first option showing in the open drop-down, once the wheel or the
    /// scroll bar has moved the window; `None`: centred on the pick.
    drop_top: Option<usize>,
    /// The scroll bar's thumb held by the mouse: where on it it was taken.
    thumb_grab: Option<i32>,
    /// The slider held by the mouse.
    slider_grab: Option<usize>,
    /// The chip held by the mouse: its chips control, its place among the chips in use, where it
    /// was pressed, and whether the mouse has moved far enough for it to be a drag and not a click.
    chip_grab: Option<(usize, usize, (i32, i32), bool)>,
    /// The keyboard goes to a field only when the mouse (or Tab) puts it
    /// there: no caret shows until a field is clicked.
    quiet: bool,
    /// The fields that hold a number: control, least, most and the step of
    /// the arrow keys and the wheel.
    numbers: Vec<(usize, i64, i64, i64)>,
}

impl<A: Copy + PartialEq> Form<A> {
    pub fn new(w: i32, h: i32) -> Form<A> {
        Form {
            w,
            h,
            controls: Vec::new(),
            pages: Vec::new(),
            hidden: Vec::new(),
            disabled: Vec::new(),
            page: 0,
            focus: None,
            pressed: None,
            open: None,
            drop_top: None,
            thumb_grab: None,
            slider_grab: None,
            chip_grab: None,
            quiet: false,
            numbers: Vec::new(),
        }
    }

    /// Adds a control shown on every page and returns its index. The first
    /// text field or list shown gets the keyboard.
    pub fn add(&mut self, rect: Rect, widget: Widget<A>) -> usize {
        self.put(None, rect, widget)
    }

    /// Adds a control shown only while `page` is.
    pub fn add_on(&mut self, page: usize, rect: Rect, widget: Widget<A>) -> usize {
        self.put(Some(page), rect, widget)
    }

    fn put(&mut self, page: Option<usize>, rect: Rect, widget: Widget<A>) -> usize {
        let i = self.controls.len();
        self.controls.push((rect, widget));
        self.pages.push(page);
        self.hidden.push(false);
        self.disabled.push(false);
        if self.focus.is_none() && self.focusable(i) && !self.quiet {
            self.focus = Some(i);
        }
        i
    }

    /// Whether control `i` is on the page shown.
    fn shown(&self, i: usize) -> bool {
        !self.hidden[i] && self.pages[i].is_none_or(|p| p == self.page)
    }

    /// A text field or list on the page shown.
    fn focusable(&self, i: usize) -> bool {
        self.shown(i) && matches!(self.controls[i].1, Widget::Input { .. } | Widget::List { .. } | Widget::Choice { .. })
    }

    /// The page shown.
    #[cfg(test)]
    pub fn shown_page(&self) -> usize {
        self.page
    }

    /// The page control `i` is on; `None`: every page.
    #[cfg(test)]
    pub fn page_of(&self, i: usize) -> Option<usize> {
        self.pages[i]
    }

    /// Picks segment `n` of the (first) list of pages, as a click on it would.
    pub fn select_page(&mut self, n: usize) {
        for (_, w) in &mut self.controls {
            if let Widget::Pages { labels, selected, .. } = w {
                if n < labels.len() {
                    *selected = n;
                    self.show_page(n);
                }
                return;
            }
        }
    }

    /// Shows `page`; the keyboard goes to its first field or list when it
    /// was on another page.
    fn show_page(&mut self, page: usize) {
        self.page = page;
        if !self.focus.is_some_and(|f| self.shown(f)) {
            self.focus = if self.quiet { None } else { (0..self.controls.len()).find(|&i| self.focusable(i)) };
        }
    }

    /// The control that has the keyboard.
    #[cfg(test)]
    pub fn focused(&self) -> Option<usize> {
        self.focus
    }

    /// Whether control `i` is on the page shown.
    pub fn is_shown(&self, i: usize) -> bool {
        self.shown(i)
    }

    /// Makes the keyboard go to no field until one is clicked.
    pub fn set_quiet(&mut self) {
        self.quiet = true;
        self.focus = None;
    }

    /// Field `i` holds a whole number from `least` to `most`: the up and
    /// down keys, and the wheel over it, change it by `step`.
    pub fn number(&mut self, i: usize, least: i64, most: i64, step: i64) {
        self.numbers.push((i, least, most, step));
    }

    /// Changes the number in field `i` by `times` steps.
    fn bump(&mut self, i: usize, times: i64) -> Event<A> {
        let Some(&(_, least, most, step)) = self.numbers.iter().find(|n| n.0 == i) else { return Event::None };
        let Widget::Input { text, cursor } = &mut self.controls[i].1 else { return Event::None };
        let now = text.trim().parse::<i64>().unwrap_or(least);
        *text = (now + times * step).clamp(least, most).to_string();
        *cursor = text.chars().count();
        Event::Edited
    }

    /// The wheel at `(x, y)`: over a number it changes the number (up: more),
    /// else it scrolls the list.
    pub fn wheel_at(&mut self, x: i32, y: i32, steps: i32) -> Event<A> {
        // Over the options of an open drop-down the wheel steps through them.
        if let Some(i) = self.open.filter(|&i| self.shown(i)) {
            if self.dropdown(i).contains(x, y) {
                // The wheel only scrolls the list; a pick is a click or an arrow.
                let n = self.options_len(i);
                if n > DROP_ROWS {
                    let top = self.drop_start(i) as i64 - i64::from(steps) * 3;
                    self.drop_top = Some(top.clamp(0, (n - DROP_ROWS) as i64) as usize);
                }
                return Event::None;
            }
        }
        let over = self.numbers.iter().map(|n| n.0).find(|&i| self.shown(i) && self.controls[i].0.contains(x, y));
        match over {
            Some(i) => self.bump(i, i64::from(steps)),
            None => {
                self.wheel(steps);
                Event::None
            }
        }
    }

    #[cfg(test)]
    pub fn widget(&self, i: usize) -> &Widget<A> {
        &self.controls[i].1
    }

    #[cfg(test)]
    pub fn count_all(&self) -> usize {
        self.controls.len()
    }

    #[cfg(test)]
    pub fn rect(&self, i: usize) -> Rect {
        self.controls[i].0
    }

    /// Changes the text of label or button `i`.
    pub fn set_label(&mut self, i: usize, new: String) {
        if let Widget::Label { text: old, .. } | Widget::Heading { text: old } | Widget::Button { label: old, .. } = &mut self.controls[i].1
        {
            *old = new;
        }
    }

    /// The parts in use of chips `i`, by place in its parts, in order.
    pub fn chips_on(&self, i: usize) -> Vec<usize> {
        match &self.controls[i].1 {
            Widget::Chips { on, .. } => on.clone(),
            _ => Vec::new(),
        }
    }

    /// Changes the examples of preview `i`.
    pub fn set_lines(&mut self, i: usize, new: Vec<(String, String)>) {
        if let Widget::Preview { lines } = &mut self.controls[i].1 {
            *lines = new;
        }
    }

    /// Shows `image` in image `i`, or `note` when there is none.
    pub fn set_image(&mut self, i: usize, new: Option<Bitmap>, new_note: &str) {
        if let Widget::Image { image, note } = &mut self.controls[i].1 {
            *image = new;
            *note = new_note.into();
        }
    }

    /// Sets the text of field `i`, the caret at its end.
    pub fn set_text(&mut self, i: usize, new: &str) {
        if let Widget::Input { text, cursor } = &mut self.controls[i].1 {
            *text = new.to_string();
            *cursor = new.chars().count();
        }
    }

    /// The row of list `i` at `(x, y)`, when that is on a row.
    pub fn list_row_at(&self, i: usize, x: i32, y: i32) -> Option<usize> {
        let (r, Widget::List { rows, .. }) = (&self.controls[i].0, &self.controls[i].1) else { return None };
        r.contains(x, y).then(|| self.list_row_near(i, y)).flatten().filter(|&n| n < rows.len())
    }

    /// The row of list `i` nearest height `y`: the first above the list, the last below it.
    pub fn list_row_near(&self, i: usize, y: i32) -> Option<usize> {
        let Widget::List { rows, scroll, .. } = &self.controls[i].1 else { return None };
        if rows.is_empty() {
            return None;
        }
        let n = (y - self.controls[i].0.y - 2).div_euclid(ROW_H) + *scroll as i32;
        Some(n.clamp(0, rows.len() as i32 - 1) as usize)
    }

    /// The text of field `i` (empty for other controls).
    pub fn text(&self, i: usize) -> &str {
        match &self.controls[i].1 {
            Widget::Input { text, .. } => text,
            _ => "",
        }
    }

    /// Puts slider `i` at `v` (kept within its range).
    pub fn set_slider(&mut self, i: usize, v: i64) {
        if let Widget::Slider { value, min, max, .. } = &mut self.controls[i].1 {
            *value = v.clamp(*min, *max);
        }
    }

    /// The value of slider `i`.
    pub fn slider(&self, i: usize) -> Option<i64> {
        match &self.controls[i].1 {
            Widget::Slider { value, .. } => Some(*value),
            _ => None,
        }
    }

    /// Shows `new` in gallery `i`, with `pick` picked.
    pub fn set_gallery(&mut self, i: usize, new: Vec<(String, [u32; 3])>, pick: Option<usize>) {
        if let Widget::Gallery { items, selected, .. } = &mut self.controls[i].1 {
            *items = new;
            *selected = pick;
        }
    }

    /// The texts of the labels, in the order they were added.
    #[cfg(all(test, target_os = "macos"))]
    pub fn labels(&self) -> Vec<&str> {
        self.controls
            .iter()
            .filter_map(|(_, w)| match w {
                Widget::Label { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Whether check box `i` is ticked.
    #[cfg(linux_like)]
    pub fn checked(&self, i: usize) -> bool {
        matches!(self.controls[i].1, Widget::Check { checked: true, .. })
    }

    /// The option picked in drop-down `i`.
    pub fn choice(&self, i: usize) -> usize {
        match &self.controls[i].1 {
            Widget::Choice { selected, .. } => *selected,
            _ => 0,
        }
    }

    /// Picks option `n` of drop-down `i` (the last, when `n` is past it).
    pub fn set_choice(&mut self, i: usize, n: usize) {
        if let Widget::Choice { options, selected } = &mut self.controls[i].1 {
            *selected = n.min(options.len().saturating_sub(1));
        }
    }

    /// Where the options of the open drop-down `i` are drawn: under it.
    fn dropdown(&self, i: usize) -> Rect {
        let r = self.controls[i].0;
        let n = match &self.controls[i].1 {
            Widget::Choice { options, .. } => options.len().min(DROP_ROWS) as i32,
            _ => 0,
        };
        let h = n * ROW_H + 4;
        // Under it, or over it when the form ends before the options do.
        let y = if r.y + r.h + h > self.h && r.y - h >= 0 { r.y - h } else { r.y + r.h };
        Rect::new(r.x, y, r.w, h)
    }

    /// A press while a drop-down is open: it picks the option under the
    /// mouse, or just closes the list; either way the press is spent.
    fn press_in_open(&mut self, i: usize, x: i32, y: i32) -> Event<A> {
        let list = self.dropdown(i);
        let n = self.options_len(i);
        // The scroll bar: a press on it moves the window and keeps the list
        // open; it never picks anything.
        if n > DROP_ROWS && list.contains(x, y) && x >= bar_track(list).x {
            let start = self.drop_start(i);
            let (ty, len) = bar_thumb(list, n, start);
            if y >= ty && y < ty + len {
                self.thumb_grab = Some(y - ty);
            } else {
                // On the track beside the thumb: a page up or down.
                let top = if y < ty { start.saturating_sub(DROP_ROWS) } else { (start + DROP_ROWS).min(n - DROP_ROWS) };
                self.drop_top = Some(top);
            }
            return Event::None;
        }
        self.open = None;
        let top = self.drop_start(i);
        self.drop_top = None;
        if !list.contains(x, y) {
            return Event::None;
        }
        let row = top + ((y - list.y - 2) / ROW_H).max(0) as usize;
        self.set_choice(i, row);
        Event::Selected
    }

    fn options_len(&self, i: usize) -> usize {
        match &self.controls[i].1 {
            Widget::Choice { options, .. } => options.len(),
            _ => 0,
        }
    }

    /// Sets slider `i` to where `x` is on its track.
    fn slide_to(&mut self, i: usize, x: i32) {
        let rect = self.controls[i].0;
        if let Widget::Slider { value, min, max, step, .. } = &mut self.controls[i].1 {
            let track = slider_track(rect);
            let frac = f64::from((x - track.x).clamp(0, track.w)) / f64::from(track.w.max(1));
            let raw = *min as f64 + frac * (*max - *min) as f64;
            let step = (*step).max(1);
            *value = (((raw / step as f64).round() as i64) * step).clamp(*min, *max);
        }
    }

    /// The mouse moved to `(x, y)`: a held slider or scroll-bar thumb follows it.
    /// Whether the form needs drawing again.
    pub fn drag(&mut self, x: i32, y: i32) -> bool {
        if let Some((i, k, (x0, y0), moved)) = self.chip_grab {
            if !moved && (x - x0).abs() < 5 && (y - y0).abs() < 5 {
                return false;
            }
            let rect = self.controls[i].0;
            let mut now = k;
            if let Widget::Chips { on, .. } = &mut self.controls[i].1 {
                // The chip follows the mouse: it takes the place of the one under it.
                let to = chip_nearest(rect, on.len(), x, y);
                if to != k && k < on.len() {
                    let id = on.remove(k);
                    on.insert(to, id);
                    now = to;
                }
            }
            self.chip_grab = Some((i, now, (x0, y0), true));
            return true;
        }
        if let Some(i) = self.slider_grab {
            self.slide_to(i, x);
            return true;
        }
        let (Some(grab), Some(i)) = (self.thumb_grab, self.open) else { return false };
        let list = self.dropdown(i);
        let n = self.options_len(i);
        if n <= DROP_ROWS {
            return false;
        }
        let track = bar_track(list);
        let (_, len) = bar_thumb(list, n, 0);
        let room = (track.h - len).max(1);
        let pos = (y - grab - track.y).clamp(0, room);
        let top = (pos as usize * (n - DROP_ROWS) + room as usize / 2) / room as usize;
        let changed = self.drop_top != Some(top);
        self.drop_top = Some(top);
        changed
    }

    /// The first option of drop-down `i` that shows when it is open: a long
    /// list is shown a window at a time, the pick in the middle of it.
    fn drop_start(&self, i: usize) -> usize {
        let Widget::Choice { options, selected } = &self.controls[i].1 else { return 0 };
        let shown = options.len().min(DROP_ROWS);
        let centred = selected.saturating_sub(shown / 2).min(options.len() - shown);
        self.drop_top.map_or(centred, |t| t.min(options.len() - shown))
    }

    /// Greys out control `i` and makes it ignore the mouse, or gives it back.
    pub fn set_disabled(&mut self, i: usize, off: bool) {
        self.disabled[i] = off;
    }

    #[cfg(test)]
    pub fn is_disabled(&self, i: usize) -> bool {
        self.disabled[i]
    }

    /// Hides control `i`, or shows it again.
    #[allow(dead_code)]
    pub fn set_hidden(&mut self, i: usize, hide: bool) {
        self.hidden[i] = hide;
    }

    /// Ticks or clears check box `i`, as a click would, without an event.
    pub fn set_checked(&mut self, i: usize, on: bool) {
        if let Widget::Check { checked, .. } | Widget::Switch { checked, .. } = &mut self.controls[i].1 {
            *checked = on;
        }
    }

    /// The picked segment of tabs `i`.
    #[allow(dead_code)]
    pub fn tab(&self, i: usize) -> usize {
        match &self.controls[i].1 {
            Widget::Tabs { selected, .. } => *selected,
            _ => 0,
        }
    }

    /// The selected row of list `i`.
    pub fn selected(&self, i: usize) -> Option<usize> {
        match &self.controls[i].1 {
            Widget::List { selected, .. } => *selected,
            _ => None,
        }
    }

    /// Replaces the rows of list `i`, selecting `select` (clamped).
    pub fn set_rows(&mut self, i: usize, new_rows: Vec<String>, select: Option<usize>) {
        if let Widget::List { rows, selected, scroll } = &mut self.controls[i].1 {
            *selected = select.filter(|_| !new_rows.is_empty()).map(|s| s.min(new_rows.len() - 1));
            *rows = new_rows;
            *scroll = 0;
        }
        self.scroll_to_selection(i);
    }

    fn default_action(&self) -> Option<A> {
        self.controls.iter().enumerate().find_map(|(i, (_, w))| match w {
            Widget::Button { action, default: true, .. } if self.shown(i) && !self.disabled[i] => Some(*action),
            _ => None,
        })
    }

    /// The list the wheel and the arrows move: the one with the keyboard,
    /// else the first shown.
    fn list_index(&self) -> Option<usize> {
        let list = |i: &usize| self.shown(*i) && matches!(self.controls[*i].1, Widget::List { .. });
        self.focus.filter(list).or_else(|| (0..self.controls.len()).find(list))
    }

    /// Visible rows of the list at `i`.
    fn page(&self, i: usize) -> usize {
        ((self.controls[i].0.h - 4) / ROW_H).max(1) as usize
    }

    fn scroll_to_selection(&mut self, i: usize) {
        let page = self.page(i);
        if let Widget::List { selected: Some(s), scroll, .. } = &mut self.controls[i].1 {
            if *s < *scroll {
                *scroll = *s;
            } else if *s >= *scroll + page {
                *scroll = *s + 1 - page;
            }
        }
    }

    /// The control a press at `(x, y)` would reach: the passive ones (text, frames, pictures) are not hit.
    fn hit_index(&self, x: i32, y: i32) -> Option<usize> {
        (0..self.controls.len()).find(|&i| {
            let (r, w) = &self.controls[i];
            self.shown(i)
                && r.contains(x, y)
                && !matches!(
                    w,
                    Widget::Label { .. }
                        | Widget::Heading { .. }
                        | Widget::Preview { .. }
                        | Widget::Card { .. }
                        | Widget::Caption { .. }
                        | Widget::Group { .. }
                        | Widget::Image { .. }
                )
        })
    }

    /// Whether `(x, y)` is on bare background: no control there, and no drop-down open. A window with no
    /// title bar of its own is moved by pressing and dragging there.
    pub fn is_bare(&self, x: i32, y: i32) -> bool {
        self.open.is_none() && self.hit_index(x, y).is_none()
    }

    pub fn mouse_down(&mut self, x: i32, y: i32, double: bool) -> Event<A> {
        if let Some(open) = self.open {
            return self.press_in_open(open, x, y);
        }
        let Some(i) = self.hit_index(x, y) else {
            if self.quiet {
                self.focus = None;
            }
            return Event::None;
        };
        if self.disabled[i] {
            return Event::None;
        }
        if self.quiet && !matches!(self.controls[i].1, Widget::Input { .. } | Widget::List { .. } | Widget::Choice { .. }) {
            self.focus = None;
        }
        let rect = self.controls[i].0;
        if matches!(self.controls[i].1, Widget::Chips { .. }) {
            return self.press_chips(i, x, y);
        }
        match &mut self.controls[i].1 {
            Widget::Input { text, cursor } => {
                self.focus = Some(i);
                *cursor = text.chars().count();
                Event::None
            }
            Widget::List { rows, selected, scroll } => {
                self.focus = Some(i);
                let row = ((y - rect.y - 2) / ROW_H) as usize + *scroll;
                if row >= rows.len() {
                    return Event::None;
                }
                *selected = Some(row);
                if double {
                    Event::Activated
                } else {
                    Event::Selected
                }
            }
            Widget::Button { .. } => {
                self.pressed = Some(i);
                Event::None
            }
            Widget::Check { checked, action, .. } => {
                *checked = !*checked;
                Event::Toggled(*action, *checked)
            }
            Widget::Tabs { labels, selected, action } => {
                let n = ((x - rect.x) * labels.len() as i32 / rect.w.max(1)).clamp(0, labels.len() as i32 - 1) as usize;
                let picked = std::mem::replace(selected, n) != n;
                if picked {
                    Event::Picked(*action, n)
                } else {
                    Event::None
                }
            }
            Widget::Pages { .. } => self.pick_page(i, y),
            Widget::Choice { .. } => {
                self.focus = Some(i);
                self.open = Some(i);
                self.drop_top = None;
                Event::None
            }
            Widget::Switch { checked, action, .. } => {
                *checked = !*checked;
                Event::Toggled(*action, *checked)
            }
            Widget::Slider { .. } => {
                self.slider_grab = Some(i);
                self.slide_to(i, x);
                Event::None
            }
            Widget::Gallery { items, selected, action } => match gallery_cell(rect, items.len(), x, y) {
                Some(n) if *selected != Some(n) => {
                    *selected = Some(n);
                    Event::Picked(*action, n)
                }
                _ => Event::None,
            },
            Widget::Label { .. }
            | Widget::Heading { .. }
            | Widget::Preview { .. }
            | Widget::Card { .. }
            | Widget::Caption { .. }
            | Widget::Group { .. }
            | Widget::Chips { .. }
            | Widget::Image { .. } => Event::None,
        }
    }

    /// A press on chips `i`: a chip in use is held (a click takes it away, a drag moves it), one
    /// below is added at the end.
    fn press_chips(&mut self, i: usize, x: i32, y: i32) -> Event<A> {
        let rect = self.controls[i].0;
        let Widget::Chips { parts, on, action } = &mut self.controls[i].1 else { return Event::None };
        if let Some(k) = (0..on.len()).find(|&k| chip_slot(rect, false, k).contains(x, y)) {
            self.chip_grab = Some((i, k, (x, y), false));
            return Event::None;
        }
        let off: Vec<usize> = (0..parts.len()).filter(|p| !on.contains(p)).collect();
        if let Some(m) = (0..off.len()).find(|&m| chip_slot(rect, true, m).contains(x, y)) {
            on.push(off[m]);
            return Event::Changed(*action);
        }
        Event::None
    }

    /// A press at height `y` on pages `i` shows the page there.
    fn pick_page(&mut self, i: usize, y: i32) -> Event<A> {
        let (rect, widget) = &mut self.controls[i];
        let Widget::Pages { labels, selected, action, groups } = widget else { return Event::None };
        let Some(n) = (0..labels.len()).find(|&k| {
            let top = rect.y + 2 + page_top(groups, k);
            y >= top && y < top + PAGE_H
        }) else {
            return Event::None;
        };
        if n == *selected {
            return Event::None;
        }
        *selected = n;
        let action = *action;
        self.show_page(n);
        Event::Picked(action, n)
    }

    /// A button fires when the mouse is released over it.
    pub fn mouse_up(&mut self, x: i32, y: i32) -> Event<A> {
        self.thumb_grab = None;
        self.slider_grab = None;
        if let Some((i, k, _, moved)) = self.chip_grab.take() {
            if let Widget::Chips { on, action, .. } = &mut self.controls[i].1 {
                if !moved && k < on.len() {
                    on.remove(k);
                }
                return Event::Changed(*action);
            }
        }
        match self.pressed.take().map(|i| &self.controls[i]) {
            Some((r, Widget::Button { action, .. })) if r.contains(x, y) => Event::Clicked(*action),
            _ => Event::None,
        }
    }

    /// Scrolls the list by `steps` wheel notches (positive = up).
    pub fn wheel(&mut self, steps: i32) {
        let Some(i) = self.list_index() else { return };
        let page = self.page(i);
        if let Widget::List { rows, scroll, .. } = &mut self.controls[i].1 {
            let max = rows.len().saturating_sub(page) as i32;
            *scroll = (*scroll as i32 - steps * 3).clamp(0, max) as usize;
        }
    }

    pub fn key(&mut self, key: Key) -> Event<A> {
        if let Some(i) = self.open {
            // An open drop-down has the keys: the arrows pick, Enter and
            // Escape close it.
            let step = match key {
                Key::Up => -1,
                Key::Down => 1,
                Key::Enter | Key::Escape => {
                    self.open = None;
                    self.drop_top = None;
                    return Event::None;
                }
                _ => return Event::None,
            };
            return self.step_choice(i, step);
        }
        // A drop-down that has the focus, closed, is stepped through by the arrows too.
        if let (Key::Up | Key::Down, Some(f)) = (key, self.focus) {
            if matches!(self.controls[f].1, Widget::Choice { .. }) && self.shown(f) {
                return self.step_choice(f, if key == Key::Up { -1 } else { 1 });
            }
        }
        match key {
            Key::Escape => return Event::Cancel,
            Key::Enter => return self.default_action().map_or(Event::Activated, Event::Clicked),
            Key::Tab => {
                self.focus_next();
                return Event::None;
            }
            // In a number the arrows change it.
            Key::Up | Key::Down if self.focus.is_some_and(|f| self.numbers.iter().any(|n| n.0 == f)) => {
                let f = self.focus.unwrap_or(0);
                return self.bump(f, if key == Key::Up { 1 } else { -1 });
            }
            // The arrows move the list even while typing in a search field.
            Key::Up | Key::Down | Key::PageUp | Key::PageDown => return self.move_selection(key),
            _ => {}
        }
        let Some(f) = self.focus else { return Event::None };
        let Widget::Input { text, cursor } = &mut self.controls[f].1 else { return Event::None };
        if edit(text, cursor, key) {
            Event::Edited
        } else {
            Event::None
        }
    }

    /// Moves the pick of drop-down `i` by `step` options (not past either end).
    fn step_choice(&mut self, i: usize, step: i64) -> Event<A> {
        let n = (self.choice(i) as i64 + step).max(0) as usize;
        self.set_choice(i, n);
        // Keep the pick in view, moving the window as little as it takes.
        let (top, picked) = (self.drop_start(i), self.choice(i));
        self.drop_top = self.open.map(|_| {
            if picked < top {
                picked
            } else if picked >= top + DROP_ROWS {
                picked + 1 - DROP_ROWS
            } else {
                top
            }
        });
        Event::Selected
    }

    fn focus_next(&mut self) {
        let focusable: Vec<usize> = (0..self.controls.len()).filter(|&i| self.focusable(i)).collect();
        if focusable.is_empty() {
            return;
        }
        let cur = self.focus.and_then(|f| focusable.iter().position(|&x| x == f));
        self.focus = Some(focusable[cur.map_or(0, |c| (c + 1) % focusable.len())]);
    }

    fn move_selection(&mut self, key: Key) -> Event<A> {
        let Some(i) = self.list_index() else { return Event::None };
        let page = self.page(i) as i64;
        let Widget::List { rows, selected, .. } = &mut self.controls[i].1 else { return Event::None };
        if rows.is_empty() {
            return Event::None;
        }
        let step = match key {
            Key::Up => -1,
            Key::Down => 1,
            Key::PageUp => -page,
            _ => page,
        };
        let cur = selected.map_or(-1, |s| s as i64);
        *selected = Some((cur + step).clamp(0, rows.len() as i64 - 1) as usize);
        self.scroll_to_selection(i);
        Event::Selected
    }

    pub fn draw(&self, pen: &mut Pen) {
        pen.fill(0, 0, self.w, self.h, BG());
        for (i, (r, w)) in self.controls.iter().enumerate().filter(|&(i, _)| self.shown(i)) {
            let focused = self.focus == Some(i);
            match w {
                Widget::Label { text, dim } => {
                    let t = pen.fit(text, r.w);
                    pen.text(r.x, r.y + (r.h - crate::pen::size()) / 2 - 1, &t, if *dim { DIM() } else { TEXT() }, r.x, r.w);
                }
                Widget::Heading { text } => {
                    // Regular weight, led by a dot in the accent colour.
                    const DOT: i32 = 9;
                    let gap = DOT + 9;
                    let t = pen.fit(text, r.w - gap);
                    let y = r.y + (r.h - crate::pen::size()) / 2 - 1;
                    pen.round(r.x, r.y + (r.h - DOT) / 2, DOT, DOT, DOT / 2, ACCENT());
                    pen.text(r.x + gap, y, &t, TEXT(), r.x + gap, r.w - gap);
                }
                Widget::Preview { lines } => draw_preview(pen, *r, lines),
                Widget::Chips { parts, on, .. } => draw_chips(pen, *r, parts, on, self.chip_grab.filter(|g| g.0 == i).map(|g| g.1)),
                Widget::Card { rows } => draw_card(pen, *r, *rows),
                Widget::Caption { title, desc } => draw_caption(pen, *r, title, desc, 0, true),
                Widget::Switch { label, desc, checked, indent, .. } => {
                    draw_switch(pen, *r, label, desc, *checked, *indent, !self.disabled[i])
                }
                Widget::Slider { value, min, max, unit, .. } => draw_slider(pen, *r, *value, *min, *max, unit),
                Widget::Gallery { items, selected, .. } => draw_gallery(pen, *r, items, *selected),
                Widget::Input { text, cursor } => draw_input(pen, *r, text, *cursor, focused),
                Widget::List { rows, selected, scroll } => draw_list(pen, *r, rows, *selected, *scroll, focused),
                Widget::Button { label, default, .. } => draw_button(pen, *r, label, self.pressed == Some(i), *default, !self.disabled[i]),
                Widget::Check { label, checked, .. } => draw_check(pen, *r, label, *checked, !self.disabled[i]),
                Widget::Group { label } => draw_group(pen, *r, label),
                Widget::Image { image, note } => draw_image(pen, *r, image.as_ref(), note),
                Widget::Tabs { labels, selected, .. } => draw_tabs(pen, *r, labels, *selected),
                Widget::Pages { labels, selected, groups, .. } => draw_pages(pen, *r, labels, *selected, groups),
                Widget::Choice { options, selected } => {
                    draw_choice(pen, *r, options.get(*selected).map_or("", |s| s), self.open == Some(i) || focused)
                }
            }
        }
        // The options of an open drop-down go over what is below it.
        if let Some(i) = self.open.filter(|&i| self.shown(i)) {
            if let Widget::Choice { options, selected } = &self.controls[i].1 {
                draw_options(pen, self.dropdown(i), options, *selected, self.drop_start(i));
            }
        }
    }
}

/// `img` shrunk to fit `w`×`h`, each pixel the average of those it covers.
pub fn fit(img: &Bitmap, w: i32, h: i32) -> Bitmap {
    if img.w <= w && img.h <= h || img.w <= 0 || img.h <= 0 {
        return img.clone();
    }
    let k = (w as f64 / img.w as f64).min(h as f64 / img.h as f64);
    let (ow, oh) = (((img.w as f64 * k) as i32).max(1), ((img.h as f64 * k) as i32).max(1));
    let mut out = Bitmap::new(ow, oh, 0);
    for y in 0..oh {
        let (y0, y1) = (y * img.h / oh, ((y + 1) * img.h / oh).max(y * img.h / oh + 1));
        for x in 0..ow {
            let (x0, x1) = (x * img.w / ow, ((x + 1) * img.w / ow).max(x * img.w / ow + 1));
            let mut sum = [0u64; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = img.px[(sy * img.w + sx) as usize];
                    for (c, s) in sum.iter_mut().enumerate() {
                        *s += ((p >> (c * 8)) & 0xff) as u64;
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u64;
            out.px[(y * ow + x) as usize] = sum.iter().enumerate().map(|(c, s)| ((s / n) as u32) << (c * 8)).sum();
        }
    }
    out
}

/// Applies an editing key to a one-line text field. Returns whether the
/// text changed.
fn edit(text: &mut String, cursor: &mut usize, key: Key) -> bool {
    let mut chars: Vec<char> = text.chars().collect();
    *cursor = (*cursor).min(chars.len());
    match key {
        Key::Char(c) if !c.is_control() => {
            chars.insert(*cursor, c);
            *cursor += 1;
        }
        Key::Backspace if *cursor > 0 => {
            *cursor -= 1;
            chars.remove(*cursor);
        }
        Key::Delete if *cursor < chars.len() => {
            chars.remove(*cursor);
        }
        Key::Left => *cursor = cursor.saturating_sub(1),
        Key::Right => *cursor = (*cursor + 1).min(chars.len()),
        Key::Home => *cursor = 0,
        Key::End => *cursor = chars.len(),
        _ => {}
    }
    let new: String = chars.into_iter().collect();
    let changed = new != *text;
    *text = new;
    changed
}

fn sunken(pen: &mut Pen, r: Rect, focused: bool) {
    pen.panel(r.x, r.y, r.w, r.h, RADIUS_BUTTON, FIELD_BG(), if focused { ACCENT() } else { BORDER() });
}

fn text_y(r: Rect) -> i32 {
    r.y + (r.h - crate::pen::size()) / 2 - 1
}

fn draw_input(pen: &mut Pen, r: Rect, text: &str, cursor: usize, focused: bool) {
    sunken(pen, r, focused);
    let (clip_x, clip_w) = (r.x + 2, r.w - 4);
    // Scroll the text left when the caret would leave the field.
    let before: String = text.chars().take(cursor).collect();
    let caret = pen.width(&before);
    let shift = (caret - (clip_w - 16)).max(0);
    let x = r.x + 8 - shift;
    pen.text(x, text_y(r), text, TEXT(), clip_x, clip_w);
    if focused {
        pen.vline(x + caret, r.y + 5, r.h - 10, ACCENT());
    }
}

/// A list row that starts with one of these draws the picture before its text.
pub const ROW_FOLDER: char = '\x01';
pub const ROW_GROUP: char = '\x02';
pub const ROW_CHILD: char = '\x03';
#[allow(non_snake_case)]
fn FOLDER_GREEN() -> u32 {
    ACCENT()
}

fn draw_list(pen: &mut Pen, r: Rect, rows: &[String], selected: Option<usize>, scroll: usize, focused: bool) {
    sunken(pen, r, focused);
    let page = ((r.h - 4) / ROW_H) as usize;
    for (n, row) in rows.iter().enumerate().skip(scroll).take(page) {
        let y = r.y + 2 + (n - scroll) as i32 * ROW_H;
        let sel = selected == Some(n);
        if sel {
            pen.round(r.x + 3, y, r.w - 6, ROW_H, RADIUS_BUTTON, if focused { ACCENT_SOFT() } else { mix(ACCENT_SOFT(), FIELD_BG(), 0.5) });
        }
        let ty = y + (ROW_H - crate::pen::size()) / 2 - 1;
        match row.split_once('\t') {
            // A row with a tab has two columns: the second starts at 60 % of the width.
            Some((left, right)) => {
                let split = r.w * 6 / 10;
                let t = pen.fit(left, split - 12);
                pen.text(r.x + 5, ty, &t, TEXT(), r.x + 2, split - 8);
                let t = pen.fit(right, r.w - split - 12);
                pen.text(r.x + split, ty, &t, TEXT(), r.x + split, r.w - split - 4);
            }
            None => {
                // A row can start with a picture: a folder, a group or the hook of a folder in a group.
                let (icon, row) = match row.chars().next() {
                    Some(c @ (ROW_FOLDER | ROW_GROUP | ROW_CHILD)) => (Some(c), &row[c.len_utf8()..]),
                    _ => (None, row.as_str()),
                };
                let mut x = r.x + 5;
                if let Some(icon) = icon {
                    // A folder in a group hangs a little further in.
                    let hang = if icon == ROW_CHILD { 12 } else { 0 };
                    let (ix, iy) = (r.x + 6 + hang, y + (ROW_H - 6) / 2);
                    match icon {
                        ROW_FOLDER => {
                            pen.fill(ix, iy, 3, 1, FOLDER_GREEN());
                            pen.fill(ix, iy + 1, 8, 5, FOLDER_GREEN());
                        }
                        ROW_GROUP => {
                            pen.fill(ix, iy, 3, 1, TEXT());
                            pen.fill(ix, iy + 1, 8, 1, TEXT());
                            pen.fill(ix, iy + 2, 1, 3, TEXT());
                            pen.fill(ix + 7, iy + 2, 1, 3, TEXT());
                            pen.fill(ix, iy + 5, 8, 1, TEXT());
                        }
                        _ => {
                            pen.fill(ix + 3, iy - 1, 1, 4, FOLDER_GREEN());
                            pen.fill(ix + 3, iy + 3, 5, 1, FOLDER_GREEN());
                        }
                    }
                    x += 16 + hang;
                }
                let t = pen.fit(row, r.w - 12 - (x - r.x - 5));
                pen.text(x, ty, &t, TEXT(), r.x + 2, r.w - 4);
            }
        }
    }
    // A thin bar on the right shows where the visible rows are.
    if rows.len() > page && page > 0 {
        let track = r.h - 4;
        let bar_h = (track * page as i32 / rows.len() as i32).max(10);
        let bar_y = r.y + 2 + (track - bar_h) * scroll as i32 / (rows.len() - page) as i32;
        pen.round(r.x + r.w - 7, bar_y, 4, bar_h, 2, SCROLL());
    }
}

fn draw_choice(pen: &mut Pen, r: Rect, text: &str, open: bool) {
    sunken(pen, r, open);
    let t = pen.fit(text, r.w - 24);
    pen.text(r.x + 5, text_y(r), &t, TEXT(), r.x + 2, r.w - 18);
    // A small arrow, pointing down.
    let (ax, ay) = (r.x + r.w - 13, r.y + r.h / 2 - 1);
    for k in 0..4 {
        pen.vline(ax + k, ay + k, 1, TEXT());
        pen.vline(ax + 7 - k, ay + k, 1, TEXT());
    }
}

/// Where the scroll bar of a long drop-down's options runs.
fn bar_track(list: Rect) -> Rect {
    Rect::new(list.x + list.w - DROP_BAR - 2, list.y + 2, DROP_BAR, list.h - 4)
}

/// The top and length of the thumb when the options show from `start`.
fn bar_thumb(list: Rect, n: usize, start: usize) -> (i32, i32) {
    let track = bar_track(list);
    let len = (track.h * DROP_ROWS as i32 / n as i32).max(12).min(track.h);
    let room = track.h - len;
    let span = (n - DROP_ROWS).max(1) as i32;
    (track.y + room * start.min(n - DROP_ROWS) as i32 / span, len)
}

fn draw_options(pen: &mut Pen, r: Rect, options: &[String], selected: usize, start: usize) {
    sunken(pen, r, true);
    let shown = (options.len()).min(DROP_ROWS);
    let long = options.len() > DROP_ROWS;
    let text_w = if long { r.w - DROP_BAR - 6 } else { r.w - 4 };
    if long {
        let track = bar_track(r);
        let (ty, len) = bar_thumb(r, options.len(), start);
        pen.round(track.x + 2, ty, track.w - 4, len, 2, SCROLL());
    }
    for (row, option) in options.iter().enumerate().skip(start).take(shown) {
        let n = row;
        let y = r.y + 2 + (row - start) as i32 * ROW_H;
        if n == selected {
            pen.round(r.x + 3, y, text_w - 1, ROW_H, RADIUS_BUTTON, ACCENT_SOFT());
        }
        let t = pen.fit(option, text_w - 8);
        pen.text(r.x + 5, y + (ROW_H - crate::pen::size()) / 2 - 1, &t, TEXT(), r.x + 2, text_w);
    }
}

fn draw_button(pen: &mut Pen, r: Rect, label: &str, down: bool, default: bool, enabled: bool) {
    // Greyed out: it does nothing now.
    let (face, ink) = match (default, down) {
        _ if !enabled => (SCROLL(), DIM()),
        (true, true) => (ACCENT_DARK(), ON_DARK()),
        (true, false) => (ACCENT(), ON_DARK()),
        (false, true) => (mix(BUTTON_FACE(), BORDER(), 0.5), TEXT()),
        (false, false) => (BUTTON_FACE(), TEXT()),
    };
    pen.round(r.x, r.y, r.w, r.h, RADIUS_BUTTON, face);
    let tw = pen.width(label);
    pen.text(r.x + (r.w - tw) / 2, text_y(r), label, ink, r.x + 2, r.w - 4);
}

fn draw_tabs(pen: &mut Pen, r: Rect, labels: &[String], selected: usize) {
    // A tray with the picked segment raised in it.
    pen.round(r.x, r.y, r.w, r.h, RADIUS_BUTTON + 3, BUTTON_FACE());
    let n = labels.len().max(1) as i32;
    let inner = Rect::new(r.x + 4, r.y + 4, r.w - 8, r.h - 8);
    for (k, label) in labels.iter().enumerate() {
        let (x0, x1) = (inner.x + inner.w * k as i32 / n, inner.x + inner.w * (k as i32 + 1) / n);
        let seg = Rect::new(x0, inner.y, x1 - x0, inner.h);
        if k == selected {
            pen.panel(seg.x, seg.y, seg.w, seg.h, RADIUS_BUTTON, FIELD_BG(), BORDER());
        }
        let t = pen.fit(label, seg.w - 6);
        let tw = pen.width(&t);
        pen.text(seg.x + (seg.w - tw) / 2, text_y(seg), &t, if k == selected { TEXT() } else { DIM() }, seg.x + 2, seg.w - 4);
    }
}

/// The space inside the frame of chips, round the chips.
const CHIP_PAD: i32 = 16;
/// The size of a chip and the space between chips; three to a row.
const CHIP_H: i32 = 30;
const CHIP_GAP: i32 = 8;
/// The height of the little caption over each of the two groups of chips.
const CHIP_HEAD: i32 = 20;
/// The height a [`Widget::Chips`] needs: two captions and two rows of chips for each group.
pub const CHIPS_H: i32 = CHIP_PAD + CHIP_HEAD + 2 * (CHIP_H + CHIP_GAP) + 6 + CHIP_HEAD + 2 * (CHIP_H + CHIP_GAP) + CHIP_PAD - CHIP_GAP;

/// Where chip `k` of the chips in use (or, with `below`, of the others) is.
pub(crate) fn chip_slot(r: Rect, below: bool, k: usize) -> Rect {
    let w = (r.w - 2 * CHIP_PAD - 2 * CHIP_GAP) / 3;
    let group = r.y + CHIP_PAD + CHIP_HEAD + if below { 2 * (CHIP_H + CHIP_GAP) + 6 + CHIP_HEAD } else { 0 };
    Rect::new(r.x + CHIP_PAD + (k % 3) as i32 * (w + CHIP_GAP), group + (k / 3) as i32 * (CHIP_H + CHIP_GAP), w, CHIP_H)
}

/// The place among `n` chips in use nearest to `(x, y)`.
fn chip_nearest(r: Rect, n: usize, x: i32, y: i32) -> usize {
    (0..n)
        .min_by_key(|&k| {
            let s = chip_slot(r, false, k);
            (x - (s.x + s.w / 2)).abs() + (y - (s.y + s.h / 2)).abs() * 2
        })
        .unwrap_or(0)
}

fn draw_chips(pen: &mut Pen, r: Rect, parts: &[(String, [u32; 2])], on: &[usize], held: Option<usize>) {
    pen.panel(r.x, r.y, r.w, r.h, RADIUS_BUTTON + 3, FIELD_BG(), BORDER());
    let head = |pen: &mut Pen, y: i32, text: &str| pen.text(r.x + CHIP_PAD, y, text, DIM(), r.x, r.w);
    head(pen, r.y + CHIP_PAD + 1, "IN THE FILENAME, LEFT TO RIGHT");
    for (k, &id) in on.iter().enumerate() {
        let s = chip_slot(r, false, k);
        let (label, [bg, ink]) = &parts[id];
        if held == Some(k) {
            pen.round(s.x - 2, s.y - 2, s.w + 4, s.h + 4, 12, ACCENT());
        }
        pen.round(s.x, s.y, s.w, s.h, 10, *bg);
        let text = pen.fit(label, s.w - 38);
        pen.text(s.x + 12, s.y + (s.h - crate::pen::size()) / 2 - 1, &text, *ink, s.x, s.w - 28);
        pen.text(s.x + s.w - 20, s.y + (s.h - crate::pen::size()) / 2 - 1, "×", *ink, s.x, s.w);
    }
    if on.is_empty() {
        let s = chip_slot(r, false, 0);
        pen.text(s.x + 2, s.y + (s.h - crate::pen::size()) / 2 - 1, "Nothing yet: pick a part below.", DIM(), r.x, r.w);
    }
    let below_y = r.y + CHIP_PAD + CHIP_HEAD + 2 * (CHIP_H + CHIP_GAP) + 6;
    head(pen, below_y - CHIP_HEAD + 1, "CLICK TO ADD");
    let off: Vec<usize> = (0..parts.len()).filter(|p| !on.contains(p)).collect();
    for (m, &id) in off.iter().enumerate() {
        let s = chip_slot(r, true, m);
        pen.panel(s.x, s.y, s.w, s.h, 10, mix(FIELD_BG(), BG(), 0.5), BORDER());
        let text = pen.fit(&format!("+ {}", parts[id].0), s.w - 20);
        pen.text(s.x + 12, s.y + (s.h - crate::pen::size()) / 2 - 1, &text, TEXT(), s.x, s.w - 8);
    }
    if off.is_empty() {
        let s = chip_slot(r, true, 0);
        pen.text(s.x + 2, s.y + (s.h - crate::pen::size()) / 2 - 1, "All parts are in use.", DIM(), r.x, r.w);
    }
}

/// A frame round a few `before → after` lines.
fn draw_preview(pen: &mut Pen, r: Rect, lines: &[(String, String)]) {
    pen.panel(r.x, r.y, r.w, r.h, RADIUS_BUTTON + 3, mix(FIELD_BG(), BG(), 0.5), BORDER());
    let rows = lines.len().max(1) as i32;
    // A row is never taller than needed: a short list sits at the top of the box.
    let step = ((r.h - 16) / rows).min(22);
    // The arrows stand in a column, just after the longest of the names before.
    let half = (r.w - 32 - 24) / 2;
    let widest = lines.iter().map(|(from, _)| pen.width(from)).max().unwrap_or(0).min(half);
    for (k, (from, to)) in lines.iter().enumerate() {
        let y = r.y + 8 + k as i32 * step + (step - crate::pen::size()) / 2 - 1;
        let from = pen.fit(from, half);
        pen.text(r.x + 16, y, &from, DIM(), r.x + 8, r.w - 16);
        let arrow_x = r.x + 16 + widest + 12;
        pen.text(arrow_x, y, "→", ACCENT(), r.x + 8, r.w - 16);
        let to = pen.fit(to, r.w - 32 - widest - 36);
        pen.text(arrow_x + 24, y, &to, TEXT(), r.x + 8, r.w - 16);
    }
}

/// The height of a caption between the pages.
const CAPTION_H: i32 = 28;

/// How far below the top of a list of pages the page `k` starts, the captions before it counted.
pub(crate) fn page_top(groups: &[(usize, String)], k: usize) -> i32 {
    k as i32 * PAGE_H + groups.iter().filter(|(at, _)| *at <= k).count() as i32 * CAPTION_H
}

fn draw_pages(pen: &mut Pen, r: Rect, labels: &[String], selected: usize, groups: &[(usize, String)]) {
    sunken(pen, r, false);
    for (at, text) in groups {
        let y = r.y + 2 + page_top(groups, *at) - CAPTION_H + 8;
        pen.text(r.x + 10, y + 4, &text.to_uppercase(), DIM(), r.x, r.w);
    }
    for (k, label) in labels.iter().enumerate() {
        let row = Rect::new(r.x + 2, r.y + 2 + page_top(groups, k), r.w - 4, PAGE_H);
        if k == selected {
            pen.round(row.x + 1, row.y, row.w - 2, row.h, RADIUS_BUTTON, ACCENT_SOFT());
        }
        let t = pen.fit(label, row.w - 12);
        pen.text(row.x + 6, text_y(row), &t, TEXT(), row.x, row.w);
    }
}

/// The height of a row in a card.
pub const ROW_CARD: i32 = 52;

fn draw_card(pen: &mut Pen, r: Rect, rows: i32) {
    pen.panel(r.x, r.y, r.w, r.h, 12, mix(FIELD_BG(), BG(), 0.5), BORDER());
    let step = r.h / rows.max(1);
    for k in 1..rows {
        pen.fill(r.x + 18, r.y + k * step, r.w - 36, 1, BORDER());
    }
}

/// A title, and under it a dim line, from `r.x + 18 + indent`.
fn draw_caption(pen: &mut Pen, r: Rect, title: &str, desc: &str, indent: i32, enabled: bool) {
    let ink = if enabled { TEXT() } else { DIM() };
    let x = r.x + 18 + indent;
    let w = r.w - 18 - indent;
    let title = pen.fit(title, w);
    if desc.is_empty() {
        pen.text(x, r.y + (r.h - crate::pen::size()) / 2 - 1, &title, ink, r.x, r.w);
        return;
    }
    let y = r.y + (r.h - 2 * crate::pen::size() - 4) / 2 - 1;
    pen.text(x, y, &title, ink, r.x, r.w);
    let desc = pen.fit(desc, w);
    pen.text(x, y + crate::pen::size() + 4, &desc, DIM(), r.x, r.w);
}

fn draw_switch(pen: &mut Pen, r: Rect, label: &str, desc: &str, on: bool, indent: bool, enabled: bool) {
    let (tw, th) = (38, 22);
    let (tx, ty) = (r.x + r.w - 18 - tw, r.y + (r.h - th) / 2);
    let text = Rect::new(r.x, r.y, r.w - 18 - tw - 12, r.h);
    draw_caption(pen, text, label, desc, if indent { 24 } else { 0 }, enabled);
    // Greyed out: it cannot be switched now.
    let track = if !enabled {
        BORDER()
    } else if on {
        ACCENT()
    } else {
        SCROLL()
    };
    pen.round(tx, ty, tw, th, th / 2, track);
    let kx = if on { tx + tw - th + 2 } else { tx + 2 };
    pen.round(kx, ty + 2, th - 4, th - 4, (th - 4) / 2, ON_DARK());
}

/// The track of a slider: all but the room for its value at the right.
fn slider_track(r: Rect) -> Rect {
    Rect::new(r.x + 8, r.y, r.w - 8 - 76, r.h)
}

fn draw_slider(pen: &mut Pen, r: Rect, value: i64, min: i64, max: i64, unit: &str) {
    let track = slider_track(r);
    let mid = r.y + r.h / 2;
    pen.round(track.x, mid - 2, track.w, 4, 2, SCROLL());
    let frac = (value - min) as f64 / (max - min).max(1) as f64;
    let kx = track.x + (frac * f64::from(track.w)).round() as i32;
    pen.round(track.x, mid - 2, (kx - track.x).max(1), 4, 2, ACCENT());
    pen.round(kx - 8, mid - 8, 16, 16, 8, ACCENT());
    pen.round(kx - 6, mid - 6, 12, 12, 6, FIELD_BG());
    let text = format!("{value}{unit}");
    let chip = Rect::new(r.x + r.w - 68, mid - 11, 68, 22);
    pen.round(chip.x, chip.y, chip.w, chip.h, 6, BUTTON_FACE());
    let t = pen.fit(&text, chip.w - 6);
    let w = pen.width(&t);
    pen.text(chip.x + (chip.w - w) / 2, text_y(chip), &t, TEXT(), chip.x, chip.w);
}

/// Columns, the room between cells, and the height of a cell, of a [`Widget::Gallery`].
const GALLERY_COLS: i32 = 5;
const GALLERY_GAP: i32 = 12;
pub const GALLERY_CELL_H: i32 = 80;

/// The cell of a gallery in `r` at `(x, y)`, when there is an item there.
fn gallery_cell(r: Rect, items: usize, x: i32, y: i32) -> Option<usize> {
    let w = (r.w - (GALLERY_COLS - 1) * GALLERY_GAP) / GALLERY_COLS;
    let (dx, dy) = (x - r.x, y - r.y);
    if dx < 0 || dy < 0 {
        return None;
    }
    let (col, row) = (dx / (w + GALLERY_GAP), dy / (GALLERY_CELL_H + GALLERY_GAP));
    let inside = dx % (w + GALLERY_GAP) < w && dy % (GALLERY_CELL_H + GALLERY_GAP) < GALLERY_CELL_H;
    let n = (row * GALLERY_COLS + col) as usize;
    (col < GALLERY_COLS && inside && n < items).then_some(n)
}

fn draw_gallery(pen: &mut Pen, r: Rect, items: &[(String, [u32; 3])], selected: Option<usize>) {
    let w = (r.w - (GALLERY_COLS - 1) * GALLERY_GAP) / GALLERY_COLS;
    for (n, (name, [window, panel, accent])) in items.iter().enumerate() {
        let (col, row) = (n as i32 % GALLERY_COLS, n as i32 / GALLERY_COLS);
        let (x, y) = (r.x + col * (w + GALLERY_GAP), r.y + row * (GALLERY_CELL_H + GALLERY_GAP));
        let picked = selected == Some(n);
        let pic_h = 56;
        if picked {
            pen.round(x - 2, y - 2, w + 4, pic_h + 4, 11, ACCENT_SOFT());
            pen.round(x - 1, y - 1, w + 2, pic_h + 2, 10, ACCENT());
        } else {
            pen.round(x, y, w, pic_h, 9, mix(*window, 0x000000, 0.14));
        }
        let inner = Rect::new(x + 1, y + 1, w - 2, pic_h - 2);
        pen.round(inner.x, inner.y, inner.w, inner.h, 8, *window);
        // Three columns and the player bar, in the colours of the scheme.
        let cw = (inner.w - 10 - 8) / 3;
        for k in 0..3 {
            pen.round(inner.x + 5 + k * (cw + 4), inner.y + 5, cw, 26, 3, *panel);
        }
        pen.round(inner.x + 5, inner.y + 35, inner.w - 10, 14, 3, *panel);
        pen.round(inner.x + inner.w / 2 - 4, inner.y + 38, 8, 8, 4, *accent);
        let label = pen.fit(name, w);
        let tw = pen.width(&label);
        let ty = y + pic_h + 8;
        let ink = if picked { ACCENT_DARK() } else { TEXT() };
        pen.text(x + (w - tw) / 2, ty, &label, ink, x, w);
        if picked {
            pen.text(x + (w - tw) / 2 + 1, ty, &label, ink, x, w);
        }
    }
}

fn draw_check(pen: &mut Pen, r: Rect, label: &str, checked: bool, enabled: bool) {
    let (bx, by) = (r.x, r.y + (r.h - 14) / 2);
    if !enabled {
        // Greyed out: it cannot be ticked now.
        pen.panel(bx, by, 14, 14, 4, BORDER(), SCROLL());
        pen.text(r.x + 22, text_y(r), label, DIM(), r.x, r.w);
        return;
    }
    if checked {
        pen.round(bx, by, 14, 14, 4, ACCENT());
        for k in 0..3 {
            pen.vline(bx + 3 + k, by + 6 + k, 2, ON_DARK());
        }
        for k in 0..5 {
            pen.vline(bx + 6 + k, by + 8 - k, 2, ON_DARK());
        }
    } else {
        pen.panel(bx, by, 14, 14, 4, FIELD_BG(), BORDER());
    }
    pen.text(r.x + 22, text_y(r), label, TEXT(), r.x, r.w);
}

fn draw_group(pen: &mut Pen, r: Rect, label: &str) {
    let top = r.y + crate::pen::size() / 2;
    pen.panel(r.x, top, r.w, r.h - (top - r.y), RADIUS_PANEL_GROUP, BG(), BORDER());
    let tw = pen.width(label);
    pen.fill(r.x + 8, r.y, tw + 6, crate::pen::size() + 2, BG());
    pen.text(r.x + 11, r.y - 1, label, DIM(), r.x, r.w);
}

fn draw_image(pen: &mut Pen, r: Rect, image: Option<&Bitmap>, note: &str) {
    match image {
        Some(img) => pen.image(img, r),
        None => {
            sunken(pen, r, false);
            let t = pen.fit(note, r.w - 8);
            let tw = pen.width(&t);
            pen.text(r.x + (r.w - tw) / 2, r.y + r.h / 2 - crate::pen::size() / 2, &t, DIM(), r.x, r.w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Act {
        Ok,
        Cancel,
        Flag,
    }

    fn rows(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("row {i}")).collect()
    }

    /// A search field over a list of 20 rows (about 5 visible) and two buttons.
    fn form() -> (Form<Act>, usize, usize) {
        let mut f = Form::new(300, 200);
        let input = f.add(Rect::new(10, 10, 200, 22), Widget::Input { text: String::new(), cursor: 0 });
        let list = f.add(Rect::new(10, 40, 200, 4 + 5 * ROW_H), Widget::List { rows: rows(20), selected: Some(0), scroll: 0 });
        f.add(Rect::new(10, 150, 80, 24), Widget::Button { label: "OK".into(), action: Act::Ok, default: true });
        f.add(Rect::new(100, 150, 80, 24), Widget::Button { label: "Cancel".into(), action: Act::Cancel, default: false });
        (f, input, list)
    }

    fn type_text(f: &mut Form<Act>, s: &str) {
        for c in s.chars() {
            f.key(Key::Char(c));
        }
    }

    #[test]
    fn a_drop_down_opens_and_picks_an_option() {
        let mut f: Form<Act> = Form::new(300, 200);
        let c = f.add(Rect::new(10, 10, 120, 24), Widget::Choice { options: rows(4), selected: 0 });
        assert_eq!(f.mouse_down(20, 20, false), Event::None);
        // The options are under the box; the third is at 10 + 24 + 2 + 2 * ROW_H.
        assert_eq!(f.mouse_down(20, 10 + 24 + 2 + 2 * ROW_H + 3, false), Event::Selected);
        assert_eq!(f.choice(c), 2);
        // Closed again: a press where the options were no longer picks.
        assert_eq!(f.mouse_down(20, 10 + 24 + 2 + 3, false), Event::None);
        assert_eq!(f.choice(c), 2);
    }

    #[test]
    fn a_press_outside_closes_a_drop_down_without_acting() {
        let mut f: Form<Act> = Form::new(300, 200);
        let c = f.add(Rect::new(10, 10, 120, 24), Widget::Choice { options: rows(3), selected: 1 });
        f.add(Rect::new(10, 150, 80, 24), Widget::Check { label: "x".into(), checked: false, action: Act::Flag });
        f.mouse_down(20, 20, false);
        assert_eq!(f.mouse_down(20, 155, false), Event::None, "the check box is not toggled by the press that closes");
        assert_eq!(f.choice(c), 1);
        assert_eq!(f.mouse_down(20, 155, false), Event::Toggled(Act::Flag, true));
    }

    #[test]
    fn the_arrows_pick_in_an_open_drop_down() {
        let mut f: Form<Act> = Form::new(300, 200);
        let c = f.add(Rect::new(10, 10, 120, 24), Widget::Choice { options: rows(3), selected: 0 });
        f.mouse_down(20, 20, false);
        assert_eq!(f.key(Key::Down), Event::Selected);
        assert_eq!(f.key(Key::Down), Event::Selected);
        assert_eq!(f.key(Key::Down), Event::Selected);
        assert_eq!(f.choice(c), 2, "stops at the last");
        assert_eq!(f.key(Key::Escape), Event::None, "closes the list, not the form");
        assert_eq!(f.key(Key::Escape), Event::Cancel);
    }

    #[test]
    fn the_arrows_pick_in_a_closed_drop_down_that_has_the_focus() {
        let mut f: Form<Act> = Form::new(300, 200);
        let c = f.add(Rect::new(10, 10, 120, 24), Widget::Choice { options: rows(3), selected: 1 });
        f.mouse_down(20, 20, false);
        assert_eq!(f.key(Key::Enter), Event::None, "Enter closes it");
        assert_eq!(f.key(Key::Down), Event::Selected, "closed, it still has the focus");
        assert_eq!(f.choice(c), 2);
        assert_eq!(f.key(Key::Up), Event::Selected);
        assert_eq!(f.key(Key::Up), Event::Selected);
        assert_eq!(f.key(Key::Up), Event::Selected);
        assert_eq!(f.choice(c), 0, "stops at the first");
        assert!(f.drop_top.is_none(), "nothing opened");
    }

    #[test]
    fn the_wheel_and_the_scroll_bar_move_a_long_drop_down_without_picking() {
        let mut f: Form<Act> = Form::new(300, 300);
        let c = f.add(Rect::new(10, 10, 120, 24), Widget::Choice { options: rows(40), selected: 5 });
        f.mouse_down(20, 20, false);
        let list = f.dropdown(c);
        assert_eq!(f.drop_start(c), 0);
        // The wheel scrolls the window, three rows a notch, and picks nothing.
        assert_eq!(f.wheel_at(list.x + 5, list.y + 5, -2), Event::None);
        assert_eq!(f.drop_start(c), 6);
        assert_eq!(f.choice(c), 5);
        f.wheel_at(list.x + 5, list.y + 5, -100);
        assert_eq!(f.drop_start(c), 30, "not past the end");
        // Dragging the thumb moves the window and picks nothing either.
        let (ty, _) = bar_thumb(list, 40, 30);
        let x = bar_track(list).x + 2;
        assert_eq!(f.mouse_down(x, ty + 2, false), Event::None);
        assert!(f.drag(x, bar_track(list).y), "up to the top");
        assert_eq!(f.drop_start(c), 0);
        f.mouse_up(x, 0);
        assert!(!f.drag(x, 200), "let go: the thumb no longer follows");
        assert_eq!(f.choice(c), 5);
        // A click on a name picks it; the arrows pick too and keep it in view.
        assert_eq!(f.mouse_down(list.x + 5, list.y + 2 + 3 * ROW_H + 2, false), Event::Selected);
        assert_eq!(f.choice(c), 3);
        f.mouse_down(20, 20, false);
        for _ in 0..20 {
            assert_eq!(f.key(Key::Down), Event::Selected);
        }
        assert_eq!(f.choice(c), 23);
        let top = f.drop_start(c);
        assert!((top..top + DROP_ROWS).contains(&23), "the pick shows");
    }

    #[test]
    fn typing_edits_the_focused_field() {
        let (mut f, input, _) = form();
        type_text(&mut f, "abc");
        assert_eq!(f.key(Key::Left), Event::None);
        assert_eq!(f.key(Key::Backspace), Event::Edited);
        assert_eq!(f.text(input), "ac");
        f.key(Key::Home);
        assert_eq!(f.key(Key::Char('x')), Event::Edited);
        f.key(Key::End);
        assert_eq!(f.key(Key::Delete), Event::None);
        assert_eq!(f.text(input), "xac");
        assert_eq!(f.key(Key::Char('й')), Event::Edited);
        assert_eq!(f.text(input), "xacй");
    }

    #[test]
    fn arrows_move_the_list_while_typing() {
        let (mut f, _, list) = form();
        type_text(&mut f, "q");
        assert_eq!(f.key(Key::Down), Event::Selected);
        assert_eq!(f.selected(list), Some(1));
        f.key(Key::PageDown);
        assert_eq!(f.selected(list), Some(6));
        f.key(Key::Up);
        f.key(Key::Up);
        assert_eq!(f.selected(list), Some(4));
        for _ in 0..30 {
            f.key(Key::Down);
        }
        assert_eq!(f.selected(list), Some(19));
    }

    #[test]
    fn keeps_the_selection_in_view() {
        let (mut f, _, list) = form();
        f.key(Key::PageDown);
        f.key(Key::PageDown);
        // Row 10 selected, 5 rows visible: the first visible row is 6.
        assert_eq!(f.mouse_down(15, 40 + 2, false), Event::Selected);
        assert_eq!(f.selected(list), Some(6));
    }

    #[test]
    fn enter_clicks_the_default_button_and_escape_cancels() {
        let (mut f, _, _) = form();
        assert_eq!(f.key(Key::Enter), Event::Clicked(Act::Ok));
        assert_eq!(f.key(Key::Escape), Event::Cancel);
        let mut plain: Form<Act> = Form::new(100, 100);
        plain.add(Rect::new(0, 0, 100, 100), Widget::List { rows: rows(2), selected: Some(0), scroll: 0 });
        assert_eq!(plain.key(Key::Enter), Event::Activated);
    }

    #[test]
    fn buttons_fire_on_release_inside() {
        let (mut f, _, _) = form();
        assert_eq!(f.mouse_down(110, 160, false), Event::None);
        assert_eq!(f.mouse_up(110, 160), Event::Clicked(Act::Cancel));
        f.mouse_down(110, 160, false);
        assert_eq!(f.mouse_up(5, 5), Event::None, "released outside");
        assert_eq!(f.mouse_up(110, 160), Event::None, "not pressed");
    }

    #[test]
    fn clicking_rows_selects_and_double_click_activates() {
        let (mut f, _, list) = form();
        let row2 = 40 + 2 + 2 * ROW_H + 1;
        assert_eq!(f.mouse_down(20, row2, false), Event::Selected);
        assert_eq!(f.selected(list), Some(2));
        assert_eq!(f.mouse_down(20, row2, true), Event::Activated);
        f.set_rows(list, rows(1), Some(0));
        assert_eq!(f.mouse_down(20, row2, false), Event::None, "below the last row");
    }

    #[test]
    fn check_boxes_toggle() {
        let mut f: Form<Act> = Form::new(100, 40);
        let c = f.add(Rect::new(0, 0, 100, 20), Widget::Check { label: "Flag".into(), checked: false, action: Act::Flag });
        assert_eq!(f.mouse_down(5, 5, false), Event::Toggled(Act::Flag, true));
        assert_eq!(f.mouse_down(5, 5, false), Event::Toggled(Act::Flag, false));
        assert!(matches!(f.widget(c), Widget::Check { checked: false, .. }));
    }

    #[test]
    fn bare_background_is_where_a_window_without_a_title_bar_is_moved() {
        let mut f: Form<Act> = Form::new(300, 200);
        f.add(Rect::new(10, 10, 100, 20), Widget::Label { text: "text".into(), dim: false });
        f.add(Rect::new(10, 40, 280, 52), Widget::Card { rows: 1 });
        f.add(Rect::new(10, 100, 80, 24), Widget::Button { label: "OK".into(), action: Act::Ok, default: true });
        assert!(f.is_bare(200, 150), "nothing there");
        assert!(f.is_bare(20, 15), "a line of text is no control");
        assert!(f.is_bare(100, 60), "nor is the frame of a card");
        assert!(!f.is_bare(20, 110), "a button is pressed, not dragged");
    }

    #[test]
    fn tab_moves_focus_between_field_and_list() {
        let (mut f, input, _) = form();
        f.key(Key::Tab);
        assert_eq!(f.key(Key::Char('a')), Event::None, "the list has the keyboard");
        f.key(Key::Tab);
        f.key(Key::Char('a'));
        assert_eq!(f.text(input), "a");
    }

    #[test]
    fn wheel_scrolls_within_bounds() {
        let (mut f, _, list) = form();
        f.wheel(-100);
        // 20 rows, 5 visible: the last page starts at row 15.
        assert_eq!(f.mouse_down(15, 40 + 2, false), Event::Selected);
        assert_eq!(f.selected(list), Some(15));
        f.wheel(100);
        f.mouse_down(15, 40 + 2, false);
        assert_eq!(f.selected(list), Some(0));
    }

    #[test]
    fn tabs_pick_the_segment_under_the_mouse() {
        let mut f: Form<Act> = Form::new(300, 40);
        let t = f.add(
            Rect::new(0, 0, 300, 24),
            Widget::Tabs { labels: vec!["A".into(), "B".into(), "C".into()], selected: 0, action: Act::Flag },
        );
        assert_eq!(f.mouse_down(250, 10, false), Event::Picked(Act::Flag, 2));
        assert_eq!(f.tab(t), 2);
        assert_eq!(f.mouse_down(250, 10, false), Event::None, "already picked");
        assert_eq!(f.mouse_down(99, 10, false), Event::Picked(Act::Flag, 0));
        assert_eq!(f.mouse_down(100, 10, false), Event::Picked(Act::Flag, 1));
    }

    #[test]
    fn new_rows_clamp_the_selection() {
        let (mut f, _, list) = form();
        f.set_rows(list, rows(3), Some(10));
        assert_eq!(f.selected(list), Some(2));
        f.set_rows(list, vec![], Some(0));
        assert_eq!(f.selected(list), None);
        assert_eq!(f.key(Key::Down), Event::None);
    }

    #[test]
    fn pictures_shrink_to_fit_averaging_pixels() {
        let mut img = Bitmap::new(4, 2, 0);
        img.px = vec![0xff00_0000, 0xff00_00ff, 0xffff_ffff, 0xffff_ffff, 0xff00_0000, 0xff00_00ff, 0xffff_ffff, 0xffff_ffff];
        let small = fit(&img, 2, 2);
        assert_eq!((small.w, small.h), (2, 1));
        assert_eq!(small.px, [0xff00_007f, 0xffff_ffff]);
        assert_eq!(fit(&img, 10, 10).w, 4, "small ones stay as they are");
    }

    #[test]
    fn pages_show_their_own_controls() {
        let mut f = Form::new(300, 200);
        let labels = vec!["One".to_string(), "Two".to_string()];
        f.add(Rect::new(0, 0, 80, 4 + 2 * PAGE_H), Widget::Pages { labels, selected: 0, action: Act::Cancel, groups: vec![] });
        let field = f.add_on(0, Rect::new(100, 10, 100, 22), Widget::Input { text: String::new(), cursor: 0 });
        f.add_on(1, Rect::new(100, 10, 100, 22), Widget::Check { label: "x".into(), checked: false, action: Act::Flag });
        f.add_on(1, Rect::new(100, 40, 100, 4 + 3 * ROW_H), Widget::List { rows: rows(3), selected: None, scroll: 0 });
        f.add(Rect::new(100, 150, 80, 24), Widget::Button { label: "OK".into(), action: Act::Ok, default: true });
        assert_eq!(f.mouse_down(105, 15, false), Event::None, "the field, not the check box under it");
        type_text(&mut f, "a");
        assert_eq!(f.mouse_down(10, 2 + PAGE_H + 5, false), Event::Picked(Act::Cancel, 1));
        assert_eq!(f.shown_page(), 1);
        assert_eq!(f.mouse_down(10, 2 + PAGE_H + 5, false), Event::None, "picked already");
        assert_eq!(f.mouse_down(105, 15, false), Event::Toggled(Act::Flag, true));
        type_text(&mut f, "b");
        assert_eq!(f.text(field), "a", "the hidden field lost the keyboard");
        assert_eq!(f.key(Key::Down), Event::Selected, "the arrows move the list of the page shown");
        assert_eq!(f.key(Key::Enter), Event::Clicked(Act::Ok), "controls on every page stay");
    }
}
