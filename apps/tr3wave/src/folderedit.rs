//! The Folder and Group Editor of the Media Library's folder tree: a list
//! of the groups and folders to add to, rename, take away, reorder (with
//! the buttons or by dragging) and move in and out of groups.

use crate::foldertree::{clean_name, normalize, Item};
use crate::model::Model;
use crate::panels::{button, Act};
use crate::widgets::{Event, Form, Rect, Widget, BUTTON, ROW_CARD, ROW_CHILD, ROW_FOLDER, ROW_GROUP, ROW_H};

const WIDTH: i32 = 720;
const LIST_ROWS: i32 = 10;
const SIDE_W: i32 = 120;

pub struct FolderEditor {
    pub(crate) form: Form<Act>,
    list: usize,
    name: usize,
    path: usize,
    /// The box that shows or hides the Bookmarks folder.
    bookmarks: usize,
    /// The box that shows or hides the History folder.
    history: usize,
    /// The box that shows or hides the folder of the playlists, and the note that says why it cannot be ticked.
    #[cfg_attr(not(test), allow(dead_code))] // read by the tests
    playlists: usize,
    #[cfg_attr(not(test), allow(dead_code))]
    playlists_note: usize,
    /// The box that shows or hides the PortableMusic folder, and the note that says why it cannot be ticked.
    #[cfg_attr(not(test), allow(dead_code))]
    portable: usize,
    #[cfg_attr(not(test), allow(dead_code))]
    portable_note: usize,
    /// The PortableMusic folder beside the program, and whether it has music in it.
    music_dir: Option<std::path::PathBuf>,
    music: bool,
    /// The Default Playlist Location when the editor opened: empty when there is none.
    playlist_dir: String,
    /// The groups and folders being edited; they replace the tree on OK.
    pub(crate) items: Vec<Item>,
    /// The row whose name and path the two fields hold.
    shown: Option<usize>,
    /// The row the mouse holds, to move it.
    held: Option<usize>,
}

/// The number of rows a group takes with the folders in it; a folder is one.
fn unit_len(items: &[Item], k: usize) -> usize {
    match items.get(k) {
        Some(Item::Group { .. }) => 1 + items[k + 1..].iter().take_while(|i| matches!(i, Item::Folder { child: true, .. })).count(),
        Some(_) => 1,
        None => 0,
    }
}

/// Whether row `k` is a folder in a group.
fn is_child(items: &[Item], k: usize) -> bool {
    matches!(items.get(k), Some(Item::Folder { child: true, .. }))
}

/// Moves the group or folder at `k` so that it lands by row `t` (a row of
/// the list as it is now) and returns where it is after. A folder dropped
/// below a group or one of its folders is in the group; a group goes
/// between whole groups.
pub fn move_to(items: &mut Vec<Item>, k: usize, t: usize) -> usize {
    let n = unit_len(items, k);
    if n == 0 || (t >= k && t < k + n) {
        return k;
    }
    let mut block: Vec<Item> = items.drain(k..k + n).collect();
    let mut pos = if t < k { t } else { t + 1 - n };
    if matches!(block[0], Item::Group { .. }) {
        if t < k {
            while pos > 0 && is_child(items, pos) {
                pos -= 1;
            }
        } else {
            while is_child(items, pos) {
                pos += 1;
            }
        }
    }
    if let Item::Folder { child, .. } = &mut block[0] {
        *child = pos > 0
            && match &items[pos - 1] {
                Item::Group { .. } => true,
                Item::Folder { child, .. } => *child,
            };
    }
    let at = pos.min(items.len());
    for (i, it) in block.into_iter().enumerate() {
        items.insert(at + i, it);
    }
    normalize(items);
    at
}

/// One step up: a folder passes the row above, a group the group or folder above it.
pub fn step_up(items: &mut Vec<Item>, k: usize) -> usize {
    if k == 0 {
        return k;
    }
    let mut to = k - 1;
    if matches!(items[k], Item::Group { .. }) {
        while to > 0 && is_child(items, to) {
            to -= 1;
        }
    }
    move_to(items, k, to)
}

/// One step down.
pub fn step_down(items: &mut Vec<Item>, k: usize) -> usize {
    let next = k + unit_len(items, k);
    if next >= items.len() {
        return k;
    }
    let to = if matches!(items[k], Item::Group { .. }) { next + unit_len(items, next) - 1 } else { next };
    move_to(items, k, to)
}

