//! Copy playlist to device: every file of the playlist is copied to a folder the user picks, either
//! under its own name or with its place in the playlist in front of the name (`001_`, `002_` …), so
//! a player that sorts by name plays them in the order of the playlist. The copying runs on a thread
//! of its own; a window shows how far it has come and can stop it.

use crate::dialogs::DialogKind;
use crate::model::{AppEvent, Model, UiReq};
use crate::panels::{Act, PanelKind};
use crate::widgets::{Event, Form, Rect, Widget};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// How a copy running on its own thread reports.
#[derive(Debug)]
pub enum CopyEvent {
    /// The number of files done.
    Progress(usize),
    Done(Summary),
}

/// How a copy ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    pub copied: usize,
    pub failed: usize,
    /// Files that already were where they were to be copied to (the same file): left alone.
    pub skipped: usize,
    pub total: usize,
    pub cancelled: bool,
}

/// Where the copy is.
#[derive(Debug, Default, Clone)]
pub enum CopyState {
    #[default]
    Idle,
    Running {
        done: usize,
        total: usize,
        /// Set to stop after the file under way.
        cancel: Arc<AtomicBool>,
    },
    Finished(Summary),
}

impl CopyState {
    pub fn is_running(&self) -> bool {
        matches!(self, CopyState::Running { .. })
    }
}

/// The name each of `files` gets in the folder it is copied to. With `numbered` the name starts with the
/// file's place in the list (at least three digits); otherwise it stays, and a second file of a name already
/// taken gets ` (2)`, ` (3)` … before its extension, so that none is written over another.
pub fn names(files: &[PathBuf], numbered: bool) -> Vec<String> {
    let width = files.len().to_string().len().max(3);
    let mut taken: HashSet<String> = HashSet::new();
    files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let own = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
            if numbered {
                return format!("{:0width$}_{own}", i + 1);
            }
            let (stem, ext) = match own.rfind('.') {
                Some(dot) if dot > 0 => (&own[..dot], &own[dot..]),
                _ => (own.as_str(), ""),
            };
            let mut name = own.clone();
            let mut n = 2;
            while !taken.insert(name.to_lowercase()) {
                name = format!("{stem} ({n}){ext}");
                n += 1;
            }
            name
        })
        .collect()
}

/// Whether `a` and `b` are the same file on disk.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Copies `files` into `dir` under `names`, telling `progress` how many are done. Stops before the next file
/// when `cancel` is set. A file that cannot be copied is counted and the rest go on.
pub fn copy_all(files: &[PathBuf], names: &[String], dir: &Path, cancel: &AtomicBool, progress: &dyn Fn(usize)) -> Summary {
    let mut sum = Summary { total: files.len(), ..Default::default() };
    if let Err(e) = std::fs::create_dir_all(dir) {
        log::warn!("cannot make {}: {e}", dir.display());
        sum.failed = files.len();
        return sum;
    }
    for (i, (src, name)) in files.iter().zip(names).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            sum.cancelled = true;
            break;
        }
        let dest = dir.join(name);
        if same_file(src, &dest) {
            sum.skipped += 1;
        } else {
            match std::fs::copy(src, &dest) {
                Ok(_) => sum.copied += 1,
                Err(e) => {
                    log::warn!("cannot copy {} to {}: {e}", src.display(), dest.display());
                    sum.failed += 1;
                }
            }
        }
        progress(i + 1);
    }
    sum
}

impl Model {
    /// The playlist's files that are on disk, in the order of the playlist (web addresses have no file).
    pub fn playlist_files(&self) -> Vec<PathBuf> {
        self.playlist
            .entries()
            .iter()
            .filter(|e| !tr3wave_core::playlist::is_url(&e.location))
            .map(|e| PathBuf::from(&e.location))
            .filter(|p| p.is_file())
            .collect()
    }

