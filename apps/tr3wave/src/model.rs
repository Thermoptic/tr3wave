//! Application state and command handling, independent of windowing.

use crate::cli::Remote;
use crate::dialogs::{DialogKind, DialogResult, Request};
use crate::menu::{MenuAction, MenuItem};
use crate::panels::PanelKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tr3wave_audio::formats::Decoders;
use tr3wave_audio::source::{Context, Sources};
use tr3wave_audio::{Engine, EngineCmd, EngineEvent, EqSettings, PlayState, ReplayGainSettings, StreamInfo};
use tr3wave_core::atf::Format;
use tr3wave_core::config::{Config, Paths, Settings};
use tr3wave_core::eqf::{self, Preset};
use tr3wave_core::history::{self, History, Played};
use tr3wave_core::meta::TrackMeta;
use tr3wave_core::playlist::{is_url, Entry, Playlist, SortKey};
use tr3wave_core::plformats::{self, Item};
use tr3wave_core::replaygain::Scanned;
use tr3wave_core::text::format_duration_ms;
use tr3wave_core::Command;
use winit::event_loop::EventLoopProxy;

/// Where background threads send their results. Headless rendering has
/// no event loop, so its sink drops everything.
#[derive(Clone)]
pub struct Events(Option<EventLoopProxy<AppEvent>>);

impl Events {
    /// Returns false once nobody is listening (or never was).
    pub fn send(&self, ev: AppEvent) -> bool {
        self.0.as_ref().is_some_and(|p| p.send_event(ev).is_ok())
    }
}

/// Events delivered to the UI thread.
#[derive(Debug)]
pub enum AppEvent {
    Engine(EngineEvent),
    Meta(u64, Result<TrackMeta, String>),
    Expanded {
        items: Vec<Item>,
        mode: AddMode,
    },
    Dialog(DialogResult),
    /// No dialog came up, and why.
    DialogFailed(crate::dialogs::DialogError),
    Remote(crate::ipc::Request),
    /// How a ReplayGain scan goes.
    Scan(crate::scan::ScanEvent),
    /// How copying the playlist to a folder goes.
    Copy(crate::devcopy::CopyEvent),
    /// How a scan of the media library's folders goes.
    Library(crate::library::LibEvent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddMode {
    ReplaceAndPlay,
    Append,
    Insert(usize),
}

/// Things only the windowing layer can do.
#[derive(Debug)]
pub enum UiReq {
    Dialog(DialogKind, Request),
    /// Open (or raise) one of tr3wave's own dialog windows.
    Panel(PanelKind),
    /// Open the search bar (J) at the foot of the column that has the keys.
    Find,
    /// Tab: the keys go to the other of the middle column and the playlist.
    SwitchColumn,
    /// Shift+Tab: the keys go to the left column, the folder list.
    SwitchColumnLeft,
    /// Window visibility/size/scale changed; re-layout and redraw.
    Layout,
    Minimize,
    Quit,
    Raise,
    AlwaysOnTop,
    Fullscreen,
}

/// What the playlist can be ordered by: the column headings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlSort {
    Name,
    Time,
    Modified,
}

#[derive(Debug, Default)]
pub struct Status {
    pub playing_id: Option<u64>,
    pub info: Option<StreamInfo>,
    pub stream_title: Option<String>,
    pub stream_name: Option<String>,
}

pub struct Model {
    pub paths: Paths,
    /// The PortableMusic folder beside the program, for music that travels with it.
    pub portable_dir: Option<std::path::PathBuf>,
    pub config: Config,
    /// The keys of the keyboard shortcuts.
    pub keymap: crate::keymap::Keymap,
    /// Where the track that was playing at the last close stopped: its place in
    /// the playlist and how far in (ms). Play starts there, once.
    pub resume: Option<(usize, u64)>,
    /// The playlist as it was just before it was emptied (Clear, or Remove on every row), and the
    /// version it had after, so that Undo is offered only while nothing has been added since.
    cleared: Option<(Vec<Entry>, u64)>,
    pub playlist: Playlist,
    pub engine: Engine,
    pub format: Arc<Format>,
    pub status: Status,
    pub stop_after_current: bool,
    /// Temporary marquee text (volume, seek, errors) and when it expires.
    pub transient: Option<(String, Instant)>,
    /// The notice the toolbar types out in the place of the folder's path, and when it began.
    pub notice: Option<(String, Instant)>,
    pub eq_presets: Vec<Preset>,
    pub eq_auto: Vec<Preset>,
    /// Favourite files and streams, kept in `bookmarks.m3u8`.
    pub bookmarks: Vec<Item>,
    /// What was played, kept in `history.txt`.
    pub history: History,
    /// The ReplayGain values tr3wave measured, kept in `replaygain.txt`.
    pub scanned: Arc<Scanned>,
    /// Where the ReplayGain scan is; its window shows it.
    pub scan: crate::scan::ScanState,
    pub copy: crate::devcopy::CopyState,
    /// The media library, kept in `library.txt`, and what its window shows.
    pub library: crate::library::LibraryPane,
    pub ui: Vec<UiReq>,
    /// Preferences opens on its Media Library page (set by Save Quick Playlist with no folder to save in).
    pub prefs_library: bool,
    /// The windows are hidden; the tray icon is there to bring them back.
    pub in_tray: bool,
    /// The window fills the screen (View > Fullscreen, F11); Esc leaves it. Not kept between runs.
    pub fullscreen: bool,
    pub quit: bool,
    pub(crate) events: Events,
    meta_tx: crossbeam_channel::Sender<(u64, String)>,
    pub(crate) sources: Arc<Sources>,
    /// The decoder plug-ins that are on; `sources` has them too.
    pub(crate) decoders: Decoders,
    error_skips: usize,
    pub last_dir: Option<PathBuf>,
    /// Increments when anything visible in the playlist changes.
    pub pl_dirty: u64,
    /// Goes up whenever tr3wave changes a file's tags, so covers are read again.
    pub tags_generation: u64,
}

/// How a bookmark shows in menus and lists: its title, else its location.
/// A play as the Media Library's History folder lists it: where, and the title.
fn history_row(p: &Played) -> (String, String) {
    (p.location.clone(), if p.title.is_empty() { p.location.clone() } else { p.title.clone() })
}

fn bookmark_label(b: &Item) -> String {
    b.title.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| b.location.clone())
}

/// Local files get their tags read; other entries only when they came
/// without a title (listings already carry one) and their source has tags.
fn wants_meta(e: &Entry) -> bool {
    !e.is_url() || e.file_title.is_none()
}

fn spawn_meta_workers(events: Events, sources: Arc<Sources>) -> crossbeam_channel::Sender<(u64, String)> {
    let (tx, rx) = crossbeam_channel::unbounded::<(u64, String)>();
    for i in 0..2 {
        let rx = rx.clone();
        let (events, sources) = (events.clone(), sources.clone());
        let _ = std::thread::Builder::new().name(format!("tr3wave-meta{i}")).spawn(move || {
            for (id, path) in rx {
                let Some(res) = sources.of(&path).describe(&path) else { continue };
                if !events.send(AppEvent::Meta(id, res)) {
                    return;
                }
            }
        });
    }
    tx
}

/// Expands folders, playlists and channels into playlist items; each
/// location goes to the source that takes it.
fn expand(sources: &Sources, locations: Vec<String>, cx: &Context) -> Vec<Item> {
    let mut out = Vec::new();
    for loc in locations {
        match sources.of(&loc).expand(&loc, cx) {
            Ok(Some(items)) => out.extend(items),
            Ok(None) => out.push(Item { location: loc, title: None, length_ms: None }),
            Err(e) => log::warn!("cannot expand {loc}: {e}"),
        }
    }
    out
}

impl Model {
    pub fn new(paths: Paths, config: Config, proxy: EventLoopProxy<AppEvent>) -> Model {
        let engine_proxy = proxy.clone();
        let sources = Arc::new(Sources::default());
        let engine = Engine::spawn(config.settings.output_device.clone(), sources.clone(), move |ev| {
            let _ = engine_proxy.send_event(AppEvent::Engine(ev));
        });
        let mut m = Self::with_engine(paths, config, engine, sources, Events(Some(proxy)));
        if m.settings().ml_scan_at_start {
            m.library_rescan();
        }
        m
    }

    /// A model with no audio device and no event loop, for the tests.
    #[cfg(test)]
    pub fn headless(paths: Paths, config: Config) -> Model {
        Self::with_engine(paths, config, Engine::headless(), Arc::default(), Events(None))
    }

    /// A headless model with default settings and its own empty settings
    /// directory, for unit tests.
    #[cfg(test)]
    pub fn for_tests() -> Model {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tr3wave-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self::headless(Paths::resolve(Some(dir.clone())), Config::load(dir.join("tr3wave.ini")))
    }
}