/// Puts the folder at `k` in the group above it, when there is one.
pub fn indent(items: &mut [Item], k: usize) {
    let ok = k > 0 && matches!(items[k - 1], Item::Group { .. }) || is_child(items, k.wrapping_sub(1));
    if let (true, Some(Item::Folder { child, .. })) = (ok, items.get_mut(k)) {
        *child = true;
    }
}

/// Takes the folder at `k` out of its group, to just after the group's folders.
pub fn outdent(items: &mut Vec<Item>, k: usize) -> usize {
    if !is_child(items, k) {
        return k;
    }
    let mut group = k;
    while is_child(items, group) {
        group -= 1;
    }
    let end = group + unit_len(items, group);
    let Item::Folder { path, name, .. } = items.remove(k) else { return k };
    let at = end - 1;
    items.insert(at, Item::Folder { path, name, child: false });
    normalize(items);
    at
}

/// Whether `item` is the folder of the playlists: a folder at `dir`.
fn is_playlist_folder(item: &Item, dir: &str) -> bool {
    let same = |a: &str, b: &str| {
        let norm = |s: &str| s.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase();
        norm(a) == norm(b)
    };
    matches!(item, Item::Folder { path, .. } if !crate::foldertree::is_virtual(path) && same(path, dir))
}

impl FolderEditor {
    pub fn new(model: &Model) -> FolderEditor {
        // The same look as Preferences: margins of 28, captions over cards, a row for each thing.
        let pad = 28;
        let cw = WIDTH - 2 * pad;
        let list_h = 4 + LIST_ROWS * ROW_H;
        let mut form = Form::new(WIDTH, 0);
        form.add(Rect::new(pad, 16, cw, 26), Widget::Heading { text: "Folders & Groups".into() });
        let note = "What the left column shows, and in what order.";
        form.add(Rect::new(pad, 44, cw, 20), Widget::Label { text: note.into(), dim: true });
        let top = 76;
        let list_w = cw - SIDE_W - 12;
        let list = form.add(Rect::new(pad, top, list_w, list_h), Widget::List { rows: vec![], selected: None, scroll: 0 });
        let side = |n: i32| Rect::new(WIDTH - pad - SIDE_W, top + n * 27, SIDE_W, BUTTON.1);
        for (n, (label, act)) in [
            ("Add folder", Act::FolderAdd),
            ("Add group", Act::GroupAdd),
            ("Remove", Act::FolderRemove),
            ("Move up", Act::FolderUp),
            ("Move down", Act::FolderDown),
            ("Into group", Act::FolderIn),
            ("Out of group", Act::FolderOut),
        ]
        .into_iter()
        .enumerate()
        {
            form.add(side(n as i32), Widget::Button { label: label.into(), action: act, default: false });
        }
        // The row picked: its name and path in a card.
        let y = top + list_h + 22;
        form.add(Rect::new(pad, y, cw, 20), Widget::Label { text: "PICKED ROW".into(), dim: true });
        let y = y + 26;
        form.add(Rect::new(pad, y, cw, 2 * ROW_CARD), Widget::Card { rows: 2 });
        let box_w = 340;
        let input = |form: &mut Form<Act>, row: i32, title: &str, desc: &str| {
            let ry = y + row * ROW_CARD;
            form.add(Rect::new(pad, ry, cw - box_w - 30, ROW_CARD), Widget::Caption { title: title.into(), desc: desc.into() });
            form.add(
                Rect::new(pad + cw - 18 - box_w, ry + (ROW_CARD - 28) / 2, box_w, 28),
                Widget::Input { text: String::new(), cursor: 0 },
            )
        };
        let name = input(&mut form, 0, "Name", "How it is written in the column");
        let path = input(&mut form, 1, "Path", "The folder on disk");
        // What the column may hold besides the folders.
        let y = y + 2 * ROW_CARD + 18;
        form.add(Rect::new(pad, y, cw, 20), Widget::Label { text: "ALSO IN THE COLUMN".into(), dim: true });
        let y = y + 26;
        form.add(Rect::new(pad, y, cw, 4 * ROW_CARD), Widget::Card { rows: 4 });
        let playlist_dir = model.settings().playlist_dir.trim().to_string();
        let have_dir = !playlist_dir.is_empty();
        let switch = |form: &mut Form<Act>, row: i32, label: &str, desc: &str, checked: bool, action: Act| {
            let row = Rect::new(pad, y + row * ROW_CARD, cw, ROW_CARD);
            form.add(row, Widget::Switch { label: label.into(), desc: desc.into(), checked, action, indent: false })
        };
        let shown = model.library.tree.items.iter().any(Item::is_bookmarks);
        let bookmarks = switch(&mut form, 0, "Bookmarks folder", "The tracks you have bookmarked", shown, Act::ShowBookmarks);
        let history_on = model.library.tree.items.iter().any(Item::is_history);
        let history = switch(&mut form, 1, "History folder", "What you played lately", history_on, Act::ShowHistory);
        let playlists_on = have_dir && model.library.tree.items.iter().any(|i| is_playlist_folder(i, &playlist_dir));
        let playlists =
            switch(&mut form, 2, "Playlist folder", "My Playlists: the folder of your saved playlists", playlists_on, Act::ShowPlaylists);
        form.set_disabled(playlists, !have_dir);
        let music_dir = model.portable_dir.clone();
        let music = music_dir.as_deref().is_some_and(tr3wave_core::portable::has_music);
        let portable_on = model.library.tree.items.iter().any(Item::is_portable);
        let portable = switch(
            &mut form,
            3,
            "Portable Music folder",
            "PortableMusic, beside tr3wave.exe: music that travels with the player",
            portable_on,
            Act::ShowPortable,
        );
        form.set_disabled(portable, !(music || portable_on));
        let y = y + 4 * ROW_CARD + 6;
        let playlists_note = form.add(
            Rect::new(pad, y, cw, 20),
            Widget::Label { text: "First set a Default Playlist Location under Preferences > Media Library.".into(), dim: true },
        );
        form.set_hidden(playlists_note, have_dir);
        let portable_note = form.add(
            Rect::new(pad, y + 22, cw, 20),
            Widget::Label {
                text: "Put music in the PortableMusic folder beside tr3wave.exe and restart to use the Portable Music folder.".into(),
                dim: true,
            },
        );
        form.set_hidden(portable_note, music || portable_on);
        let by = y + 58;
        button(&mut form, WIDTH - 3 * BUTTON.0 - 22, by, "Apply", Act::Apply, false);
        button(&mut form, WIDTH - 2 * BUTTON.0 - 16, by, "OK", Act::Ok, true);
        button(&mut form, WIDTH - BUTTON.0 - 10, by, "Cancel", Act::Close, false);
        form.h = by + BUTTON.1 + 14;
        let mut editor = FolderEditor {
            form,
            list,
            name,
            path,
            bookmarks,
            history,
            playlists,
            playlists_note,
            portable,
            portable_note,
            music_dir,
            music,
            playlist_dir,
            items: model.library.tree.items.clone(),
            shown: None,
            held: None,
        };
        let first = editor.items.iter().position(Item::is_folder).or(if editor.items.is_empty() { None } else { Some(0) });
        editor.refresh(first);
        editor.load(first);
        editor
    }

