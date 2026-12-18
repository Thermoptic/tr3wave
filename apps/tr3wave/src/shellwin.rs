//! The one-window player's window: creates it and the model, follows the
//! window's size and the display's scaling, turns the mouse into commands
//! and shows what `shell.rs` draws.

use crate::cli::{Options, Remote};
use crate::dialogs::{self, DialogResult};
use crate::find::{Col, Find, Out};
use crate::font::Font;
use crate::gfx::Icons;
use crate::keymap::Scope;
use crate::library::DropZone;
use crate::model::{AddMode, AppEvent, Model, UiReq};
use crate::panels::PanelKind;
use crate::pen::dialog;
use crate::platform::Surface;
use crate::scale::Scale;
use crate::shell::{self, Content, Corner, Edge, Focus, Ghost, Layout, Nav, Tool, WinBtn, MIN_SIZE, WINDOW_RADIUS};
use crate::shellbar::{BarLayout, BarView, Hit};
use crate::shellmenu::{self, Click, OpenMenu};
use crate::shellpanel::{Outcome, PanelHost};
use crate::shellplaylist::{Act, PlLayout, PlView};
use crate::widgets::{Key as FormKey, Rect};
use crate::{hotkeys, ipc, media};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tr3wave_audio::PlayState;
use tr3wave_core::config::{Config, Paths};
use tr3wave_core::Command;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{CursorIcon, Fullscreen, ResizeDirection, Window, WindowId, WindowLevel};

/// Opens the window and runs until it is closed.
pub fn run(opts: &Options) -> Result<(), String> {
    let class = opts.instance_class.clone().unwrap_or_else(|| "default".into());
    let socket = ipc::socket_path(&class);
    // A player that is running already takes the request, unless /NEW.
    if !opts.new_instance {
        let mut remotes = opts.remotes.clone();
        if opts.kill {
            remotes = vec![Remote::Quit];
        }
        let forwarded = if remotes.is_empty() { vec![Remote::Show] } else { remotes };
        match ipc::send(&socket, &forwarded) {
            Ok(reply) => {
                if forwarded.contains(&Remote::Status) {
                    println!("{reply}");
                }
                return Ok(());
            }
            Err(e) => {
                log::debug!("no instance at {}: {e}", socket.display());
                if opts.kill || forwarded.iter().all(|r| matches!(r, Remote::Quit | Remote::Status)) {
                    return Err("no running instance".into());
                }
            }
        }
    }
    if let Err(e) = tr3wave_audio::output::available() {
        log::error!("{e} — audio output will not work");
    }
    let event_loop = EventLoop::<AppEvent>::with_user_event().build().map_err(|e| format!("cannot open a display: {e}"))?;
    let proxy = event_loop.create_proxy();
    let paths = Paths::resolve(opts.ini_dir.clone());
    // The folder for music that travels with the program, with its note, made on the first start.
    if let Some(dir) = tr3wave_core::portable::music_dir() {
        tr3wave_core::portable::ensure_music_dir(&dir);
    }
    let ini = opts.config_file.clone().unwrap_or_else(|| paths.ini_file());
    let mut model = Model::new(paths, Config::load(ini), proxy.clone());
    model.load_session();
    let socket =
        if opts.new_instance && opts.instance_class.is_none() { ipc::socket_path(&format!("new-{}", std::process::id())) } else { socket };
    let server_proxy = proxy.clone();
    if let Err(e) = ipc::serve(socket.clone(), move |req| {
        let _ = server_proxy.send_event(AppEvent::Remote(req));
    }) {
        log::warn!("cannot create control socket {}: {e}", socket.display());
    }
    let media = media::spawn(proxy.clone(), model.engine.shared().clone(), &class);
    let hotkeys_proxy = proxy.clone();
    let hotkeys = hotkeys::Hotkeys::new(Arc::new(move |c| media::send(&hotkeys_proxy, vec![Remote::Cmd(c)])));
    // The one-window player is the folder tree, whatever the old library window is set to.
    model.library.tree_mode = true;
    model.on_remote(opts.remotes.clone());
    let font_name = model.settings().font_family.clone();
    crate::theme::set(&model.settings().theme);
    crate::font::set_style(crate::font::style_of(model.settings()));
    let mut app = ShellWindow {
        model,
        window: None,
        surface: None,
        font_name: font_name.clone(),
        font: Font::load(&font_name),
        icons: Icons::new(),
        pct: 100,
        cursor: (0, 0),
        held: None,
        seeking: None,
        mods: ModifiersState::empty(),
        last_click: None,
        lib_held: false,
        pl_drag: None,
        pl: PlView::default(),
        focus: Focus::Library,
        split: None,
        menu: None,
        panels: Vec::new(),
        maximized: false,
        maximized_before_fullscreen: false,
        hover_btn: None,
        media,
        hotkeys,
        pl_seen: 0,
        dropped: Vec::new(),
        find: None,
        tab_anim: None,
        tool_w: [82, 142, 110],
        analyzer: Default::default(),
        vis_last: None,
    };
    let result = event_loop.run_app(&mut app).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&socket);
    result
}

/// A press on a playlist row: where, which row, and whether the mouse has moved far enough to carry rows.
struct PlDrag {
    start: (i32, i32),
    row: usize,
    moved: bool,
}

struct ShellWindow {
    model: Model,
    window: Option<Arc<Window>>,
    surface: Option<Surface>,
    font: Font,
    /// The family `font` was loaded from.
    font_name: String,
    icons: Icons,
    /// The display's scaling, in percent.
    pct: i32,
    /// The mouse, in dialog pixels.
    cursor: (i32, i32),
    /// The slider the mouse button is held on.
    held: Option<Hit>,
    /// Where the seek knob is while it is held: 0.0 to 1.0.
    seeking: Option<f32>,
    mods: ModifiersState,
    /// When and where the last press was, to tell a double click.
    last_click: Option<(Instant, (i32, i32))>,
    /// The mouse button is held in the folder lists (a scroll bar or a row being carried).
    lib_held: bool,
    /// The playlist has a press held, to pick rows by moving.
    /// A press on a playlist row that may become a drag: the rows are carried to another place.
    pl_drag: Option<PlDrag>,
    /// The playlist column's scroll and anchor, and the column that has the keys.
    pl: PlView,
    focus: Focus,
    /// The border between two columns that is being dragged.
    split: Option<usize>,
    /// The menu that is open, if one is.
    menu: Option<OpenMenu>,
    /// The window fills the screen (its corners are square then).
    maximized: bool,
    /// The window was maximized when the full screen began, and is again when it ends.
    maximized_before_fullscreen: bool,
    /// The window button the mouse is over.
    hover_btn: Option<WinBtn>,
    /// tr3wave's own dialogs that are open, each in its window.
    panels: Vec<PanelHost>,
    /// The desktop's media keys and now-playing display.
    media: media::Controls,
    hotkeys: hotkeys::Hotkeys,
    /// The model's `pl_dirty` when the dialogs were last told of the playlist.
    pl_seen: u64,
    /// Files dropped on the window from another program, taken in when the batch of events is over.
    dropped: Vec<std::path::PathBuf>,
    /// The search bar (J) at the foot of a column, when one is open.
    find: Option<Find>,
    /// Tab pressed: when, and whether the mark is on its way to the playlist.
    tab_anim: Option<(Instant, bool)>,
    /// The widths of the toolbar buttons, as the last frame measured them.
    tool_w: [i32; 3],
    /// What the visualizer shows now, and when it was last worked out.
    analyzer: crate::visualizer::Analyzer,
    vis_last: Option<Instant>,
}