    /// Opens the Copy playlist to device window, unless there is nothing to copy.
    pub fn copy_to_device(&mut self) {
        if self.copy.is_running() || !self.playlist_files().is_empty() {
            self.ui.push(UiReq::Panel(PanelKind::CopyToDevice));
        } else {
            self.flash("NO FILES IN THE PLAYLIST TO COPY");
        }
    }

    /// Starts copying the playlist to `dir`; the folder and the way of naming are remembered.
    pub fn start_copy(&mut self, dir: &str, numbered: bool) {
        let dir = dir.trim();
        if self.copy.is_running() || dir.is_empty() {
            return;
        }
        self.settings_mut().copy_dir = dir.to_string();
        self.settings_mut().copy_numbered = numbered;
        let files = self.playlist_files();
        if files.is_empty() {
            return self.flash("NO FILES IN THE PLAYLIST TO COPY");
        }
        let (names, dir, events, cancel, total) =
            (names(&files, numbered), PathBuf::from(dir), self.events.clone(), Arc::new(AtomicBool::new(false)), files.len());
        let stop = cancel.clone();
        let spawned = std::thread::Builder::new().name("tr3wave-copy".into()).spawn(move || {
            let sum = copy_all(&files, &names, &dir, &stop, &|done| {
                events.send(AppEvent::Copy(CopyEvent::Progress(done)));
            });
            events.send(AppEvent::Copy(CopyEvent::Done(sum)));
        });
        match spawned {
            Ok(_) => self.copy = CopyState::Running { done: 0, total, cancel },
            Err(e) => log::warn!("cannot start copying: {e}"),
        }
    }

    pub fn on_copy(&mut self, ev: CopyEvent) {
        match ev {
            CopyEvent::Progress(now) => {
                if let CopyState::Running { done, .. } = &mut self.copy {
                    *done = now;
                }
            }
            CopyEvent::Done(sum) => self.copy = CopyState::Finished(sum),
        }
    }