/// A test model's settings folder goes with it; only folders made by
/// `for_tests` are touched.
#[cfg(test)]
impl Drop for Model {
    fn drop(&mut self) {
        let dir = &self.paths.config_dir;
        let made_for_tests = dir.parent() == Some(std::env::temp_dir().as_path())
            && dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with("tr3wave-test-"));
        if made_for_tests {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The date and time now, local: year, month, day, hour, minute.
pub fn now_parts() -> (i32, u32, u32, u32, u32) {
    // The tests' pictures and names must not change with the day.
    if cfg!(test) {
        return (2026, 12, 3, 18, 0);
    }
    let t = jiff::Zoned::now();
    (i32::from(t.year()), t.month() as u32, t.day() as u32, t.hour() as u32, t.minute() as u32)
}

/// How long each letter of a notice takes to be typed, and how long it stays when it is all there.
const NOTICE_TYPE: Duration = Duration::from_millis(16);
const NOTICE_HOLD: Duration = Duration::from_millis(3000);

impl Model {
    fn with_engine(paths: Paths, config: Config, engine: Engine, sources: Arc<Sources>, events: Events) -> Model {
        let meta_tx = spawn_meta_workers(events.clone(), sources.clone());
        let eq_presets = eqf::read_file(&paths.eq_library()).unwrap_or_else(|_| eqf::builtin_presets());
        let eq_auto = eqf::read_file(&paths.eq_auto_library()).unwrap_or_default();
        let bookmarks = plformats::read_file(&paths.bookmarks_file()).unwrap_or_default();
        let history = History::load(&paths.history_file(), config.settings.history_limit.clamp(10, 100_000) as usize);
        let scanned = Arc::new(Scanned::load(&paths.replaygain_file()));
        let format = Format::cached(&config.settings.titlefmt);
        let library = crate::library::LibraryPane::new(tr3wave_core::library::Library::load(&paths.library_file()));
        let mut library = library;
        // The tree is kept in the ini file; the file of folders it was kept in before is read once.
        library.tree = match config.folder_tree() {
            Some(lines) => crate::foldertree::FolderTree::from_lines(&lines),
            None => crate::foldertree::FolderTree::load(&paths.foldertree_file()),
        };
        // Music in the PortableMusic folder beside the program shows up by itself, at the foot of the list.
        let portable_dir = tr3wave_core::portable::music_dir();
        if let Some(dir) = &portable_dir {
            library.tree.add_portable_music(dir, config.settings.portable_music_hidden);
        }
        library.tree_mode = config.settings.ml_foldertree;
        library.tree.hide_ext = config.settings.ml_hide_ext;
        library.tree.set_bookmarks(bookmarks.iter().map(|b| (b.location.clone(), bookmark_label(b))).collect());
        library.tree.set_history(history.newest_first().map(history_row).collect());
        // The window as it was left: the folder, the place in it, the order.
        library.restore(&|key| config.state(key).map(String::from));
        let keymap = crate::keymap::Keymap::load(|id| config.hotkey(id));
        let mut m = Model {
            cleared: None,
            portable_dir,
            keymap,
            resume: None,
            library,
            paths,
            config,
            playlist: Playlist::new(),
            engine,
            format,
            status: Status::default(),
            stop_after_current: false,
            transient: None,
            notice: None,
            eq_presets,
            eq_auto,
            bookmarks,
            history,
            scanned,
            scan: Default::default(),
            copy: Default::default(),
            ui: Vec::new(),
            in_tray: false,
            fullscreen: false,
            prefs_library: false,
            quit: false,
            events,
            meta_tx,
            sources,
            decoders: Decoders::default(),
            error_skips: 0,
            last_dir: None,
            pl_dirty: 0,
            tags_generation: 0,
        };
        m.push_engine_settings();
        m
    }

    pub fn settings(&self) -> &Settings {
        &self.config.settings
    }

    pub fn settings_mut(&mut self) -> &mut Settings {
        &mut self.config.settings
    }

    pub fn events(&self) -> &Events {
        &self.events
    }

    /// What sources need from the settings.
    pub(crate) fn source_context(&self) -> Context {
        Context {
            proxy: self.settings().proxy.clone(),
            soundfont: self.settings().soundfont.clone(),
            decoders: self.decoders.clone(),
            scanned: self.scanned.clone(),
        }
    }

    pub fn push_engine_settings(&mut self) {
        let s = self.settings().clone();
        self.engine.send(EngineCmd::Volume(s.volume as u8));
        self.engine.send(EngineCmd::Balance(s.balance as i8));
        self.engine.send(EngineCmd::Config {
            device: s.output_device.clone(),
            buffer_ms: s.buffer_ms,
            fade_ms: s.fade_ms,
            crossfade_ms: s.crossfade_ms,
            cx: self.source_context(),
        });
        self.engine.send(EngineCmd::ReplayGain(ReplayGainSettings {
            enabled: s.replaygain,
            album: s.replaygain_mode == 1,
            preamp_db: s.replaygain_preamp,
            non_rg_db: s.replaygain_non_rg_gain,
        }));
        self.push_eq();
    }

    pub fn eq_settings(&self) -> EqSettings {
        let s = self.settings();
        EqSettings {
            enabled: s.use_eq,
            iso: s.eq_frequencies == 1,
            limiter: s.eq_limiter,
            bands_db: s.eq_bands().map(eqf::value_to_db),
            preamp_db: eqf::value_to_db(s.preamp as u8),
        }
    }

    pub fn push_eq(&mut self) {
        let eq = self.eq_settings();
        self.engine.send(EngineCmd::Eq(eq));
    }

    pub fn state(&self) -> PlayState {
        self.engine.shared().state()
    }

    pub fn flash(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.transient = Some((text.clone(), Instant::now() + Duration::from_millis(1500)));
        // A notice that follows one still on show (the volume, going up) goes on typing from where they differ.
        let kept = self
            .notice
            .as_ref()
            .filter(|_| self.notice_text().is_some())
            .map_or(0, |(old, _)| old.chars().zip(text.chars()).take_while(|(a, b)| a == b).count());
        let begin = Instant::now().checked_sub(NOTICE_TYPE * kept as u32).unwrap_or_else(Instant::now);
        self.notice = Some((text, begin));
    }

    /// What the toolbar says in the place of the path: the notice as far as it has been typed (with a
    /// cursor while it is being typed), until it has been there for [`NOTICE_HOLD`]. `None` when there is
    /// none, and the path is shown.
    pub fn notice_text(&self) -> Option<String> {
        let (text, at) = self.notice.as_ref()?;
        Self::typed(text, at.elapsed())
    }

    /// Whether a notice is on its way in or out, so that the window has to be redrawn often.
    pub fn notice_live(&self) -> bool {
        self.notice.as_ref().is_some_and(|(text, at)| at.elapsed() < Self::notice_span(text) + Duration::from_millis(100))
    }

    fn notice_span(text: &str) -> Duration {
        NOTICE_TYPE * text.chars().count() as u32 + NOTICE_HOLD
    }

    /// `text` after `elapsed` of being typed and held.
    fn typed(text: &str, elapsed: Duration) -> Option<String> {
        let typing = NOTICE_TYPE * text.chars().count() as u32;
        if elapsed >= typing + NOTICE_HOLD {
            None
        } else if elapsed >= typing {
            Some(text.to_string())
        } else {
            let n = (elapsed.as_millis() / NOTICE_TYPE.as_millis()) as usize;
            Some(format!("{}|", text.chars().take(n).collect::<String>()))
        }
    }

    // --- playlist ------------------------------------------------------------

    pub fn add(&mut self, locations: Vec<String>, mode: AddMode) {
        if locations.is_empty() {
            return;
        }
        if let Some(first) = locations.iter().find(|l| !is_url(l)) {
            let p = PathBuf::from(first);
            self.last_dir = if p.is_dir() { Some(p) } else { p.parent().map(Path::to_path_buf) };
        }
        let events = self.events.clone();
        let (sources, cx) = (self.sources.clone(), self.source_context());
        let _ = std::thread::Builder::new().name("tr3wave-expand".into()).spawn(move || {
            let items = expand(&sources, locations, &cx);
            events.send(AppEvent::Expanded { items, mode });
        });
    }

    /// Like `add`, but expands the locations and reads their tags on this
    /// thread. For headless rendering, which has no event loop to wait on.
    #[cfg(test)]
    pub fn add_now(&mut self, locations: Vec<String>, mode: AddMode) {
        if locations.is_empty() {
            return;
        }
        let items = expand(&self.sources, locations, &self.source_context());
        self.on_expanded(items, mode);
        let local: Vec<(u64, String)> =
            self.playlist.entries().iter().filter(|e| !e.is_url()).map(|e| (e.id, e.location.clone())).collect();
        for (id, path) in local {
            if let Some(res) = self.sources.of_now(&path).describe(&path) {
                self.on_meta(id, res);
            }
        }
    }

    pub fn on_expanded(&mut self, items: Vec<Item>, mode: AddMode) {
        let entries: Vec<Entry> = items.into_iter().map(Item::into_entry).collect();
        if entries.is_empty() {
            self.flash("Nothing to add");
            return;
        }
        for e in &entries {
            if wants_meta(e) {
                let _ = self.meta_tx.send((e.id, e.location.clone()));
            }
        }
        let first_id = entries[0].id;
        match mode {
            AddMode::ReplaceAndPlay => {
                self.engine.send(EngineCmd::Stop);
                self.playlist.clear();
                self.playlist.extend(entries);
            }
            AddMode::Append => self.playlist.extend(entries),
            AddMode::Insert(at) => self.playlist.insert(at, entries),
        }
        self.pl_dirty += 1;
        if mode == AddMode::ReplaceAndPlay {
            if let Some(i) = self.playlist.index_of_id(first_id) {
                self.play_index(i);
            }
        } else {
            self.update_next();
        }
    }

    pub fn on_meta(&mut self, id: u64, meta: Result<TrackMeta, String>) {
        let fmt = self.format.clone();
        if let Some(e) = self.playlist.find_mut_by_id(id) {
            match meta {
                Ok(m) => {
                    e.length_ms = m.length_ms.or(e.length_ms);
                    e.meta = Some(Arc::new(m));
                    e.refresh_display(&fmt);
                }
                Err(err) => log::debug!("no tags for {}: {err}", e.location),
            }
            self.pl_dirty += 1;
        }
    }

    /// How many plays the History window keeps; fewer drops the oldest now.
    pub fn set_history_limit(&mut self, n: u32) {
        let n = n.clamp(10, 100_000);
        self.settings_mut().history_limit = n as i32;
        self.history.set_limit(n as usize);
        self.library.tree.set_history(self.history.newest_first().map(history_row).collect());
    }

    pub fn set_title_format(&mut self, fmt: &str) {
        self.settings_mut().titlefmt = fmt.to_string();
        self.format = Format::cached(fmt);
        let f = self.format.clone();
        self.playlist.refresh_all_displays(&f);
        self.pl_dirty += 1;
    }

    /// The name "Save Quick Playlist" gives the file (without `.m3u`), by the parts and the separator
    /// chosen under Preferences > Media Library. With `example`, or an empty playlist, it is made from
    /// an example of a playlist, for the preview there.
    pub fn quick_name(&self, example: bool) -> String {
        use tr3wave_core::quickname as q;
        let s = self.settings();
        let when = now_parts();
        let facts = if example || self.playlist.is_empty() {
            q::Facts::example(when)
        } else {
            let entries = self.playlist.entries();
            let tracks: Vec<q::Track> = entries
                .iter()
                .map(|e| {
                    let m = e.meta.as_deref();
                    q::Track {
                        shown: e.display.clone(),
                        location: e.location.clone(),
                        artist: m.and_then(|m| m.artist.clone().or_else(|| m.album_artist.clone())),
                        album: m.and_then(|m| m.album.clone()),
                        genre: m.and_then(|m| m.genre.clone()),
                        year: m.and_then(|m| m.year.clone()),
                    }
                })
                .collect();
            q::Facts {
                tracks: entries.len(),
                length_ms: entries.iter().filter_map(|e| e.length_ms).sum(),
                when,
                generated: q::generate(&tracks),
            }
        };
        q::build(&q::parse_format(&s.quick_name_format), s.quick_name_sep, &facts)
    }

    /// "Save Quick Playlist": writes the playlist in the Default Playlist Location, named by
    /// [`Model::quick_name`] (`Playlist_<n>tracks_<dd-mm-yyyy>.m3u` to begin with). With none set, Preferences opens on the
    /// page where it is set.
    pub fn save_quick_playlist(&mut self) {
        let Some(dir) = self.playlist_dir() else {
            self.prefs_library = true;
            self.ui.push(UiReq::Panel(PanelKind::Preferences));
            return;
        };
        let n = self.playlist.len();
        if n == 0 {
            return self.flash("The playlist is empty");
        }
        let base = self.quick_name(false);
        // A list saved the same day with as many tracks is not overwritten.
        let mut path = dir.join(format!("{base}.m3u"));
        for k in 2.. {
            if !path.exists() {
                break;
            }
            path = dir.join(format!("{base}_{k}.m3u"));
        }
        match self.save_playlist_file(&path) {
            Ok(()) => self.flash(format!("Playlist saved as {}", path.file_name().unwrap_or_default().to_string_lossy())),
            Err(e) => self.flash(format!("Save failed: {e}")),
        }
    }

    /// Runs `change` on the playlist and, when that leaves a list that had tracks in it empty,
    /// keeps what was in it for [`Command::UndoClearPlaylist`].
    fn emptying(&mut self, change: impl FnOnce(&mut Model)) {
        let before: Vec<Entry> = self.playlist.entries().to_vec();
        change(self);
        if !before.is_empty() && self.playlist.is_empty() {
            self.cleared = Some((before, self.playlist.version()));
        }
    }

    /// Whether the playlist was emptied just now and nothing has been added since: then it can be got back.
    pub fn can_undo_clear(&self) -> bool {
        self.playlist.is_empty() && self.cleared.as_ref().is_some_and(|(_, v)| *v == self.playlist.version())
    }

    pub fn save_playlist_file(&self, path: &Path) -> std::io::Result<()> {
        plformats::write_file(path, &plformats::items_from_entries(self.playlist.entries()))
    }

    pub fn load_session(&mut self) {
        let path = self.paths.playlist_file();
        if let Ok(items) = plformats::read_file(&path) {
            let entries: Vec<Entry> = items.into_iter().map(Item::into_entry).collect();
            for e in &entries {
                if wants_meta(e) {
                    let _ = self.meta_tx.send((e.id, e.location.clone()));
                }
            }
            self.playlist.extend(entries);
            let pos = self.settings().plpos.max(0) as usize;
            if pos < self.playlist.len() {
                self.playlist.set_current(Some(pos));
                self.playlist.cursor = pos;
                // The track that was playing: stopped, but Play goes on from where it was.
                let (loc, ms) = (self.settings().resume_loc.clone(), u64::from(self.settings().resume_ms));
                // The same place in the playlist and the same file (a path may be written another way).
                let same = |a: &str, b: &str| {
                    let name = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
                    !a.is_empty() && name(a) == name(b)
                };
                if ms >= 2000 && self.playlist.entry(pos).is_some_and(|e| same(&e.location, &loc)) {
                    self.resume = Some((pos, ms));
                }
            }
            self.pl_dirty += 1;
        }
    }

    /// Gives keyboard shortcut `i` (a place in `keymap::BINDINGS`) the keys
    /// `chord`, in place of its own or (`add`) besides them, and keeps it in
    /// the ini file. Returns the shortcut that lost the keys, if one did.
    pub fn set_hotkey(&mut self, i: usize, chord: crate::keymap::Chord, add: bool) -> Option<usize> {
        let lost = self.keymap.assign(i, chord, add);
        self.keep_hotkeys(i);
        if let Some(j) = lost {
            self.keep_hotkeys(j);
        }
        lost
    }

    /// Takes the keys off shortcut `i` (`reset`: gives it its own again).
    pub fn change_hotkey(&mut self, i: usize, reset: bool) {
        if reset {
            self.keymap.reset(i);
        } else {
            self.keymap.clear(i);
        }
        self.keep_hotkeys(i);
    }

    /// Writes what shortcut `i` has into the settings and the file.
    fn keep_hotkeys(&mut self, i: usize) {
        let id = crate::keymap::BINDINGS[i].id;
        if self.keymap.is_default(i) {
            self.config.clear_hotkey(id);
        } else {
            self.config.set_hotkey(id, &self.keymap.saved(i));
        }
        if let Err(e) = self.config.save() {
            log::warn!("cannot save the hotkeys: {e}");
        }
    }

    pub fn save_session(&mut self) {
        self.sync_tree();
        self.settings_mut().plpos = self.playlist.current().unwrap_or(0) as i32;
        // The track playing or paused now, and how far: the next start goes on from it.
        if self.state() != PlayState::Stopped {
            let at = self.playlist.current().and_then(|i| self.playlist.entry(i)).map(|e| e.location.clone());
            let ms = self.engine.position_ms().min(u64::from(u32::MAX)) as u32;
            self.settings_mut().resume_loc = at.unwrap_or_default();
            self.settings_mut().resume_ms = ms;
        } else if self.resume.is_none() {
            self.settings_mut().resume_loc = String::new();
            self.settings_mut().resume_ms = 0;
        }
        // And what the Media Library is like.
        for (key, value) in self.library.state() {
            self.config.set_state(key, &value);
        }
        if let Err(e) = self.save_playlist_file(&self.paths.playlist_file()) {
            log::warn!("cannot save playlist: {e}");
        }
        if let Err(e) = self.config.save() {
            log::warn!("cannot save settings to {}: {e}", self.config.path().display());
        }
    }

    // --- playback -----------------------------------------------------------

    pub fn play_index(&mut self, idx: usize) {
        self.resume = None;
        self.open_index(idx, 0);
    }

    /// Starts track `idx` `start_ms` into it.
    fn open_index(&mut self, idx: usize, start_ms: u64) {
        let Some(e) = self.playlist.entry(idx) else { return };
        let (id, loc) = (e.id, e.location.clone());
        self.playlist.set_current(Some(idx));
        self.playlist.cursor = idx;
        self.status.stream_title = None;
        self.status.stream_name = None;
        if self.sources.of_now(&loc).slow() {
            self.flash("Connecting");
        }
        self.engine.send(EngineCmd::Open { id, location: loc, start_ms });
        self.pl_dirty += 1;
    }

    /// Tells the engine what to continue with when the current track ends.
    pub fn update_next(&mut self) {
        let s = self.settings();
        let (shuffle, repeat, adv) = (s.shuffle, s.repeat, s.pladv);
        if self.state() == PlayState::Stopped {
            return;
        }
        let next = if adv && !self.stop_after_current {
            self.playlist.next_index(shuffle, repeat).and_then(|i| self.playlist.entry(i)).map(|e| (e.id, e.location.clone()))
        } else {
            None
        };
        self.engine.send(EngineCmd::SetNext(next));
    }

    pub fn play(&mut self) {
        match self.state() {
            PlayState::Paused => self.engine.send(EngineCmd::Pause(false)),
            _ => {
                let idx = self.playlist.current().or(if self.playlist.is_empty() { None } else { Some(0) });
                match idx {
                    Some(i) => {
                        // The first Play after a start goes on where the last close left the track.
                        let start = match self.resume.take() {
                            Some((j, ms)) if j == i => ms,
                            _ => 0,
                        };
                        self.open_index(i, start);
                    }
                    None => self.request_dialog(DialogKind::OpenFiles { play: true }),
                }
            }
        }
    }

    pub fn pause_toggle(&mut self) {
        match self.state() {
            PlayState::Playing => self.engine.send(EngineCmd::Pause(true)),
            PlayState::Paused => self.engine.send(EngineCmd::Pause(false)),
            PlayState::Stopped => {}
        }
    }

    pub fn next(&mut self) {
        let s = self.settings();
        let (shuffle, repeat) = (s.shuffle, s.repeat);
        // Manual "next" always wraps, like the original.
        if let Some(i) = self.playlist.next_index(shuffle, true).or(if repeat { Some(0) } else { None }) {
            self.go_to(i);
        }
    }

    pub fn prev(&mut self) {
        let s = self.settings();
        let shuffle = s.shuffle;
        if let Some(i) = self.playlist.prev_index(shuffle, true) {
            self.go_to(i);
        }
    }

    /// Plays `i` if something is playing, otherwise just selects it.
    fn go_to(&mut self, i: usize) {
        if self.state() == PlayState::Stopped {
            self.playlist.set_current(Some(i));
            self.playlist.cursor = i;
            self.pl_dirty += 1;
        } else {
            self.play_index(i);
        }
    }

    pub fn seek_relative(&mut self, delta_ms: i64) {
        if self.state() == PlayState::Stopped {
            return;
        }
        let pos = self.engine.position_ms() as i64;
        let len = self.engine.shared().length_ms().map(|l| l as i64).unwrap_or(i64::MAX);
        self.engine.send(EngineCmd::Seek((pos + delta_ms).clamp(0, len.saturating_sub(500).max(0)) as u64));
    }

    pub fn seek_to(&mut self, ms: u64) {
        if self.state() != PlayState::Stopped {
            self.engine.send(EngineCmd::Seek(ms));
        }
    }

    pub fn set_volume(&mut self, v: i32) {
        let v = v.clamp(0, 255);
        self.settings_mut().volume = v;
        self.engine.send(EngineCmd::Volume(v as u8));
        self.flash(format!("Volume {}%", (v * 100 + 127) / 255));
    }

    pub fn set_balance(&mut self, b: i32) {
        let b = b.clamp(-127, 127);
        self.settings_mut().balance = b;
        self.engine.send(EngineCmd::Balance(b as i8));
        let pct = (b.abs() * 100 + 63) / 127;
        self.flash(match b {
            0 => "Balance centred".to_string(),
            b if b < 0 => format!("Balance {pct}% left"),
            _ => format!("Balance {pct}% right"),
        });
    }

    pub fn on_engine(&mut self, ev: EngineEvent) {
        match ev {
            EngineEvent::Started { id, info, meta, stream } => self.track_started(id, info, meta, stream.and_then(|s| s.name)),
            EngineEvent::TrackChanged { id, info, meta } => {
                if let Some(i) = self.playlist.index_of_id(id) {
                    self.playlist.set_current(Some(i));
                    self.playlist.cursor = i;
                }
                self.track_started(id, info, meta, None)
            }
            EngineEvent::Finished { .. } => {
                self.stop_after_current = false;
                self.status.playing_id = None;
                // At the end of the list the cursor returns to the first entry.
                if !self.playlist.is_empty() && self.settings().pladv {
                    let last = self.playlist.current() == Some(self.playlist.len() - 1);
                    if last && !self.settings().repeat && !self.settings().shuffle {
                        self.playlist.set_current(Some(0));
                    }
                }
                self.pl_dirty += 1;
            }
            EngineEvent::Stopped => {
                self.status.playing_id = None;
            }
            EngineEvent::Error { id, message } => {
                self.flash(format!("Error: {message}"));
                self.status.playing_id = None;
                let len = self.playlist.len();
                if self.settings().pladv && self.error_skips < len && len > 1 {
                    self.error_skips += 1;
                    if let Some(i) = self.playlist.index_of_id(id) {
                        self.playlist.set_current(Some(i));
                        let (shuffle, repeat) = (self.settings().shuffle, self.settings().repeat);
                        if let Some(n) = self.playlist.next_index(shuffle, repeat) {
                            self.play_index(n);
                        }
                    }
                }
            }
            EngineEvent::StreamTitle { title, .. } => {
                self.status.stream_title = Some(title);
            }
        }
    }

    fn track_started(&mut self, id: u64, info: StreamInfo, meta: TrackMeta, stream_name: Option<String>) {
        self.error_skips = 0;
        self.status.playing_id = Some(id);
        self.status.info = Some(info.clone());
        if stream_name.is_some() {
            self.status.stream_name = stream_name;
        }
        let fmt = self.format.clone();
        let autoload = self.settings().autoload_eq;
        let mut file_name = None;
        if let Some(e) = self.playlist.find_mut_by_id(id) {
            if e.meta.is_none() || e.length_ms.is_none() {
                e.length_ms = info.length_ms.or(e.length_ms);
                if !e.is_url() || meta.title.is_some() {
                    e.meta = Some(Arc::new(meta));
                }
                e.refresh_display(&fmt);
            }
            file_name = Some(e.location.rsplit('/').next().unwrap_or("").to_string());
            let played = Played { at: history::now(), location: e.location.clone(), title: e.display.clone() };
            self.history.record(&self.paths.history_file(), played);
            self.library.tree.set_history(self.history.newest_first().map(history_row).collect());
        }
        if autoload {
            if let Some(name) = file_name {
                if let Some(p) = self.eq_auto.iter().find(|p| p.name.eq_ignore_ascii_case(&name)).cloned() {
                    self.apply_preset(&p);
                }
            }
        }
        self.pl_dirty += 1;
        self.update_next();
    }
    // --- equalizer ----------------------------------------------------------

    #[cfg(test)]
    pub fn set_eq_band(&mut self, band: usize, value: i32) {
        let mut bands = self.settings().eq_bands();
        bands[band] = value.clamp(0, 63) as u8;
        self.settings_mut().set_eq_bands(&bands);
        self.push_eq();
        self.flash(format!("Equalizer {:+.1} dB", eqf::value_to_db(bands[band])));
    }
    pub fn apply_preset(&mut self, p: &Preset) {
        self.settings_mut().eq_preset = p.name.clone();
        self.settings_mut().set_eq_bands(&p.bands);
        self.settings_mut().preamp = p.preamp as i32;
        self.push_eq();
    }

    pub fn current_preset(&self, name: &str) -> Preset {
        Preset { name: name.to_string(), bands: self.settings().eq_bands(), preamp: self.settings().preamp as u8 }
    }

    /// Plays a track from the history: from the playlist when it is there,
    /// else added to its end.
    pub fn play_again(&mut self, played: &Played) {
        let at = self.playlist.entries().iter().position(|e| e.location == played.location);
        let at = at.unwrap_or_else(|| {
            let item = Item { location: played.location.clone(), title: Some(played.title.clone()), length_ms: None };
            self.on_expanded(vec![item], AddMode::Append);
            self.playlist.len() - 1
        });
        self.play_index(at);
    }

    // --- bookmarks ---------------------------------------------------------------

    fn add_bookmarks(&mut self, entries: &[Entry]) {
        if entries.is_empty() {
            return;
        }
        self.bookmarks.extend(plformats::items_from_entries(entries));
        self.save_bookmarks();
        self.show_bookmarks_in_library();
        self.flash(if entries.len() == 1 {
            "Track added to bookmarks".to_string()
        } else {
            format!("{} tracks added to bookmarks", entries.len())
        });
    }

    /// Orders the playlist by what a column heading says: `reverse` is the way down (Z to A, longest
    /// first, newest first). What has no value (a stream has no time or date) is last either way.
    pub fn sort_playlist(&mut self, by: PlSort, reverse: bool) {
        use std::cmp::Ordering;
        let dates: std::collections::HashMap<String, Option<std::time::SystemTime>> = if by == PlSort::Modified {
            self.playlist
                .entries()
                .iter()
                .map(|e| {
                    (
                        e.location.clone(),
                        if e.location.contains("://") { None } else { std::fs::metadata(&e.location).and_then(|m| m.modified()).ok() },
                    )
                })
                .collect()
        } else {
            Default::default()
        };
        fn known<T: Ord>(a: Option<T>, b: Option<T>, reverse: bool) -> Ordering {
            match (a, b) {
                (Some(a), Some(b)) => {
                    if reverse {
                        b.cmp(&a)
                    } else {
                        a.cmp(&b)
                    }
                }
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            }
        }
        self.playlist.sort_with(|a, b| match by {
            PlSort::Name => {
                let o = tr3wave_core::text::natural_cmp(&a.display, &b.display);
                if reverse {
                    o.reverse()
                } else {
                    o
                }
            }
            PlSort::Time => known(a.length_ms, b.length_ms, reverse),
            PlSort::Modified => known(dates.get(&a.location).copied().flatten(), dates.get(&b.location).copied().flatten(), reverse),
        });
        self.pl_dirty += 1;
        self.update_next();
    }

    /// Whether the playing (or selected) track is among the bookmarks.
    pub fn is_bookmarked(&self) -> bool {
        self.playlist.current_entry().is_some_and(|e| self.bookmarks.iter().any(|b| b.location == e.location))
    }

    /// The heart of the player bar: bookmarks the track, or takes it from the bookmarks again.
    fn toggle_bookmark(&mut self) {
        let Some(location) = self.playlist.current_entry().map(|e| e.location.clone()) else { return };
        match self.bookmarks.iter().position(|b| b.location == location) {
            Some(i) => {
                self.remove_bookmark(i);
                self.flash("Track removed from bookmarks");
            }
            None => self.exec(Command::AddBookmark),
        }
    }

    pub fn remove_bookmark(&mut self, i: usize) {
        if i < self.bookmarks.len() {
            self.bookmarks.remove(i);
            self.save_bookmarks();
            self.show_bookmarks_in_library();
        }
    }

    #[cfg(test)]
    pub fn bookmarks_len(&self) -> usize {
        self.bookmarks.len()
    }

    /// Takes the tracks picked in the Bookmarks folder of the library out of the bookmarks.
    fn remove_picked_bookmarks(&mut self) {
        if !self.library.tree.showing_bookmarks() {
            return;
        }
        let picked = self.library.picked();
        let before = self.bookmarks.len();
        self.bookmarks.retain(|b| !picked.contains(&b.location));
        let removed = before - self.bookmarks.len();
        if removed > 0 {
            self.save_bookmarks();
            self.show_bookmarks_in_library();
            self.flash(if removed == 1 {
                "Track removed from bookmarks".to_string()
            } else {
                format!("{removed} tracks removed from bookmarks")
            });
        }
    }

    /// Gives the Media Library's Bookmarks folder the bookmarks as they are now.
    fn show_bookmarks_in_library(&mut self) {
        let list = self.bookmarks.iter().map(|b| (b.location.clone(), bookmark_label(b))).collect();
        self.library.tree.set_bookmarks(list);
        self.pl_dirty += 1;
    }

    fn save_bookmarks(&self) {
        if let Err(e) = plformats::write_file(&self.paths.bookmarks_file(), &self.bookmarks) {
            log::warn!("cannot save bookmarks: {e}");
        }
    }

    /// "Bookmarks" in the main menu: managing them, then one item each.
    pub fn bookmarks_menu(&self) -> Vec<MenuItem> {
        use Command as C;
        let mut v = vec![
            MenuItem::cmd("Add current as bookmark", "Alt+I", C::AddBookmark),
            MenuItem::cmd("Remove bookmark", "Ctrl+Alt+I", C::RemoveBookmark),
        ];
        if !self.bookmarks.is_empty() {
            v.push(MenuItem::sep());
            v.extend(self.bookmarks.iter().enumerate().map(|(i, b)| MenuItem::action(&bookmark_label(b), "", MenuAction::PlayBookmark(i))));
        }
        v
    }

    fn save_eq_libraries(&self) {
        if let Err(e) = eqf::write_file(&self.paths.eq_library(), &self.eq_presets) {
            log::warn!("cannot save EQ presets: {e}");
        }
        if let Err(e) = eqf::write_file(&self.paths.eq_auto_library(), &self.eq_auto) {
            log::warn!("cannot save EQ auto presets: {e}");
        }
    }

    // --- dialogs ---------------------------------------------------------------

    fn start_dir(&self) -> Option<PathBuf> {
        self.last_dir.clone().or_else(|| {
            std::env::home_dir().map(|h| {
                let music = h.join("Music");
                if music.is_dir() {
                    music
                } else {
                    h
                }
            })
        })
    }

    /// The folder set as the default for playlists, when it is there.
    fn playlist_dir(&self) -> Option<PathBuf> {
        let dir = PathBuf::from(self.settings().playlist_dir.trim());
        (!self.settings().playlist_dir.trim().is_empty() && dir.is_dir()).then_some(dir)
    }

    pub fn request_dialog(&mut self, kind: DialogKind) {
        let own = tr3wave_core::audio_extensions().chain(["m3u", "m3u8", "pls", "xspf", "cue"]).map(|e| format!("*.{e}"));
        let media_filter: Vec<String> = own.chain(self.decoders.extensions().iter().map(|e| format!("*.{e}"))).collect();
        let start = self.start_dir();
        let req = match &kind {
            DialogKind::OpenFiles { .. } => Request::Files { title: "Open file(s)".into(), multiple: true, filter: media_filter, start },
            DialogKind::OpenFolder { .. } => Request::Folder { title: "Open folder".into(), start },
            DialogKind::LibraryFolder => Request::Folder { title: "Add a folder to the media library".into(), start },
            DialogKind::CopyTarget => {
                let last = PathBuf::from(&self.settings().copy_dir);
                Request::Folder { title: "Copy playlist to device".into(), start: Some(last).filter(|d| d.is_dir()).or(start) }
            }
            DialogKind::OpenUrl { .. } => Request::Entry {
                title: "Open URL".into(),
                text: "Enter a URL to open (a stream or a playlist):".into(),
                initial: String::new(),
            },
            DialogKind::LoadPlaylist => Request::Files {
                title: "Load playlist".into(),
                multiple: false,
                filter: ["*.m3u", "*.m3u8", "*.pls", "*.xspf"].map(String::from).to_vec(),
                start: self.playlist_dir().or(start),
            },
            DialogKind::SavePlaylist => {
                Request::Save { title: "Save playlist".into(), name: "playlist.m3u8".into(), start: self.playlist_dir().or(start) }
            }
            DialogKind::PlaylistFolder => {
                Request::Folder { title: "Default playlist location".into(), start: self.playlist_dir().or(start) }
            }
            DialogKind::SaveHtml => Request::Save { title: "Generate HTML playlist".into(), name: "playlist.html".into(), start },
            DialogKind::JumpToTime => {
                let len = self.engine.shared().length_ms().map(format_duration_ms).unwrap_or_else(|| "?".into());
                Request::Entry {
                    title: "Jump to time".into(),
                    text: format!("Jump to (m:ss), track length {len}:"),
                    initial: String::new(),
                }
            }
            DialogKind::EditEntry { id } => {
                let loc =
                    self.playlist.index_of_id(*id).and_then(|i| self.playlist.entry(i)).map(|e| e.location.clone()).unwrap_or_default();
                Request::Entry { title: "Edit playlist entry".into(), text: "Location:".into(), initial: loc }
            }
            DialogKind::RemoveBookmark => Request::List {
                title: "Remove bookmark".into(),
                column: "Bookmark".into(),
                rows: self.bookmarks.iter().map(bookmark_label).collect(),
            },
            DialogKind::EqLoadPreset { auto } | DialogKind::EqDeletePreset { auto } => {
                let list = if *auto { &self.eq_auto } else { &self.eq_presets };
                Request::List { title: "EQ presets".into(), column: "Preset".into(), rows: list.iter().map(|p| p.name.clone()).collect() }
            }
            DialogKind::EqSavePreset { auto } => {
                let initial = if *auto {
                    self.playlist.current_entry().map(|e| e.location.rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default()
                } else {
                    String::new()
                };
                Request::Entry { title: "Save EQ preset".into(), text: "Preset name:".into(), initial }
            }
            DialogKind::EqImport => {
                Request::Files { title: "Load EQ preset file".into(), multiple: false, filter: vec!["*.eqf".into(), "*.q1".into()], start }
            }
            DialogKind::EqExport => Request::Save { title: "Save EQ preset file".into(), name: "preset.eqf".into(), start },
            // A message carries its own text: see `C::About`.
            DialogKind::Info => return,
            DialogKind::PickCover { dir } => Request::Files {
                title: "Choose a cover picture".into(),
                multiple: false,
                filter: ["jpg", "jpeg", "png", "gif", "bmp"].iter().map(|e| format!("*.{e}")).collect(),
                start: dir.clone(),
            },
            DialogKind::ConfirmPhysicalRemove { paths } => Request::Question {
                title: "Delete files".into(),
                text: format!(
                    "Permanently delete {} file(s) from disk?\n\n{}",
                    paths.len(),
                    paths.iter().take(10).cloned().collect::<Vec<_>>().join("\n")
                ),
            },
        };
        self.ui.push(UiReq::Dialog(kind, req));
    }

    /// Name/value rows describing the selected (or else the playing) entry.
    /// The entry File info is about: the first selected one, else the
    /// current one.
    pub fn info_entry(&self) -> Option<&Entry> {
        let idx = self.playlist.selected_indices().first().copied().or(self.playlist.current());
        idx.and_then(|i| self.playlist.entry(i))
    }

    /// tr3wave changed the tags of the file at `location`: its entries read
    /// them again, and covers are read again.
    pub fn tags_changed(&mut self, location: &str) {
        self.tags_generation += 1;
        let fmt = self.format.clone();
        let ids: Vec<u64> = self.playlist.entries().iter().filter(|e| e.location == location).map(|e| e.id).collect();
        for id in ids {
            if let Some(e) = self.playlist.find_mut_by_id(id) {
                e.meta = None;
                e.refresh_display(&fmt);
                let _ = self.meta_tx.send((e.id, e.location.clone()));
            }
        }
        self.pl_dirty += 1;
    }

    pub fn file_info_fields(&self) -> Vec<(String, String)> {
        let Some(e) = self.info_entry() else { return vec![("".into(), "No file selected.".into())] };
        let mut rows = vec![("Location".to_string(), e.location.clone())];
        match (&e.meta, &e.file_title) {
            (Some(m), _) => rows.extend(meta_rows(m)),
            (None, Some(t)) => rows.push(("Title".into(), t.clone())),
            (None, None) => {}
        }
        let mut push = |k: &str, v: String| rows.push((k.to_string(), v));
        if self.status.playing_id == Some(e.id) {
            if let Some(n) = &self.status.stream_name {
                push("Station", n.clone());
            }
            if let Some(t) = &self.status.stream_title {
                push("Now playing", t.clone());
            }
        }
        rows
    }

    pub fn on_dialog(&mut self, r: DialogResult) {
        let first = r.values.first().cloned();
        match r.kind {
            DialogKind::OpenFiles { play } | DialogKind::OpenFolder { play } | DialogKind::OpenUrl { play } => {
                let vals: Vec<String> = r.values.into_iter().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect();
                self.add(vals, if play { AddMode::ReplaceAndPlay } else { AddMode::Append });
            }
            DialogKind::LoadPlaylist => {
                if let Some(f) = first {
                    self.add(vec![f], AddMode::ReplaceAndPlay);
                }
            }
            DialogKind::SavePlaylist => {
                if let Some(f) = first {
                    let mut p = PathBuf::from(f);
                    if plformats::PlaylistFormat::from_path(&p).is_none() {
                        p.set_extension("m3u8");
                    }
                    if let Err(e) = self.save_playlist_file(&p) {
                        self.flash(format!("Save failed: {e}"));
                    }
                }
            }
            DialogKind::SaveHtml => {
                if let Some(f) = first {
                    let mut p = PathBuf::from(f);
                    if p.extension().is_none() {
                        p.set_extension("html");
                    }
                    let html = plformats::html(&plformats::items_from_entries(self.playlist.entries()));
                    if let Err(e) = std::fs::write(&p, html) {
                        self.flash(format!("Save failed: {e}"));
                    }
                }
            }
            DialogKind::JumpToTime => {
                if let Some(ms) = first.as_deref().and_then(crate::dialogs::parse_time) {
                    self.seek_to(ms);
                }
            }
            DialogKind::EditEntry { id } => {
                if let Some(loc) = first.filter(|l| !l.trim().is_empty()) {
                    let fmt = self.format.clone();
                    if let Some(e) = self.playlist.find_mut_by_id(id) {
                        e.location = loc.trim().to_string();
                        e.meta = None;
                        e.file_title = None;
                        e.refresh_display(&fmt);
                        if wants_meta(e) {
                            let _ = self.meta_tx.send((e.id, e.location.clone()));
                        }
                    }
                    self.pl_dirty += 1;
                }
            }
            DialogKind::EqLoadPreset { auto } => {
                let list = if auto { &self.eq_auto } else { &self.eq_presets };
                if let Some(p) = first.and_then(|s| s.trim().parse::<usize>().ok()).and_then(|i| list.get(i)).cloned() {
                    self.apply_preset(&p);
                }
            }
            DialogKind::RemoveBookmark => {
                if let Some(i) = first.and_then(|s| s.trim().parse::<usize>().ok()) {
                    self.remove_bookmark(i);
                }
            }
            DialogKind::EqDeletePreset { auto } => {
                if let Some(i) = first.and_then(|s| s.trim().parse::<usize>().ok()) {
                    let list = if auto { &mut self.eq_auto } else { &mut self.eq_presets };
                    if i < list.len() {
                        list.remove(i);
                        self.save_eq_libraries();
                    }
                }
            }
            DialogKind::EqSavePreset { auto } => {
                if let Some(name) = first.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    let preset = self.current_preset(&name);
                    let list = if auto { &mut self.eq_auto } else { &mut self.eq_presets };
                    match list.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&name)) {
                        Some(p) => *p = preset,
                        None => list.push(preset),
                    }
                    self.save_eq_libraries();
                }
            }
            DialogKind::EqImport => {
                if let Some(f) = first {
                    match eqf::read_file(Path::new(&f)) {
                        Ok(presets) if !presets.is_empty() => self.apply_preset(&presets[0]),
                        Ok(_) => self.flash("The equalizer file is empty"),
                        Err(e) => self.flash(format!("Equalizer file error: {e}")),
                    }
                }
            }
            DialogKind::EqExport => {
                if let Some(f) = first {
                    let mut p = PathBuf::from(f);
                    if p.extension().is_none() {
                        p.set_extension("eqf");
                    }
                    let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    if let Err(e) = eqf::write_file(&p, &[self.current_preset(&name)]) {
                        self.flash(format!("Save failed: {e}"));
                    }
                }
            }
            DialogKind::PlaylistFolder => {
                if let Some(f) = first.map(|f| f.trim().to_string()).filter(|f| !f.is_empty()) {
                    self.settings_mut().playlist_dir = f;
                }
            }
            DialogKind::CopyTarget => {
                if let Some(f) = first.map(|f| f.trim().to_string()).filter(|f| !f.is_empty()) {
                    self.settings_mut().copy_dir = f;
                }
            }
            DialogKind::LibraryFolder => {
                if let Some(f) = first.map(|f| f.trim().to_string()).filter(|f| !f.is_empty()) {
                    self.library_add_folder(&f);
                }
            }
            DialogKind::Info => {}
            // The File info window takes the picture (app.rs).
            DialogKind::PickCover { .. } => {}
            DialogKind::ConfirmPhysicalRemove { paths } => {
                if first.as_deref() == Some("yes") {
                    for p in &paths {
                        if let Err(e) = std::fs::remove_file(p) {
                            log::warn!("cannot delete {p}: {e}");
                        }
                    }
                    self.playlist.remove_selected();
                    self.pl_dirty += 1;
                }
            }
        }
    }