/// Where the window has not been kept yet.
const NO_POSITION: i32 = -32768;

/// What Enter and a double click in the library run here: they play what is opened, and Shift+Enter adds
/// it to the playlist; with "Enqueue as default action" (`enqueue`) it is the other way round.
fn open_command(c: Command, enqueue: bool) -> Command {
    match c {
        Command::LibraryOpen if enqueue => Command::LibraryEnqueue,
        Command::LibraryOpen => Command::LibraryPlay,
        Command::LibraryOpenOther if enqueue => Command::LibraryPlay,
        Command::LibraryOpenOther => Command::LibraryEnqueue,
        other => other,
    }
}

/// The keys the folder lists understand.
fn form_key(key: &Key) -> Option<FormKey> {
    Some(match key {
        Key::Named(n) => match n {
            NamedKey::Enter => FormKey::Enter,
            NamedKey::Backspace => FormKey::Backspace,
            NamedKey::Delete => FormKey::Delete,
            NamedKey::ArrowUp => FormKey::Up,
            NamedKey::ArrowDown => FormKey::Down,
            NamedKey::PageUp => FormKey::PageUp,
            NamedKey::PageDown => FormKey::PageDown,
            NamedKey::Home => FormKey::Home,
            NamedKey::End => FormKey::End,
            _ => return None,
        },
        _ => return None,
    })
}

impl ShellWindow {
    /// Size in screen pixels.
    fn size(&self) -> (i32, i32) {
        self.window.as_ref().map(|w| (w.inner_size().width as i32, w.inner_size().height as i32)).unwrap_or((0, 0))
    }

    fn layout(&self) -> Layout {
        let (w, h) = self.size();
        let s = self.model.settings();
        Layout::with_cols(dialog(self.pct, w), dialog(self.pct, h), (s.shell_tree_w, s.shell_contents_w))
            .with_text(s.window_font_px)
            .with_find(self.find.as_ref().map(|f| f.col))
            .with_tools(self.tool_w)
    }

    fn bar(&self) -> BarLayout {
        BarLayout::new(self.layout().bar)
    }

    fn playlist_layout(&self) -> PlLayout {
        PlLayout::new(self.layout().playlist_panel())
    }

    fn over_playlist(&self) -> bool {
        self.layout().playlist.contains(self.cursor.0, self.cursor.1)
    }

    /// The column the keys are in.
    fn focused_col(&self) -> Col {
        if self.focus == Focus::Playlist {
            Col::Playlist
        } else if self.model.library.tree.left_has_focus() {
            Col::Tree
        } else {
            Col::Contents
        }
    }

    /// Shift+Tab: the keys go to the left column, the folder list.
    fn switch_column_left(&mut self) {
        self.focus = Focus::Library;
        self.model.library.tree.focus_left(true);
        self.tab_anim = None;
        self.redraw();
    }

    /// Tab: the keys go from the folder list to the middle column, from there to the playlist, and
    /// from the playlist back to the middle column.
    fn switch_column(&mut self) {
        if self.focus == Focus::Library && self.model.library.tree.left_has_focus() {
            self.model.library.tree.focus_left(false);
            self.model.library.tree.mark_first_if_none();
            self.tab_anim = None;
        } else if self.focus == Focus::Playlist {
            self.focus = Focus::Library;
            self.model.library.tree.focus_left(false);
            // The row marked last is still the one; with none, the top one.
            self.model.library.tree.mark_first_if_none();
            self.tab_anim = Some((Instant::now(), false));
        } else {
            self.focus = Focus::Playlist;
            if !self.model.playlist.is_empty() && self.model.playlist.selected_indices().is_empty() {
                self.model.playlist.select_only(0);
                self.model.playlist.cursor = 0;
                self.pl.anchor = 0;
            }
            self.tab_anim = Some((Instant::now(), true));
        }
        self.redraw();
    }

    /// Opens the search bar at the foot of the column that has the keys.
    fn open_find(&mut self) {
        if self.find.is_some() {
            return;
        }
        let col = self.focused_col();
        match col {
            Col::Tree => self.model.library.tree.focus_left(true),
            Col::Contents => self.model.library.tree.focus_left(false),
            Col::Playlist => {
                // Every row is shown to begin with, the row picked still the one lit.
                self.pl.set_find(&self.model.playlist, "");
                self.pl.find_pick(self.model.playlist.cursor);
            }
        }
        self.find = Some(Find::new(col));
        self.redraw();
    }

    /// Filters the column again for what is typed in the search bar.
    fn refind(&mut self) {
        let Some(f) = &self.find else { return };
        let text = f.text.clone();
        match f.col {
            Col::Tree => self.model.library.tree.set_left_filter(&text),
            Col::Contents => self.model.library.tree.set_find_filter(&text),
            Col::Playlist => self.pl.set_find(&self.model.playlist, &text),
        }
    }

    /// The playlist changed while it is searched: the matches are found again and the pick stays.
    fn refind_playlist(&mut self) {
        if let Some(Find { col: Col::Playlist, text }) = &self.find {
            let (text, target) = (text.clone(), self.pl.find_target());
            self.pl.set_find(&self.model.playlist, &text);
            if let Some(n) = target {
                self.pl.find_pick(n);
            }
        }
    }

    /// Closes the search bar and shows the whole column again; nothing is played.
    fn close_find(&mut self) {
        let Some(f) = self.find.take() else { return };
        match f.col {
            Col::Tree => self.model.library.tree.set_left_filter(""),
            Col::Contents => self.model.library.tree.set_filter(String::new()),
            Col::Playlist => self.pl.clear_find(),
        }
    }

    /// Enter while the search bar is open: what Enter does without it, to the pick. A track plays,
    /// a folder opens (and its contents are not searched for what was typed for the one left);
    /// Shift+Enter adds a track or a folder to the playlist. The bar and what is typed stay.
    fn find_enter(&mut self, shift: bool) {
        let Some(col) = self.find.as_ref().map(|f| f.col) else { return };
        match col {
            Col::Playlist => {
                if let (false, Some(n)) = (shift, self.pl.find_target()) {
                    self.model.playlist.select_only(n);
                    self.model.playlist.cursor = n;
                    self.pl.anchor = n;
                    self.model.play_index(n);
                }
            }
            Col::Contents | Col::Tree => {
                let before = self.model.library.tree.path_text();
                let (_, run) = self.model.library.key(self.layout().tree_place(), FormKey::Enter, shift);
                if let Some(c) = run {
                    self.model.exec(open_command(c, self.model.settings().enqueue_default));
                }
                // A folder was opened: the new list is not the one that was searched.
                if col == Col::Contents && self.model.library.tree.path_text() != before {
                    if let Some(f) = self.find.as_mut() {
                        f.text.clear();
                    }
                    self.model.library.tree.set_filter(String::new());
                }
            }
        }
    }