    /// What a row says.
    fn row_text(items: &[Item], k: usize) -> String {
        match &items[k] {
            Item::Group { name, .. } => format!("{ROW_GROUP}{name}"),
            Item::Folder { path, child, .. } => {
                let icon = if *child { ROW_CHILD } else { ROW_FOLDER };
                let place = if crate::foldertree::is_portable_music(path) {
                    "(Portable music folder)"
                } else if crate::foldertree::is_bookmarks(path) {
                    "(your bookmarks)"
                } else if crate::foldertree::is_history(path) {
                    "(what you played lately)"
                } else {
                    path
                };
                format!("{icon}{}   {place}", items[k].label())
            }
        }
    }

    /// Writes the list again, with row `select` picked.
    fn refresh(&mut self, select: Option<usize>) {
        let shown = self.items.iter().any(Item::is_bookmarks);
        self.form.set_checked(self.bookmarks, shown);
        self.form.set_checked(self.history, self.items.iter().any(Item::is_history));
        self.form.set_checked(self.portable, self.items.iter().any(Item::is_portable));
        let rows = (0..self.items.len()).map(|k| Self::row_text(&self.items, k)).collect();
        self.form.set_rows(self.list, rows, select);
    }

    /// Puts the name and path of row `k` in the two fields.
    fn load(&mut self, k: Option<usize>) {
        self.shown = k.filter(|&k| k < self.items.len());
        let (name, path) = match self.shown.map(|k| &self.items[k]) {
            Some(it @ Item::Group { .. }) => (it.label(), String::new()),
            Some(it @ Item::Folder { .. }) if it.is_bookmarks() => (it.label(), String::from("(the players bookmarks)")),
            Some(it @ Item::Folder { .. }) if it.is_history() => (it.label(), String::from("(the players history)")),
            Some(it @ Item::Folder { .. }) if it.is_portable() => (it.label(), String::from("(Portable music folder)")),
            Some(it @ Item::Folder { path, .. }) => (it.label(), path.clone()),
            None => (String::new(), String::new()),
        };
        self.form.set_text(self.name, &name);
        self.form.set_text(self.path, &path);
    }