    // --- commands ---------------------------------------------------------------

    /// The window's close button (or Alt+F4): quits, or with "Close to the tray" hides the windows in the tray.
    pub fn close_window(&mut self) {
        if self.settings().close_to_tray && !self.quit {
            self.in_tray = true;
            self.ui.push(UiReq::Layout);
        } else {
            self.exec(Command::Exit);
        }
    }

    pub fn exec(&mut self, cmd: Command) {
        use Command as C;
        match cmd {
            C::Exit => {
                self.quit = true;
                self.ui.push(UiReq::Quit);
            }
            C::Play => self.play(),
            C::Pause => self.pause_toggle(),
            C::PlayPause => match self.state() {
                PlayState::Stopped => self.play(),
                _ => self.pause_toggle(),
            },
            C::Stop => self.engine.send(EngineCmd::Stop),
            C::StopFadeout => self.engine.send(EngineCmd::StopFade),
            C::StopAfterCurrent => {
                self.stop_after_current = !self.stop_after_current;
                self.flash(if self.stop_after_current { "Stop after current track enabled" } else { "Stop after current track disabled" });
                self.update_next();
            }
            C::Next => self.next(),
            C::Previous => self.prev(),
            C::Back5s | C::Rewind5s => self.seek_relative(-5000),
            C::Fwd5s | C::Forward5s => self.seek_relative(5000),
            C::StartOfList => {
                if !self.playlist.is_empty() {
                    self.go_to(0)
                }
            }
            C::EndOfList => {
                if !self.playlist.is_empty() {
                    self.go_to(self.playlist.len() - 1)
                }
            }
            C::TenTracksBack | C::TenTracksForward => {
                if !self.playlist.is_empty() {
                    let cur = self.playlist.current().unwrap_or(0) as i64;
                    let d = if cmd == C::TenTracksBack { -10 } else { 10 };
                    self.go_to((cur + d).clamp(0, self.playlist.len() as i64 - 1) as usize);
                }
            }
            C::VolumeUp => self.set_volume(self.settings().volume + 5),
            C::VolumeDown => self.set_volume(self.settings().volume - 5),
            C::BalanceLeft => self.set_balance(self.settings().balance - 8),
            C::BalanceRight => self.set_balance(self.settings().balance + 8),
            C::ToggleRepeat => {
                let v = !self.settings().repeat;
                self.settings_mut().repeat = v;
                self.flash(if v { "Repeat enabled" } else { "Repeat disabled" });
                self.update_next();
            }
            C::ToggleShuffle => {
                let v = !self.settings().shuffle;
                self.settings_mut().shuffle = v;
                self.flash(if v { "Shuffle enabled" } else { "Shuffle disabled" });
                self.update_next();
            }
            C::ToggleManualAdvance => {
                let v = !self.settings().pladv;
                self.settings_mut().pladv = v;
                self.flash(if v { "Advance to next track enabled" } else { "Advance to next track disabled" });
                self.update_next();
            }
            C::OpenFile => self.request_dialog(DialogKind::OpenFiles { play: true }),
            C::OpenFolder => self.request_dialog(DialogKind::OpenFolder { play: true }),
            C::OpenUrl => self.request_dialog(DialogKind::OpenUrl { play: true }),
            C::PlAddFiles => self.request_dialog(DialogKind::OpenFiles { play: false }),
            C::PlAddFolder => self.request_dialog(DialogKind::OpenFolder { play: false }),
            C::PlAddUrl => self.request_dialog(DialogKind::OpenUrl { play: false }),
            C::PlaylistOpen => self.request_dialog(DialogKind::LoadPlaylist),
            C::PlaylistSave => self.request_dialog(DialogKind::SavePlaylist),
            C::JumpToTime => self.request_dialog(DialogKind::JumpToTime),
            C::JumpToFile | C::LibraryJump => self.ui.push(UiReq::Find),
            C::SwitchColumn => self.ui.push(UiReq::SwitchColumn),
            C::SwitchColumnLeft => self.ui.push(UiReq::SwitchColumnLeft),
            C::LibraryFilter => self.library.tree.filtering = true,
            C::LibraryReveal => {
                if let Some(path) = self.library.picked().first() {
                    if let Err(e) = reveal(path) {
                        log::warn!("cannot show {path}: {e}");
                        self.flash("Cannot open the file manager");
                    }
                }
            }
            C::LibraryCopyFiles => {
                let files: Vec<PathBuf> = self.library.picked().iter().map(PathBuf::from).filter(|p| p.exists()).collect();
                if files.is_empty() {
                    return self.flash("Nothing to copy");
                }
                match crate::clipboard::copy_files(&files) {
                    Ok(()) => self.flash(format!(
                        "Copied {} to clipboard",
                        if files.len() == 1 { "1 item".to_string() } else { format!("{} items", files.len()) }
                    )),
                    Err(e) => self.flash(format!("Clipboard: {e}")),
                }
            }
            C::LibraryEditFolders => self.ui.push(UiReq::Panel(PanelKind::FolderEditor)),
            C::FileInfo => self.ui.push(UiReq::Panel(PanelKind::FileInfo)),
            C::PlGenerateHtml => self.request_dialog(DialogKind::SaveHtml),
            C::PlSaveQuick => self.save_quick_playlist(),
            C::PlCopyToClipboard => self.copy_playlist_to_clipboard(),
            C::PlCopyToDevice => self.copy_to_device(),
            C::EqLoadDefault => {
                let p = self.settings().eq_default();
                self.apply_preset(&p);
            }
            C::EqSaveDefault => {
                let p = self.current_preset("Default");
                self.settings_mut().set_eq_default(&p);
            }
            C::AddBookmark => {
                let current = self.playlist.current_entry().into_iter().cloned().collect::<Vec<_>>();
                self.add_bookmarks(&current);
            }
            C::BookmarkSelected => {
                let selected: Vec<Entry> = self.playlist.entries().iter().filter(|e| e.selected).cloned().collect();
                self.add_bookmarks(&selected);
            }
            C::ToggleBookmark => self.toggle_bookmark(),
            C::RemoveBookmark => self.request_dialog(DialogKind::RemoveBookmark),
            C::EditPlaylistEntry => {
                let idx = self.playlist.selected_indices().first().copied().or(self.playlist.current());
                if let Some(id) = idx.and_then(|i| self.playlist.entry(i)).map(|e| e.id) {
                    self.request_dialog(DialogKind::EditEntry { id });
                }
            }
            C::AlbumArt => self.ui.push(UiReq::Panel(PanelKind::AlbumArt)),
            C::History => self.ui.push(UiReq::Panel(PanelKind::History)),
            C::ScanReplayGain => self.scan_replaygain(),
            C::LibraryPlay => self.library_play(AddMode::ReplaceAndPlay),
            C::LibraryEnqueue => self.library_play(AddMode::Append),
            C::LibraryOpen => self.exec(self.library_open(false)),
            C::LibraryOpenOther => self.exec(self.library_open(true)),
            C::LibraryAddFolder => self.request_dialog(DialogKind::LibraryFolder),
            C::LibraryRescan => self.library_rescan(),
            C::LibraryRemoveFolder => self.library_remove_folder(),
            C::LibraryRemoveBookmark => self.remove_picked_bookmarks(),
            C::Plugins => {}
            C::EqPresetLoad => self.request_dialog(DialogKind::EqLoadPreset { auto: false }),
            C::EqPresetSave => self.request_dialog(DialogKind::EqSavePreset { auto: false }),
            C::EqPresetDelete => self.request_dialog(DialogKind::EqDeletePreset { auto: false }),
            C::EqImportEqf => self.request_dialog(DialogKind::EqImport),
            C::EqExportEqf => self.request_dialog(DialogKind::EqExport),
            C::EqReset => {
                self.settings_mut().eq_preset = "Flat".into();
                self.settings_mut().set_eq_bands(&[31; 10]);
                self.settings_mut().preamp = 31;
                self.push_eq();
            }
            C::ToggleEq => {
                let v = !self.settings().use_eq;
                self.settings_mut().use_eq = v;
                self.flash(if v { "Equalizer enabled" } else { "Equalizer disabled" });
                self.push_eq();
            }
            C::ToggleEqAutoload => {
                let v = !self.settings().autoload_eq;
                self.settings_mut().autoload_eq = v;
                self.flash(if v { "Automatic equalizer presets enabled" } else { "Automatic equalizer presets disabled" });
            }
            C::ClearPlaylist => {
                self.emptying(|m| m.playlist.clear());
                self.flash("Playlist cleared");
                self.pl_dirty += 1;
                self.update_next();
            }
            C::UndoClearPlaylist => {
                if self.can_undo_clear() {
                    if let Some((entries, _)) = self.cleared.take() {
                        self.playlist.extend(entries);
                        self.playlist.cursor = 0;
                        self.pl_dirty += 1;
                        self.update_next();
                    }
                }
            }
            C::PlRemoveSelected => {
                self.emptying(|m| m.playlist.remove_selected());
                self.pl_dirty += 1;
                self.update_next();
            }
            C::PlCropSelected => {
                self.emptying(|m| m.playlist.crop_selected());
                self.pl_dirty += 1;
                self.update_next();
            }
            C::RemoveMissing => {
                self.emptying(|m| m.playlist.remove_missing());
                self.pl_dirty += 1;
            }
            C::PhysicallyRemove => {
                let paths: Vec<String> = self
                    .playlist
                    .selected_indices()
                    .iter()
                    .filter_map(|&i| self.playlist.entry(i))
                    .filter(|e| !e.is_url())
                    .map(|e| e.location.clone())
                    .collect();
                if !paths.is_empty() {
                    self.request_dialog(DialogKind::ConfirmPhysicalRemove { paths });
                }
            }
            C::SelectAll => {
                self.playlist.select_all(true);
                self.pl_dirty += 1;
            }
            C::SelectNone => {
                self.playlist.select_all(false);
                self.pl_dirty += 1;
            }
            C::InvertSelection => {
                self.playlist.invert_selection();
                self.pl_dirty += 1;
            }
            C::SortByTitle | C::SortByFileName | C::SortByPath => {
                self.playlist.sort(match cmd {
                    C::SortByTitle => SortKey::Title,
                    C::SortByFileName => SortKey::FileName,
                    _ => SortKey::Path,
                });
                self.pl_dirty += 1;
                self.update_next();
            }
            C::ReverseList => {
                self.playlist.reverse();
                self.pl_dirty += 1;
                self.update_next();
            }
            C::RandomizeList => {
                self.playlist.randomize();
                self.pl_dirty += 1;
                self.update_next();
            }
            C::MoveSelectionUp | C::MoveSelectionDown => {
                self.playlist.move_selected(if cmd == C::MoveSelectionUp { -1 } else { 1 });
                self.pl_dirty += 1;
                self.update_next();
            }
            C::PlaySelected => {
                let idx = self.playlist.selected_indices().first().copied().unwrap_or(self.playlist.cursor);
                self.play_index(idx);
            }
            C::TimeElapsed => self.settings_mut().timeleftmode = false,
            C::TimeRemaining => self.settings_mut().timeleftmode = true,
            C::ToggleTimeMode => {
                let v = !self.settings().timeleftmode;
                self.settings_mut().timeleftmode = v;
            }
            C::ToggleAlwaysOnTop => {
                let v = !self.settings().aot;
                self.settings_mut().aot = v;
                self.ui.push(UiReq::AlwaysOnTop);
            }
            C::ToggleDarkMode => {
                // The moon of a light theme picks a dark one at random, the sun of a dark one a light one.
                let next = crate::theme::opposite(&self.settings().theme, fastrand::usize(..));
                self.flash(format!("Theme: {next}"));
                self.settings_mut().theme = next.to_string();
            }
            C::ToggleFullscreen => {
                self.fullscreen = !self.fullscreen;
                self.flash(if self.fullscreen { "Full screen" } else { "Full screen off" });
                self.ui.push(UiReq::Fullscreen);
            }
            C::ToggleMainWindow => self.raise(),
            C::Minimize if self.settings().minimize_to_tray => {
                self.in_tray = true;
                self.ui.push(UiReq::Layout);
            }
            C::Minimize => self.ui.push(UiReq::Minimize),
            C::Preferences => self.ui.push(UiReq::Panel(PanelKind::Preferences)),
            C::About => {
                let text = format!(
                    "{}\n\nPlays your music. That is the whole trick.\nNo accounts, no ads, no cloud, no \"because you listened to...\".\nJust the files you already own, like it is 1999, with better corners.\n\nFree and open source, made in 2026 by Thermoptic Software.\nhttps://thermoptic.github.io/tr3wave/\n\nConfig: {}",
                    crate::edition::title(),
                    self.config.path().display()
                );
                self.ui.push(UiReq::Dialog(DialogKind::Info, Request::Info { title: format!("About {}", crate::edition::NAME), text }));
            }
        }
    }