    /// The Jump button: goes to the pick and plays it, the bar goes away and the whole column comes back with it marked.
    fn commit_find(&mut self) {
        let Some(f) = self.find.take() else { return };
        match f.col {
            Col::Playlist => {
                let target = self.pl.find_target();
                self.pl.clear_find();
                if let Some(n) = target {
                    let (len, page) = (self.model.playlist.len(), self.playlist_layout().page());
                    self.model.playlist.select_only(n);
                    self.model.playlist.cursor = n;
                    self.pl.anchor = n;
                    self.pl.show(n, len, page);
                    self.model.play_index(n);
                }
            }
            Col::Contents => {
                let marked = self.model.library.tree.marked_path();
                self.model.library.tree.set_filter(String::new());
                if let Some(path) = marked {
                    self.model.library.tree.mark_path(&path);
                    // What Enter does on that row in the list.
                    let (_, run) = self.model.library.key(self.layout().tree_place(), FormKey::Enter, false);
                    if let Some(c) = run {
                        self.model.exec(open_command(c, self.model.settings().enqueue_default));
                    }
                }
            }
            // The folder picked stays on screen in the middle column.
            Col::Tree => self.model.library.tree.set_left_filter(""),
        }
    }

    /// A key while the search bar is open.
    fn find_key(&mut self, event_loop: &ActiveEventLoop, event: &winit::event::KeyEvent) {
        let keys: Vec<FormKey> = match &event.logical_key {
            Key::Named(NamedKey::Escape) => vec![FormKey::Escape],
            k if form_key(k).is_some() => form_key(k).into_iter().collect(),
            _ if self.mods.control_key() || self.mods.alt_key() => vec![],
            _ => event.text.iter().flat_map(|t| t.chars()).map(FormKey::Char).collect(),
        };
        for key in keys {
            let Some(find) = self.find.as_mut() else { break };
            let col = find.col;
            match find.key(key) {
                Out::None => {}
                Out::Edited => self.refind(),
                Out::Move(k) => match col {
                    Col::Playlist => {
                        let page = self.playlist_layout().page();
                        self.pl.find_move(k, page);
                    }
                    _ => {
                        let at = self.layout().tree_place();
                        self.model.library.key(at, k, false);
                    }
                },
                Out::Enter => self.find_enter(self.mods.shift_key()),
                Out::Close => self.close_find(),
            }
        }
        self.after_model(event_loop);
        self.redraw();
    }

    /// Where the pointer is in the window, in dialog pixels, now. A drag from another program sends no mouse
    /// events, so the place of the last one is not it.
    #[cfg(windows)]
    fn pointer_now(&self) -> (i32, i32) {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut at = POINT { x: 0, y: 0 };
        // SAFETY: `at` is a point to write to.
        let got = unsafe { GetCursorPos(&mut at) } != 0;
        match (got, self.window.as_ref().and_then(|w| w.inner_position().ok())) {
            (true, Some(origin)) => (dialog(self.pct, at.x - origin.x), dialog(self.pct, at.y - origin.y)),
            _ => self.cursor,
        }
    }

    #[cfg(not(windows))]
    fn pointer_now(&self) -> (i32, i32) {
        self.cursor
    }

    /// Where a drop at the pointer lands: a folder on the left column becomes a folder of the library, anything
    /// else goes to the playlist, at the row it is over when it is over the playlist.
    fn drop_zone(&self) -> DropZone {
        let (x, y) = self.pointer_now();
        let l = self.layout();
        if l.tree.contains(x, y) {
            DropZone::Folders
        } else if l.playlist.contains(x, y) {
            DropZone::Playlist(Some(self.pl.drop_index(&self.playlist_layout(), self.model.playlist.len(), y)))
        } else {
            DropZone::Playlist(None)
        }
    }

    /// Where playlist rows carried by the mouse would stand if let go now, when it is over the playlist.
    fn drag_drop_index(&self) -> Option<usize> {
        if !self.over_playlist() {
            return None;
        }
        Some(self.pl.drop_index(&self.playlist_layout(), self.model.playlist.len(), self.cursor.1))
    }

    /// The playlist row that tracks carried over the mouse would go in front of: a row, or the end.
    fn drop_row(&self) -> Option<usize> {
        if !self.over_playlist() {
            return None;
        }
        let len = self.model.playlist.len();
        let (x, y) = self.cursor;
        Some(self.pl.row_at(&self.playlist_layout(), len, x, y).unwrap_or(len))
    }

    /// What the playlist's input asked of the model.
    fn run(&mut self, act: Act) {
        match act {
            Act::None => {}
            Act::Play(i) => self.model.play_index(i),
            Act::Remove => self.model.exec(Command::PlRemoveSelected),
            Act::Move(-1) => self.model.exec(Command::MoveSelectionUp),
            Act::Move(_) => self.model.exec(Command::MoveSelectionDown),
        }
    }

    /// The size of the window in dialog pixels.
    fn win(&self) -> (i32, i32) {
        let (w, h) = self.size();
        (dialog(self.pct, w), dialog(self.pct, h))
    }

    /// The size of the text of the menus, the columns and the player bar.
    fn sizes(&self) -> (i32, i32, i32) {
        let s = self.model.settings();
        (s.menu_font_px, s.window_font_px, s.player_font_px)
    }

    /// The names on the menu bar.
    fn titles(&mut self) -> Vec<Rect> {
        crate::pen::set_size(self.sizes().0);
        let menu = self.layout().menu;
        shellmenu::bar_titles(&mut self.font, self.pct, menu)
    }

    fn open_menu(&mut self, which: usize) {
        crate::pen::set_size(self.sizes().0);
        let (win, pct) = (self.win(), self.pct);
        let titles = self.titles();
        let items = shellmenu::items(&self.model, which);
        self.menu = Some(OpenMenu::open(which, items, titles[which], &mut self.font, pct, win));
    }

    /// A press while a menu is open, or on a name of the bar. True when the menu took it.
    fn press_menu(&mut self) -> bool {
        let (x, y) = self.cursor;
        let on_title = self.titles().iter().position(|r| r.contains(x, y));
        let open = self.menu.as_ref().map(|m| m.bar);
        let click = self.menu.as_ref().map(|m| m.click(x, y));
        match (open, on_title, click) {
            (Some(bar), Some(i), _) => {
                if bar == Some(i) {
                    self.menu = None;
                } else {
                    self.open_menu(i);
                }
            }
            (Some(_), None, Some(Click::Action(action))) => {
                self.menu = None;
                self.model.on_menu(action);
            }
            (Some(_), None, Some(Click::Inside)) => {}
            (Some(_), None, _) => self.menu = None,
            (None, Some(i), _) => self.open_menu(i),
            (None, None, _) => return false,
        }
        true
    }

    /// The mouse moved with a menu open: it follows, and moving over another name opens that menu.
    fn hover_menu(&mut self) {
        crate::pen::set_size(self.sizes().0);
        let (x, y) = self.cursor;
        let (win, pct) = (self.win(), self.pct);
        if let Some(i) = self.titles().iter().position(|r| r.contains(x, y)) {
            // A right-click menu does not give way to the names on the bar by hovering.
            if self.menu.as_ref().is_some_and(|m| m.bar.is_some()) && self.menu.as_ref().map(|m| m.bar) != Some(Some(i)) {
                self.open_menu(i);
            }
        } else if let Some(menu) = &mut self.menu {
            menu.hover(x, y, &mut self.font, pct, win);
        }
    }