    /// Stops the copy under way after the file it is on.
    pub fn cancel_copy(&self) {
        if let CopyState::Running { cancel, .. } = &self.copy {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// What the status line of the window says.
fn status_text(state: &CopyState, files: usize) -> String {
    match state {
        CopyState::Idle => match files {
            1 => "1 file in the playlist.".into(),
            n => format!("{n} files in the playlist."),
        },
        CopyState::Running { cancel, .. } if cancel.load(Ordering::Relaxed) => "Stopping after the file under way…".into(),
        CopyState::Running { done, total, .. } => format!("Copying: {done} of {total} files"),
        CopyState::Finished(s) => {
            let mut text = if s.cancelled {
                format!("Stopped: {} of {} files copied", s.copied, s.total)
            } else {
                format!("Done: {} of {} files copied", s.copied, s.total)
            };
            if s.failed > 0 {
                text += &format!(", {} failed", s.failed);
            }
            if s.skipped > 0 {
                text += &format!(", {} already there", s.skipped);
            }
            text
        }
    }
}

/// What the window shows, to draw only on a change.
#[derive(Default, PartialEq)]
struct View {
    heading: String,
    status: String,
    start_label: String,
    can_start: bool,
    cancel_label: &'static str,
    preview: Vec<(String, String)>,
}

/// The Copy playlist to device window.
pub struct CopyPanel {
    pub(crate) form: Form<Act>,
    heading: usize,
    path: usize,
    #[allow(dead_code)] // read by the tests
    naming: usize,
    preview: usize,
    status: usize,
    start: usize,
    cancel: usize,
    /// The files of the playlist, read again when the playlist changes.
    files: Vec<PathBuf>,
    seen_list: Option<u64>,
    /// The first files as they are named under each rule: (before, after) for keeping the names, then for the order.
    examples: [Vec<(String, String)>; 2],
    /// The files get their place in the playlist in front of the name.
    numbered: bool,
    /// The folder of the settings the field last took from them (a folder picked in the dialog arrives there).
    seen_dir: String,
    shown: View,
}

impl CopyPanel {
    pub fn new(model: &Model) -> CopyPanel {
        // Margins of 28 all round; the groups are 22 to 24 apart.
        let (w, pad) = (560, 28);
        let inner = w - 2 * pad;
        let mut form = Form::new(w, 430);
        let heading = form.add(Rect::new(pad, 26, inner, 24), Widget::Heading { text: String::new() });
        form.add(Rect::new(pad, 54, inner, 20), Widget::Label { text: "Pick a folder, then how the files are named.".into(), dim: true });
        form.add(Rect::new(pad, 96, inner, 16), Widget::Label { text: "SAVE TO".into(), dim: true });
        let dir = model.settings().copy_dir.clone();
        let browse = 96;
        let path = form.add(Rect::new(pad, 118, inner - browse - 8, 38), Widget::Input { text: dir.clone(), cursor: dir.chars().count() });
        form.add(
            Rect::new(w - pad - browse, 118, browse, 38),
            Widget::Button { label: "Browse…".into(), action: Act::CopyBrowse, default: false },
        );
        form.add(Rect::new(pad, 180, inner, 16), Widget::Label { text: "FILE NAMES".into(), dim: true });
        let numbered = model.settings().copy_numbered;
        let naming = form.add(
            Rect::new(pad, 202, inner, 44),
            Widget::Tabs {
                labels: vec!["Keep filenames".into(), "Playlist order".into()],
                selected: numbered as usize,
                action: Act::CopyNaming,
            },
        );
        let preview = form.add(Rect::new(pad, 258, inner, 64), Widget::Preview { lines: vec![] });
        let status = form.add(Rect::new(pad, 336, inner, 20), Widget::Label { text: String::new(), dim: true });
        let cancel =
            form.add(Rect::new(w - pad - 96, 368, 96, 38), Widget::Button { label: "Cancel".into(), action: Act::Close, default: false });
        let start = form.add(
            Rect::new(w - pad - 96 - 10 - 160, 368, 160, 38),
            Widget::Button { label: "Copy files".into(), action: Act::CopyStart, default: true },
        );
        let mut p = CopyPanel {
            form,
            heading,
            path,
            naming,
            preview,
            status,
            start,
            cancel,
            files: vec![],
            seen_list: None,
            examples: Default::default(),
            numbered,
            seen_dir: dir,
            shown: View::default(),
        };
        p.sync(model);
        p
    }

    /// Whether a folder is named: only then can the copying start.
    fn has_folder(&self) -> bool {
        !self.form.text(self.path).trim().is_empty()
    }

    pub fn handle(&mut self, ev: Event<Act>, model: &mut Model) -> bool {
        match ev {
            Event::Picked(Act::CopyNaming, n) => {
                self.numbered = n == 1;
                model.settings_mut().copy_numbered = self.numbered;
            }
            Event::Clicked(Act::CopyBrowse) => model.request_dialog(DialogKind::CopyTarget),
            Event::Clicked(Act::CopyStart) => {
                if self.has_folder() && !model.copy.is_running() {
                    let dir = self.form.text(self.path).to_string();
                    model.start_copy(&dir, self.numbered);
                }
            }
            // Cancel stops a copy under way; with none, it closes the window.
            Event::Clicked(_) | Event::Cancel => {
                if model.copy.is_running() {
                    model.cancel_copy();
                } else {
                    return false;
                }
            }
            _ => {}
        }
        self.sync(model);
        true
    }

    /// Follows the model and the field; returns whether the window needs drawing again.
    pub fn refresh(&mut self, model: &Model) -> bool {
        // A folder picked in the dialog arrives in the settings.
        let now = &model.settings().copy_dir;
        if *now != self.seen_dir {
            self.seen_dir = now.clone();
            self.form.set_text(self.path, now);
        }
        self.sync(model)
    }

    /// Reads the playlist's files again, and what the first of them are called under each rule.
    fn read_files(&mut self, model: &Model) {
        self.files = model.playlist_files();
        self.seen_list = Some(model.pl_dirty);
        for (numbered, out) in self.examples.iter_mut().enumerate() {
            let after = names(&self.files, numbered == 1);
            *out = self
                .files
                .iter()
                .zip(after)
                .take(2)
                .map(|(f, to)| (f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), to))
                .collect();
        }
    }

    fn sync(&mut self, model: &Model) -> bool {
        if self.seen_list != Some(model.pl_dirty) {
            self.read_files(model);
        }
        let n = self.files.len();
        let running = model.copy.is_running();
        let now = View {
            heading: match n {
                1 => "1 song to copy".into(),
                n => format!("{n} songs to copy"),
            },
            status: status_text(&model.copy, n),
            start_label: if n == 1 { "Copy 1 file".into() } else { format!("Copy {n} files") },
            can_start: self.has_folder() && !running,
            cancel_label: if matches!(model.copy, CopyState::Finished(_)) { "Close" } else { "Cancel" },
            preview: self.examples[self.numbered as usize].clone(),
        };
        if now == self.shown {
            return false;
        }
        self.form.set_label(self.heading, now.heading.clone());
        self.form.set_label(self.status, now.status.clone());
        self.form.set_label(self.start, now.start_label.clone());
        self.form.set_disabled(self.start, !now.can_start);
        self.form.set_label(self.cancel, now.cancel_label.into());
        self.form.set_lines(self.preview, now.preview.clone());
        self.shown = now;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::{Panel, PanelKind};
    use tr3wave_core::playlist::Entry;

    /// Picks segment `n` of the row that names the files.
    fn pick(p: &mut Panel, m: &mut Model, n: i32) -> bool {
        let i = (0..).find(|&i| matches!(p.form().widget(i), Widget::Tabs { .. })).unwrap();
        let r = p.form().rect(i);
        let ev = p.form_mut().mouse_down(r.x + r.w * (2 * n + 1) / 4, r.y + r.h / 2, false);
        p.handle(ev, m)
    }

    /// Clicks the button or check box of `act`, as the mouse would.
    fn act(p: &mut Panel, m: &mut Model, act: Act) -> bool {
        let i = (0..)
            .find(|&i| matches!(p.form().widget(i), Widget::Button { action, .. } | Widget::Check { action, .. } if *action == act))
            .unwrap();
        let r = p.form().rect(i);
        let down = p.form_mut().mouse_down(r.x + 2, r.y + 2, false);
        let ev = if down == Event::None { p.form_mut().mouse_up(r.x + 2, r.y + 2) } else { down };
        p.handle(ev, m)
    }

    fn unique(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tr3wave-devcopy-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn filenames_stay_as_they_are_and_a_clash_gets_a_number() {
        let files = paths(&["/a/one.mp3", "/b/two.flac", "/c/one.mp3", "/d/ONE.mp3", "/e/noext", "/f/noext"]);
        assert_eq!(names(&files, false), ["one.mp3", "two.flac", "one (2).mp3", "ONE (3).mp3", "noext", "noext (2)"]);
    }

    #[test]
    fn playlist_order_puts_the_place_in_front() {
        let files = paths(&["/a/one.mp3", "/b/two.flac", "/a/one.mp3"]);
        assert_eq!(names(&files, true), ["001_one.mp3", "002_two.flac", "003_one.mp3"]);
        let many: Vec<PathBuf> = (0..1200).map(|i| PathBuf::from(format!("/m/{i}.mp3"))).collect();
        let n = names(&many, true);
        assert_eq!((n[0].as_str(), n[1199].as_str()), ("0001_0.mp3", "1200_1199.mp3"), "the numbers get wider with the list");
    }

    #[test]
    fn the_files_are_copied_and_a_missing_one_is_counted() {
        let (from, to) = (unique("from"), unique("to").join("deep"));
        std::fs::write(from.join("a.mp3"), b"aaa").unwrap();
        std::fs::write(from.join("b.mp3"), b"bbbb").unwrap();
        let files = vec![from.join("a.mp3"), from.join("gone.mp3"), from.join("b.mp3")];
        let seen = std::sync::Mutex::new(vec![]);
        let sum = copy_all(&files, &names(&files, true), &to, &AtomicBool::new(false), &|n| seen.lock().unwrap().push(n));
        assert_eq!((sum.copied, sum.failed, sum.skipped, sum.cancelled), (2, 1, 0, false));
        assert_eq!(*seen.lock().unwrap(), [1, 2, 3]);
        assert_eq!(std::fs::read(to.join("001_a.mp3")).unwrap(), b"aaa", "the folder was made");
        assert_eq!(std::fs::read(to.join("003_b.mp3")).unwrap(), b"bbbb");
        assert!(!to.join("002_gone.mp3").exists());
    }

    #[test]
    fn a_file_is_never_copied_onto_itself() {
        let dir = unique("self");
        std::fs::write(dir.join("a.mp3"), b"keep me").unwrap();
        let files = vec![dir.join("a.mp3")];
        let sum = copy_all(&files, &names(&files, false), &dir, &AtomicBool::new(false), &|_| {});
        assert_eq!((sum.copied, sum.skipped, sum.failed), (0, 1, 0));
        assert_eq!(std::fs::read(dir.join("a.mp3")).unwrap(), b"keep me", "not emptied");
    }

    #[test]
    fn a_stop_leaves_the_rest_and_says_so() {
        let (from, to) = (unique("stopfrom"), unique("stopto"));
        let files: Vec<PathBuf> = (0..4).map(|i| from.join(format!("{i}.mp3"))).collect();
        for f in &files {
            std::fs::write(f, b"x").unwrap();
        }
        let cancel = AtomicBool::new(false);
        let sum = copy_all(&files, &names(&files, false), &to, &cancel, &|done| {
            if done == 2 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert!(sum.cancelled && sum.copied == 2, "{sum:?}");
        assert!(to.join("1.mp3").exists() && !to.join("2.mp3").exists());
        assert_eq!(status_text(&CopyState::Finished(sum), 4), "Stopped: 2 of 4 files copied");
    }

    fn model_with_files(tag: &str, n: usize) -> (Model, PathBuf) {
        let dir = unique(tag);
        let mut m = Model::for_tests();
        for i in 0..n {
            let f = dir.join(format!("song{i}.mp3"));
            std::fs::write(&f, format!("song {i}")).unwrap();
            m.playlist.push(Entry::new(f.to_string_lossy().into_owned()));
        }
        (m, dir)
    }

    #[test]
    fn the_window_opens_only_with_something_to_copy() {
        let mut m = Model::for_tests();
        m.exec(tr3wave_core::Command::PlCopyToDevice);
        assert!(!m.ui.iter().any(|r| matches!(r, UiReq::Panel(PanelKind::CopyToDevice))), "an empty playlist has nothing to copy");
        let (mut m, _) = model_with_files("opens", 2);
        m.exec(tr3wave_core::Command::PlCopyToDevice);
        assert!(m.ui.iter().any(|r| matches!(r, UiReq::Panel(PanelKind::CopyToDevice))));
    }

    #[test]
    fn copy_files_is_grey_until_a_folder_is_named_and_the_choices_exclude_each_other() {
        let (mut m, dir) = model_with_files("panel", 3);
        let mut p = Panel::open(PanelKind::CopyToDevice, &m);
        let Panel::Copy(c) = &mut p else { panic!("not the copy window") };
        assert!(c.form.is_disabled(c.start), "no folder: grey");
        assert!(!c.numbered, "filenames are kept to begin with");
        assert_eq!(c.shown.preview[0], ("song0.mp3".to_string(), "song0.mp3".to_string()));
        assert_eq!(c.shown.heading, "3 songs to copy");
        assert_eq!(c.shown.start_label, "Copy 3 files");
        assert!(act(&mut p, &mut m, Act::CopyStart), "the window stays");
        assert!(matches!(m.copy, CopyState::Idle));
        let Panel::Copy(c) = &mut p else { unreachable!() };
        c.form.set_text(c.path, &dir.join("out").to_string_lossy());
        c.sync(&m);
        assert!(!c.form.is_disabled(c.start), "a folder is named: it can start");
        pick(&mut p, &mut m, 1);
        let Panel::Copy(c) = &p else { unreachable!() };
        assert!(c.numbered && matches!(c.form.widget(c.naming), Widget::Tabs { selected: 1, .. }));
        assert_eq!(c.shown.preview[1], ("song1.mp3".to_string(), "002_song1.mp3".to_string()), "the preview shows the rule");
        pick(&mut p, &mut m, 0);
        let Panel::Copy(c) = &p else { unreachable!() };
        assert!(!c.numbered && c.shown.preview[1].1 == "song1.mp3");
        pick(&mut p, &mut m, 1);
        assert!(m.settings().copy_numbered, "remembered");
    }

    #[test]
    fn copy_files_copies_in_playlist_order_and_cancel_closes() {
        let (mut m, dir) = model_with_files("run", 3);
        let out = dir.join("out");
        let mut p = Panel::open(PanelKind::CopyToDevice, &m);
        let Panel::Copy(c) = &mut p else { panic!() };
        c.form.set_text(c.path, &out.to_string_lossy());
        pick(&mut p, &mut m, 1);
        assert!(act(&mut p, &mut m, Act::CopyStart), "the window stays while it works");
        assert!(m.copy.is_running());
        assert_eq!(m.settings().copy_dir, out.to_string_lossy());
        // The thread's events go to a sink here: wait for the files, then take the result in by hand.
        for _ in 0..200 {
            if out.join("003_song2.mp3").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        for n in 1..=3 {
            assert_eq!(std::fs::read_to_string(out.join(format!("00{n}_song{}.mp3", n - 1))).unwrap(), format!("song {}", n - 1));
        }
        m.on_copy(CopyEvent::Done(Summary { copied: 3, total: 3, ..Default::default() }));
        assert!(p.refresh(&m), "the window shows the end");
        let Panel::Copy(c) = &p else { unreachable!() };
        assert_eq!(c.shown.status, "Done: 3 of 3 files copied");
        assert!(!act(&mut p, &mut m, Act::Close), "Close closes it");
    }

    #[test]
    fn a_folder_picked_in_the_dialog_shows_in_the_field() {
        let (mut m, dir) = model_with_files("pick", 1);
        let mut p = Panel::open(PanelKind::CopyToDevice, &m);
        assert!(act(&mut p, &mut m, Act::CopyBrowse));
        assert!(matches!(m.ui.last(), Some(UiReq::Dialog(DialogKind::CopyTarget, _))));
        m.on_dialog(crate::dialogs::DialogResult { kind: DialogKind::CopyTarget, values: vec![dir.to_string_lossy().into_owned()] });
        assert!(p.refresh(&m));
        let Panel::Copy(c) = &p else { unreachable!() };
        assert_eq!(c.form.text(c.path), dir.to_string_lossy());
        assert!(!c.form.is_disabled(c.start));
    }

    #[test]
    fn both_playlist_menus_and_tools_have_it() {
        let m = Model::for_tests();
        assert!(m.playlist_row_menu().iter().any(|i| i.label == "Copy playlist to device…"));
        for menu in [crate::shellmenu::playlist_menu(&m, false), crate::shellmenu::playlist_menu(&m, true), crate::shellmenu::items(&m, 4)]
        {
            assert!(menu.iter().any(|i| i.label == "Copy playlist to device…"));
        }
    }
}