    pub fn on_menu(&mut self, action: MenuAction) {
        match action {
            MenuAction::Cmd(c) => self.exec(c),
            MenuAction::EqBands(iso) => {
                self.settings_mut().eq_frequencies = iso as i32;
                self.push_eq();
            }
            MenuAction::EqLimiter => {
                let v = !self.settings().eq_limiter;
                self.settings_mut().eq_limiter = v;
                self.push_eq();
            }
            MenuAction::ReplayGain(mode) => {
                let s = self.settings_mut();
                match mode {
                    None => s.replaygain = false,
                    Some(m) => {
                        s.replaygain = true;
                        s.replaygain_mode = m;
                    }
                }
                self.push_engine_settings();
            }
            MenuAction::EqPreset(i, auto) => {
                let list = if auto { &self.eq_auto } else { &self.eq_presets };
                if let Some(p) = list.get(i).cloned() {
                    self.apply_preset(&p);
                }
            }
            MenuAction::EqDialog(kind) => self.request_dialog(kind),
            MenuAction::PlaySelected => self.exec(Command::PlaySelected),
            MenuAction::PlayBookmark(i) => {
                if let Some(b) = self.bookmarks.get(i) {
                    self.add(vec![b.location.clone()], AddMode::ReplaceAndPlay);
                }
            }
        }
    }
    /// ReplayGain and the equalizer's bands and limiter, which Preferences has no place for.
    pub fn sound_menu(&self) -> Vec<MenuItem> {
        let s = self.settings();
        vec![
            MenuItem::sub(
                "ReplayGain",
                vec![
                    MenuItem::action("Off", "", MenuAction::ReplayGain(None)).checked(!s.replaygain),
                    MenuItem::action("Track gain", "", MenuAction::ReplayGain(Some(0))).checked(s.replaygain && s.replaygain_mode == 0),
                    MenuItem::action("Album gain", "", MenuAction::ReplayGain(Some(1))).checked(s.replaygain && s.replaygain_mode == 1),
                ],
            ),
            MenuItem::sub(
                "Equalizer bands",
                vec![
                    MenuItem::action("Winamp bands (60Hz-16kHz)", "", MenuAction::EqBands(false)).checked(s.eq_frequencies == 0),
                    MenuItem::action("ISO bands (31Hz-16kHz)", "", MenuAction::EqBands(true)).checked(s.eq_frequencies == 1),
                    MenuItem::sep(),
                    MenuItem::action("Limiter (prevents clipping)", "", MenuAction::EqLimiter).checked(s.eq_limiter),
                ],
            ),
        ]
    }