    /// A right click: the row under it is picked, and the menu of what is there opens.
    fn press_right(&mut self) {
        crate::pen::set_size(self.sizes().0);
        self.menu = None;
        let (x, y) = self.cursor;
        let (win, pct) = (self.win(), self.pct);
        let items = if self.over_playlist() {
            self.focus = Focus::Playlist;
            let len = self.model.playlist.len();
            let row = self.pl.row_at(&self.playlist_layout(), len, x, y);
            if let Some(n) = row.filter(|&n| !self.model.playlist.selected_indices().contains(&n)) {
                self.pl.click(&mut self.model.playlist, n, false, false, false);
            }
            shellmenu::playlist_menu(&self.model, row.is_some())
        } else if self.over_lists() {
            self.focus = Focus::Library;
            self.model.library.press_right(self.layout().tree_place(), x, y);
            shellmenu::library_menu(&self.model)
        } else {
            return;
        };
        self.menu = Some(OpenMenu::popup(items, (x, y), &mut self.font, pct, win));
    }

    /// A key that is no typing in a list: the shortcuts of the player.
    fn shortcut(&mut self, event_loop: &ActiveEventLoop, code: KeyCode) {
        let (ctrl, shift, alt) = (self.mods.control_key(), self.mods.shift_key(), self.mods.alt_key());
        if ctrl && code == KeyCode::KeyA && self.focus == Focus::Library {
            self.model.library.select_all();
            return self.redraw();
        }
        // Alt and an arrow go back, forward and up in the folders.
        if alt && !ctrl && self.focus == Focus::Library {
            let nav = match code {
                KeyCode::ArrowLeft => Some(Nav::Back),
                KeyCode::ArrowRight => Some(Nav::Forward),
                KeyCode::ArrowUp => Some(Nav::Up),
                _ => None,
            };
            if let Some(nav) = nav {
                self.navigate(nav);
                return self.redraw();
            }
        }
        // Alt and the first letter of a menu opens it.
        if alt && !ctrl {
            let which = match code {
                KeyCode::KeyF => Some(0),
                KeyCode::KeyE => Some(1),
                KeyCode::KeyV => Some(2),
                KeyCode::KeyP => Some(3),
                KeyCode::KeyT => Some(4),
                KeyCode::KeyH => Some(5),
                _ => None,
            };
            if let Some(which) = which {
                self.open_menu(which);
                return self.redraw();
            }
        }
        let scope = (self.focus == Focus::Playlist).then_some(Scope::Playlist);
        let cmd = scope
            .and_then(|s| self.model.keymap.find(s, code, ctrl, shift, alt))
            .or_else(|| self.model.keymap.find(Scope::Global, code, ctrl, shift, alt));
        // In the folder tree, Jump to file searches its files.
        let cmd = match cmd {
            Some(Command::JumpToFile) if self.focus == Focus::Library => Some(Command::LibraryJump),
            c => c,
        };
        if let Some(c) = cmd {
            self.model.exec(c);
            self.after_model(event_loop);
        }
    }

    /// Keeps where the window is, to open there next time.
    fn remember_window(&mut self) {
        let Some(w) = &self.window else { return };
        let (maxed, minimised) = (w.is_maximized(), w.is_minimized().unwrap_or(false));
        let (scale, size, pos) = (w.scale_factor(), w.inner_size(), w.outer_position().ok());
        let s = self.model.settings_mut();
        s.shell_max = maxed;
        if maxed || minimised {
            return; // the size and place it comes back to are the ones before
        }
        s.shell_w = (size.width as f64 / scale).round() as i32;
        s.shell_h = (size.height as f64 / scale).round() as i32;
        if let Some(p) = pos.filter(|p| p.x > -30_000 && p.y > -30_000) {
            (s.shell_x, s.shell_y) = (p.x, p.y);
        }
    }

    /// Opens a dialog of tr3wave's, or brings it up when it is open.
    fn open_panel(&mut self, event_loop: &ActiveEventLoop, kind: PanelKind) {
        if let Some(p) = self.panels.iter().find(|p| p.panel.kind() == kind) {
            return p.window.focus_window();
        }
        let scale = self.window.as_ref().map_or(1.0, |w| w.scale_factor());
        if let Some(host) = PanelHost::open(event_loop, kind, &self.model, &mut self.font, scale) {
            self.panels.push(host);
        }
    }

    /// Whether the point is over one of the two folder lists.
    fn over_lists(&self) -> bool {
        let l = self.layout();
        l.tree.contains(self.cursor.0, self.cursor.1) || l.contents.contains(self.cursor.0, self.cursor.1)
    }

    fn redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn paint(&mut self) {
        let (w, h) = self.size();
        let Some(window) = &self.window else { return };
        self.pct = (window.scale_factor() * 100.0).round().clamp(100.0, 300.0) as i32;
        crate::font::set_style(crate::font::style_of(self.model.settings()));
        self.tool_w = shell::tool_widths(&mut self.font, self.pct, self.model.settings().menu_font_px);
        let drop_at = if self.lib_held && self.model.library.carrying() {
            self.drop_row()
        } else if self.pl_drag.as_ref().is_some_and(|d| d.moved) {
            self.drag_drop_index()
        } else {
            None
        };
        let page = PlLayout::new(self.layout().playlist_panel()).page();
        let Some(surface) = &mut self.surface else { return };
        if w == 0 || h == 0 {
            return; // minimised
        }
        // The mark on its way from one column to the other.
        let tab = self.tab_anim.and_then(|(at, to_playlist)| {
            let t = at.elapsed().as_secs_f32() / shell::TAB_SECS;
            (t < 1.0).then(|| shell::tab_fractions(to_playlist, t))
        });
        if tab.is_none() {
            self.tab_anim = None;
        }
        // The visualizer: the last of what was played, looked at; it dies away when the music stops.
        let look = crate::visualizer::Look::of(self.model.settings());
        let show_vis = look.any() && (self.model.state() == PlayState::Playing || !self.analyzer.frame().is_silent());
        if show_vis {
            let now = Instant::now();
            let dt = self.vis_last.map_or(1.0 / 30.0, |t| now.duration_since(t).as_secs_f32());
            self.vis_last = Some(now);
            let mut samples = [0.0f32; crate::visualizer::WINDOW];
            let shared = self.model.engine.shared();
            if self.model.state() == PlayState::Playing {
                shared.vis.lock().read(shared.played_frames(), &mut samples);
            }
            let smooth = self.model.settings().vis_smooth.clamp(0, 95) as f32 / 100.0;
            self.analyzer.step(&samples, shared.sample_rate(), dt, smooth);
        } else {
            self.vis_last = None;
        }
        // Playlist rows carried by the mouse: a note at the pointer, and what letting go would do.
        let ghost = self.pl_drag.as_ref().filter(|d| d.moved).map(|_| {
            let n = self.model.playlist.selected_count();
            let (text, ok) = match self.model.library.tree.carry_verdict() {
                Some(true) => (Some(if n == 1 { "Add track to m3u".to_string() } else { format!("Add {n} tracks to m3u") }), true),
                Some(false) => (Some("Can't add to this file".to_string()), false),
                None => (None, true),
            };
            Ghost { at: self.cursor, text, ok }
        });
        let view = BarView::of(&self.model);
        let playing = self.model.playlist.current_entry().map(|e| e.location.clone());
        // A notice (what was just done) is typed out where the path is, for a few seconds.
        let notice = self.model.notice_text();
        let path = notice.clone().unwrap_or_else(|| self.model.library.tree.path_text());
        let eq_name = self.model.eq_label();
        self.pl.clamp(self.model.playlist.len(), page);
        let content = Content {
            drop_at,
            ghost,
            bar: &view,
            seeking: self.seeking,
            tree: &self.model.library.tree,
            playing: playing.as_deref(),
            playlist: &self.model.playlist,
            pl_view: &self.pl,
            find: self.find.as_ref(),
            vis: show_vis.then(|| (self.analyzer.frame(), look)),
            is_playing: self.model.state() == PlayState::Playing,
            focus: self.focus,
            tab,
            menu: self.menu.as_ref(),
            cols: (self.model.settings().shell_tree_w, self.model.settings().shell_contents_w),
            sizes: (self.model.settings().menu_font_px, self.model.settings().window_font_px, self.model.settings().player_font_px),
            nav: {
                let t = &self.model.library.tree;
                [t.can_back(), t.can_forward(), t.can_up()]
            },
            path: &path,
            notice: notice.is_some(),
            fullscreen: self.model.fullscreen,
            eq: (self.model.settings().use_eq, self.model.settings().autoload_eq, &eq_name),
            maximized: self.maximized || self.model.fullscreen,
            hover: self.hover_btn,
        };
        let frame = shell::render(w, h, self.pct, &mut self.font, &self.icons, &content);
        // The corners of a window that is not maximized are round: outside the arc it is see-through.
        let radius = if self.maximized || self.model.fullscreen { 0 } else { crate::pen::screen(self.pct, WINDOW_RADIUS) };
        surface.present((w, h), |buf| {
            Scale::ONE.present(&frame, buf, w as usize, h as usize);
            crate::gfx::round_corners(buf, w as usize, h as usize, radius);
        });
        if tab.is_some() {
            self.redraw();
        }
    }

