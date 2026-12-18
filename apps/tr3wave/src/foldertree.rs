//! The media library as a folder tree: the other kind of Media Library,
//! chosen in Preferences. It reads no tags, only names. The left list holds
//! the folders the user added, the right one shows what is in the folder
//! picked there, as Windows Explorer does: folders first, then the audio
//! files, named as their files are without the extension. A double click on
//! a folder goes into it, `..` goes back up, and the headers sort by name or
//! by date. A double click on a file plays it or adds it to the playlist,
//! as in the other library.
//!
//! The window is the library's: its parts, buttons and drawing helpers come
//! from `library.rs`, and `LibraryPane` hands every call to this when the
//! folder tree is on.

use crate::library::{lay, rect, Carry, List, Parts, Place, Reaction, Width, CARRY_SLACK};
use crate::widgets::Key;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tr3wave_core::text::natural_cmp;
use tr3wave_core::Command;
use tr3wave_draw::Rect;

#[path = "foldertree_shell.rs"]
mod shell;

/// A sweep over rows: the row (or the empty space after the last, `len`) it
/// began at, and what was picked before it.
#[derive(Debug, Default)]
struct Band {
    anchor: usize,
    base: Vec<bool>,
}

/// What the right list is ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Date,
}

/// A row of the right list.
#[derive(Debug, Clone)]
pub struct Entry {
    /// What the row says: the name of the folder, or of the file without its extension.
    pub name: String,
    /// The file's whole name, with its extension.
    pub file: String,
    pub path: String,
    pub dir: bool,
    /// The row `..`, which goes up to the folder above.
    pub up: bool,
    pub modified: Option<SystemTime>,
}

/// The path of the Bookmarks folder in the left list: no real folder, the
/// player's bookmarks, which are listed in the right list when it is picked.
pub const BOOKMARKS: &str = "tr3wave:bookmarks";

/// Whether `path` is the Bookmarks folder.
pub fn is_bookmarks(path: &str) -> bool {
    path == BOOKMARKS
}

/// The path of the History folder in the left list: no real folder either,
/// the tracks played lately, the newest first.
pub const HISTORY: &str = "tr3wave:history";

/// Whether `path` is the History folder.
pub fn is_history(path: &str) -> bool {
    path == HISTORY
}

/// How the PortableMusic folder (beside the program) is kept in the ini file: the place it is at
/// changes with the folder of the program, so it is not kept as a path.
pub const PORTABLE: &str = "tr3wave:portable";

/// Whether `path` is the PortableMusic folder beside the program.
pub fn is_portable_music(path: &str) -> bool {
    let norm = |s: &str| s.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    path == PORTABLE || tr3wave_core::portable::music_dir().is_some_and(|d| norm(path) == norm(&d.to_string_lossy()))
}

/// Whether `path` is a folder that is not on disk: Bookmarks or History.
pub fn is_virtual(path: &str) -> bool {
    is_bookmarks(path) || is_history(path)
}

/// A line of the left list: a group, or a folder that may be in a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A heading that folds the folders under it in and out.
    Group { name: String, open: bool },
    /// A folder. `name` is what the list says, or empty for the folder's own
    /// name; `child`: it is in the group above it.
    Folder { path: String, name: String, child: bool },
}

impl Item {
    pub fn is_folder(&self) -> bool {
        matches!(self, Item::Folder { .. })
    }

    /// What the list says.
    pub fn label(&self) -> String {
        match self {
            Item::Group { name, .. } => name.clone(),
            Item::Folder { name, .. } if !name.is_empty() => name.clone(),
            Item::Folder { path, .. } => label(path),
        }
    }

    /// Whether this is the Bookmarks folder.
    pub fn is_bookmarks(&self) -> bool {
        matches!(self, Item::Folder { path, .. } if is_bookmarks(path))
    }

    /// Whether this is the History folder.
    pub fn is_history(&self) -> bool {
        matches!(self, Item::Folder { path, .. } if is_history(path))
    }

    /// Whether this is the PortableMusic folder beside the program.
    pub fn is_portable(&self) -> bool {
        matches!(self, Item::Folder { path, .. } if is_portable_music(path))
    }

    /// The line it is kept as in the ini file: `group|1|Name` (1: unfolded)
    /// or `folder|1|Name|path` (1: in a group).
    pub fn line(&self) -> String {
        match self {
            Item::Group { name, open } => format!("group|{}|{name}", u8::from(*open)),
            Item::Folder { path, name, child } => {
                let kept = if is_portable_music(path) { PORTABLE } else { path.as_str() };
                format!("folder|{}|{name}|{kept}", u8::from(*child))
            }
        }
    }

    pub fn parse(line: &str) -> Option<Item> {
        let (kind, rest) = line.trim().split_once('|')?;
        match kind {
            "group" => {
                let (open, name) = rest.split_once('|')?;
                Some(Item::Group { name: name.trim().to_string(), open: open != "0" })
            }
            "folder" => {
                let mut parts = rest.splitn(3, '|');
                let (child, name, path) = (parts.next()?, parts.next()?, parts.next()?);
                // The PortableMusic folder is where the program is now.
                let path = match tr3wave_core::portable::music_dir() {
                    Some(d) if path.trim() == PORTABLE => d.to_string_lossy().into_owned(),
                    _ => path.trim().to_string(),
                };
                (!path.is_empty()).then(|| Item::Folder { path, name: name.trim().to_string(), child: child != "0" })
            }
            _ => None,
        }
    }
}

/// A name as the ini file can keep it: one line, no bars.
pub fn clean_name(name: &str) -> String {
    name.replace(['|', '\n', '\r'], " ").trim().to_string()
}

/// Makes the list hold together: a folder is in a group only when a group
/// (or a folder of it) is just above.
pub fn normalize(items: &mut [Item]) {
    let mut inside = false;
    for it in items {
        match it {
            Item::Group { .. } => inside = true,
            Item::Folder { child, .. } => {
                *child = *child && inside;
                inside = *child;
            }
        }
    }
}

/// A row of the left list: a group or folder that was added, or a folder
/// inside one that is opened out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftRow {
    /// A group or folder of `items`, by its place there.
    Item(usize),
    /// A folder `depth` levels inside the added folder `root`.
    Sub { path: String, root: usize, depth: usize },
}

/// How far a level of folders inside one another is indented, in dialog pixels.
const SUB_INDENT: i32 = 14;
/// How far in a folder that is in a group sits.
const GROUP_INDENT: i32 = 16;

/// The folders directly inside `path`, by name: no hidden ones and none of
/// the system's own on a drive.
fn subdirs(path: &str) -> Vec<String> {
    let mut names: Vec<(String, String)> = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| m.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let hidden = name.starts_with('.') || name.starts_with('$') || name == "System Volume Information";
            (!hidden).then(|| (name, e.path().to_string_lossy().into_owned()))
        })
        .collect();
    names.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    names.into_iter().map(|(_, p)| p).collect()
}

#[derive(Debug, Default)]
pub struct FolderTree {
    /// The groups and folders of the left list.
    pub items: Vec<Item>,
    /// The picked folder, by its place in `items`.
    root: Option<usize>,
    /// The player's bookmarks, as the right list shows them when the Bookmarks
    /// folder is picked: where each is, and how it is written.
    bookmarks: Vec<(String, String)>,
    /// The tracks played lately, newest first, as the History folder shows them.
    history: Vec<(String, String)>,
    /// The row of the left list last clicked (a group too), by its place in
    /// `items`: while that list has the focus, Play and Enqueue take all it holds.
    left: Option<usize>,
    /// A folder opened out under `left` that was clicked, rather than `left` itself.
    left_sub: Option<String>,
    /// The folders opened out in the left list, by path, and what is in each
    /// of them once it has been read.
    open_dirs: HashSet<String>,
    kids: HashMap<String, Vec<String>>,
    /// The folder the right list shows: the root or one inside it.
    dir: Option<PathBuf>,
    entries: Vec<Entry>,
    sort: Option<(SortBy, bool)>,
    selected: Vec<bool>,
    cursor: usize,
    anchor: usize,
    /// The playlist file (a row of the right list) that playlist rows carried by the mouse are over.
    drop_row: Option<usize>,
    /// The carried rows are over a row that cannot be added to (a track, a folder, a PLS file).
    drop_refused: bool,
    /// First visible row of the roots and of the entries.
    scroll: [usize; 2],
    focus: Option<List>,
    dragging: Option<(List, i32)>,
    carry: Option<Carry>,
    /// The row pressed was not picked before.
    fresh: bool,
    /// The rows being swept over with the mouse.
    band: Option<Band>,
    /// The folders gone through, to go back to and forward to again: the
    /// folder added and the folder in it, as they were on screen.
    nav_back: Vec<(String, PathBuf)>,
    nav_fwd: Vec<(String, PathBuf)>,
    /// Only the rows that have this in their name are shown (any case), and
    /// whether keys are going into it now.
    pub filter: String,
    pub filtering: bool,
    /// What the search bar (J) under the left list has typed: only the folders with all its words are shown.
    left_filter: String,
    /// The folder on screen could not be read.
    unreadable: bool,
    /// Names are written without their extension.
    pub hide_ext: bool,
}

/// Whether `path` is a file tr3wave plays.
fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| tr3wave_core::audio_extensions().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Whether the row is a playlist file.
fn is_list(e: &Entry) -> bool {
    !e.dir && tr3wave_core::plformats::is_playlist(&e.file)
}

/// Whether tracks can be added to this row: an M3U or M3U8 file.
fn is_appendable(e: &Entry) -> bool {
    !e.dir
        && !e.up
        && matches!(
            tr3wave_core::plformats::PlaylistFormat::from_path(Path::new(&e.file)),
            Some(tr3wave_core::plformats::PlaylistFormat::M3u | tr3wave_core::plformats::PlaylistFormat::M3u8)
        )
}

/// The name of the last part of `path`.
pub fn path_label(path: &str) -> String {
    label(path)
}