    /// What the preset button on the toolbar says: the preset last loaded.
    pub fn eq_label(&self) -> String {
        let name = &self.settings().eq_preset;
        if name.is_empty() {
            "Presets".to_string()
        } else {
            name.clone()
        }
    }

    /// The list under the preset button: every preset at once, the one in use marked.
    pub fn eq_dropdown(&self) -> Vec<MenuItem> {
        let current = &self.settings().eq_preset;
        let mut items: Vec<MenuItem> = self
            .eq_presets
            .iter()
            .enumerate()
            .map(|(i, p)| MenuItem::action(&p.name, "", MenuAction::EqPreset(i, false)).checked(p.name.eq_ignore_ascii_case(current)))
            .collect();
        if items.is_empty() {
            items.push(MenuItem::label("(no presets)"));
        }
        items
    }

    pub fn eq_presets_menu(&self) -> Vec<MenuItem> {
        let presets = |auto: bool| -> Vec<MenuItem> {
            let list = if auto { &self.eq_auto } else { &self.eq_presets };
            let mut v: Vec<MenuItem> =
                list.iter().enumerate().take(40).map(|(i, p)| MenuItem::action(&p.name, "", MenuAction::EqPreset(i, auto))).collect();
            if v.is_empty() {
                v.push(MenuItem::label("(none)"));
            }
            v
        };
        vec![
            MenuItem::sub("Load", {
                let mut v = presets(false);
                v.push(MenuItem::sep());
                v.push(MenuItem::sub("Auto-load presets", presets(true)));
                v.push(MenuItem::cmd("Default", "", Command::EqLoadDefault));
                v.push(MenuItem::cmd("From EQF", "", Command::EqImportEqf));
                v
            }),
            MenuItem::sub(
                "Save",
                vec![
                    MenuItem::cmd("Preset", "", Command::EqPresetSave),
                    MenuItem::action("Auto-load preset", "", MenuAction::EqDialog(DialogKind::EqSavePreset { auto: true })),
                    MenuItem::cmd("Default", "", Command::EqSaveDefault),
                    MenuItem::sep(),
                    MenuItem::cmd("To EQF", "", Command::EqExportEqf),
                ],
            ),
            MenuItem::sub(
                "Delete",
                vec![
                    MenuItem::cmd("Preset", "", Command::EqPresetDelete),
                    MenuItem::action("Auto-load preset", "", MenuAction::EqDialog(DialogKind::EqDeletePreset { auto: true })),
                ],
            ),
            MenuItem::sep(),
            MenuItem::cmd("Reset to flat", "", Command::EqReset),
        ]
    }