    /// Which edge or corner of the window the mouse is at, to drag the size by. None when maximized.
    fn edge_at(&self, at: (i32, i32)) -> Option<ResizeDirection> {
        if self.maximized || self.model.fullscreen {
            return None;
        }
        Some(match shell::edge_at(self.win(), at)? {
            Edge::North => ResizeDirection::North,
            Edge::South => ResizeDirection::South,
            Edge::East => ResizeDirection::East,
            Edge::West => ResizeDirection::West,
            Edge::NorthEast => ResizeDirection::NorthEast,
            Edge::NorthWest => ResizeDirection::NorthWest,
            Edge::SouthEast => ResizeDirection::SouthEast,
            Edge::SouthWest => ResizeDirection::SouthWest,
        })
    }

    /// Maximizes the window, or gives it back its size.
    fn toggle_maximize(&mut self) {
        if let Some(window) = &self.window {
            window.set_maximized(!window.is_maximized());
        }
    }

    /// A press on the window's own frame: an edge to drag the size by, one of its three buttons, or the
    /// empty part of the top row, which moves the window (and a double click on it maximizes). True when it took the press.
    fn press_chrome(&mut self) -> bool {
        let (x, y) = self.cursor;
        if let (Some(dir), Some(window)) = (self.edge_at(self.cursor), &self.window) {
            let _ = window.drag_resize_window(dir);
            return true;
        }
        let layout = self.layout();
        match layout.window_button_at(x, y) {
            Some(WinBtn::Minimize) => self.model.exec(Command::Minimize),
            Some(WinBtn::Maximize) => self.toggle_maximize(),
            Some(WinBtn::Close) => self.model.close_window(),
            None => {
                if !self.over_title_row_gap(&layout) {
                    return false;
                }
                let double = self
                    .last_click
                    .is_some_and(|(t, (cx, cy))| t.elapsed() < Duration::from_millis(500) && (x - cx).abs() <= 4 && (y - cy).abs() <= 4);
                self.last_click = if double { None } else { Some((Instant::now(), (x, y))) };
                if double {
                    self.toggle_maximize();
                } else if let Some(window) = &self.window {
                    let _ = window.drag_window();
                }
            }
        }
        true
    }

    /// Whether the mouse is on the empty part of the top row: after the names of the menus and before the
    /// buttons, or at the logo. That is what the window is moved by.
    fn over_title_row_gap(&mut self, layout: &Layout) -> bool {
        let (x, y) = self.cursor;
        if y < 0 || y >= layout.menu.h {
            return false;
        }
        let titles = self.titles();
        let (start, end) = (titles.first().map_or(0, |r| r.x), titles.last().map_or(0, |r| r.x + r.w));
        x < start || layout.drag_area(end).contains(x, y)
    }

    fn press(&mut self) {
        // The window's frame comes first, unless a menu is open (then a press closes it, or picks from it).
        if self.menu.is_none() && self.press_chrome() {
            return;
        }
        if self.press_menu() {
            return;
        }
        if let Some(which) = self.layout().splitter_at(self.cursor.0, self.cursor.1) {
            let double =
                self.last_click.is_some_and(|(t, (cx, _))| t.elapsed() < Duration::from_millis(400) && (self.cursor.0 - cx).abs() <= 4);
            self.last_click = Some((Instant::now(), self.cursor));
            if double {
                // Back to the widths the window's size gives.
                let s = self.model.settings_mut();
                (s.shell_tree_w, s.shell_contents_w) = (0, 0);
            } else {
                self.split = Some(which);
            }
            return;
        }
        let bar = self.bar();
        let Some(hit) = bar.hit(self.cursor.0, self.cursor.1) else { return self.press_lists() };
        match hit {
            Hit::Heart => self.model.exec(Command::ToggleBookmark),
            Hit::Shuffle => self.model.exec(Command::ToggleShuffle),
            Hit::Repeat => self.model.exec(Command::ToggleRepeat),
            Hit::Prev => self.model.exec(Command::Previous),
            Hit::Next => self.model.exec(Command::Next),
            Hit::PlayPause => match self.model.state() {
                PlayState::Playing => self.model.pause_toggle(),
                _ => self.model.play(),
            },
            Hit::Seek | Hit::Volume => {
                self.held = Some(hit);
                self.drag();
            }
        }
    }