    /// Takes what the fields say into the row they were showing.
    fn commit(&mut self) {
        let Some(k) = self.shown.filter(|&k| k < self.items.len()) else { return };
        let (name, path) = (clean_name(self.form.text(self.name)), self.form.text(self.path).trim().to_string());
        match &mut self.items[k] {
            Item::Group { name: old, .. } => {
                if !name.is_empty() {
                    *old = name;
                }
            }
            Item::Folder { path: old_path, name: old, .. } => {
                // Bookmarks and History have no path to change, nor has the PortableMusic folder.
                if !crate::foldertree::is_virtual(old_path) && !crate::foldertree::is_portable_music(old_path) {
                    *old_path = path;
                }
                let own = crate::foldertree::path_label(old_path);
                *old = if name == own { String::new() } else { name };
            }
        }
    }

    fn selected(&self) -> Option<usize> {
        self.form.selected(self.list)
    }

    /// Shows the list after a change that leaves `k` picked.
    fn picked(&mut self, k: usize) {
        self.refresh(Some(k));
        self.load(Some(k));
    }

    pub fn handle(&mut self, ev: Event<Act>, model: &mut Model) -> bool {
        match ev {
            Event::Selected => {
                self.commit();
                self.refresh_keep();
                let k = self.selected();
                self.load(k);
            }
            Event::Edited => {
                self.commit();
                self.refresh_keep();
            }
            Event::Toggled(Act::ShowBookmarks, on) => {
                self.commit();
                if on && !self.items.iter().any(Item::is_bookmarks) {
                    let at = self.items.len();
                    self.items.push(Item::Folder { path: crate::foldertree::BOOKMARKS.into(), name: "Bookmarks".into(), child: false });
                    self.picked(at);
                } else if !on {
                    self.items.retain(|i| !i.is_bookmarks());
                    normalize(&mut self.items);
                    let k = self.selected().unwrap_or(0).min(self.items.len().saturating_sub(1));
                    self.refresh((!self.items.is_empty()).then_some(k));
                    self.load((!self.items.is_empty()).then_some(k));
                }
            }
            Event::Toggled(Act::ShowHistory, on) => {
                self.commit();
                if on && !self.items.iter().any(Item::is_history) {
                    let at = self.items.len();
                    self.items.push(Item::Folder { path: crate::foldertree::HISTORY.into(), name: "History".into(), child: false });
                    self.picked(at);
                } else if !on {
                    self.items.retain(|i| !i.is_history());
                    normalize(&mut self.items);
                    let k = self.selected().unwrap_or(0).min(self.items.len().saturating_sub(1));
                    self.refresh((!self.items.is_empty()).then_some(k));
                    self.load((!self.items.is_empty()).then_some(k));
                }
            }
            Event::Toggled(Act::ShowPortable, on) => {
                self.commit();
                if let (true, Some(dir)) = (on && !self.items.iter().any(Item::is_portable), self.music_dir.clone()) {
                    let at = self.items.len();
                    self.items.push(Item::Folder { path: dir.to_string_lossy().into_owned(), name: String::new(), child: false });
                    self.picked(at);
                } else if !on {
                    self.items.retain(|i| !i.is_portable());
                    normalize(&mut self.items);
                    let k = self.selected().unwrap_or(0).min(self.items.len().saturating_sub(1));
                    self.refresh((!self.items.is_empty()).then_some(k));
                    self.load((!self.items.is_empty()).then_some(k));
                }
            }
            Event::Toggled(Act::ShowPlaylists, on) => {
                self.commit();
                let dir = self.playlist_dir.clone();
                if on && !dir.is_empty() && !self.items.iter().any(|i| is_playlist_folder(i, &dir)) {
                    let at = self.items.len();
                    self.items.push(Item::Folder { path: dir, name: "My Playlists".into(), child: false });
                    self.picked(at);
                } else if !on {
                    self.items.retain(|i| !is_playlist_folder(i, &dir));
                    normalize(&mut self.items);
                    let k = self.selected().unwrap_or(0).min(self.items.len().saturating_sub(1));
                    self.refresh((!self.items.is_empty()).then_some(k));
                    self.load((!self.items.is_empty()).then_some(k));
                }
            }
            Event::Clicked(Act::FolderAdd) => {
                self.commit();
                // Under the row picked: in its group when it is a group or in one.
                let (at, child) = match self.selected() {
                    Some(k) => (k + 1, matches!(self.items[k], Item::Group { .. }) || is_child(&self.items, k)),
                    None => (self.items.len(), false),
                };
                self.items.insert(at, Item::Folder { path: String::new(), name: "New folder".into(), child });
                normalize(&mut self.items);
                self.picked(at);
            }
            Event::Clicked(Act::GroupAdd) => {
                self.commit();
                let at = self.selected().map_or(self.items.len(), |k| k + unit_len(&self.items, k));
                self.items.insert(at, Item::Group { name: "New group".into(), open: true });
                normalize(&mut self.items);
                self.picked(at);
            }
            Event::Clicked(Act::FolderRemove) => {
                self.commit();
                if let Some(k) = self.selected() {
                    self.items.remove(k);
                    normalize(&mut self.items);
                    let next = k.min(self.items.len().saturating_sub(1));
                    self.refresh((!self.items.is_empty()).then_some(next));
                    self.load((!self.items.is_empty()).then_some(next));
                }
            }
            Event::Clicked(Act::FolderUp) => self.change(step_up),
            Event::Clicked(Act::FolderDown) => self.change(step_down),
            Event::Clicked(Act::FolderIn) => {
                self.change(|items, k| {
                    indent(items, k);
                    k
                });
            }
            Event::Clicked(Act::FolderOut) => self.change(outdent),
            Event::Clicked(Act::Apply) => {
                // The tree takes the edits; the editor stays open to go on.
                self.commit();
                let items: Vec<Item> =
                    self.items.iter().filter(|i| !matches!(i, Item::Folder { path, .. } if path.is_empty())).cloned().collect();
                self.keep_hidden_choice(&items, model);
                model.library_set_tree(items);
            }
            Event::Clicked(Act::Ok) => {
                self.commit();
                let items: Vec<Item> = std::mem::take(&mut self.items)
                    .into_iter()
                    .filter(|i| !matches!(i, Item::Folder { path, .. } if path.is_empty()))
                    .collect();
                self.keep_hidden_choice(&items, model);
                model.library_set_tree(items);
                return false;
            }
            Event::Clicked(_) | Event::Cancel => return false,
            _ => {}
        }
        true
    }