    pub fn playlist_row_menu(&self) -> Vec<MenuItem> {
        use Command as C;
        vec![
            MenuItem::action("Play item", "Enter", MenuAction::PlaySelected),
            MenuItem::sep(),
            MenuItem::cmd("Remove item(s)", "Del", C::PlRemoveSelected),
            MenuItem::cmd("Crop item(s)", "Ctrl+Del", C::PlCropSelected),
            MenuItem::sep(),
            MenuItem::cmd("View file info", "Alt+3", C::FileInfo),
            MenuItem::cmd("Playlist entry", "Ctrl+E", C::EditPlaylistEntry),
            MenuItem::cmd("Bookmark item(s)", "Alt+I", C::BookmarkSelected),
            MenuItem::cmd("Scan ReplayGain", "", C::ScanReplayGain),
            MenuItem::cmd("Copy playlist to clipboard", "", C::PlCopyToClipboard),
            MenuItem::cmd("Copy playlist to device", "", C::PlCopyToDevice),
            MenuItem::sep(),
            MenuItem::cmd("Save Quick Playlist", "", C::PlSaveQuick),
            MenuItem::sep(),
            MenuItem::sub("Sort", self.sort_menu()),
        ]
    }

    /// Puts every file in the playlist on the clipboard, as files to paste
    /// in a folder of the file manager. Web addresses have no file to copy.
    pub fn copy_playlist_to_clipboard(&mut self) {
        let files: Vec<PathBuf> = self
            .playlist
            .entries()
            .iter()
            .filter(|e| !is_url(&e.location))
            .map(|e| PathBuf::from(&e.location))
            .filter(|p| p.is_file())
            .collect();
        if files.is_empty() {
            return self.flash("No files in the playlist to copy");
        }
        match crate::clipboard::copy_files(&files) {
            Ok(()) => self.flash(if files.len() == 1 {
                "Playlist copied to clipboard".to_string()
            } else {
                format!("Playlist copied to clipboard ({} files)", files.len())
            }),
            Err(e) => {
                log::warn!("cannot copy to the clipboard: {e}");
                self.flash(format!("Clipboard: {e}"));
            }
        }
    }

    /// Moves the selected playlist rows to stand in front of row `at` (the length: the end), as a drag does.
    pub fn move_selected_to(&mut self, at: usize) {
        if self.playlist.move_selected_to(at) {
            self.pl_dirty += 1;
            self.update_next();
        }
    }

    /// Adds the picked rows of the playlist at the end of the M3U or M3U8 file `path`, and says what came of it.
    pub fn add_picked_to_file(&mut self, path: &str) {
        let entries: Vec<Entry> =
            self.playlist.selected_indices().into_iter().filter_map(|i| self.playlist.entries().get(i).cloned()).collect();
        let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
        if entries.is_empty() {
            return;
        }
        let items = plformats::items_from_entries(&entries);
        let tracks = |n: usize| format!("{n} {}", if n == 1 { "track" } else { "tracks" });
        match plformats::append_m3u(Path::new(path), &items) {
            Ok(done) if done.added == 0 => self.flash(format!("Already in {name}")),
            Ok(done) if done.skipped == 0 => self.flash(format!("Added {} to {name}", tracks(done.added))),
            Ok(done) => self.flash(format!("Added {} to {name} ({} already there)", tracks(done.added), done.skipped)),
            Err(e) => self.flash(format!("Could not add to {name}: {e}")),
        }
        self.library.tree.reload();
    }

    pub fn sort_menu(&self) -> Vec<MenuItem> {
        use Command as C;
        vec![
            MenuItem::cmd("Sort list by title", "Ctrl+Shift+1", C::SortByTitle),
            MenuItem::cmd("Sort list by filename", "Ctrl+Shift+2", C::SortByFileName),
            MenuItem::cmd("Sort list by path and filename", "Ctrl+Shift+3", C::SortByPath),
            MenuItem::sep(),
            MenuItem::cmd("Reverse list", "Ctrl+R", C::ReverseList),
            MenuItem::cmd("Randomize list", "Ctrl+Shift+R", C::RandomizeList),
        ]
    }

    // --- remote control --------------------------------------------------------