    fn press_lists(&mut self) {
        let (x, y) = self.cursor;
        let layout = self.layout();
        if layout.find_button().is_some_and(|b| b.contains(x, y)) {
            return self.commit_find();
        }
        if layout.find_close().is_some_and(|b| b.contains(x, y)) {
            return self.close_find();
        }
        if layout.add_button().contains(x, y) {
            return self.model.exec(Command::LibraryAddFolder);
        }
        match layout.corner_at(x, y) {
            Some(Corner::EqOn) => return self.model.exec(Command::ToggleEq),
            Some(Corner::EqAuto) => return self.model.exec(Command::ToggleEqAutoload),
            // The list of all the presets drops from the button at once.
            Some(Corner::EqPresets) => {
                crate::pen::set_size(self.sizes().0);
                let (win, pct) = (self.win(), self.pct);
                let b = layout.corner_buttons()[2].1;
                let items = self.model.eq_dropdown();
                self.menu = Some(OpenMenu::popup(items, (b.x, b.y + b.h + 2), &mut self.font, pct, win));
                return;
            }
            Some(Corner::Mode) => return self.model.exec(Command::ToggleDarkMode),
            Some(Corner::Fullscreen) => return self.model.exec(Command::ToggleFullscreen),
            None => {}
        }
        if let Some(nav) = layout.nav_at(x, y) {
            self.navigate(nav);
            return;
        }
        match layout.tool_at(x, y) {
            Some(Tool::Play) => return self.model.exec(Command::LibraryPlay),
            Some(Tool::Add) => return self.model.exec(Command::LibraryEnqueue),
            // Starting over: what plays would go on without a title, so it stops too.
            Some(Tool::Clear) => {
                self.model.exec(Command::Stop);
                return self.model.exec(Command::ClearPlaylist);
            }
            None => {}
        }
        if !self.over_lists() && !self.over_playlist() {
            return;
        }
        let double = self
            .last_click
            .is_some_and(|(t, (cx, cy))| t.elapsed() < Duration::from_millis(400) && (x - cx).abs() <= 4 && (y - cy).abs() <= 4);
        self.last_click = if double { None } else { Some((Instant::now(), (x, y))) };
        if self.over_playlist() {
            self.focus = Focus::Playlist;
            if let Some(by) = self.pl.heading_at(&self.playlist_layout(), self.sizes().1, x, y) {
                let (by, reverse) = self.pl.sort_click(by);
                self.model.sort_playlist(by, reverse);
                return;
            }
            let len = self.model.playlist.len();
            // With the search open a press picks a match, and a double click goes to it.
            if self.pl.find.is_some() {
                if let Some(n) = self.pl.row_at(&self.playlist_layout(), len, x, y) {
                    self.pl.find_pick(n);
                    if double {
                        self.commit_find();
                    }
                }
                return;
            }
            if let Some(n) = self.pl.row_at(&self.playlist_layout(), len, x, y) {
                let plain = !double && !self.mods.shift_key() && !self.mods.control_key();
                // A press on one of several picked rows keeps them all, so they can be carried together;
                // letting go without moving then picks just that row.
                let in_block =
                    plain && self.model.playlist.entry(n).is_some_and(|e| e.selected) && self.model.playlist.selected_count() > 1;
                let act = if in_block {
                    Act::None
                } else {
                    self.pl.click(&mut self.model.playlist, n, self.mods.shift_key(), self.mods.control_key(), double)
                };
                // Held and moved, a plain press carries the picked rows to another place.
                self.pl_drag = plain.then_some(PlDrag { start: (x, y), row: n, moved: false });
                self.run(act);
            }
            return;
        }
        self.focus = Focus::Library;
        let reaction = self.model.library.press(layout.tree_place(), x, y, self.mods.shift_key(), self.mods.control_key(), double);
        self.lib_held = reaction.capture;
        if let Some(c) = reaction.run {
            self.model.exec(open_command(c, self.model.settings().enqueue_default));
        }
    }

    /// Back, forward or up in the folders.
    fn navigate(&mut self, nav: Nav) {
        let tree = &mut self.model.library.tree;
        match nav {
            Nav::Back => tree.back(),
            Nav::Forward => tree.forward(),
            Nav::Up => tree.up(),
        }
        self.focus = Focus::Library;
    }

    /// The held slider follows the mouse.
    fn drag(&mut self) {
        let bar = self.bar();
        match self.held {
            Some(Hit::Seek) => {
                if BarView::of(&self.model).len_ms.is_some() && self.model.state() != PlayState::Stopped {
                    self.seeking = Some(BarLayout::fraction(bar.seek, self.cursor.0));
                }
            }
            Some(Hit::Volume) => self.model.set_volume((BarLayout::fraction(bar.volume, self.cursor.0) * 255.0).round() as i32),
            _ => {}
        }
    }

    fn release(&mut self) {
        if let Some(drag) = self.pl_drag.take() {
            if drag.moved {
                // Let go over a playlist file in the folder column, the rows are added to it.
                if let Some(file) = self.model.library.tree.drop_target() {
                    self.model.add_picked_to_file(&file);
                }
                // Let go over the playlist, the rows stand where the line was; anywhere else, they stay.
                else if let Some(at) = self.drag_drop_index() {
                    self.model.move_selected_to(at);
                }
                self.model.library.tree.carry_ended();
            } else if self.model.playlist.selected_count() > 1 {
                // Pressed and let go on one of several picked rows: just that row is picked.
                self.pl.click(&mut self.model.playlist, drag.row, false, false, false);
            }
        }
        if self.split.take().is_some() {
            // What the borders came to, after the window's least widths are kept.
            let l = self.layout();
            let s = self.model.settings_mut();
            (s.shell_tree_w, s.shell_contents_w) = (l.tree.w, l.contents.w);
        }
        if std::mem::take(&mut self.lib_held) {
            let (x, y) = self.cursor;
            // Tracks carried out of the library go in front of the row they are let go over.
            if self.model.library.take_carried() {
                if let Some(row) = self.drop_row() {
                    self.model.library_play(AddMode::Insert(row));
                }
            }
            if let Some(c) = self.model.library.release(self.layout().tree_place(), x, y) {
                self.model.exec(c);
            }
        }
        if let (Some(Hit::Seek), Some(f), Some(len)) = (self.held, self.seeking, BarView::of(&self.model).len_ms) {
            self.model.seek_to((f * len as f32) as u64);
        }
        self.held = None;
        self.seeking = None;
    }

    /// What the model asked of the window, now that it has been given something to do.
    fn after_model(&mut self, event_loop: &ActiveEventLoop) {
        for req in std::mem::take(&mut self.model.ui) {
            match req {
                UiReq::Quit => {
                    self.remember_window();
                    self.model.save_session();
                    event_loop.exit();
                }
                UiReq::Panel(kind) => self.open_panel(event_loop, kind),
                UiReq::Find => self.open_find(),
                UiReq::SwitchColumn => self.switch_column(),
                UiReq::SwitchColumnLeft => self.switch_column_left(),
                UiReq::Minimize => {
                    if let Some(window) = &self.window {
                        window.set_minimized(true);
                    }
                }
                // Bring the window back: from the tray, from the taskbar, from behind others.
                UiReq::Raise => {
                    if let Some(window) = &self.window {
                        window.set_visible(true);
                        window.set_minimized(false);
                        window.focus_window();
                    }
                }
                UiReq::Layout => {
                    // Minimising to the tray hides the window.
                    if let Some(window) = &self.window {
                        window.set_visible(!self.model.in_tray);
                    }
                }
                UiReq::Fullscreen => {
                    if let Some(window) = &self.window {
                        if self.model.fullscreen {
                            // A maximized window goes back to normal first, else Windows keeps the taskbar over it;
                            // it is maximized again when the full screen ends.
                            self.maximized_before_fullscreen = window.is_maximized();
                            if self.maximized_before_fullscreen {
                                window.set_maximized(false);
                            }
                            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                        } else {
                            window.set_fullscreen(None);
                            if std::mem::take(&mut self.maximized_before_fullscreen) {
                                window.set_maximized(true);
                            }
                        }
                    }
                }
                UiReq::AlwaysOnTop => {
                    if let Some(window) = &self.window {
                        window.set_window_level(window_level(self.model.settings().aot));
                    }
                }
                // A file or folder dialog of the system, on a thread of its own; the answer comes back as an event.
                UiReq::Dialog(kind, req) => {
                    let events = self.model.events().clone();
                    let _ = std::thread::Builder::new().name("tr3wave-dialog".into()).spawn(move || {
                        let values = dialogs::show(&req).unwrap_or_else(|why| {
                            events.send(AppEvent::DialogFailed(why));
                            Vec::new()
                        });
                        events.send(AppEvent::Dialog(DialogResult { kind, values }));
                    });
                }
                #[allow(unreachable_patterns)] // the visualizer request exists only in some builds
                _ => {}
            }
        }
        // A theme chosen in Preferences shows at once, in the window and the dialogs.
        if crate::theme::current().name != crate::theme::THEMES[crate::theme::index_of(&self.model.settings().theme)].name {
            crate::theme::set(&self.model.settings().theme);
            for p in &mut self.panels {
                p.render(&mut self.font, self.model.settings().menu_font_px);
            }
            self.redraw();
        }
        // A typeface chosen in Preferences shows at once, in the window and the dialogs.
        if self.model.settings().font_family != self.font_name {
            self.font_name = self.model.settings().font_family.clone();
            self.font = Font::load(&self.font_name);
            for p in &mut self.panels {
                p.render(&mut self.font, self.model.settings().menu_font_px);
            }
        }
        // The dialogs follow what the model does: the playing track, a scan.
        let list_changed = std::mem::replace(&mut self.pl_seen, self.model.pl_dirty) != self.model.pl_dirty;
        if list_changed {
            self.refind_playlist();
        }
        for p in &mut self.panels {
            if p.panel.refresh(&self.model) {
                p.render(&mut self.font, self.model.settings().menu_font_px);
            }
        }
        self.panels.retain(|p| !p.panel.wants_close());
        // Here, not after each command: the engine pauses and stops on its own thread.
        self.media.update(self.model.media_snapshot());
        self.hotkeys.want(self.model.settings().global_hotkeys);
        self.redraw();
    }
}