/// The name of the last part of `path`.
fn label(path: &str) -> String {
    if is_bookmarks(path) {
        return "Bookmarks".into();
    }
    if is_history(path) {
        return "History".into();
    }
    Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// The day a file was changed, `2026-11-18`, in local time (no time of day).
pub(crate) fn date_text(at: SystemTime) -> String {
    jiff::Timestamp::try_from(at).map(|t| t.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d").to_string()).unwrap_or_default()
}

fn slot(list: List) -> usize {
    usize::from(list == List::Tracks)
}

impl FolderTree {
    /// The folders kept in `file`, one to a line: how they were kept before
    /// the groups, and still read when the ini file has no tree yet.
    pub fn load(file: &Path) -> FolderTree {
        let text = tr3wave_core::portable::read_text(file).unwrap_or_default();
        let lines: Vec<String> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| format!("folder|0||{l}")).collect();
        FolderTree::from_lines(&lines)
    }

    /// The tree kept as `lines` (see [`Item::line`]).
    pub fn from_lines(lines: &[String]) -> FolderTree {
        let mut tree = FolderTree { items: lines.iter().filter_map(|l| Item::parse(l)).collect(), ..FolderTree::default() };
        normalize(&mut tree.items);
        tree.pick_first();
        tree
    }

    /// Puts the PortableMusic folder `dir` last in the list when there is music in it, it is not
    /// there already and it was not taken out on purpose (`hidden`).
    pub fn add_portable_music(&mut self, dir: &Path, hidden: bool) {
        if hidden || self.items.iter().any(Item::is_portable) || !tr3wave_core::portable::has_music(dir) {
            return;
        }
        self.items.push(Item::Folder { path: dir.to_string_lossy().into_owned(), name: String::new(), child: false });
        normalize(&mut self.items);
    }

    pub fn lines(&self) -> Vec<String> {
        self.items.iter().map(Item::line).collect()
    }

    fn pick_first(&mut self) {
        match self.items.iter().position(Item::is_folder) {
            Some(i) => self.pick_root(i),
            None => {
                (self.root, self.dir) = (None, None);
                self.reload();
            }
        }
    }

    /// The bookmarks of the player; the right list shows them while the
    /// Bookmarks folder is on screen.
    pub fn set_bookmarks(&mut self, list: Vec<(String, String)>) {
        let showing = self.showing_bookmarks();
        self.bookmarks = list;
        if showing {
            self.reload();
        }
    }

    /// Whether the file at `path` is one of the player's bookmarks: the list shows it with a heart.
    pub fn is_bookmark(&self, path: &str) -> bool {
        self.bookmarks.iter().any(|b| b.0 == path)
    }

    /// The tracks played lately (newest first); the right list shows them
    /// while the History folder is on screen.
    pub fn set_history(&mut self, list: Vec<(String, String)>) {
        let showing = self.showing_history();
        self.history = list;
        if showing {
            self.reload();
        }
    }

    pub fn showing_bookmarks(&self) -> bool {
        self.dir.as_deref().and_then(Path::to_str).is_some_and(is_bookmarks)
    }

    fn showing_history(&self) -> bool {
        self.dir.as_deref().and_then(Path::to_str).is_some_and(is_history)
    }

    /// What the window is like, to come back to it: the folder picked, the
    /// folder inside it on screen, the order, where the lists are scrolled
    /// and the rows picked.
    pub fn state(&self) -> Vec<(&'static str, String)> {
        let dir = self.dir.as_ref().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        let sort = match self.sort {
            None => String::new(),
            Some((by, reverse)) => {
                format!("{}:{}", if by == SortBy::Date { "date" } else { "name" }, if reverse { "reverse" } else { "forward" })
            }
        };
        let picked: Vec<&str> =
            self.entries.iter().zip(&self.selected).filter(|(_, &on)| on).map(|(e, _)| e.path.as_str()).take(50).collect();
        vec![
            ("ft_root", self.folder().unwrap_or_default().to_string()),
            ("ft_dir", dir),
            ("ft_sort", sort),
            ("ft_scroll", format!("{},{}", self.scroll[0], self.scroll[1])),
            ("ft_picked", picked.join("|")),
            ("ft_cursor", self.cursor.to_string()),
            ("ft_open", {
                let mut open: Vec<&str> = self.open_dirs.iter().map(String::as_str).collect();
                open.sort_unstable();
                open.join("|")
            }),
        ]
    }

    /// Goes back to what `state` wrote, as far as it is still there.
    pub fn restore(&mut self, get: &dyn Fn(&str) -> Option<String>) {
        if let Some(s) = get("ft_sort") {
            self.sort = match s.split_once(':') {
                Some(("name", o)) => Some((SortBy::Name, o == "reverse")),
                Some(("date", o)) => Some((SortBy::Date, o == "reverse")),
                _ => None,
            };
        }
        for path in get("ft_open").unwrap_or_default().split('|').filter(|p| !p.is_empty()) {
            if Path::new(path).is_dir() {
                self.kids.insert(path.to_string(), subdirs(path));
                self.open_dirs.insert(path.to_string());
            }
        }
        let root = get("ft_root").filter(|r| !r.is_empty());
        let found = root.as_ref().and_then(|r| self.items.iter().position(|i| matches!(i, Item::Folder { path, .. } if path == r)));
        if let Some(i) = found {
            self.pick_root(i);
            let inside = get("ft_dir").filter(|d| !d.is_empty()).filter(|d| {
                let root = root.as_deref().unwrap_or_default();
                is_virtual(root) && d == root || !is_virtual(root) && Path::new(d).starts_with(root) && Path::new(d).is_dir()
            });
            if let Some(dir) = inside {
                self.dir = Some(PathBuf::from(dir));
                self.reload();
            }
        } else {
            self.reload();
        }
        let picked = get("ft_picked").unwrap_or_default();
        for want in picked.split('|').filter(|p| !p.is_empty()) {
            if let Some(n) = self.entries.iter().position(|e| e.path == want && !e.up) {
                self.selected[n] = true;
            }
        }
        let last = self.entries.len().saturating_sub(1);
        let cursor = get("ft_cursor").and_then(|c| c.parse::<usize>().ok()).unwrap_or(0).min(last);
        (self.cursor, self.anchor) = (cursor, cursor);
        if let Some((a, b)) = get("ft_scroll").and_then(|s| s.split_once(',').map(|(a, b)| (a.to_string(), b.to_string()))) {
            self.scroll = [a.parse().unwrap_or(0), b.parse().unwrap_or(0)];
        }
    }

    /// Whether any folder is added.
    pub fn has_folders(&self) -> bool {
        self.items.iter().any(Item::is_folder)
    }

    /// The paths of the folders, in order.
    #[cfg(test)]
    pub fn folders(&self) -> Vec<&str> {
        self.items
            .iter()
            .filter_map(|i| match i {
                Item::Folder { path, .. } => Some(path.as_str()),
                Item::Group { .. } => None,
            })
            .collect()
    }

    /// Adds `folder` to the left list and shows it. False when it is there already.
    pub fn add_root(&mut self, folder: &str) -> bool {
        if let Some(i) = self.items.iter().position(|i| matches!(i, Item::Folder { path, .. } if path == folder)) {
            self.pick_root(i);
            return false;
        }
        self.items.push(Item::Folder { path: folder.to_string(), name: String::new(), child: false });
        self.pick_root(self.items.len() - 1);
        true
    }

    /// Takes the picked folder out of the left list; its files stay.
    pub fn remove_root(&mut self) {
        let Some(i) = self.root else { return };
        self.set_left(None);
        self.items.remove(i);
        normalize(&mut self.items);
        self.scroll = [0, 0];
        let next = (i..self.items.len()).chain((0..i.min(self.items.len())).rev()).find(|&n| self.items[n].is_folder());
        match next {
            Some(n) => self.pick_root(n),
            None => self.pick_first(),
        }
    }

    /// Puts `items` in the place of the list, keeping the folder on screen
    /// when it is still there.
    pub fn set_items(&mut self, mut items: Vec<Item>) {
        normalize(&mut items);
        let on = self.folder().map(String::from);
        self.set_left(None);
        self.items = items;
        let found = on.and_then(|p| self.items.iter().position(|i| matches!(i, Item::Folder { path, .. } if *path == p)));
        match found {
            Some(i) => {
                self.root = Some(i);
                self.reload();
            }
            None => self.pick_first(),
        }
    }

    /// Sets the row last clicked in the left list.
    fn set_left(&mut self, i: Option<usize>) {
        self.left = i;
        self.left_sub = None;
    }

    /// The rows of the left list: what was added, with the folders opened
    /// out under their folder.
    pub fn left_rows(&self) -> Vec<LeftRow> {
        let mut rows = Vec::new();
        for i in self.shown() {
            rows.push(LeftRow::Item(i));
            if let Item::Folder { path, .. } = &self.items[i] {
                self.push_subs(&mut rows, path, i, 1);
            }
        }
        if !self.left_filter.is_empty() {
            rows.retain(|r| {
                let name = match r {
                    LeftRow::Item(i) => self.items[*i].label(),
                    LeftRow::Sub { path, .. } => label(path),
                };
                crate::find::words_match(&name, &self.left_filter)
            });
        }
        rows
    }

    /// The search bar under the left list: shows only the folders that match, and the right list follows the
    /// first of them. Empty shows all again.
    pub fn set_left_filter(&mut self, text: &str) {
        self.left_filter = text.to_string();
        self.scroll[0] = 0;
        if !text.is_empty() {
            if let Some(first) = self.left_rows().into_iter().next() {
                self.select_row(&first);
            }
        }
    }

    /// The search bar under the right list: shows only the rows that match, and marks the first file or folder.
    pub fn set_find_filter(&mut self, text: &str) {
        self.set_filter(text.to_string());
        if let Some(n) = self.entries.iter().position(|e| !e.up) {
            self.select_only(n);
        }
        self.focus = Some(List::Tracks);
    }

    /// The path of the row marked in the right list, when one is.
    pub fn marked_path(&self) -> Option<String> {
        self.entries.get(self.cursor).filter(|_| self.selected.get(self.cursor) == Some(&true)).map(|e| e.path.clone())
    }

    /// Marks the row of the right list that is `path`, and scrolls to it. Nothing is opened or played.
    pub fn mark_path(&mut self, path: &str) {
        if let Some(n) = self.entries.iter().position(|e| e.path == path) {
            self.jump_to(n);
        }
    }

    /// Marks the first file or folder of the right list when none is marked, so that the keys
    /// have a row to start from.
    pub fn mark_first_if_none(&mut self) {
        if !self.selected.iter().any(|&s| s) {
            if let Some(n) = self.entries.iter().position(|e| !e.up) {
                self.select_only(n);
            }
        }
    }

    /// Gives the keys to the left list (true) or the right one.
    pub fn focus_left(&mut self, left: bool) {
        self.focus = Some(if left { List::Views } else { List::Tracks });
    }

    /// Whether the left list has the keys.
    pub fn left_has_focus(&self) -> bool {
        self.focus == Some(List::Views)
    }

    fn push_subs(&self, rows: &mut Vec<LeftRow>, path: &str, root: usize, depth: usize) {
        if !self.open_dirs.contains(path) {
            return;
        }
        for child in self.kids.get(path).into_iter().flatten() {
            rows.push(LeftRow::Sub { path: child.clone(), root, depth });
            self.push_subs(rows, child, root, depth + 1);
        }
    }

    /// The path a row of the left list stands for, when it is a folder on the disk.
    pub fn row_path(&self, row: &LeftRow) -> Option<String> {
        match row {
            LeftRow::Sub { path, .. } => Some(path.clone()),
            LeftRow::Item(i) => match self.items.get(*i)? {
                Item::Folder { path, .. } if !is_virtual(path) => Some(path.clone()),
                _ => None,
            },
        }
    }

    /// Whether the row can be opened out or folded in: a folder on the disk
    /// that is not known to have no folders in it.
    pub fn row_has_kids(&self, row: &LeftRow) -> bool {
        self.row_path(row).is_some_and(|p| self.kids.get(&p).is_none_or(|k| !k.is_empty()))
    }

    pub fn row_is_open(&self, row: &LeftRow) -> bool {
        self.row_path(row).is_some_and(|p| self.open_dirs.contains(&p))
    }

    /// How far in the row is, in dialog pixels.
    pub fn row_indent(&self, row: &LeftRow) -> i32 {
        let group = |i: usize| if matches!(self.items.get(i), Some(Item::Folder { child: true, .. })) { GROUP_INDENT } else { 0 };
        match row {
            LeftRow::Item(i) => group(*i),
            LeftRow::Sub { root, depth, .. } => group(*root) + *depth as i32 * SUB_INDENT,
        }
    }

    /// The row that shows where the right list is: the folder it is in when
    /// that is opened out, else the folder added that holds it.
    pub fn current_row(&self, rows: &[LeftRow]) -> Option<usize> {
        let dir = self.dir.as_deref().and_then(Path::to_str);
        let inside = rows.iter().position(|r| matches!(r, LeftRow::Sub { path, .. } if Some(path.as_str()) == dir));
        inside.or_else(|| rows.iter().position(|r| matches!(r, LeftRow::Item(i) if Some(*i) == self.root)))
    }

    /// Opens a folder out in the left list, or folds it in.
    pub fn toggle_row(&mut self, row: &LeftRow) {
        let Some(path) = self.row_path(row) else { return };
        if !self.open_dirs.remove(&path) {
            let found = subdirs(&path);
            self.kids.insert(path.clone(), found);
            self.open_dirs.insert(path);
        }
    }

    /// Shows the folder of a row of the left list in the right one.
    fn select_row(&mut self, row: &LeftRow) {
        match row {
            LeftRow::Item(i) => {
                self.set_left(Some(*i));
                let here = matches!(self.items.get(*i), Some(Item::Folder { path, .. }) if self.dir.as_deref() == Some(Path::new(path)));
                if !here && self.items.get(*i).is_some_and(Item::is_folder) {
                    self.pick_root(*i);
                }
            }
            LeftRow::Sub { path, root, .. } => {
                self.remember();
                self.set_left(Some(*root));
                self.left_sub = Some(path.clone());
                self.root = Some(*root);
                self.dir = Some(PathBuf::from(path));
                self.scroll[1] = 0;
                self.reload();
            }
        }
    }

    /// A row of the left list was picked: a group folds in or out, a folder shows.
    fn pick_row(&mut self, n: usize) {
        let Some(row) = self.left_rows().get(n).cloned() else { return };
        if let LeftRow::Item(i) = row {
            if let Item::Group { open, .. } = &mut self.items[i] {
                *open = !*open;
                self.set_left(Some(i));
                return;
            }
        }
        self.select_row(&row);
    }

    /// Whether `x` (from the left edge of the left list) is on the opening arrow of row `n`.
    fn on_arrow(&self, n: usize, x: i32) -> bool {
        let rows = self.left_rows();
        let Some(row) = rows.get(n) else { return false };
        let indent = self.row_indent(row);
        self.row_has_kids(row) && x >= indent && x < indent + 18
    }

    /// The places in `items` of the rows on screen: a folded group hides
    /// the folders in it.
    pub fn shown(&self) -> Vec<usize> {
        let mut open = true;
        let mut rows = Vec::new();
        for (i, it) in self.items.iter().enumerate() {
            match it {
                Item::Group { open: o, .. } => {
                    open = *o;
                    rows.push(i);
                }
                Item::Folder { child: false, .. } => {
                    open = true;
                    rows.push(i);
                }
                Item::Folder { .. } if open => rows.push(i),
                Item::Folder { .. } => {}
            }
        }
        rows
    }

    /// The folder picked in the left list.
    pub fn folder(&self) -> Option<&str> {
        match self.items.get(self.root?)? {
            Item::Folder { path, .. } => Some(path),
            Item::Group { .. } => None,
        }
    }

    fn pick_root(&mut self, i: usize) {
        let Some(Item::Folder { path, .. }) = self.items.get(i) else { return };
        let path = path.clone();
        self.remember();
        self.dir = Some(PathBuf::from(path));
        self.root = Some(i);
        self.scroll[1] = 0;
        self.reload();
    }

    /// The folder on screen: the picked folder, or one inside it.
    #[cfg(test)]
    pub fn current(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Shows only the rows with `text` in their name; empty shows all.
    pub fn set_filter(&mut self, text: String) {
        if self.filter != text {
            self.filter = text;
            self.reload();
        }
    }

    /// Reads the folder on screen again.
    pub fn reload(&mut self) {
        self.entries.clear();
        self.unreadable = false;
        if self.showing_bookmarks() || self.showing_history() {
            let list = if self.showing_history() { &self.history } else { &self.bookmarks };
            for (location, text) in list {
                let entry = Entry { name: text.clone(), file: text.clone(), path: location.clone(), dir: false, up: false, modified: None };
                self.entries.push(entry);
            }
        } else if let Some(dir) = self.dir.clone() {
            match std::fs::read_dir(&dir) {
                Ok(read) => {
                    for e in read.flatten() {
                        let name = e.file_name().to_string_lossy().into_owned();
                        let Ok(meta) = e.metadata() else { continue };
                        if name.starts_with('.') {
                            continue;
                        }
                        let path = e.path();
                        let file = name.clone();
                        let name = if meta.is_dir() {
                            name
                        } else if is_audio(&path) || tr3wave_core::plformats::is_playlist(&name) {
                            path.file_stem().map_or(name, |s| s.to_string_lossy().into_owned())
                        } else {
                            continue;
                        };
                        let path = path.to_string_lossy().into_owned();
                        self.entries.push(Entry { name, file, path, dir: meta.is_dir(), up: false, modified: meta.modified().ok() });
                    }
                }
                Err(e) => {
                    log::warn!("folder tree: cannot read {}: {e}", dir.display());
                    self.unreadable = true;
                }
            }
        }
        if !self.filter.is_empty() {
            let want = self.filter.to_lowercase();
            self.entries.retain(|e| e.name.to_lowercase().contains(&want) || e.file.to_lowercase().contains(&want));
        }
        // The history is in the order it was played unless a column is clicked.
        if !(self.showing_history() && self.sort.is_none()) {
            self.order();
        }
        let above = self
            .dir
            .as_deref()
            .filter(|d| !self.showing_bookmarks() && !self.showing_history() && self.folder().map(Path::new) != Some(*d))
            .and_then(Path::parent);
        if let Some(parent) = above {
            let up = Entry {
                name: "..".into(),
                file: "..".into(),
                path: parent.to_string_lossy().into_owned(),
                dir: true,
                up: true,
                modified: None,
            };
            self.entries.insert(0, up);
        }
        self.selected = vec![false; self.entries.len()];
        (self.cursor, self.anchor) = (0, 0);
        self.scroll[1] = 0;
    }

    /// Puts folders first, then the files, each in the order asked for.
    fn order(&mut self) {
        let (by, reverse) = self.sort.unwrap_or((SortBy::Name, false));
        self.entries.sort_by(|a, b| {
            b.dir.cmp(&a.dir).then_with(|| {
                let o = match by {
                    SortBy::Name => natural_cmp(&a.name, &b.name),
                    SortBy::Date => a.modified.cmp(&b.modified).then_with(|| natural_cmp(&a.name, &b.name)),
                };
                if reverse {
                    o.reverse()
                } else {
                    o
                }
            })
        });
    }

    /// Sorts by `by`; the same column again turns the order round. Names
    /// start at A, dates with the newest.
    fn sort_by(&mut self, by: SortBy) {
        self.sort = Some(match self.sort {
            Some((b, reverse)) if b == by => (by, !reverse),
            _ => (by, by == SortBy::Date),
        });
        self.reload();
    }

    /// Goes into the folder `path`.
    fn enter(&mut self, path: &str) {
        self.remember();
        self.dir = Some(PathBuf::from(path));
        self.reload();
    }

    /// Where the right list is, as the navigation keeps it.
    fn here(&self) -> Option<(String, PathBuf)> {
        Some((self.folder()?.to_string(), self.dir.clone()?))
    }

    /// Notes where the right list is before it goes somewhere else.
    fn remember(&mut self) {
        let Some(here) = self.here() else { return };
        if self.nav_back.last() != Some(&here) {
            self.nav_back.push(here);
            if self.nav_back.len() > 100 {
                self.nav_back.remove(0);
            }
        }
        self.nav_fwd.clear();
    }

    /// Shows `at` again, if the folder it was in is still in the list.
    fn go_to(&mut self, at: (String, PathBuf)) -> bool {
        let found = self.items.iter().position(|i| matches!(i, Item::Folder { path, .. } if *path == at.0));
        let Some(i) = found else { return false };
        self.set_left(Some(i));
        self.root = Some(i);
        self.dir = Some(at.1);
        self.scroll[1] = 0;
        self.reload();
        true
    }

    pub fn can_back(&self) -> bool {
        !self.nav_back.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.nav_fwd.is_empty()
    }

    pub fn can_up(&self) -> bool {
        self.entries.first().is_some_and(|e| e.up)
    }

    /// Back to the folder shown before.
    pub fn back(&mut self) {
        while let Some(to) = self.nav_back.pop() {
            let here = self.here();
            if self.go_to(to) {
                self.nav_fwd.extend(here);
                return;
            }
        }
    }

    /// Forward again to the folder gone back from.
    pub fn forward(&mut self) {
        while let Some(to) = self.nav_fwd.pop() {
            let here = self.here();
            if self.go_to(to) {
                self.nav_back.extend(here);
                return;
            }
        }
    }

    /// Where the right list is, written out: the path of the folder.
    pub fn path_text(&self) -> String {
        match self.dir.as_deref().and_then(Path::to_str) {
            Some(d) if is_virtual(d) => label(d),
            Some(d) => d.to_string(),
            None => String::new(),
        }
    }

    /// Goes up to the folder above, unless this is the picked one.
    pub fn up(&mut self) {
        if let Some(up) = self.entries.first().filter(|e| e.up).map(|e| e.path.clone()) {
            self.enter(&up);
        }
    }

    /// The paths of the picked rows: files and folders, in the order of the
    /// list; all the files when none is picked. A folder plays all it holds.
    pub fn picked(&self) -> Vec<String> {
        // With the left list in hand: the folder clicked there, all of it, or
        // the folders of the group clicked.
        if self.focus == Some(List::Views) {
            if let (Some(sub), Some(_)) = (&self.left_sub, self.left) {
                return vec![sub.clone()];
            }
            match self.left.and_then(|i| self.items.get(i).map(|it| (i, it))) {
                Some((_, Item::Folder { path, .. })) if is_bookmarks(path) => return self.bookmarks.iter().map(|b| b.0.clone()).collect(),
                Some((_, Item::Folder { path, .. })) if is_history(path) => return self.history.iter().map(|b| b.0.clone()).collect(),
                Some((_, Item::Folder { path, .. })) => return vec![path.clone()],
                Some((i, Item::Group { .. })) => {
                    return self.items[i + 1..]
                        .iter()
                        .map_while(|it| match it {
                            Item::Folder { path, child: true, .. } => Some(path.clone()),
                            _ => None,
                        })
                        .collect();
                }
                None => {}
            }
        }
        let some = self.selected.contains(&true);
        let rows = self.entries.iter().zip(&self.selected).filter(|(e, &on)| !e.up && if some { on } else { !e.dir });
        rows.map(|(e, _)| e.path.clone()).collect()
    }

    // --- scrolling ------------------------------------------------------------

    fn len(&self, list: List) -> usize {
        if list == List::Views {
            self.left_rows().len()
        } else {
            self.entries.len()
        }
    }

    fn window(&self, p: &Parts, list: List) -> (usize, usize) {
        let page = p.rows(list).map_or(1, |r| p.page(r));
        (self.scroll[slot(list)].min(self.len(list).saturating_sub(page)), page)
    }

    /// Where the thumb of `list`'s bar is (as in the other library).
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

    fn scroll_thumb_to(&mut self, p: &Parts, list: List, top: i32) {
        let (Some(bar), Some(thumb)) = (p.bar(list), self.thumb(p, list)) else { return };
        let max = self.len(list).saturating_sub(self.window(p, list).1);
        let track = (bar.h - thumb.h).max(1);
        let t = (top - bar.y).clamp(0, track) as usize;
        self.scroll[slot(list)] = (2 * t * max + track as usize) / (2 * track as usize);
    }

    fn show_row(&mut self, p: &Parts, list: List, row: usize) {
        let (scroll, page) = self.window(p, list);
        self.scroll[slot(list)] = if row < scroll {
            row
        } else if row >= scroll + page {
            row + 1 - page
        } else {
            scroll
        };
    }

    fn row_at(&self, p: &Parts, list: List, x: i32, y: i32) -> Option<usize> {
        let rows = p.rows(list).filter(|r| r.contains(x, y))?;
        let n = self.window(p, list).0 + p.row(rows, y);
        (n < self.len(list)).then_some(n)
    }

    // --- columns --------------------------------------------------------------

    /// The two columns across `rows`: the name, and the date when there is room.
    fn columns(rows: Rect, px: i32) -> Vec<(SortBy, i32, i32)> {
        let date = rows.w >= px * 26;
        let cols: Vec<(SortBy, Width)> =
            if date { vec![(SortBy::Name, Width::Share(1)), (SortBy::Date, Width::Px(12))] } else { vec![(SortBy::Name, Width::Share(1))] };
        lay(&cols, rows, px)
    }
    // --- drawing --------------------------------------------------------------
    // --- mouse ----------------------------------------------------------------
    /// The rows of the right list that the jump window searches: the place
    /// of each in the list, and how it is written (a folder in brackets).
    #[cfg(test)]
    pub fn jump_rows(&self) -> Vec<(usize, String)> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.up)
            .map(|(n, e)| {
                let name = if self.hide_ext { &e.name } else { &e.file };
                (n, if e.dir { format!("[{name}]") } else { name.clone() })
            })
            .collect()
    }

    /// Marks row `n` of the right list, a folder or a file, as the only one
    /// picked, and scrolls to it. Nothing is opened or played.
    pub fn jump_to(&mut self, n: usize) {
        if n >= self.entries.len() {
            return;
        }
        self.select_only(n);
        self.focus = Some(List::Tracks);
        self.scroll[slot(List::Tracks)] = n.saturating_sub(2);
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

    #[allow(clippy::too_many_arguments)]
    pub fn press(&mut self, at: Place, x: i32, y: i32, shift: bool, ctrl: bool, double: bool) -> Reaction {
        self.carry = None;
        let p = Parts::new(at, false);
        if let Some(list) = [List::Views, List::Tracks].into_iter().find(|&l| p.bar(l).is_some_and(|b| b.contains(x, y))) {
            let Some(t) = self.thumb(&p, list) else { return Reaction::default() };
            let grab = if y >= t.y && y < t.y + t.h { y - t.y } else { t.h / 2 };
            self.dragging = Some((list, grab));
            self.scroll_thumb_to(&p, list, y - grab);
            return Reaction { capture: true, run: None };
        }
        if let Some(n) = self.row_at(&p, List::Views, x, y) {
            self.focus = Some(List::Views);
            if self.on_arrow(n, x - p.views.x) {
                let row = self.left_rows()[n].clone();
                self.toggle_row(&row);
            } else {
                let row = self.left_rows()[n].clone();
                // A group opens or folds at the first click already; the second of a double click would undo it.
                if double && matches!(row, LeftRow::Item(i) if matches!(self.items.get(i), Some(Item::Group { .. }))) {
                    return Reaction::default();
                }
                self.pick_row(n);
                // A double click on a folder opens it out in the list or folds it in.
                if double && self.row_has_kids(&row) {
                    self.toggle_row(&row);
                }
            }
            return Reaction::default();
        }
        self.press_entries(&p, at.px, (x, y), shift, ctrl, double)
    }

    /// A press in the right list: its header sorts, its rows select, a
    /// double click on a folder goes in and on a file opens it.
    fn press_entries(&mut self, p: &Parts, px: i32, (x, y): (i32, i32), shift: bool, ctrl: bool, double: bool) -> Reaction {
        if p.table.header.contains(x, y) {
            if let Some(&(by, ..)) = Self::columns(p.table.rows, px).iter().find(|&&(_, cx, cw)| x >= cx && x < cx + cw) {
                self.sort_by(by);
            }
            return Reaction::default();
        }
        let Some(n) = self.row_at(p, List::Tracks, x, y) else {
            if p.table.rows.contains(x, y) {
                // Empty space below the rows: a band is pulled from here.
                self.focus = Some(List::Tracks);
                let base = if ctrl { self.selected.clone() } else { vec![false; self.entries.len()] };
                self.selected = base.clone();
                self.band = Some(Band { anchor: self.entries.len(), base });
                self.carry = None;
                return Reaction { capture: true, run: None };
            }
            return Reaction::default();
        };
        self.focus = Some(List::Tracks);
        match (double, shift, ctrl) {
            (true, ..) => {
                self.select_only(n);
                return self.open(n);
            }
            (_, true, _) => self.select_range(n),
            (_, _, true) => {
                self.selected[n] = !self.selected[n];
                (self.cursor, self.anchor) = (n, n);
            }
            _ => {
                // A row that was not picked is carried out sideways, or
                // swept over downwards or upwards to pick more rows.
                self.fresh = !self.selected[n];
                if self.fresh {
                    self.select_only(n);
                }
                // Not `..`: there is nothing to carry.
                if !self.entries[n].up {
                    self.carry = Some(Carry::Pressed { x, y, row: n });
                    return Reaction { capture: true, run: None };
                }
            }
        }
        Reaction::default()
    }

    /// Opens row `n`: a folder is gone into, a file played or enqueued.
    fn open(&mut self, n: usize) -> Reaction {
        let Some(e) = self.entries.get(n).cloned() else { return Reaction::default() };
        if e.dir {
            self.enter(&e.path);
            Reaction::default()
        } else {
            Reaction { capture: false, run: Some(Command::LibraryOpen) }
        }
    }

    /// Whether the right list has the keys and has something picked: the
    /// right-click menu then offers what can be done with files.
    pub fn on_files(&self) -> bool {
        self.focus == Some(List::Tracks) && self.selected.contains(&true)
    }

    /// Playlist rows carried by the mouse are at (`x`, `y`) (`None`: not over this list): marks the M3U or
    /// M3U8 file there as the place to let go, if there is one.
    pub fn carry_over(&mut self, at: Place, over: Option<(i32, i32)>) {
        let p = Parts::new(at, false);
        let row = over.and_then(|(x, y)| self.row_at(&p, List::Tracks, x, y));
        let virtual_list = self.showing_bookmarks() || self.showing_history();
        self.drop_row = row.filter(|&n| !virtual_list && self.entries.get(n).is_some_and(is_appendable));
        self.drop_refused = row.is_some() && self.drop_row.is_none();
    }

    /// What letting go would do with the carried rows: `Some(true)` add them to the file under them,
    /// `Some(false)` nothing, the row cannot be added to, `None` not over a row at all.
    pub fn carry_verdict(&self) -> Option<bool> {
        if self.drop_row.is_some() {
            Some(true)
        } else {
            self.drop_refused.then_some(false)
        }
    }

    /// The file the carried rows would be added to if let go now.
    pub fn drop_target(&self) -> Option<String> {
        self.drop_row.and_then(|n| self.entries.get(n)).map(|e| e.path.clone())
    }

    /// Nothing is carried over the list any more.
    pub fn carry_ended(&mut self) {
        self.drop_row = None;
        self.drop_refused = false;
    }

    pub fn press_right(&mut self, at: Place, x: i32, y: i32) {
        let p = Parts::new(at, false);
        if let Some(n) = self.row_at(&p, List::Tracks, x, y) {
            self.focus = Some(List::Tracks);
            if !self.selected[n] {
                self.select_only(n);
            }
        } else if let Some(n) = self.row_at(&p, List::Views, x, y) {
            // A folder (or group) of the left list: the menu is for all it holds.
            self.focus = Some(List::Views);
            if let Some(row) = self.left_rows().get(n).cloned() {
                self.select_row(&row);
            }
        } else if p.views.contains(x, y) {
            // Empty space in the left list: the menu is the left list's.
            self.focus = Some(List::Views);
        } else if p.table.rows.contains(x, y) {
            self.focus = Some(List::Tracks);
        }
    }

    pub fn drag(&mut self, at: Place, x: i32, y: i32) -> bool {
        if let Some((list, grab)) = self.dragging {
            self.scroll_thumb_to(&Parts::new(at, false), list, y - grab);
            return true;
        }
        if let Some(Carry::Pressed { x: px, y: py, row }) = self.carry {
            let moved = (x - px).abs().max((y - py).abs()) >= CARRY_SLACK;
            if !moved {
                return false;
            }
            let p = Parts::new(at, false);
            let inside = p.rows(List::Tracks).is_some_and(|r| x >= r.x && x < r.x + r.w);
            if self.fresh && inside {
                // Still in the column: it is a sweep, not a carry.
                self.carry = None;
                self.band = Some(Band { anchor: row, base: vec![false; self.entries.len()] });
            } else {
                self.carry = Some(Carry::Moving);
                return true;
            }
        }
        if self.band.is_some() {
            self.sweep(&Parts::new(at, false), y);
            return true;
        }
        false
    }

    /// The band follows the mouse: the rows between where it began and `y`
    /// are picked, besides those picked before. The list scrolls a row at a
    /// time when the mouse is above or below it.
    fn sweep(&mut self, p: &Parts, y: i32) {
        let (Some(rows), Some(band)) = (p.rows(List::Tracks), self.band.as_ref()) else { return };
        let len = self.entries.len();
        if len == 0 {
            return;
        }
        let page = p.page(rows);
        let scroll = &mut self.scroll[slot(List::Tracks)];
        let max = len.saturating_sub(page);
        if y < rows.y {
            *scroll = scroll.saturating_sub(1);
        } else if y >= rows.y + rows.h {
            *scroll = (*scroll + 1).min(max);
        }
        let first = (*scroll).min(max);
        // `len` stands for the empty space below the last row.
        let to = if y < rows.y {
            first
        } else if y >= rows.y + rows.h {
            first + page - 1
        } else {
            first + p.row(rows, y)
        }
        .min(len);
        let (lo, hi) = (band.anchor.min(to), band.anchor.max(to));
        for (i, on) in self.selected.iter_mut().enumerate() {
            // A band that began below the rows picks nothing until it meets one.
            *on = band.base[i] || (lo < len && i >= lo && i <= hi && !self.entries[i].up);
        }
        self.cursor = to.min(len - 1);
    }

    pub fn carrying(&self) -> bool {
        self.carry == Some(Carry::Moving)
    }

    pub fn take_carried(&mut self) -> bool {
        let moving = self.carry == Some(Carry::Moving);
        if moving {
            self.carry = None;
        }
        moving
    }

    pub fn release(&mut self, _at: Place, _x: i32, _y: i32) -> Option<Command> {
        self.dragging = None;
        self.band = None;
        if let Some(Carry::Pressed { row, .. }) = self.carry.take() {
            self.select_only(row);
        }
        None
    }

    pub fn wheel(&mut self, at: Place, x: i32, y: i32, steps: i32) {
        let p = Parts::new(at, false);
        let over = [p.rows(List::Views), p.bar(List::Views)].into_iter().flatten().any(|r| r.contains(x, y));
        let list = if over { List::Views } else { List::Tracks };
        let (scroll, page) = self.window(&p, list);
        let max = self.len(list).saturating_sub(page);
        self.scroll[slot(list)] = scroll.saturating_add_signed(-steps as isize * 3).min(max);
    }

    // --- keys -----------------------------------------------------------------

    /// Tab goes between the lists, the arrows move in the one with the
    /// focus, Enter opens (`shift`: the other way), Backspace goes up.
    pub fn key(&mut self, at: Place, key: Key, shift: bool) -> (bool, Option<Command>) {
        let p = Parts::new(at, false);
        let list = self.focus.unwrap_or(List::Tracks);
        match key {
            Key::Enter => {
                let cursor = self.cursor;
                let single_folder = list == List::Tracks && self.entries.get(cursor).is_some_and(|e| e.dir);
                // Shift+Enter on a folder does the other thing, with all it holds: it
                // enqueues it (or plays it) instead of going in.
                if single_folder && !shift && !self.selected.iter().enumerate().any(|(i, &on)| on && i != cursor) {
                    return (true, self.open(cursor).run);
                }
                return (true, Some(if shift { Command::LibraryOpenOther } else { Command::LibraryOpen }));
            }
            Key::Right | Key::Left if list == List::Views => self.fold_current(key == Key::Right),
            Key::Backspace => self.up(),
            Key::Tab => self.focus = Some(if list == List::Tracks { List::Views } else { List::Tracks }),
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End => self.navigate(&p, list, key, shift),
            _ => return (false, None),
        }
        (true, None)
    }

    /// Right opens the folder of the left list out, Left folds it in, or goes
    /// to the folder it is in.
    fn fold_current(&mut self, open: bool) {
        let rows = self.left_rows();
        let Some(n) = self.current_row(&rows) else { return };
        let row = rows[n].clone();
        if open != self.row_is_open(&row) && self.row_has_kids(&row) {
            return self.toggle_row(&row);
        }
        if !open {
            if let LeftRow::Sub { path, root, .. } = &row {
                let parent = Path::new(path).parent().map(|p| p.to_string_lossy().into_owned());
                let up = rows.iter().find(|r| match r {
                    LeftRow::Sub { path, .. } => Some(path) == parent.as_ref(),
                    LeftRow::Item(i) => i == root,
                });
                if let Some(up) = up.cloned() {
                    self.select_row(&up);
                }
            }
        }
    }

    fn navigate(&mut self, p: &Parts, list: List, key: Key, shift: bool) {
        let (len, page) = (self.len(list), self.window(p, list).1);
        if len == 0 {
            return;
        }
        let rows = self.left_rows();
        let cur = if list == List::Tracks { self.cursor } else { self.current_row(&rows).unwrap_or(0) };
        let mut to = match key {
            Key::Up => cur.saturating_sub(1),
            Key::Down => cur + 1,
            Key::PageUp => cur.saturating_sub(page),
            Key::PageDown => cur + page,
            Key::Home => 0,
            _ => len - 1,
        }
        .min(len - 1);
        if list == List::Views {
            self.set_left(None);
            // A group is no folder to show: go on to the nearest folder.
            let up = to < cur || key == Key::Home;
            let ok = |n: &usize| match &rows[*n] {
                LeftRow::Item(i) => self.items[*i].is_folder(),
                LeftRow::Sub { .. } => true,
            };
            let found = if up { (0..=to).rev().find(ok) } else { (to..len).find(ok) };
            let Some(n) = found.or_else(|| if up { (to..len).find(ok) } else { (0..=to).rev().find(ok) }) else { return };
            to = n;
            self.select_row(&rows[to]);
        }
        match list {
            List::Tracks if shift => self.select_range(to),
            List::Tracks => self.select_only(to),
            _ => {}
        }
        self.show_row(p, list, to);
    }

    pub fn select_all(&mut self) {
        for (on, e) in self.selected.iter_mut().zip(&self.entries) {
            *on = !e.up;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_file_is_a_bookmark_when_its_path_is_in_the_bookmarks() {
        let mut t = FolderTree::default();
        t.set_bookmarks(vec![("/music/a.mp3".into(), "Alpha".into())]);
        assert!(t.is_bookmark("/music/a.mp3"));
        assert!(!t.is_bookmark("/music/b.mp3"));
        t.set_bookmarks(vec![]);
        assert!(!t.is_bookmark("/music/a.mp3"), "taken away again");
    }

    use super::*;

    const R: Rect = rect(0, 0, 500, 300);
    const PX: i32 = 10;
    const AT: Place = Place { r: R, px: PX, gap: 3, thumb: Some((8, 18)), panes: None };

    /// A music folder in a folder of this test's own:
    /// `Albums/` holding `b.mp3` and a folder `Live/`, plus `a.mp3`, `Z.MP3`,
    /// a note and a hidden file.
    fn music(name: &str) -> (PathBuf, FolderTree) {
        let root = std::env::temp_dir().join(format!("tr3wave-foldertree-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Albums/Live")).unwrap();
        for f in ["a.mp3", "Z.MP3", "notes.txt", ".hidden.mp3", "Albums/b.mp3", "Albums/Live/c.flac"] {
            std::fs::write(root.join(f), b"x").unwrap();
        }
        let mut tree = FolderTree::default();
        assert!(tree.add_root(&root.to_string_lossy()));
        (root, tree)
    }

    fn names(t: &FolderTree) -> Vec<&str> {
        t.entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn row(p: &Parts, n: usize) -> (i32, i32) {
        (p.table.rows.x + 20, p.table.rows.y + n as i32 * p.row_h + 2)
    }

    fn grouped(name: &str) -> (PathBuf, FolderTree) {
        let (root, _) = music(name);
        let at = |d: &str| root.join(d).to_string_lossy().into_owned();
        let lines = vec![
            format!("folder|0||{}", root.to_string_lossy()),
            "group|1|Play".to_string(),
            format!("folder|1|Live|{}", at("Albums/Live")),
            format!("folder|1||{}", at("Albums")),
        ];
        (root, FolderTree::from_lines(&lines))
    }

    #[test]
    fn a_group_holds_folders_and_a_click_on_it_folds_them_in_and_out() {
        let (root, mut t) = grouped("grp-fold");
        assert_eq!(t.shown(), [0, 1, 2, 3], "all shown: the group is unfolded");
        assert_eq!(t.items[2].label(), "Live", "a folder can have a name of its own");
        assert_eq!(t.items[3].label(), "Albums", "else its own name");
        let p = Parts::new(AT, false);
        let on = |n: usize| (p.views.x + 5, p.views.y + n as i32 * p.row_h + 2);
        let shown_before = t.folder().map(String::from);
        let (x, y) = on(1);
        t.press(AT, x, y, false, false, false);
        assert_eq!(t.shown(), [0, 1], "the group is folded in: its folders are hidden");
        assert_eq!(t.folder().map(String::from), shown_before, "the group is no folder: the right list stays");
        t.press(AT, x, y, false, false, false);
        assert_eq!(t.shown(), [0, 1, 2, 3], "and out again");
        let (x, y) = on(2);
        t.press(AT, x, y, false, false, false);
        assert_eq!(names(&t), ["c"], "a folder in the group shows its files");
        assert_eq!(t.lines()[1], "group|1|Play");
        t.items[1] = Item::Group { name: "Play".into(), open: false };
        assert_eq!(t.lines()[1], "group|0|Play", "whether it is folded is kept");
        let back = FolderTree::from_lines(&t.lines());
        assert_eq!(back.items, t.items);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_keys_skip_a_group_and_a_folded_group_hides_its_folders_from_them() {
        let (root, mut t) = grouped("grp-keys");
        t.focus = Some(List::Views);
        t.pick_root(0);
        t.key(AT, Key::Down, false);
        assert_eq!(t.folder().map(label), Some("Live".to_string()), "down passes the group");
        t.key(AT, Key::Up, false);
        assert_eq!(t.folder().map(label), Some(label(&root.to_string_lossy())), "up passes it too");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rows_are_picked_by_sweeping_the_mouse_over_them() {
        let (root, mut t) = music("sweep");
        let p = Parts::new(AT, false);
        let picked = |t: &FolderTree| t.selected.iter().enumerate().filter(|(_, &on)| on).map(|(i, _)| i).collect::<Vec<_>>();
        // From an unpicked row, down inside the column.
        let (x, y) = row(&p, 0);
        assert!(t.press(AT, x, y, false, false, false).capture);
        let (x, y) = row(&p, 2);
        t.drag(AT, x, y);
        assert_eq!(picked(&t), [0, 1, 2]);
        assert!(!t.carrying(), "inside the column it is a sweep, not a carry");
        let (x, y) = row(&p, 1);
        t.drag(AT, x, y);
        assert_eq!(picked(&t), [0, 1], "back up again takes a row off");
        t.release(AT, x, y);
        // From the empty space below the rows, upwards.
        let (x, y) = row(&p, 5);
        assert!(t.press(AT, x, y, false, false, false).capture);
        t.drag(AT, x, y - 1);
        assert_eq!(picked(&t), Vec::<usize>::new(), "nothing until the band meets a row");
        let (x, y) = row(&p, 1);
        t.drag(AT, x, y);
        assert_eq!(picked(&t), [1, 2]);
        t.release(AT, x, y);
        // Out of the column sideways an unpicked row is carried instead.
        let (x, y) = row(&p, 0);
        t.press(AT, x, y, false, false, false);
        t.drag(AT, x + 600, y);
        assert!(t.carrying());
        assert_eq!(picked(&t), [0]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_date_column_has_room_for_the_date_in_a_wide_typeface_at_every_text_size() {
        let mut font = crate::font::Font::load("JetBrains Mono");
        for px in 9..=22 {
            let cols = FolderTree::columns(rect(0, 0, 640, 300), px);
            let &(_, _, w) = cols.iter().find(|c| c.0 == SortBy::Date).expect("the date shows in a wide list");
            let text = font.width("2026-11-18", px as u32);
            assert!(text + 8 <= w, "size {px}: the date is {text} wide in a column {w} wide");
        }
        assert!(FolderTree::columns(rect(0, 0, 200, 300), 12).iter().all(|c| c.0 == SortBy::Name), "a narrow list leaves it out");
    }

    #[test]
    fn the_jump_window_searches_the_right_list_and_goes_to_what_is_found() {
        let (root, mut t) = music("jump");
        t.hide_ext = true;
        t.reload();
        let rows = t.jump_rows();
        let texts: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
        assert_eq!(texts, ["[Albums]", "a", "Z"], "folders in brackets, no .mp3, no note, no ..");
        // A file: marked as the only one picked; nothing is played.
        let z = rows.iter().find(|r| r.1 == "Z").unwrap().0;
        t.jump_to(z);
        assert_eq!(t.picked().iter().map(|p| label(p)).collect::<Vec<_>>(), ["Z.MP3"]);
        assert_eq!(names(&t), ["Albums", "a", "Z"], "still the same folder");
        // A folder: marked too, not opened.
        let albums = rows[0].0;
        t.jump_to(albums);
        assert_eq!(t.picked().iter().map(|p| label(p)).collect::<Vec<_>>(), ["Albums"]);
        assert_eq!(names(&t), ["Albums", "a", "Z"], "not gone into");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn enqueue_on_a_folder_of_the_left_list_takes_all_it_holds_and_on_a_row_of_the_right_one_that_row() {
        let (root, _) = music("left-pick");
        let albums = root.join("Albums");
        let lines = vec![
            format!("folder|0||{}", root.to_string_lossy()),
            "group|1|G".to_string(),
            format!("folder|1||{}", albums.to_string_lossy()),
        ];
        let mut t = FolderTree::from_lines(&lines);
        let p = Parts::new(AT, false);
        let left = |n: i32| (p.views.x + 5, p.views.y + n * p.row_h + 2);
        // Right-click the first folder of the left list: the folder itself, all of it.
        let (x, y) = left(0);
        t.press_right(AT, x, y);
        assert_eq!(t.picked(), [root.to_string_lossy().to_string()], "the whole folder, which expands to every song in it");
        // A group: the folders in it.
        let (x, y) = left(1);
        t.press_right(AT, x, y);
        assert_eq!(t.picked(), [albums.to_string_lossy().to_string()]);
        // A row of the right list: that row, as before.
        t.press_right(AT, p.table.rows.x + 20, p.table.rows.y + p.row_h + 2);
        assert_eq!(t.picked().iter().map(|p| label(p)).collect::<Vec<_>>(), ["a.mp3"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_bookmarks_folder_lists_the_bookmarks_and_plays_them() {
        let lines = vec!["folder|0|Bookmarks|tr3wave:bookmarks".to_string()];
        let mut t = FolderTree::from_lines(&lines);
        t.hide_ext = true;
        t.set_bookmarks(vec![("/music/a.mp3".into(), "Alpha".into()), ("http://radio:8000/live".into(), "Radio".into())]);
        assert_eq!(t.items[0].label(), "Bookmarks");
        assert_eq!(names(&t), ["Alpha", "Radio"], "no `..`: it is no folder");
        assert!(t.entries.iter().all(|e| !e.dir && !e.up));
        // Right-click the folder in the left list: Play and Enqueue take every bookmark.
        let p = Parts::new(AT, false);
        t.press_right(AT, p.views.x + 5, p.views.y + 2);
        assert_eq!(t.picked(), ["/music/a.mp3", "http://radio:8000/live"]);
        // A bookmark made later shows at once.
        t.set_bookmarks(vec![("/music/b.mp3".into(), "Beta".into())]);
        assert_eq!(names(&t), ["Beta"]);
        assert_eq!(t.lines(), ["folder|0|Bookmarks|tr3wave:bookmarks"], "kept like a folder in the ini file");
    }

    #[test]
    fn the_folder_tree_comes_back_as_it_was_left() {
        let (root, mut t) = music("state");
        t.hide_ext = true;
        // Into Albums, ordered by date with the oldest first, a row picked, scrolled a little.
        let albums = root.join("Albums").to_string_lossy().into_owned();
        t.enter(&albums);
        t.sort_by(SortBy::Date);
        t.sort_by(SortBy::Date);
        t.select_only(2);
        t.scroll = [1, 3];
        let saved: Vec<(&str, String)> = t.state();
        let get = |k: &str| saved.iter().find(|s| s.0 == k).map(|s| s.1.clone());
        // A new window with the same folders, as after a restart.
        let mut back = FolderTree::from_lines(&t.lines());
        back.hide_ext = true;
        assert_ne!(back.current(), t.current(), "it starts in the folder picked, not where it was left");
        back.restore(&get);
        assert_eq!(back.current(), t.current(), "in the folder it was left in");
        assert_eq!(back.sort, t.sort, "ordered as it was");
        assert_eq!(
            back.entries.iter().map(|e| e.path.clone()).collect::<Vec<_>>(),
            t.entries.iter().map(|e| e.path.clone()).collect::<Vec<_>>()
        );
        assert_eq!(back.picked(), t.picked(), "the same row picked");
        assert_eq!(back.scroll, [1, 3]);
        // A folder that is gone is not gone into.
        let mut gone = saved.clone();
        for s in &mut gone {
            if s.0 == "ft_dir" {
                s.1 = root.join("nowhere").to_string_lossy().into_owned();
            }
        }
        let mut again = FolderTree::from_lines(&t.lines());
        again.restore(&|k: &str| gone.iter().find(|s| s.0 == k).map(|s| s.1.clone()));
        assert_eq!(again.current(), Some(root.as_path()), "back in the folder picked");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn hide_file_extension_is_a_preference_that_shows_or_hides_every_extension() {
        let mut m = crate::model::Model::for_tests();
        assert!(m.settings().ml_hide_ext && m.library.tree.hide_ext, "hidden by default");
        crate::panels::Flag::HideExt.set(&mut m, false);
        assert!(!m.settings().ml_hide_ext && !m.library.tree.hide_ext);
        crate::panels::Flag::HideExt.set(&mut m, true);
        assert!(m.library.tree.hide_ext);
    }

    #[test]
    fn playlist_files_are_listed_with_their_own_icon_and_open_as_their_songs() {
        let (root, _) = music("lists");
        std::fs::write(
            root.join("mix.m3u"),
            "x.ogg
y.ogg
",
        )
        .unwrap();
        std::fs::write(
            root.join("radio.pls"),
            "[playlist]
",
        )
        .unwrap();
        std::fs::write(root.join("notes.txt"), "").unwrap();
        let mut t = FolderTree::default();
        t.add_root(&root.to_string_lossy());
        let names: Vec<_> = t.entries.iter().map(|e| e.file.clone()).collect();
        assert!(names.contains(&"mix.m3u".to_string()) && names.contains(&"radio.pls".to_string()));
        assert!(!names.iter().any(|n| n.contains("notes")));
        assert!(t.entries.iter().any(|e| e.name == "mix" && is_list(e)), "the name without its extension, and a playlist icon");
        // Opened, the playlist file goes to the same place a song does, and
        // adding expands it into its songs.
        let i = t.entries.iter().position(|e| e.file == "mix.m3u").unwrap();
        assert_eq!(t.open(i).run, Some(Command::LibraryOpen));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_shows_its_folders_first_then_its_audio_files_without_the_extension() {
        let (root, t) = music("list");
        assert_eq!(names(&t), ["Albums", "a", "Z"], "no note, no hidden file, no .mp3");
        assert!(t.entries[0].dir && !t.entries[1].dir);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_double_click_goes_into_a_folder_and_dot_dot_comes_back() {
        let (root, mut t) = music("enter");
        let p = Parts::new(AT, false);
        let (x, y) = row(&p, 0);
        assert_eq!(t.press(AT, x, y, false, false, true), Reaction::default(), "a folder opens in the list");
        assert_eq!(names(&t), ["..", "Live", "b"]);
        assert_eq!(t.current(), Some(root.join("Albums").as_path()));
        let (x, y) = row(&p, 1);
        t.press(AT, x, y, false, false, true);
        assert_eq!(names(&t), ["..", "c"]);
        let (x, y) = row(&p, 0);
        t.press(AT, x, y, false, false, true);
        assert_eq!(names(&t), ["..", "Live", "b"], "up one folder");
        assert_eq!(t.key(AT, Key::Backspace, false), (true, None));
        assert_eq!(names(&t), ["Albums", "a", "Z"], "Backspace goes up too, and the picked folder has no ..");
        assert_eq!(t.key(AT, Key::Backspace, false), (true, None));
        assert_eq!(names(&t).len(), 3, "it stays in the picked folder");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn carried_playlist_rows_can_be_let_go_on_an_m3u_file_and_on_nothing_else() {
        let (root, mut t) = music("carry");
        std::fs::write(root.join("mix.m3u8"), "#EXTM3U\n").unwrap();
        std::fs::write(root.join("old.pls"), "[playlist]\n").unwrap();
        t.reload();
        let p = Parts::new(AT, false);
        let spots: Vec<(String, (i32, i32))> = t.entries.iter().enumerate().map(|(n, e)| (e.file.clone(), row(&p, n))).collect();
        let at = |name: &str| spots.iter().find(|s| s.0 == name).unwrap_or_else(|| panic!("no {name} in {spots:?}")).1;
        let (x, y) = at("mix.m3u8");
        t.carry_over(AT, Some((x, y)));
        assert_eq!(t.drop_target(), Some(root.join("mix.m3u8").to_string_lossy().into_owned()), "an M3U8 file is a target");
        assert_eq!(t.carry_verdict(), Some(true));
        let (x, y) = at("a.mp3");
        t.carry_over(AT, Some((x, y)));
        assert_eq!(t.drop_target(), None, "a track is not");
        assert_eq!(t.carry_verdict(), Some(false), "and the pointer is told so");
        let (x, y) = at("old.pls");
        t.carry_over(AT, Some((x, y)));
        assert_eq!(t.drop_target(), None, "nor is a PLS file, yet");
        let (x, y) = at("Albums");
        t.carry_over(AT, Some((x, y)));
        assert_eq!(t.drop_target(), None, "nor a folder");
        let (x, y) = at("mix.m3u8");
        t.carry_over(AT, Some((x, y)));
        t.carry_over(AT, None);
        assert_eq!(t.drop_target(), None, "and the mouse that leaves the list leaves it");
        assert_eq!(t.carry_verdict(), None, "with nothing said");
        t.carry_over(AT, Some((x, y)));
        t.carry_ended();
        assert_eq!(t.drop_target(), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_double_click_on_a_file_plays_or_enqueues_it() {
        let (root, mut t) = music("open");
        let p = Parts::new(AT, false);
        let (x, y) = row(&p, 1);
        let re = t.press(AT, x, y, false, false, true);
        assert_eq!(re.run, Some(Command::LibraryOpen));
        assert_eq!(t.picked(), [root.join("a.mp3").to_string_lossy().into_owned()]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_headers_sort_and_a_second_click_turns_the_order_round() {
        let (root, mut t) = music("sort");
        let p = Parts::new(AT, false);
        let name_header = (p.table.header.x + 5, p.table.header.y + 2);
        assert_eq!(t.sort, None, "no arrow until a header is pressed");
        t.press(AT, name_header.0, name_header.1, false, false, false);
        assert_eq!((names(&t), t.sort), (vec!["Albums", "a", "Z"], Some((SortBy::Name, false))), "A to Z first");
        t.press(AT, name_header.0, name_header.1, false, false, false);
        assert_eq!(names(&t), ["Albums", "Z", "a"], "then Z to A, the folder still first");
        t.press(AT, name_header.0, name_header.1, false, false, false);
        assert_eq!(names(&t), ["Albums", "a", "Z"], "A to Z again");
        // Date: the newest first, then the oldest.
        let old = std::fs::File::options().write(true).open(root.join("a.mp3")).unwrap();
        old.set_modified(SystemTime::now() - std::time::Duration::from_secs(86_400 * 30)).unwrap();
        let date = Parts::new(AT, false);
        let cols = FolderTree::columns(date.table.rows, PX);
        let (_, dx, _) = cols[1];
        t.press(AT, dx + 3, date.table.header.y + 2, false, false, false);
        assert_eq!(names(&t), ["Albums", "Z", "a"], "newest first");
        t.press(AT, dx + 3, date.table.header.y + 2, false, false, false);
        assert_eq!(names(&t), ["Albums", "a", "Z"], "oldest first");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn what_is_picked_is_what_plays() {
        let (root, mut t) = music("picked");
        let all = |t: &FolderTree| t.picked().iter().map(|p| label(p)).collect::<Vec<_>>();
        assert_eq!(all(&t), ["a.mp3", "Z.MP3"], "none picked: the files shown");
        let p = Parts::new(AT, false);
        let (x, y) = row(&p, 0);
        t.press(AT, x, y, false, false, false);
        t.release(AT, x, y);
        assert_eq!(all(&t), ["Albums"], "a folder is passed on whole");
        let (x, y) = row(&p, 2);
        t.press(AT, x, y, true, false, false);
        assert_eq!(all(&t), ["Albums", "a.mp3", "Z.MP3"], "shift picks the range");
        t.select_all();
        assert_eq!(all(&t).len(), 3);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_left_list_keeps_the_added_folders_and_a_click_shows_one() {
        let (root, mut t) = music("roots");
        let other = root.join("Albums");
        assert!(t.add_root(&other.to_string_lossy()));
        assert!(!t.add_root(&other.to_string_lossy()), "not twice");
        assert_eq!(names(&t), ["Live", "b"], "the folder just added is shown");
        let p = Parts::new(AT, false);
        t.press(AT, p.views.x + 60, p.views.y + 2, false, false, false);
        assert_eq!(names(&t), ["Albums", "a", "Z"], "the first one again");
        let back = FolderTree::from_lines(&t.lines());
        assert_eq!(back.folders(), t.folders());
        let file = root.join("foldertree.txt");
        std::fs::write(
            &file,
            t.folders().join(
                "
",
            ),
        )
        .unwrap();
        assert_eq!(FolderTree::load(&file).folders(), t.folders(), "the old file is still read");
        assert_eq!(names(&back), ["Albums", "a", "Z"], "the first is shown at start");
        t.remove_root();
        assert_eq!(t.folders().len(), 1);
        assert_eq!(names(&t), ["Live", "b"]);
        t.remove_root();
        assert!(t.items.is_empty() && t.entries.is_empty() && t.folder().is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_keys_move_open_and_go_up() {
        let (root, mut t) = music("keys");
        assert_eq!(t.key(AT, Key::Down, false), (true, None));
        assert_eq!(t.key(AT, Key::Up, false), (true, None));
        // Shift+Enter on a folder: the other of play and enqueue, for all the folder holds.
        assert_eq!(t.key(AT, Key::Enter, true), (true, Some(Command::LibraryOpenOther)), "not gone into");
        assert_eq!(names(&t), ["Albums", "a", "Z"]);
        assert_eq!(t.picked().iter().map(|p| label(p)).collect::<Vec<_>>(), ["Albums"], "the folder, which expands to everything in it");
        assert_eq!(t.key(AT, Key::Enter, false), (true, None), "Enter on a folder goes in");
        assert_eq!(names(&t), ["..", "Live", "b"]);
        t.key(AT, Key::Down, false);
        t.key(AT, Key::Down, false);
        assert_eq!(t.key(AT, Key::Enter, false), (true, Some(Command::LibraryOpen)), "on a file it plays");
        assert_eq!(t.key(AT, Key::Enter, true), (true, Some(Command::LibraryOpenOther)));
        assert_eq!(t.key(AT, Key::Char('x'), false), (false, None), "no search here");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_track_in_the_bookmarks_folder_can_be_taken_out_of_the_bookmarks_and_the_folder_has_a_proper_name() {
        use crate::model::AddMode;
        let mut m = crate::model::Model::for_tests();
        m.set_library_type(true);
        m.library.tree.set_items(vec![Item::Folder { path: BOOKMARKS.into(), name: String::new(), child: false }]);
        m.add_now(vec!["/music/1.mp3".into(), "/music/2.mp3".into()], AddMode::Append);
        m.playlist.select_range(0, 1);
        m.exec(Command::BookmarkSelected);
        assert_eq!(m.bookmarks_len(), 2);
        let label = |m: &crate::model::Model, starts: &str| m.library_menu().into_iter().map(|i| i.label).find(|l| l.starts_with(starts));
        // The left column: the folder is called Bookmarks, not by its inner path.
        let (x, y) = left(0, 60);
        m.library.press_right(AT, x, y);
        assert_eq!(label(&m, "Remove “").as_deref(), Some("Remove “Bookmarks” from the list"));
        assert!(label(&m, "Remove from").is_none(), "nothing to take out of the bookmarks there");
        // The middle column: a track of the folder.
        let p = Parts::new(AT, false);
        let (x, y) = row(&p, 0);
        m.library.press_right(AT, x, y);
        assert_eq!(label(&m, "Remove from").as_deref(), Some("Remove from Bookmarks"));
        assert!(label(&m, "Remove “").is_none(), "and not the folder");
        m.exec(Command::LibraryRemoveBookmark);
        assert_eq!(m.bookmarks_len(), 1, "the track picked is out of the bookmarks");
        assert_eq!(m.library.tree.jump_rows().len(), 1, "and out of the list");
    }

    #[test]
    fn remove_folder_is_in_the_menu_of_the_left_column_only() {
        let mut m = crate::model::Model::for_tests();
        let (root, _) = music("menu-remove");
        m.set_library_type(true);
        m.library_add_folder(&root.to_string_lossy());
        let has_remove = |m: &crate::model::Model| m.library_menu().iter().any(|i| i.label.starts_with("Remove"));
        let (x, y) = left(0, 60);
        m.library.press_right(AT, x, y);
        assert!(has_remove(&m), "a right click on a folder of the left column");
        let p = Parts::new(AT, false);
        // Empty space under the folders of the left column.
        m.library.press_right(AT, p.views.x + 20, p.views.y + 8 * p.row_h);
        assert!(has_remove(&m), "and on empty space there");
        // A row of the middle column.
        let (x, y) = row(&p, 1);
        m.library.press_right(AT, x, y);
        assert!(!has_remove(&m), "but not on a track in the middle column");
        m.library.press_right(AT, p.table.rows.x + 20, p.table.rows.y + 12 * p.row_h);
        assert!(!has_remove(&m), "nor on empty space there");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_model_adds_removes_and_keeps_the_folders_of_the_tree() {
        let mut m = crate::model::Model::for_tests();
        let (root, _) = music("model");
        m.set_library_type(true);
        assert!(m.library.tree_mode);
        m.library_add_folder(&root.to_string_lossy());
        assert_eq!(m.library.folder(), Some(root.to_string_lossy().as_ref()));
        assert_eq!(m.library.picked().len(), 2, "no tags read: the two files by name");
        let saved = m.config.folder_tree().expect("kept in the ini file");
        assert_eq!(saved, [format!("folder|0||{}", root.to_string_lossy())]);
        m.library_add_folder(&root.to_string_lossy());
        assert_eq!(m.library.tree.folders().len(), 1, "not twice");
        assert!(m.library.lib.folders.is_empty(), "the tag library is left alone");
        m.library_rescan();
        m.exec(Command::LibraryRemoveFolder);
        assert!(m.library.tree.items.is_empty());
        assert_eq!(m.config.folder_tree(), Some(vec![]), "an empty tree is saved too");
        let menu = m.library_menu();
        assert!(menu.iter().any(|i| format!("{i:?}").contains("Add folder")));
        let _ = std::fs::remove_dir_all(root);
    }

    /// Where the left list's row `n` is, a few pixels in from its left edge or at `dx`.
    fn left(n: usize, dx: i32) -> (i32, i32) {
        let p = Parts::new(AT, false);
        (p.views.x + dx, p.views.y + n as i32 * p.row_h + 2)
    }

    #[test]
    fn a_folder_opens_out_in_the_left_list_to_the_folders_inside_it() {
        let (root, mut t) = music("opens-out");
        let (albums, live) =
            (root.join("Albums").to_string_lossy().into_owned(), root.join("Albums").join("Live").to_string_lossy().into_owned());
        assert_eq!(t.left_rows(), [LeftRow::Item(0)], "closed at first");
        assert!(t.row_has_kids(&LeftRow::Item(0)), "a folder shows an arrow until it is known to hold no folders");
        // A click on the arrow opens it out and shows no other folder.
        let before = t.current().map(Path::to_path_buf);
        let (x, y) = left(0, 6);
        t.press(AT, x, y, false, false, false);
        assert_eq!(t.left_rows().len(), 2, "Albums is under it");
        assert_eq!(t.current().map(Path::to_path_buf), before, "the arrow does not change the folder on screen");
        let sub = LeftRow::Sub { path: albums.clone(), root: 0, depth: 1 };
        assert_eq!(t.left_rows()[1], sub);
        assert_eq!(t.row_indent(&sub), SUB_INDENT);
        // A click on its name shows it; Play and Enqueue take all of it.
        let (x, y) = left(1, 60);
        t.press(AT, x, y, false, false, false);
        assert_eq!(t.current(), Some(Path::new(&albums)));
        assert_eq!(names(&t), ["..", "Live", "b"]);
        assert_eq!(t.picked(), std::slice::from_ref(&albums), "the folder clicked in the left list, all of it");
        assert_eq!(t.current_row(&t.left_rows()), Some(1), "the opened folder is the lit one");
        // Open out one further, then fold the first in again: both go.
        let live_row = LeftRow::Sub { path: live.clone(), root: 0, depth: 2 };
        t.toggle_row(&sub);
        assert_eq!(t.left_rows()[2], live_row);
        t.toggle_row(&LeftRow::Item(0));
        assert_eq!(t.left_rows(), [LeftRow::Item(0)], "folding the top in hides what is under it");
        assert_eq!(t.current_row(&t.left_rows()), Some(0), "the added folder is lit while its folder is out of sight");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_double_click_on_a_folder_in_the_left_list_opens_it_out_and_folds_it_in() {
        let (root, mut t) = music("double-left");
        assert_eq!(t.left_rows().len(), 1, "closed at first");
        let (x, y) = left(0, 60);
        t.press(AT, x, y, false, false, false);
        t.press(AT, x, y, false, false, true);
        assert_eq!(t.left_rows().len(), 2, "the double click opened it out");
        t.press(AT, x, y, false, false, false);
        t.press(AT, x, y, false, false, true);
        assert_eq!(t.left_rows().len(), 1, "and the next one folded it in");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_without_folders_loses_its_arrow_and_hidden_ones_do_not_count() {
        let (root, mut t) = music("no-kids");
        std::fs::create_dir_all(root.join("Albums/.cache")).unwrap();
        t.toggle_row(&LeftRow::Item(0));
        let albums = t.left_rows()[1].clone();
        t.toggle_row(&albums);
        let kids: Vec<_> = t.left_rows().iter().filter_map(|r| t.row_path(r)).map(|p| label(&p)).collect();
        assert_eq!(kids, [label(&root.to_string_lossy()), "Albums".to_string(), "Live".to_string()], "no hidden folder");
        let live = t.left_rows()[2].clone();
        t.toggle_row(&live);
        assert!(!t.row_has_kids(&live), "Live holds no folders: no arrow");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_arrow_keys_open_fold_and_walk_the_folders_of_the_left_list() {
        let (root, mut t) = music("left-keys");
        t.focus = Some(List::Views);
        t.key(AT, Key::Right, false);
        assert_eq!(t.left_rows().len(), 2, "Right opens the folder out");
        t.key(AT, Key::Down, false);
        assert_eq!(t.current().map(label_of), Some("Albums".to_string()), "Down goes into the opened folder");
        t.key(AT, Key::Right, false);
        assert_eq!(t.left_rows().len(), 3);
        t.key(AT, Key::Left, false);
        assert_eq!(t.left_rows().len(), 2, "Left folds it in");
        t.key(AT, Key::Left, false);
        assert_eq!(t.current().map(label_of), Some(label(&root.to_string_lossy())), "Left again goes to the folder it is in");
        t.key(AT, Key::Left, false);
        assert_eq!(t.left_rows().len(), 1, "and folds that in");
        let _ = std::fs::remove_dir_all(root);
    }

    fn label_of(p: &Path) -> String {
        label(&p.to_string_lossy())
    }

    #[test]
    fn what_is_opened_out_is_remembered_with_the_rest() {
        let (root, mut t) = music("remember");
        t.toggle_row(&LeftRow::Item(0));
        let state = t.state();
        let get = |k: &str| state.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
        let lines = t.lines();
        let mut back = FolderTree::from_lines(&lines);
        back.restore(&get);
        assert_eq!(back.left_rows().len(), 2, "Albums is open again");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn back_forward_and_up_walk_through_the_folders_gone_through() {
        let (root, mut t) = music("nav");
        let albums = root.join("Albums").to_string_lossy().into_owned();
        let live = root.join("Albums").join("Live").to_string_lossy().into_owned();
        assert!(!t.can_back() && !t.can_forward() && !t.can_up(), "at the folder added, nothing before or above");
        assert_eq!(t.path_text(), root.to_string_lossy());
        t.enter(&albums);
        t.enter(&live);
        assert!(t.can_back() && t.can_up());
        t.up();
        assert_eq!(t.path_text(), albums, "up is the folder above");
        t.back();
        assert_eq!(t.path_text(), live, "back is where it was before going up");
        t.back();
        assert_eq!(t.path_text(), albums);
        assert!(t.can_forward());
        t.forward();
        assert_eq!(t.path_text(), live);
        t.back();
        t.enter(&root.to_string_lossy());
        assert!(!t.can_forward(), "going somewhere new forgets what was ahead");
        // Back to a folder added that has gone from the list is skipped.
        let other = root.join("Albums");
        assert!(t.add_root(&other.to_string_lossy()));
        t.remove_root();
        t.back();
        assert!(t.folder().is_some());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_filter_keeps_the_rows_with_the_text_in_their_name_in_any_case_and_the_way_up() {
        let (root, mut t) = music("filter");
        assert_eq!(names(&t), ["Albums", "a", "Z"]);
        t.set_filter("z".into());
        assert_eq!(names(&t), ["Z"], "any case, files and folders alike");
        t.set_filter("ALB".into());
        assert_eq!(names(&t), ["Albums"]);
        let albums = root.join("Albums").to_string_lossy().into_owned();
        t.enter(&albums);
        t.set_filter("b".into());
        assert_eq!(names(&t), ["..", "b"], "the way up stays, and the filter follows into the folder");
        assert_eq!(t.summary().1, "1 file");
        t.set_filter(String::new());
        assert_eq!(names(&t), ["..", "Live", "b"], "no filter shows all again");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn dates_are_written_as_a_day_without_the_time() {
        let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let text = date_text(at);
        assert_eq!(text.len(), 10, "{text}");
        assert!(text.starts_with("2023-11-1"), "{text}");
    }

    #[test]
    fn the_search_bars_show_only_what_matches_and_the_pick_can_be_found_again() {
        let (root, mut t) = music("find");
        assert_eq!(t.entries.len(), 3, "Albums, a and Z");
        // The right list: only the matches, the first marked.
        t.set_find_filter("z");
        assert_eq!(names(&t), ["Z"]);
        let path = t.marked_path().expect("the first match is marked");
        assert!(path.to_lowercase().ends_with("z.mp3"));
        // Closing it brings the rest back, and the pick can be marked again.
        t.set_filter(String::new());
        assert_eq!(t.entries.len(), 3);
        assert_eq!(t.marked_path(), None, "the list is read again, nothing is marked");
        t.mark_path(&path);
        assert_eq!(t.marked_path(), Some(path));
        // The left list: the folders that match.
        assert_eq!(t.left_rows().len(), 1);
        t.set_left_filter("nothing like it");
        assert!(t.left_rows().is_empty());
        t.set_left_filter("FOLDERTREE find");
        assert_eq!(t.left_rows().len(), 1, "every word, in any case");
        t.set_left_filter("");
        assert_eq!(t.left_rows().len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_portable_music_folder_comes_last_when_it_has_music_and_is_kept_as_a_token() {
        let base = std::env::temp_dir().join(format!("tr3wave-portable-tree-{}", std::process::id()));
        let dir = base.join("PortableMusic");
        std::fs::create_dir_all(&dir).unwrap();
        tr3wave_core::portable::set_music_dir_for_tests(Some(dir.clone()));
        let mut t = FolderTree::from_lines(&["folder|0||/m/one".to_string(), "folder|0||/m/two".to_string()]);
        t.add_portable_music(&dir, false);
        assert_eq!(t.items.len(), 2, "no music in it: not shown");
        std::fs::write(dir.join("a.mp3"), b"x").unwrap();
        t.add_portable_music(&dir, true);
        assert_eq!(t.items.len(), 2, "taken out on purpose: it stays out");
        t.add_portable_music(&dir, false);
        assert_eq!(t.items.len(), 3);
        assert!(t.items[2].is_portable() || matches!(&t.items[2], Item::Folder { path, .. } if path == &dir.to_string_lossy()));
        assert_eq!(t.items[2].label(), "PortableMusic", "named after the folder");
        t.add_portable_music(&dir, false);
        assert_eq!(t.items.len(), 3, "not twice");
        tr3wave_core::portable::set_music_dir_for_tests(None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_portable_folder_is_written_as_a_token_and_read_as_where_the_program_is() {
        let Some(dir) = tr3wave_core::portable::music_dir() else { return };
        let item = Item::Folder { path: dir.to_string_lossy().into_owned(), name: "My music".into(), child: false };
        assert!(item.is_portable());
        assert_eq!(item.line(), "folder|0|My music|tr3wave:portable", "no path in the file");
        assert_eq!(Item::parse(&item.line()), Some(item), "and the folder beside the program when it is read");
    }
}