    pub fn on_remote(&mut self, remotes: Vec<Remote>) -> String {
        let mut reply = "ok".to_string();
        for r in remotes {
            match r {
                Remote::Open(files) => self.add(files, AddMode::ReplaceAndPlay),
                Remote::Add(files) => self.add(files, AddMode::Append),
                Remote::Cmd(c) => self.exec(c),
                Remote::SetVolumePercent(p) => self.set_volume((p as i32 * 255 + 50) / 100),
                Remote::VolumeStep(d) => self.set_volume(self.settings().volume + d * 255 / 100),
                Remote::SetPan(p) => self.set_balance(p),
                Remote::PanStep(d) => self.set_balance(self.settings().balance + d * 127 / 100),
                Remote::Shuffle(v) => {
                    let v = v.unwrap_or(!self.settings().shuffle);
                    self.settings_mut().shuffle = v;
                    self.update_next();
                }
                Remote::Repeat(v) => {
                    let v = v.unwrap_or(!self.settings().repeat);
                    self.settings_mut().repeat = v;
                    self.update_next();
                }
                Remote::SeekMs(ms) => self.seek_to(ms),
                Remote::Clear => self.exec(Command::ClearPlaylist),
                Remote::Show => self.raise(),
                Remote::Quit => self.exec(Command::Exit),
                Remote::Status => reply = self.status_json(),
            }
        }
        reply
    }

    /// Brings the windows up, out of the tray if they are there.
    fn raise(&mut self) {
        if std::mem::take(&mut self.in_tray) {
            self.ui.push(UiReq::Layout);
        }
        self.ui.push(UiReq::Raise);
    }

    pub fn media_snapshot(&self) -> crate::media::Snapshot {
        let s = self.settings();
        let status = match self.state() {
            PlayState::Playing => "Playing",
            PlayState::Paused => "Paused",
            PlayState::Stopped => "Stopped",
        };
        let track = self.playlist.current_entry().map(|e| {
            let playing = self.status.playing_id == Some(e.id);
            let meta = e.meta.as_deref();
            let title = match (&self.status.stream_title, playing) {
                (Some(t), true) => t.clone(),
                _ => meta.and_then(|m| m.title.clone()).unwrap_or_else(|| e.display.clone()),
            };
            crate::media::Track {
                id: e.id,
                title,
                artist: meta.and_then(|m| m.artist.clone()),
                album: meta.and_then(|m| m.album.clone()),
                url: e.location.clone(),
                length_ms: e.length_ms,
            }
        });
        crate::media::Snapshot {
            status,
            repeat: s.repeat,
            shuffle: s.shuffle,
            volume: s.volume as f64 / 255.0,
            track,
            notify: s.notify_tracks,
            tray: s.tray_icon || self.in_tray,
        }
    }

    pub fn status_json(&self) -> String {
        fn esc(s: &str) -> String {
            let mut o = String::new();
            for c in s.chars() {
                match c {
                    '"' => o.push_str("\\\""),
                    '\\' => o.push_str("\\\\"),
                    c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
                    c => o.push(c),
                }
            }
            o
        }
        let sh = self.engine.shared();
        let state = match sh.state() {
            PlayState::Playing => "playing",
            PlayState::Paused => "paused",
            PlayState::Stopped => "stopped",
        };
        let s = self.settings();
        let cur = self.playlist.current_entry();
        format!(
            "{{\"state\":\"{state}\",\"position_ms\":{},\"length_ms\":{},\"volume\":{},\"balance\":{},\"shuffle\":{},\"repeat\":{},\"index\":{},\"count\":{},\"title\":\"{}\",\"location\":\"{}\"}}",
            self.engine.position_ms(),
            sh.length_ms().map(|l| l.to_string()).unwrap_or_else(|| "null".into()),
            s.volume,
            s.balance,
            s.shuffle,
            s.repeat,
            self.playlist.current().map(|i| i.to_string()).unwrap_or_else(|| "null".into()),
            self.playlist.len(),
            esc(&cur.map(|e| e.display.clone()).unwrap_or_default()),
            esc(&cur.map(|e| e.location.clone()).unwrap_or_default()),
        )
    }
}

/// Shows `path` in the file manager: its folder opens with the file picked.
fn reveal(path: &str) -> std::io::Result<()> {
    use std::process::Command as Process;
    if cfg!(windows) {
        // Explorer wants `/select,` and the path as one argument.
        Process::new("explorer").arg(format!("/select,{}", path.replace('/', "\\"))).spawn().map(drop)
    } else if cfg!(target_os = "macos") {
        Process::new("open").args(["-R", path]).spawn().map(drop)
    } else {
        let dir = std::path::Path::new(path).parent().unwrap_or(std::path::Path::new("/"));
        Process::new("xdg-open").arg(dir).spawn().map(drop)
    }
}