    /// Remembers that the PortableMusic folder was taken out of the list (or put back) while there is
    /// music in it, so that it does not come back by itself at the next start.
    fn keep_hidden_choice(&self, items: &[Item], model: &mut Model) {
        if self.music {
            model.settings_mut().portable_music_hidden = !items.iter().any(Item::is_portable);
        }
    }

    /// Writes the rows again, keeping the pick.
    fn refresh_keep(&mut self) {
        let k = self.selected();
        self.refresh(k);
    }

    /// Changes the list with `f(items, picked row) -> the row it is at after`.
    fn change(&mut self, f: impl FnOnce(&mut Vec<Item>, usize) -> usize) {
        self.commit();
        if let Some(k) = self.selected() {
            let to = f(&mut self.items, k);
            self.picked(to);
        }
    }

    // --- dragging ---------------------------------------------------------------

    /// The mouse went down at `(x, y)`: a row of the list is held.
    pub fn mouse_press(&mut self, x: i32, y: i32) {
        self.held = self.form.list_row_at(self.list, x, y);
    }

    /// The mouse moved with the button down: the row held follows it.
    pub fn mouse_drag(&mut self, _x: i32, y: i32) -> bool {
        let Some(k) = self.held else { return false };
        let Some(t) = self.form.list_row_near(self.list, y) else { return false };
        if t == k {
            return false;
        }
        let to = move_to(&mut self.items, k, t);
        self.held = Some(to);
        self.shown = Some(to);
        self.refresh(Some(to));
        true
    }

    pub fn mouse_release(&mut self) {
        self.held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, child: bool) -> Item {
        Item::Folder { path: format!("/m/{name}"), name: String::new(), child }
    }

    fn group(name: &str) -> Item {
        Item::Group { name: name.into(), open: true }
    }