impl ApplicationHandler<AppEvent> for ShellWindow {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        let playing = self.model.state() == PlayState::Playing;
        // The visualizer moves with the music: about thirty times a second while it is on and has something to show.
        let moving = crate::visualizer::Look::of(self.model.settings()).any() && (playing || !self.analyzer.frame().is_silent());
        // A notice is typed out quickly, and the path comes back when it is gone.
        let typing = self.model.notice_live();
        let moving = moving || typing;
        if matches!(cause, StartCause::ResumeTimeReached { .. } | StartCause::Poll) && (playing || moving) {
            self.redraw();
        }
        let every = if moving {
            33
        } else if playing {
            100
        } else {
            500
        };
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(every)));
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.dropped.is_empty() {
            let paths = std::mem::take(&mut self.dropped);
            let zone = self.drop_zone();
            self.model.drop_paths(paths, zone);
            self.after_model(event_loop);
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let s = self.model.settings();
        let (w, h, maxed) = (s.shell_w.max(MIN_SIZE.0), s.shell_h.max(MIN_SIZE.1), s.shell_max);
        let kept = (s.shell_x, s.shell_y);
        let mut attributes = Window::default_attributes()
            .with_title("tr3wave")
            // No title bar of the system: the window draws its own, and its own round corners.
            .with_decorations(false)
            .with_transparent(true)
            .with_window_icon(crate::logo::small())
            .with_inner_size(LogicalSize::new(w, h))
            .with_min_inner_size(LogicalSize::new(MIN_SIZE.0, MIN_SIZE.1))
            .with_maximized(maxed)
            .with_window_level(window_level(s.aot));
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            attributes = attributes.with_taskbar_icon(crate::logo::large());
        }
        // Where it was last, if that place is still on a screen.
        if kept != (NO_POSITION, NO_POSITION) && on_a_screen(event_loop, kept) {
            attributes = attributes.with_position(PhysicalPosition::new(kept.0, kept.1));
        }
        let window = match event_loop.create_window(attributes) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                eprintln!("tr3wave: cannot create the window: {e}");
                event_loop.exit();
                return;
            }
        };
        #[cfg(windows)]
        crate::platform::keep_frame_hidden(&window);
        match Surface::soft(&window) {
            Ok(s) => self.surface = Some(s),
            Err(e) => {
                eprintln!("tr3wave: {e}");
                event_loop.exit();
                return;
            }
        }
        window.request_redraw();
        self.window = Some(window);
        // What the command line asked for may have asked for a dialog.
        self.after_model(event_loop);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::Engine(e) => {
                self.model.on_engine(e);
                if let Some(cur) = self.model.playlist.current() {
                    let page = self.playlist_layout().page();
                    self.pl.show(cur, self.model.playlist.len(), page);
                }
            }
            AppEvent::Meta(id, m) => self.model.on_meta(id, m),
            AppEvent::Expanded { items, mode } => self.model.on_expanded(items, mode),
            AppEvent::Scan(e) => self.model.on_scan(e),
            AppEvent::Copy(e) => self.model.on_copy(e),
            AppEvent::Library(e) => self.model.on_library(e),
            // The File info window takes the picture.
            AppEvent::Dialog(r) if matches!(r.kind, crate::dialogs::DialogKind::PickCover { .. }) => {
                if let (Some(p), Some(f)) = (self.panels.iter_mut().find(|p| p.panel.kind() == PanelKind::FileInfo), r.values.first()) {
                    p.panel.cover_picked(std::path::Path::new(f));
                    p.render(&mut self.font, self.model.settings().menu_font_px);
                }
            }
            AppEvent::Dialog(r) => self.model.on_dialog(r),
            AppEvent::DialogFailed(why) => self.model.flash(why.short()),
            AppEvent::Remote(req) => {
                let reply = self.model.on_remote(req.remotes);
                let _ = req.reply.send(reply);
            }
            #[allow(unreachable_patterns)] // the plug-in events exist only in some builds
            _ => {}
        }
        self.after_model(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let WindowEvent::ModifiersChanged(m) = &event {
            self.mods = m.state();
        }
        // An event of one of the dialogs.
        if let Some(i) = self.panels.iter().position(|p| p.id() == id) {
            if self.panels[i].event(event, self.mods, &mut self.model, &mut self.font) == Outcome::Closed {
                self.panels.remove(i);
            }
            return self.after_model(event_loop);
        }
        match event {
            WindowEvent::CloseRequested => {
                // Closed by the system's own way (Alt+F4, the taskbar): hidden in the tray when it is asked for.
                if self.model.settings().close_to_tray && !self.model.quit {
                    self.model.close_window();
                    return self.after_model(event_loop);
                }
                self.remember_window();
                self.model.save_session();
                event_loop.exit();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(window) = &self.window {
                    self.maximized = window.is_maximized();
                }
                self.redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                if self.hover_btn.take().is_some() {
                    self.redraw();
                }
            }
            // A file or folder dragged in from another program arrives one event for each, together.
            WindowEvent::DroppedFile(path) => self.dropped.push(path),
            WindowEvent::RedrawRequested => self.paint(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (dialog(self.pct, position.x as i32), dialog(self.pct, position.y as i32));
                let over_border =
                    self.split.is_some() || self.menu.is_none() && self.layout().splitter_at(self.cursor.0, self.cursor.1).is_some();
                let edge = if self.menu.is_none() { self.edge_at(self.cursor) } else { None };
                if let Some(window) = &self.window {
                    window.set_cursor(match edge {
                        Some(ResizeDirection::North | ResizeDirection::South) => CursorIcon::NsResize,
                        Some(ResizeDirection::East | ResizeDirection::West) => CursorIcon::EwResize,
                        Some(ResizeDirection::NorthWest | ResizeDirection::SouthEast) => CursorIcon::NwseResize,
                        Some(ResizeDirection::NorthEast | ResizeDirection::SouthWest) => CursorIcon::NeswResize,
                        None if over_border => CursorIcon::ColResize,
                        None => CursorIcon::Default,
                    });
                }
                let hover = if edge.is_some() { None } else { self.layout().window_button_at(self.cursor.0, self.cursor.1) };
                if hover != self.hover_btn {
                    self.hover_btn = hover;
                    self.redraw();
                }
                if let Some(which) = self.split {
                    let (t, c) = self.layout().dragged(which, self.cursor.0);
                    let s = self.model.settings_mut();
                    (s.shell_tree_w, s.shell_contents_w) = (t, c);
                    self.redraw();
                } else if self.menu.is_some() {
                    self.hover_menu();
                    self.redraw();
                } else if self.held.is_some() {
                    self.drag();
                    self.redraw();
                } else if self.pl_drag.is_some() {
                    let (x, y) = self.cursor;
                    if let Some(drag) = &mut self.pl_drag {
                        drag.moved |= (x - drag.start.0).abs().max((y - drag.start.1).abs()) >= 5;
                    }
                    if self.pl_drag.as_ref().is_some_and(|d| d.moved) {
                        let (l, len) = (self.playlist_layout(), self.model.playlist.len());
                        self.pl.edge_scroll(&l, len, y);
                        // Over a playlist file in the folder column, the rows would be added to it.
                        let over = self.layout().contents.contains(x, y).then_some((x, y));
                        let place = self.layout().tree_place();
                        self.model.library.tree.carry_over(place, over);
                    }
                    self.redraw();
                } else if self.lib_held {
                    let (x, y) = self.cursor;
                    self.model.library.drag(self.layout().tree_place(), x, y);
                    self.redraw();
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                match state {
                    ElementState::Pressed => self.press(),
                    ElementState::Released => self.release(),
                }
                self.after_model(event_loop);
            }
            // The side buttons of a mouse, as in a browser.
            WindowEvent::MouseInput {
                state: ElementState::Pressed, button: button @ (MouseButton::Back | MouseButton::Forward), ..
            } => {
                self.navigate(if button == MouseButton::Back { Nav::Back } else { Nav::Forward });
                self.redraw();
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                self.press_right();
                self.redraw();
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            // The wheel scrolls a menu that is longer than the window.
            WindowEvent::MouseWheel { delta, .. } if self.menu.is_some() => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y.round() as i32,
                    MouseScrollDelta::PixelDelta(p) => (p.y / (self.pct as f64 * 0.3)).round() as i32,
                };
                let (x, y) = self.cursor;
                if let Some(menu) = &mut self.menu {
                    menu.wheel(x, y, steps);
                }
                self.redraw();
            }
            WindowEvent::MouseWheel { delta, .. } if self.over_lists() || self.over_playlist() => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y.round() as i32,
                    MouseScrollDelta::PixelDelta(p) => (p.y / (self.pct as f64 * 0.3)).round() as i32,
                };
                let (x, y) = self.cursor;
                if self.over_playlist() {
                    let (len, page) = (self.model.playlist.len(), self.playlist_layout().page());
                    self.pl.wheel(steps, len, page);
                } else {
                    self.model.library.wheel(self.layout().tree_place(), x, y, steps);
                }
                self.redraw();
            }
            // Over the player bar the wheel is the volume: up is louder.
            WindowEvent::MouseWheel { delta, .. } if self.layout().bar.contains(self.cursor.0, self.cursor.1) => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y.round() as i32,
                    MouseScrollDelta::PixelDelta(p) => (p.y / (self.pct as f64 * 0.3)).round() as i32,
                };
                if steps != 0 {
                    let v = self.model.settings().volume + steps * 10;
                    self.model.set_volume(v);
                    self.redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                // An open menu takes Escape and ignores the rest.
                if self.menu.is_some() {
                    if event.logical_key == Key::Named(NamedKey::Escape) {
                        self.menu = None;
                        self.redraw();
                    }
                    return;
                }
                // An open search bar takes the keys.
                if self.find.is_some() {
                    return self.find_key(event_loop, &event);
                }
                // While the filter is being typed, the keys go into it.
                if self.model.library.tree.filtering {
                    let mut text = self.model.library.tree.filter.clone();
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            text.clear();
                            self.model.library.tree.filtering = false;
                        }
                        Key::Named(NamedKey::Enter) => self.model.library.tree.filtering = false,
                        Key::Named(NamedKey::Backspace) => {
                            text.pop();
                        }
                        _ if self.mods.control_key() || self.mods.alt_key() => {}
                        _ => text.extend(event.text.iter().flat_map(|t| t.chars()).filter(|c| !c.is_control())),
                    }
                    self.model.library.tree.set_filter(text);
                    return self.redraw();
                }
                // Esc leaves the full screen.
                if self.model.fullscreen && event.logical_key == Key::Named(NamedKey::Escape) {
                    self.model.exec(Command::ToggleFullscreen);
                    return self.after_model(event_loop);
                }
                let list_key = form_key(&event.logical_key);
                if let (Some(key), Focus::Playlist) = (list_key, self.focus) {
                    let page = self.playlist_layout().page();
                    let act = self.pl.key(&mut self.model.playlist, page, key, self.mods.shift_key(), self.mods.control_key());
                    self.run(act);
                    return self.after_model(event_loop);
                }
                if let Some(key) = list_key {
                    let (handled, run) = self.model.library.key(self.layout().tree_place(), key, self.mods.shift_key());
                    if let Some(c) = run {
                        self.model.exec(open_command(c, self.model.settings().enqueue_default));
                    }
                    if handled {
                        return self.after_model(event_loop);
                    }
                }
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.shortcut(event_loop, code);
                }
            }
            _ => {}
        }
    }
}

/// Where the window sits in the stack of windows.
fn window_level(always_on_top: bool) -> WindowLevel {
    if always_on_top {
        WindowLevel::AlwaysOnTop
    } else {
        WindowLevel::Normal
    }
}

/// Whether a window with its corner at `at` would be on a screen that is there now.
fn on_a_screen(event_loop: &ActiveEventLoop, at: (i32, i32)) -> bool {
    let (x, y) = (at.0 + 60, at.1 + 20);
    event_loop.available_monitors().any(|m| {
        let (p, s) = (m.position(), m.size());
        x >= p.x && y >= p.y && x < p.x + s.width as i32 && y < p.y + s.height as i32
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_plays_and_the_other_way_adds() {
        assert_eq!(open_command(Command::LibraryOpen, false), Command::LibraryPlay);
        assert_eq!(open_command(Command::LibraryOpenOther, false), Command::LibraryEnqueue);
        assert_eq!(open_command(Command::LibraryOpen, true), Command::LibraryEnqueue, "enqueueing by default");
        assert_eq!(open_command(Command::LibraryOpenOther, true), Command::LibraryPlay);
        assert_eq!(open_command(Command::Stop, true), Command::Stop, "everything else is left as it is");
    }
}