/// The tags and format of a track as File info lists them.
pub fn meta_rows(m: &TrackMeta) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    let mut push = |k: &str, v: String| rows.push((k.to_string(), v));
    let fields = [
        ("Title", &m.title),
        ("Artist", &m.artist),
        ("Album", &m.album),
        ("Album artist", &m.album_artist),
        ("Year", &m.year),
        ("Track", &m.track),
        ("Disc", &m.disc),
        ("Genre", &m.genre),
        ("Composer", &m.composer),
        ("Comment", &m.comment),
        ("Codec", &m.codec),
    ];
    for (k, v) in fields {
        if let Some(v) = v {
            push(k, v.clone());
        }
    }
    if let Some(l) = m.length_ms {
        push("Length", format_duration_ms(l));
    }
    if let (Some(r), Some(c)) = (m.sample_rate, m.channels) {
        push("Format", format!("{r} Hz, {c} channel(s){}", m.bitrate_kbps.map(|b| format!(", {b} kbps")).unwrap_or_default()));
    }
    if let Some(g) = m.replaygain_track_gain {
        push("ReplayGain", format!("{g:+.2} dB (track)"));
    }
    rows
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_notice_is_typed_out_held_for_three_seconds_and_then_gone() {
        let ms = Duration::from_millis;
        let text = "Shuffle enabled";
        let typed = text.chars().count() as u64 * 16;
        assert_eq!(Model::typed(text, ms(0)).as_deref(), Some("|"), "begins with a cursor");
        assert_eq!(Model::typed(text, ms(48)).as_deref(), Some("Shu|"), "three letters in 48 ms");
        assert_eq!(Model::typed(text, ms(typed)).as_deref(), Some(text), "all of it, no cursor");
        assert_eq!(Model::typed(text, ms(typed + 2900)).as_deref(), Some(text), "held");
        assert_eq!(Model::typed(text, ms(typed + 3000)), None, "then the path is back");
    }

    #[test]
    fn a_notice_that_follows_another_does_not_start_over() {
        let mut m = with_songs(1);
        m.flash("Volume 45%");
        m.flash("Volume 46%");
        let shown = m.notice_text().unwrap();
        assert!(shown.starts_with("Volume 4"), "the common part is there at once: {shown}");
    }

    #[test]
    fn what_is_done_in_the_player_makes_a_notice() {
        let mut m = with_songs(2);
        assert_eq!(m.notice_text(), None);
        m.exec(Command::ToggleShuffle);
        assert!(m.notice.as_ref().is_some_and(|n| n.0 == "Shuffle enabled") && m.notice_live());
        m.exec(Command::ToggleShuffle);
        assert_eq!(m.notice.as_ref().map(|n| n.0.as_str()), Some("Shuffle disabled"));
    }

    use super::*;

    /// A model whose playlist holds `n` local entries titled "Song 1"...
    fn with_songs(n: usize) -> Model {
        let mut m = Model::for_tests();
        let items =
            (1..=n).map(|i| Item { location: format!("/music/{i}.mp3"), title: Some(format!("Song {i}")), length_ms: None }).collect();
        m.on_expanded(items, AddMode::Append);
        m
    }

    fn titles(m: &Model) -> Vec<String> {
        m.bookmarks.iter().map(|b| b.title.clone().unwrap_or_default()).collect()
    }

    #[test]
    fn adding_expands_each_location_through_its_source() {
        let dir = std::env::temp_dir().join(format!("tr3wave-add-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("album")).unwrap();
        for f in ["2.mp3", "1.mp3"] {
            std::fs::write(dir.join("album").join(f), b"").unwrap();
        }
        std::fs::write(dir.join("list.m3u"), "x.ogg\n").unwrap();
        let mut m = Model::for_tests();
        let at = |f: &str| f.split('/').fold(dir.clone(), |p, part| p.join(part)).to_string_lossy().into_owned();
        m.add_now(vec![at("album"), at("list.m3u"), "http://radio:8000/stream".into()], AddMode::Append);
        let got: Vec<_> = m.playlist.entries().iter().map(|e| e.location.clone()).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(got, [at("album/1.mp3"), at("album/2.mp3"), at("x.ogg"), "http://radio:8000/stream".into()]);
    }

    #[test]
    fn a_test_model_takes_its_settings_folder_with_it() {
        let m = Model::for_tests();
        let dir = m.paths.config_dir.clone();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bookmarks.m3u8"), "#EXTM3U\n").unwrap();
        drop(m);
        assert!(!dir.exists(), "{dir:?} left behind");
    }

    #[test]
    fn minimizing_to_the_tray_shows_the_icon_until_the_windows_come_back() {
        let mut m = Model::for_tests();
        m.settings_mut().tray_icon = false;
        m.exec(Command::Minimize);
        assert!(matches!(m.ui.pop(), Some(UiReq::Minimize)), "to the taskbar");
        assert!(!m.media_snapshot().tray);

        m.settings_mut().minimize_to_tray = true;
        m.exec(Command::Minimize);
        assert!(m.in_tray && matches!(m.ui.pop(), Some(UiReq::Layout)), "the windows hide");
        assert!(m.media_snapshot().tray, "the icon comes for them");

        m.on_remote(vec![Remote::Show]);
        assert!(!m.in_tray && !m.media_snapshot().tray, "back up, the icon goes");
        assert!(matches!(m.ui[..], [UiReq::Layout, UiReq::Raise]));

        m.settings_mut().tray_icon = true;
        m.exec(Command::Minimize);
        m.exec(Command::ToggleMainWindow);
        assert!(m.media_snapshot().tray, "an icon asked for stays");
    }

    #[test]
    fn the_right_click_menu_of_a_picked_file_offers_the_file_manager_and_a_copy() {
        let mut m = Model::for_tests();
        m.library.tree_mode = true;
        let has = |m: &Model| m.library_menu().iter().any(|i| i.label == "Show in the file manager");
        assert!(!has(&m), "nothing is picked: no file things");
        let dir = std::env::temp_dir().join(format!("tr3wave-reveal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.mp3"), b"x").unwrap();
        m.library_add_folder(&dir.to_string_lossy());
        let place = crate::library::Place {
            r: tr3wave_draw::Rect { x: 0, y: 0, w: 500, h: 300 },
            px: 12,
            gap: 3,
            thumb: Some((8, 18)),
            panes: None,
        };
        let p = crate::library::Parts::new(place, false);
        m.library.tree.press(place, p.table.rows.x + 20, p.table.rows.y + 2, false, false, false);
        assert!(has(&m), "a file is picked in the right list");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_preset_list_shows_every_preset_at_once_and_the_one_loaded_is_named_and_ticked() {
        use crate::menu::MenuAction;
        let mut m = Model::for_tests();
        assert_eq!(m.eq_label(), "Presets", "none loaded yet");
        let items = m.eq_dropdown();
        assert_eq!(items.len(), m.eq_presets.len(), "all of them, no Load submenu");
        assert!(items.iter().all(|i| i.sub.is_empty() && !i.checked));
        let n = m.eq_presets.iter().position(|p| p.name == "Treble Boost").expect("a built-in preset");
        let Some(MenuAction::EqPreset(i, false)) = items[n].action.clone() else { panic!("a preset") };
        m.on_menu(MenuAction::EqPreset(i, false));
        assert_eq!(m.eq_label(), "Treble Boost");
        let ticked: Vec<String> = m.eq_dropdown().into_iter().filter(|i| i.checked).map(|i| i.label).collect();
        assert_eq!(ticked, ["Treble Boost"]);
        assert_ne!(m.settings().eq_bands(), [31; 10], "and its bands are set");
        m.exec(Command::EqReset);
        assert_eq!(m.eq_label(), "Flat");
        let on = m.settings().use_eq;
        m.exec(Command::ToggleEq);
        assert_eq!(m.settings().use_eq, !on, "the toggle turns the equalizer on or off");
    }

    #[test]
    fn the_moon_picks_a_dark_theme_and_the_sun_a_light_one() {
        let mut m = Model::for_tests();
        m.settings_mut().theme = "Ember".into();
        for _ in 0..20 {
            m.exec(Command::ToggleDarkMode);
            assert!(crate::theme::is_dark(&m.settings().theme), "a light theme goes dark: {}", m.settings().theme);
            m.exec(Command::ToggleDarkMode);
            assert!(!crate::theme::is_dark(&m.settings().theme), "and a dark one goes light: {}", m.settings().theme);
        }
    }

    #[test]
    fn the_playlist_is_ordered_by_name_time_and_date_both_ways_with_the_unknown_last() {
        let dir = std::env::temp_dir().join(format!("tr3wave-sort-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let day = |d: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000 + d * 86_400);
        let mut entries = Vec::new();
        for (name, secs, d) in [("b", 200, 3), ("a", 300, 1), ("c", 100, 2)] {
            let path = dir.join(format!("{name}.mp3"));
            let f = std::fs::File::create(&path).unwrap();
            f.set_modified(day(d)).unwrap();
            entries.push(Item {
                location: path.to_string_lossy().into_owned(),
                title: Some(name.to_string()),
                length_ms: Some(secs * 1000),
            });
        }
        entries.push(Item { location: "http://radio:8000/live".into(), title: Some("radio".into()), length_ms: None });
        let mut m = Model::for_tests();
        m.on_expanded(entries, AddMode::Append);
        let order = |m: &Model| m.playlist.entries().iter().map(|e| e.display.clone()).collect::<Vec<_>>();
        m.sort_playlist(PlSort::Name, false);
        assert_eq!(order(&m), ["a", "b", "c", "radio"]);
        m.sort_playlist(PlSort::Name, true);
        assert_eq!(order(&m), ["radio", "c", "b", "a"]);
        m.sort_playlist(PlSort::Time, false);
        assert_eq!(order(&m), ["c", "b", "a", "radio"], "shortest first, the stream (no length) last");
        m.sort_playlist(PlSort::Time, true);
        assert_eq!(order(&m), ["a", "b", "c", "radio"], "longest first, and the stream is still last");
        m.sort_playlist(PlSort::Modified, true);
        assert_eq!(order(&m), ["b", "c", "a", "radio"], "newest first, the stream last");
        m.sort_playlist(PlSort::Modified, false);
        assert_eq!(order(&m), ["a", "c", "b", "radio"], "oldest first");
        // The track that plays stays the one that plays.
        m.playlist.set_current(Some(1));
        let playing = m.playlist.current_entry().map(|e| e.display.clone());
        m.sort_playlist(PlSort::Name, true);
        assert_eq!(m.playlist.current_entry().map(|e| e.display.clone()), playing);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn picked_playlist_rows_are_added_to_an_m3u_file_and_the_notice_says_how_many() {
        let dir = std::env::temp_dir().join(format!("tr3wave-addto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let list = dir.join("mix.m3u");
        std::fs::write(&list, "#EXTM3U\n").unwrap();
        let mut m = Model::for_tests();
        let songs = (1..=3)
            .map(|i| Item {
                location: dir.join(format!("{i}.mp3")).to_string_lossy().into_owned(),
                title: Some(format!("Song {i}")),
                length_ms: None,
            })
            .collect();
        m.on_expanded(songs, AddMode::Append);
        m.playlist.select_all(false);
        m.playlist.select_range(0, 1);
        m.add_picked_to_file(&list.to_string_lossy());
        assert_eq!(m.notice.as_ref().map(|n| n.0.as_str()), Some("Added 2 tracks to mix.m3u"));
        assert_eq!(plformats::read_file(&list).unwrap().len(), 2);
        m.playlist.select_range(0, 2);
        m.add_picked_to_file(&list.to_string_lossy());
        assert_eq!(m.notice.as_ref().map(|n| n.0.as_str()), Some("Added 1 track to mix.m3u (2 already there)"));
        m.playlist.select_range(2, 2);
        m.add_picked_to_file(&list.to_string_lossy());
        assert_eq!(m.notice.as_ref().map(|n| n.0.as_str()), Some("Already in mix.m3u"));
        assert_eq!(plformats::read_file(&list).unwrap().len(), 3);
        assert_eq!(m.playlist.len(), 3, "the playlist itself is not touched");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_heart_bookmarks_the_playing_track_and_takes_it_away_again() {
        let mut m = with_songs(3);
        m.exec(Command::ToggleBookmark);
        assert!(m.bookmarks.is_empty() && !m.is_bookmarked(), "nothing playing: nothing to bookmark");
        m.playlist.set_current(Some(1));
        assert!(!m.is_bookmarked());
        m.exec(Command::ToggleBookmark);
        assert_eq!(titles(&m), ["Song 2"], "the playing track is a bookmark now");
        assert!(m.is_bookmarked(), "so the heart is full");
        m.playlist.set_current(Some(0));
        assert!(!m.is_bookmarked(), "another track has an empty heart");
        m.playlist.set_current(Some(1));
        m.exec(Command::ToggleBookmark);
        assert!(m.bookmarks.is_empty() && !m.is_bookmarked(), "a second press takes it away");
        let again = Model::headless(m.paths.clone(), Config::load(m.paths.ini_file()));
        assert!(again.bookmarks.is_empty(), "and that is kept");
    }

    #[test]
    fn bookmarks_current_and_selected_and_persist() {
        let mut m = with_songs(3);
        m.exec(Command::AddBookmark); // nothing playing: nothing to add
        assert!(m.bookmarks.is_empty());
        m.playlist.set_current(Some(1));
        m.exec(Command::AddBookmark);
        m.playlist.select_only(0);
        m.playlist.select_range(0, 2);
        m.exec(Command::BookmarkSelected);
        assert_eq!(titles(&m), ["Song 2", "Song 1", "Song 2", "Song 3"]);
        assert_eq!(m.bookmarks[0].location, "/music/2.mp3");
        // Saved: a new model on the same settings directory sees them.
        let again = Model::headless(m.paths.clone(), Config::load(m.paths.ini_file()));
        assert_eq!(titles(&again), titles(&m));
    }

    #[test]
    fn eq_default_preset_saves_and_loads() {
        let mut m = Model::for_tests();
        m.set_eq_band(0, 10);
        m.exec(Command::EqSaveDefault);
        m.exec(Command::EqReset);
        assert_eq!(m.settings().eq_bands()[0], 31);
        m.exec(Command::EqLoadDefault);
        assert_eq!(m.settings().eq_bands()[0], 10);
    }

    #[test]
    fn an_emptied_playlist_can_be_got_back_until_something_is_added() {
        let mut m = with_songs(3);
        assert!(!m.can_undo_clear(), "nothing has been emptied");
        m.exec(Command::UndoClearPlaylist);
        assert_eq!(m.playlist.len(), 3, "an undo with nothing to undo does nothing");
        // Clear, and get it back.
        m.exec(Command::ClearPlaylist);
        assert!(m.playlist.is_empty() && m.can_undo_clear());
        m.exec(Command::UndoClearPlaylist);
        assert_eq!(m.playlist.len(), 3);
        assert_eq!(m.playlist.entries()[1].location, "/music/2.mp3", "the same tracks in the same order");
        assert!(!m.can_undo_clear(), "it is not offered twice");
        // Select everything and delete it: the same.
        m.playlist.select_all(true);
        m.exec(Command::PlRemoveSelected);
        assert!(m.playlist.is_empty() && m.can_undo_clear());
        // A track added since: no longer offered.
        m.on_expanded(vec![Item { location: "/music/new.mp3".into(), title: None, length_ms: None }], AddMode::Append);
        assert!(!m.can_undo_clear(), "the list is not empty");
        m.playlist.select_all(true);
        m.exec(Command::PlRemoveSelected);
        assert!(m.can_undo_clear(), "emptied again: it brings back the track that was there, not the old three");
        m.exec(Command::UndoClearPlaylist);
        assert_eq!(m.playlist.len(), 1);
        // Taking away only some does not empty it, so there is nothing to get back.
        let mut m = with_songs(3);
        m.playlist.select_only(0);
        m.exec(Command::PlRemoveSelected);
        assert_eq!(m.playlist.len(), 2);
        assert!(!m.can_undo_clear());
    }

    #[test]
    fn the_close_button_hides_the_window_in_the_tray_only_when_asked_and_exit_always_quits() {
        let mut m = with_songs(1);
        m.close_window();
        assert!(m.quit && !m.in_tray, "by default the close button quits");
        let mut m = with_songs(1);
        m.settings_mut().close_to_tray = true;
        m.close_window();
        assert!(!m.quit && m.in_tray, "with Close to the tray the windows hide");
        assert!(matches!(m.ui.pop(), Some(UiReq::Layout)));
        assert!(m.media_snapshot().tray, "and the tray icon is there to bring them back");
        m.exec(Command::Exit);
        assert!(m.quit, "File > Exit and the tray's Exit still quit");
        m.close_window();
        assert!(m.quit, "and a close after that is not turned into a hide");
    }

    #[test]
    fn about_has_the_version_the_home_page_and_who_made_it() {
        let mut m = with_songs(0);
        m.exec(Command::About);
        let Some(UiReq::Dialog(DialogKind::Info, Request::Info { text, .. })) = m.ui.last() else { panic!("no About") };
        assert!(text.starts_with(crate::edition::title().as_str()), "the version first: {text}");
        assert!(text.contains("https://thermoptic.github.io/tr3wave/"), "{text}");
        assert!(text.contains("2026") && text.contains("Thermoptic Software") && text.contains("open source"), "{text}");
    }

    #[test]
    fn generates_an_html_playlist() {
        let mut m = with_songs(2);
        m.exec(Command::PlGenerateHtml);
        assert!(matches!(m.ui.last(), Some(UiReq::Dialog(DialogKind::SaveHtml, _))));
        let path = m.paths.config_dir.join("list");
        std::fs::create_dir_all(&m.paths.config_dir).unwrap();
        m.on_dialog(DialogResult { kind: DialogKind::SaveHtml, values: vec![path.to_string_lossy().into_owned()] });
        let html = std::fs::read_to_string(path.with_extension("html")).unwrap();
        assert!(html.contains("<li>Song 2 <span>(?)</span></li>"));
    }

    #[test]
    fn the_libraries_bookmarks_folder_follows_the_bookmarks() {
        let mut m = Model::for_tests();
        m.library.tree.set_items(vec![crate::foldertree::Item::Folder {
            path: crate::foldertree::BOOKMARKS.into(),
            name: String::new(),
            child: false,
        }]);
        m.add_now(vec!["/music/1.mp3".into(), "/music/2.mp3".into()], AddMode::Append);
        m.playlist.select_only(1);
        m.exec(Command::BookmarkSelected);
        assert_eq!(m.library.tree.jump_rows().len(), 1, "the bookmark is in the Bookmarks folder at once");
        m.remove_bookmark(0);
        assert!(m.library.tree.jump_rows().is_empty());
    }

    #[test]
    fn the_player_comes_back_as_it_was_closed_stopped_but_ready_to_go_on() {
        use tr3wave_audio::{PlayState, StreamInfo};
        let dir = std::env::temp_dir().join(format!("tr3wave-resume-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let open = || Model::headless(Paths::resolve(Some(dir.clone())), Config::load(dir.join("tr3wave.ini")));
        let mut m = open();
        m.add_now(vec!["/music/1.mp3".into(), "/music/2.mp3".into(), "/music/3.mp3".into()], AddMode::Append);
        m.playlist.set_current(Some(1));
        let info = StreamInfo {
            sample_rate: 44_100,
            channels: 2,
            length_ms: Some(200_000),
            bitrate_kbps: Some(128),
            codec: "mp3".into(),
            seekable: true,
        };
        m.engine.simulate(PlayState::Playing, 83_000, &info);
        m.save_session();
        drop(m);
        // Opened again: the playlist and the track are back, nothing plays, and Play goes on from 83 s.
        let mut m = open();
        m.load_session();
        assert_eq!(m.playlist.len(), 3);
        assert_eq!(m.playlist.current(), Some(1));
        assert_eq!(m.state(), PlayState::Stopped, "no sound at the start");
        assert_eq!(m.resume, Some((1, 83_000)));
        m.play();
        assert_eq!(m.resume, None, "used once");
        // Closed again without playing: still the same.
        let mut m = open();
        m.load_session();
        m.save_session();
        drop(m);
        let mut m = open();
        m.load_session();
        assert_eq!(m.resume, Some((1, 83_000)), "kept while nothing played");
        // Another track played: the old place is forgotten.
        m.play_index(2);
        assert_eq!(m.resume, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn removing_and_playing_bookmarks() {
        let mut m = with_songs(2);
        m.playlist.select_range(0, 1);
        m.exec(Command::BookmarkSelected);
        m.remove_bookmark(0);
        m.remove_bookmark(7); // out of range: ignored
        assert_eq!(titles(&m), ["Song 2"]);
        let menu = m.bookmarks_menu();
        assert!(menu.iter().any(|i| i.label == "Song 2"));
    }
}