    fn describe(items: &[Item]) -> String {
        items
            .iter()
            .map(|i| match i {
                Item::Group { name, .. } => format!("[{name}]"),
                Item::Folder { path, child, .. } => format!("{}{}", if *child { ">" } else { "" }, path.trim_start_matches("/m/")),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn sample() -> Vec<Item> {
        vec![folder("a", false), group("G"), folder("b", true), folder("c", true), folder("d", false)]
    }

    #[test]
    fn a_folder_dropped_below_a_group_or_its_folders_is_in_it() {
        let mut v = sample();
        assert_eq!(move_to(&mut v, 0, 1), 1, "a goes below the group header: first in G");
        assert_eq!(describe(&v), "[G] >a >b >c d");
        let mut v = sample();
        move_to(&mut v, 4, 2);
        assert_eq!(describe(&v), "a [G] >d >b >c", "d dropped on b: in G, before it");
        let mut v = sample();
        move_to(&mut v, 2, 0);
        assert_eq!(describe(&v), "b a [G] >c d", "b dropped on top: out of the group");
    }

    #[test]
    fn a_group_moves_with_its_folders_and_goes_between_whole_groups() {
        let mut v = sample();
        move_to(&mut v, 1, 4);
        assert_eq!(describe(&v), "a d [G] >b >c");
        let mut v = vec![group("A"), folder("x", true), group("B"), folder("y", true), folder("z", true)];
        let at = move_to(&mut v, 2, 1);
        assert_eq!(describe(&v), "[B] >y >z [A] >x", "B above the folder of A goes above A");
        assert_eq!(at, 0);
    }

    #[test]
    fn the_buttons_step_a_row_and_move_it_in_and_out_of_a_group() {
        let mut v = sample();
        assert_eq!(step_down(&mut v, 0), 1);
        assert_eq!(describe(&v), "[G] >a >b >c d", "a steps below the group header: into G");
        assert_eq!(outdent(&mut v, 1), 3);
        assert_eq!(describe(&v), "[G] >b >c a d", "out of G, after its other folders");
        indent(&mut v, 3);
        assert_eq!(describe(&v), "[G] >b >c >a d");
        indent(&mut v, 4);
        assert_eq!(describe(&v), "[G] >b >c >a >d", "d under a folder of G goes in too");
        assert_eq!(step_up(&mut v, 4), 3);
        let mut v = sample();
        assert_eq!(step_down(&mut v, 1), 2, "G with its folders passes d");
        assert_eq!(describe(&v), "a d [G] >b >c");
        assert_eq!(step_up(&mut v, 2), 1);
        assert_eq!(describe(&v), "a [G] >b >c d");
    }

    #[test]
    fn only_a_folder_under_a_group_can_be_in_it() {
        let mut v = vec![folder("a", true), folder("b", false), folder("c", true)];
        normalize(&mut v);
        assert_eq!(describe(&v), "a b c");
        indent(&mut v, 1);
        assert_eq!(describe(&v), "a b c", "nothing above to go into");
    }

    #[test]
    fn the_editor_edits_a_copy_that_replaces_the_tree_on_ok() {
        use crate::panels::{Panel, PanelKind};
        let mut m = Model::for_tests();
        m.library.tree.set_items(sample());
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        // The first folder is picked, with its name and path in the fields.
        assert_eq!(e.shown, Some(0));
        assert_eq!(e.form.text(e.path), "/m/a");
        e.form.set_text(e.name, "Alpha");
        assert!(e.handle(Event::Edited, &mut m));
        assert_eq!(e.items[0].label(), "Alpha");
        assert_eq!(m.library.tree.items[0].label(), "a", "not yet");
        assert!(e.handle(Event::Clicked(Act::GroupAdd), &mut m));
        assert_eq!(e.items.len(), 6);
        assert!(!e.handle(Event::Clicked(Act::Ok), &mut m), "OK closes");
        assert_eq!(m.library.tree.items[0].label(), "Alpha");
        assert_eq!(m.library.tree.items.len(), 6);
        assert_eq!(m.config.folder_tree().map(|l| l.len()), Some(6), "kept in the ini file");
    }

    #[test]
    fn the_show_bookmarks_box_puts_the_bookmarks_folder_in_the_list_or_takes_it_out() {
        use crate::panels::{Panel, PanelKind};
        let mut m = Model::for_tests();
        m.library.tree.set_items(sample());
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        let n = e.items.len();
        assert!(!e.items.iter().any(Item::is_bookmarks), "not there at first");
        assert!(e.handle(Event::Toggled(Act::ShowBookmarks, true), &mut m));
        assert_eq!(e.items.len(), n + 1);
        assert!(e.items.last().is_some_and(Item::is_bookmarks), "at the end, like any folder, to be moved as the others");
        assert_eq!(e.items.last().map(Item::label), Some("Bookmarks".to_string()));
        // Moved up like a folder.
        let at = e.items.len() - 1;
        e.items.swap(at - 1, at);
        // OK: the library's left list has it.
        assert!(!e.handle(Event::Clicked(Act::Ok), &mut m));
        assert!(m.library.tree.items.iter().any(Item::is_bookmarks));
        assert_eq!(m.config.folder_tree().map(|l| l.iter().any(|x| x.ends_with("|tr3wave:bookmarks"))), Some(true), "kept in the ini file");
        // Open again: the box is ticked; take it away and OK.
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        assert!(matches!(e.form.widget(e.bookmarks), Widget::Switch { checked: true, .. }));
        assert!(e.handle(Event::Toggled(Act::ShowBookmarks, false), &mut m));
        assert!(!e.items.iter().any(Item::is_bookmarks));
        assert!(!e.handle(Event::Clicked(Act::Ok), &mut m));
        assert!(!m.library.tree.items.iter().any(Item::is_bookmarks), "hidden again");
    }

    #[test]
    fn the_show_history_box_puts_the_history_folder_in_the_list_and_it_lists_the_plays() {
        use crate::panels::{Panel, PanelKind};
        let mut m = Model::for_tests();
        m.library.tree.set_items(sample());
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        assert!(e.handle(Event::Toggled(Act::ShowHistory, true), &mut m));
        assert!(e.items.last().is_some_and(Item::is_history));
        assert!(!e.handle(Event::Clicked(Act::Ok), &mut m));
        assert!(m.library.tree.items.iter().any(Item::is_history));
        assert_eq!(m.config.folder_tree().map(|l| l.iter().any(|x| x.ends_with("|tr3wave:history"))), Some(true));
        m.library.tree.set_history(vec![("/m/b.mp3".into(), "B".into()), ("/m/a.mp3".into(), "A".into())]);
        let last = m.library.tree.items.len() - 1;
        m.library.tree.set_items(vec![m.library.tree.items[last].clone()]);
        m.library.tree.set_history(vec![("/m/b.mp3".into(), "B".into()), ("/m/a.mp3".into(), "A".into())]);
        assert_eq!(m.library.tree.jump_rows().len(), 2, "the plays are in the folder");
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        assert!(matches!(e.form.widget(e.history), Widget::Switch { checked: true, .. }));
        assert!(e.handle(Event::Toggled(Act::ShowHistory, false), &mut m));
        assert!(!e.items.iter().any(Item::is_history));
    }

    #[test]
    fn the_playlist_folder_box_waits_for_a_default_playlist_location_and_then_adds_my_playlists() {
        use crate::panels::{Panel, PanelKind};
        let mut m = Model::for_tests();
        m.library.tree.set_items(sample());
        m.settings_mut().playlist_dir = String::new();
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        assert!(e.form.is_disabled(e.playlists), "greyed out with no location");
        assert!(e.form.is_shown(e.playlists_note), "and the note says why");
        let r = e.form.rect(e.playlists);
        assert_eq!(e.form.mouse_down(r.x + 4, r.y + 8, false), Event::None, "a press does nothing");
        assert!(!e.items.iter().any(|i| is_playlist_folder(i, "D:/Playlists")));

        let dir = std::env::temp_dir().join(format!("tr3wave-playlists-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        m.settings_mut().playlist_dir = dir.to_string_lossy().into_owned();
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        assert!(!e.form.is_disabled(e.playlists) && !e.form.is_shown(e.playlists_note), "ready, and the note is gone");
        let r = e.form.rect(e.playlists);
        let ev = e.form.mouse_down(r.x + 4, r.y + 8, false);
        assert_eq!(ev, Event::Toggled(Act::ShowPlaylists, true));
        assert!(e.handle(ev, &mut m));
        let mine = e.items.last().cloned();
        assert!(matches!(&mine, Some(Item::Folder { name, .. }) if name == "My Playlists"), "{mine:?}");
        assert!(!e.handle(Event::Clicked(Act::Ok), &mut m));
        assert!(m.library.tree.items.iter().any(|i| i.label() == "My Playlists"), "it is in the left column");
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        assert!(matches!(e.form.widget(e.playlists), Widget::Switch { checked: true, .. }), "ticked when it is there");
        assert!(e.handle(Event::Toggled(Act::ShowPlaylists, false), &mut m));
        assert!(!e.items.iter().any(|i| i.label() == "My Playlists"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn apply_gives_the_tree_the_edits_and_keeps_the_editor_open() {
        use crate::panels::{Panel, PanelKind};
        let mut m = Model::for_tests();
        m.library.tree.set_items(sample());
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        e.form.set_text(e.name, "Alpha");
        assert!(e.handle(Event::Edited, &mut m));
        assert!(e.handle(Event::Clicked(Act::Apply), &mut m), "still open");
        assert_eq!(m.library.tree.items[0].label(), "Alpha");
        assert_eq!(e.items.len(), 5, "the editor still has its rows");
    }

    #[test]
    fn cancel_forgets_the_edits_and_a_folder_without_a_path_is_dropped() {
        use crate::panels::{Panel, PanelKind};
        let mut m = Model::for_tests();
        m.library.tree.set_items(sample());
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        e.handle(Event::Clicked(Act::FolderRemove), &mut m);
        assert!(!e.handle(Event::Cancel, &mut m));
        assert_eq!(m.library.tree.items.len(), 5);
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        e.handle(Event::Clicked(Act::FolderAdd), &mut m);
        assert_eq!(e.items.len(), 6);
        assert!(!e.handle(Event::Clicked(Act::Ok), &mut m));
        assert_eq!(m.library.tree.items.len(), 5, "the new folder has no path yet");
    }

    #[test]
    fn dragging_a_row_moves_it_to_the_row_under_the_mouse() {
        use crate::panels::{Panel, PanelKind};
        let mut m = Model::for_tests();
        m.library.tree.set_items(sample());
        let mut p = Panel::open(PanelKind::FolderEditor, &m);
        let Panel::Folders(e) = &mut p else { panic!() };
        let r = e.form.rect(e.list);
        let y_of = |row: i32| r.y + 2 + row * ROW_H + ROW_H / 2;
        e.mouse_press(r.x + 5, y_of(4));
        assert_eq!(e.held, Some(4));
        assert!(e.mouse_drag(r.x + 5, y_of(2)));
        assert_eq!(describe(&e.items), "a [G] >d >b >c", "d is in the group where it was dropped");
        assert!(!e.mouse_drag(r.x + 5, y_of(2)), "no move, no redraw");
        e.mouse_release();
        assert!(!e.mouse_drag(r.x + 5, y_of(0)), "let go: nothing is held");
    }

    #[test]
    fn the_portable_music_box_is_grey_until_there_is_music_and_taking_the_folder_out_only_hides_it() {
        use crate::panels::{Panel, PanelKind};
        let base = std::env::temp_dir().join(format!("tr3wave-portable-edit-{}", std::process::id()));
        let dir = base.join("PortableMusic");
        std::fs::create_dir_all(&dir).unwrap();
        tr3wave_core::portable::set_music_dir_for_tests(Some(dir.clone()));
        let mut m = Model::for_tests();
        m.portable_dir = Some(dir.clone());
        let editor = |m: &Model| match Panel::open(PanelKind::FolderEditor, m) {
            Panel::Folders(e) => e,
            _ => unreachable!(),
        };
        // No music: the box is grey and says why.
        let e = editor(&m);
        assert!(e.form.is_disabled(e.portable), "grey without music");
        assert!(e.form.is_shown(e.portable_note), "with the reason");
        // Music in it: the box can be ticked, and the folder joins the list, last.
        std::fs::write(dir.join("a.mp3"), b"x").unwrap();
        let mut e = editor(&m);
        assert!(!e.form.is_disabled(e.portable) && !e.form.is_shown(e.portable_note));
        assert!(e.handle(Event::Toggled(Act::ShowPortable, true), &mut m));
        assert_eq!(e.items.last().map(Item::is_portable), Some(true));
        assert_eq!(FolderEditor::row_text(&e.items, e.items.len() - 1), format!("{ROW_FOLDER}PortableMusic   (Portable music folder)"));
        // OK keeps it, and a rename too; the path stays where the program is.
        e.form.set_text(e.name, "On the stick");
        assert!(!e.handle(Event::Clicked(Act::Ok), &mut m));
        assert_eq!(m.library.tree.items.last().map(Item::label), Some("On the stick".to_string()));
        assert!(!m.settings().portable_music_hidden);
        // Taking it out hides it, and the choice is kept so it does not come back by itself.
        let mut e = editor(&m);
        assert!(e.handle(Event::Toggled(Act::ShowPortable, false), &mut m));
        assert!(!e.handle(Event::Clicked(Act::Ok), &mut m));
        assert!(!m.library.tree.items.iter().any(Item::is_portable));
        assert!(m.settings().portable_music_hidden);
        assert!(dir.join("a.mp3").is_file(), "nothing is taken off the disk");
        tr3wave_core::portable::set_music_dir_for_tests(None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
