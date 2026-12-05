//! tr3wave's own dialog windows: Preferences (File info and
//! Album art are in `fileinfo.rs`, the Plug-ins window in `plugins.rs`).
//! Each is a [`Form`] plus the logic that turns its events into changes to
//! the [`Model`]; the windows live in `shellpanel.rs`.

use crate::fileinfo::{AlbumArt, FileInfo};
#[cfg(linux_like)]
use crate::filetypes::Group;
use crate::model::Model;
use crate::widgets::{Event, Form, Rect, Widget, BUTTON, ROW_H};
use tr3wave_audio::output::Device;
use tr3wave_core::config::Settings;
use tr3wave_core::quickname;
use tr3wave_core::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    FileInfo,
    Preferences,
    AlbumArt,
    History,
    ReplayGainScan,
    FolderEditor,
    CopyToDevice,
}

/// What a button or check box in a panel stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Ok,
    /// Preferences: what OK does, with the window kept open.
    Apply,
    Close,
    /// The Folder and Group Editor: add a folder or a group, take away,
    /// move a row up or down, in or out of its group.
    FolderAdd,
    GroupAdd,
    FolderRemove,
    FolderUp,
    FolderDown,
    FolderIn,
    FolderOut,
    /// The Folder and Group Editor: the Bookmarks folder is in the left list.
    ShowBookmarks,
    /// The Folder and Group Editor: the History folder is in the left list.
    ShowHistory,
    ShowPlaylists,
    /// Preferences > Media Library: the parts of the quick playlist's name changed, and the separator picked.
    QuickChips,
    QuickSep,
    /// Preferences > Visualizer: a ready-made strength, bass and smoothing (by place in `VIS_PRESETS`).
    VisPreset(usize),
    /// The Folder and Group Editor: the PortableMusic folder is in the left list.
    ShowPortable,
    /// Copy playlist to device: pick the folder, start, and the way of naming, picked in a row of two segments (the second: the playlist order in front).
    CopyBrowse,
    CopyStart,
    CopyNaming,
    /// Preferences > Interface: the kind of themes shown, and one of them picked.
    ThemeFilter,
    ThemePick,
    /// Preferences > Media Library: pick the folder playlists are loaded from and saved to.
    SetPlaylistFolder,
    /// Preferences > Hotkeys: give the picked shortcut other keys, more keys, none, or its own again.
    HotkeyChange,
    HotkeyAdd,
    HotkeyClear,
    HotkeyDefault,
    HotkeysAllDefault,
    /// Picks a picture for the cover in File info.
    ChangeCover,
    RemoveCover,
    Flag(Flag),
    /// A section of Preferences was picked.
    Section,
    /// A file type check box, read on OK.
    #[cfg(linux_like)]
    FileType,
    /// Opens the system's default apps.
    #[cfg(windows)]
    DefaultApps,
}

pub enum Panel {
    Info(FileInfo),
    Prefs(Preferences),
    Art(AlbumArt),
    History(crate::history::HistoryPanel),
    Scan(crate::scan::ScanPanel),
    Folders(crate::folderedit::FolderEditor),
    Copy(crate::devcopy::CopyPanel),
}

impl Panel {
    /// Preferences with a fixed list of sound devices and typefaces, so a picture of it is the same on every computer.
    #[cfg(test)]
    pub(crate) fn preferences_with_fixed_lists(model: &Model) -> Panel {
        let devices = ["Default device", "Speakers", "Headphones"]
            .map(|n| Device { label: n.to_string(), name: if n == "Default device" { "default".to_string() } else { n.to_lowercase() } })
            .to_vec();
        let typefaces = [("Segoe UI", false), ("Arial", false), ("Verdana", false), ("Consolas", true), ("Courier New", true)]
            .map(|(n, t)| (n.to_string(), t))
            .to_vec();
        let mut prefs = Preferences::new_with(model.settings(), devices, typefaces, FileTypes::from_env(), &model.keymap);
        prefs.show_quick_name(model);
        Panel::Prefs(prefs)
    }

    pub fn open(kind: PanelKind, model: &Model) -> Panel {
        match kind {
            PanelKind::FileInfo => Panel::Info(FileInfo::new(model)),
            PanelKind::Preferences => {
                let mut p = Panel::Prefs(Preferences::new(
                    model.settings(),
                    tr3wave_audio::output::devices(),
                    FileTypes::from_env(),
                    &model.keymap,
                ));
                if model.prefs_library {
                    p.show_library_page();
                }
                p
            }
            PanelKind::AlbumArt => Panel::Art(AlbumArt::new(model)),
            PanelKind::History => Panel::History(crate::history::HistoryPanel::new(model)),
            PanelKind::ReplayGainScan => Panel::Scan(crate::scan::ScanPanel::new(model)),
            PanelKind::FolderEditor => Panel::Folders(crate::folderedit::FolderEditor::new(model)),
            PanelKind::CopyToDevice => Panel::Copy(crate::devcopy::CopyPanel::new(model)),
        }
    }

    pub fn kind(&self) -> PanelKind {
        match self {
            Panel::Info(_) => PanelKind::FileInfo,
            Panel::Prefs(_) => PanelKind::Preferences,
            Panel::Art(_) => PanelKind::AlbumArt,
            Panel::History(_) => PanelKind::History,
            Panel::Scan(_) => PanelKind::ReplayGainScan,
            Panel::Folders(_) => PanelKind::FolderEditor,
            Panel::Copy(_) => PanelKind::CopyToDevice,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Panel::Info(_) => "File info",
            Panel::Prefs(_) => "Preferences",
            Panel::Art(_) => "Album art",
            Panel::History(_) => "History",
            Panel::Scan(_) => "ReplayGain scan",
            Panel::Folders(_) => "Folders & Groups",
            Panel::Copy(_) => "Copy playlist to device",
        }
    }

    pub fn form(&self) -> &Form<Act> {
        match self {
            Panel::Info(p) => &p.form,
            Panel::Prefs(p) => &p.form,
            Panel::Art(p) => &p.form,
            Panel::History(p) => &p.form,
            Panel::Scan(p) => &p.form,
            Panel::Folders(p) => &p.form,
            Panel::Copy(p) => &p.form,
        }
    }

    pub fn form_mut(&mut self) -> &mut Form<Act> {
        match self {
            Panel::Info(p) => &mut p.form,
            Panel::Prefs(p) => &mut p.form,
            Panel::Art(p) => &mut p.form,
            Panel::History(p) => &mut p.form,
            Panel::Scan(p) => &mut p.form,
            Panel::Folders(p) => &mut p.form,
            Panel::Copy(p) => &mut p.form,
        }
    }

    /// Acts on what happened in the form. Returns `false` when the panel
    /// should close.
    pub fn handle(&mut self, ev: Event<Act>, model: &mut Model) -> bool {
        match self {
            Panel::Info(p) => p.handle(ev, model),
            Panel::Prefs(p) => p.handle(ev, model),
            Panel::Art(p) => p.handle(ev),
            Panel::History(p) => p.handle(ev, model),
            Panel::Scan(p) => p.handle(ev, model),
            Panel::Folders(p) => p.handle(ev, model),
            Panel::Copy(p) => p.handle(ev, model),
        }
    }

    /// A key pressed with these modifiers (ctrl, shift, alt), before the form
    /// reads it: whether the panel used it (a shortcut waits for its keys).
    pub fn raw_key(&mut self, code: winit::keyboard::KeyCode, mods: (bool, bool, bool), model: &mut Model) -> bool {
        match self {
            Panel::Prefs(p) => p.raw_key(code, mods, model),
            _ => false,
        }
    }

    /// The mouse went down at `(x, y)` of the form.
    pub fn mouse_press(&mut self, x: i32, y: i32) {
        if let Panel::Folders(p) = self {
            p.mouse_press(x, y);
        }
    }

    /// The mouse moved to `(x, y)`; whether the panel needs drawing again.
    pub fn mouse_drag(&mut self, x: i32, y: i32) -> bool {
        match self {
            Panel::Folders(p) => p.mouse_drag(x, y),
            _ => false,
        }
    }

    pub fn mouse_release(&mut self) {
        if let Panel::Folders(p) = self {
            p.mouse_release();
        }
    }

    /// The model may have moved to another track or changed tags. Returns
    /// whether the panel needs drawing again.
    pub fn refresh(&mut self, model: &Model) -> bool {
        match self {
            Panel::Art(p) => p.refresh(model),
            Panel::History(p) => p.refresh(model),
            Panel::Scan(p) => p.refresh(model),
            Panel::Prefs(p) => p.refresh(model),
            Panel::Copy(p) => p.refresh(model),
            _ => false,
        }
    }

    /// Preferences shows its Media Library page.
    pub fn show_library_page(&mut self) {
        if let Panel::Prefs(p) = self {
            p.form.select_page(Section::ALL.iter().position(|&s| s == Section::Library).unwrap_or(0));
        }
    }

    /// The panel's work is over and it closes by itself.
    pub fn wants_close(&self) -> bool {
        matches!(self, Panel::Scan(p) if p.wants_close())
    }

    /// The picture the user chose for a cover.
    pub fn cover_picked(&mut self, path: &std::path::Path) {
        if let Panel::Info(p) = self {
            p.cover_picked(path);
        }
    }
}

pub(crate) fn button(form: &mut Form<Act>, x: i32, y: i32, label: &str, action: Act, default: bool) {
    form.add(Rect::new(x, y, BUTTON.0, BUTTON.1), Widget::Button { label: label.into(), action, default });
}

/// The look of the search dialogs (Jump to file, the same in the library, History): a title, a search field,
/// a list and the two buttons, close together with margins of 16. `hint` says what Enter does. Returns the form
/// and the numbers of the search field and the list.
pub(crate) fn search_form(title: &str, hint: &str, width: i32, rows: i32, go: &str) -> (Form<Act>, usize, usize) {
    let pad = 16;
    let inner = width - 2 * pad;
    let list_h = 4 + rows * ROW_H;
    let by = 78 + list_h + 10;
    let mut form = Form::new(width, by + 30 + pad);
    form.add(Rect::new(pad, 14, 150, 22), Widget::Heading { text: title.into() });
    form.add(Rect::new(pad + 150, 16, inner - 150, 20), Widget::Label { text: hint.into(), dim: true });
    let search = form.add(Rect::new(pad, 42, inner, 30), Widget::Input { text: String::new(), cursor: 0 });
    let list = form.add(Rect::new(pad, 78, inner, list_h), Widget::List { rows: vec![], selected: None, scroll: 0 });
    form.add(Rect::new(width - pad - 84, by, 84, 30), Widget::Button { label: "Close".into(), action: Act::Close, default: false });
    form.add(Rect::new(width - pad - 84 - 8 - 96, by, 96, 30), Widget::Button { label: go.into(), action: Act::Ok, default: true });
    (form, search, list)
}

// --- Search -----------------------------------------------------------------------

/// Playlist positions whose title contains every word of `query`, ignoring case.
pub fn search<'a>(titles: impl Iterator<Item = &'a str>, query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    titles
        .enumerate()
        .filter(|(_, t)| {
            let t = t.to_lowercase();
            words.iter().all(|w| t.contains(w))
        })
        .map(|(i, _)| i)
        .collect()
}

// --- Preferences ----------------------------------------------------------------

/// The on/off preferences. Check boxes take effect at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    DimInactive,
    SingleClickButtons,
    ShowNumbers,
    ZeroPad,
    AutoAdvance,
    TrayIcon,
    MinimizeToTray,
    CloseToTray,
    NotifyTracks,
    GlobalHotkeys,
    KeepScanOpen,
    EnqueueDefault,
    HideExt,
    Antialias,
    EvenSpacing,
    ClearType,
    StrongerText,
    VisGlow,
    VisBottom,
    VisRings,
    VisFlow,
}

impl Flag {
    fn label(self) -> &'static str {
        match self {
            Flag::DimInactive => "Dim inactive playlist",
            Flag::SingleClickButtons => "Single-click playlist buttons",
            Flag::ShowNumbers => "Show playlist numbers",
            Flag::ZeroPad => "Zero-pad numbers",
            Flag::AutoAdvance => "Advance to next track",
            Flag::TrayIcon => "Icon in the system tray",
            Flag::MinimizeToTray => "Minimize to the tray",
            Flag::CloseToTray => "Close to the tray",
            Flag::NotifyTracks => "Notify of each new track",
            Flag::GlobalHotkeys => "Global hotkeys (Ctrl+Alt)",
            Flag::KeepScanOpen => "Keep the ReplayGain scan window open",
            Flag::EnqueueDefault => "Enqueue as default action",
            Flag::HideExt => "Hide file extension",
            Flag::Antialias => "Antialiasing",
            Flag::EvenSpacing => "Even letter spacing",
            Flag::ClearType => "ClearType-style text",
            Flag::StrongerText => "Stronger text",
            Flag::VisGlow => "Top glow",
            Flag::VisBottom => "Bottom glow",
            Flag::VisRings => "Rings from the play button",
            Flag::VisFlow => "Pulsing colour",
        }
    }

    /// What the preference does, in a few words under its name; empty when the name says it.
    fn hint(self) -> &'static str {
        match self {
            Flag::DimInactive | Flag::SingleClickButtons => "",
            Flag::EnqueueDefault => "Enter and double-click add to the playlist without playing",
            Flag::ShowNumbers => "A number in front of every title",
            Flag::ZeroPad => "001 instead of 1",
            Flag::AutoAdvance => "Play the next track when one ends",
            Flag::TrayIcon => "An icon by the clock",
            Flag::MinimizeToTray => "The window leaves the taskbar when minimized",
            Flag::CloseToTray => "The close button hides the window; File > Exit or Exit in the tray quits",
            Flag::NotifyTracks => "A message when a new track starts",
            Flag::GlobalHotkeys => "Control the player from any program",
            Flag::KeepScanOpen => "It stays when the scan is done",
            Flag::HideExt => "Names in the folder tree lose .mp3 and the like",
            Flag::Antialias => "Smooth edges; off keeps pixel fonts sharp",
            Flag::EvenSpacing => "Letters on thirds of a pixel, so none run together",
            Flag::ClearType => "Sharper edges on an LCD screen, from its red, green and blue parts",
            Flag::StrongerText => "Thin strokes drawn darker, so small letters stay distinct",
            Flag::VisGlow => "The top edge of the player bar glows, and flashes on every beat",
            Flag::VisBottom => "The bottom edge glows, like a light under the player",
            Flag::VisRings => "A ring spreads out from the play button on every beat",
            Flag::VisFlow => "The accent colour pulses to the beat in the heart, play button and time bar",
        }
    }

    /// The command that toggles the preference elsewhere (menu, keys), when
    /// changing it needs more than storing it.
    fn command(self) -> Option<Command> {
        match self {
            Flag::AutoAdvance => Some(Command::ToggleManualAdvance),
            _ => None,
        }
    }

    fn slot(self, s: &mut Settings) -> &mut bool {
        match self {
            Flag::DimInactive => &mut s.dim_inactive,
            Flag::SingleClickButtons => &mut s.pl_single_click,
            Flag::ShowNumbers => &mut s.shownumsinpl,
            Flag::ZeroPad => &mut s.zeropadplnum,
            Flag::AutoAdvance => &mut s.pladv,
            Flag::TrayIcon => &mut s.tray_icon,
            Flag::MinimizeToTray => &mut s.minimize_to_tray,
            Flag::CloseToTray => &mut s.close_to_tray,
            Flag::NotifyTracks => &mut s.notify_tracks,
            Flag::GlobalHotkeys => &mut s.global_hotkeys,
            Flag::KeepScanOpen => &mut s.rg_scan_keep_open,
            Flag::EnqueueDefault => &mut s.enqueue_default,
            Flag::HideExt => &mut s.ml_hide_ext,
            Flag::Antialias => &mut s.font_antialias,
            Flag::EvenSpacing => &mut s.font_even_spacing,
            Flag::ClearType => &mut s.font_cleartype,
            Flag::StrongerText => &mut s.font_stronger,
            Flag::VisGlow => &mut s.vis_glow,
            Flag::VisBottom => &mut s.vis_bottom,
            Flag::VisRings => &mut s.vis_rings,
            Flag::VisFlow => &mut s.vis_flow,
        }
    }

    pub fn get(self, s: &Settings) -> bool {
        // A copy keeps the list of fields in one place, `slot`; it is
        // only read when a check box is drawn or clicked.
        *self.slot(&mut s.clone())
    }

    /// Sets the preference the way its menu entry or key would, so that
    /// windows, flashes and the engine follow.
    pub fn set(self, model: &mut Model, on: bool) {
        if self.get(model.settings()) == on {
            return;
        }
        match self.command() {
            Some(c) => model.exec(c),
            None => *self.slot(model.settings_mut()) = on,
        }
        if self == Flag::HideExt {
            model.library.tree.hide_ext = on;
        }
        model.pl_dirty += 1;
    }
}

/// How a [`Field`] is set.
#[derive(Debug, Clone, Copy)]
enum Control {
    Slider(&'static str),
    Typed(i32),
}

/// The preferences typed in. They apply on OK; Cancel forgets the edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    MenuSize,
    WindowSize,
    PlayerSize,
    FontSize,
    RowGap,
    HistoryLimit,
    PlaylistDir,
    TitleFormat,
    FadeMs,
    CrossfadeMs,
    BufferMs,
    Proxy,
    SoundFont,
    VisStrength,
    VisBass,
    VisSmooth,
}

impl Field {
    fn get(self, s: &Settings) -> String {
        match self {
            Field::MenuSize => s.menu_font_px.to_string(),
            Field::WindowSize => s.window_font_px.to_string(),
            Field::VisStrength => s.vis_strength.to_string(),
            Field::VisBass => s.vis_bass.to_string(),
            Field::VisSmooth => s.vis_smooth.to_string(),
            Field::PlayerSize => s.player_font_px.to_string(),
            Field::FontSize => s.pe_fontsize.to_string(),
            Field::RowGap => s.row_gap.to_string(),
            Field::HistoryLimit => s.history_limit.to_string(),
            Field::PlaylistDir => s.playlist_dir.clone(),
            Field::TitleFormat => s.titlefmt.clone(),
            Field::FadeMs => s.fade_ms.to_string(),
            Field::CrossfadeMs => s.crossfade_ms.to_string(),
            Field::BufferMs => s.buffer_ms.to_string(),
            Field::Proxy => s.proxy.clone(),
            Field::SoundFont => s.soundfont.clone(),
        }
    }

    /// What the field is called in its row, and what it does, in a few words.
    fn row(self) -> (&'static str, &'static str) {
        match self {
            Field::MenuSize => ("Menu size", "File, Edit ... and the toolbar"),
            Field::WindowSize => ("Window size", "The three columns"),
            Field::PlayerSize => ("Player size", "The player bar"),
            Field::FontSize => ("Playlist font size", "The text in the playlist"),
            Field::RowGap => ("Line spacing", "Air between list rows"),
            Field::HistoryLimit => ("History log count", "How many played tracks are kept"),
            Field::PlaylistDir => ("Default Playlist Location", "Where the playlist dialogs start"),
            Field::TitleFormat => ("Title format", "How a track is named"),
            Field::FadeMs => ("Fade-out", "How long the sound fades out"),
            Field::CrossfadeMs => ("Crossfade", "How long two tracks overlap"),
            Field::BufferMs => ("Output buffer", "Larger is safer"),
            Field::Proxy => ("HTTP proxy", "For streams; leave it empty for none"),
            Field::SoundFont => ("MIDI SoundFont", "Leave it empty for the system's"),
            Field::VisStrength => ("Strength", "How big the effect is"),
            Field::VisBass => ("Bass punch", "How much bass and beats count"),
            Field::VisSmooth => ("Smoothing", "How slowly it falls back"),
        }
    }

    /// How the field is set in its row: a slider with a unit after its value, or typed in a box of this width.
    fn control(self) -> Control {
        match self {
            Field::RowGap => Control::Slider(" px"),
            Field::FadeMs | Field::CrossfadeMs | Field::BufferMs => Control::Slider(" ms"),
            Field::VisStrength | Field::VisBass | Field::VisSmooth => Control::Slider(" %"),
            Field::MenuSize | Field::WindowSize | Field::PlayerSize | Field::FontSize => Control::Typed(64),
            Field::HistoryLimit => Control::Typed(88),
            Field::TitleFormat | Field::Proxy | Field::SoundFont | Field::PlaylistDir => Control::Typed(240),
        }
    }

    /// The least, the most and the step of a field that holds a number.
    fn range(self) -> Option<(i64, i64, i64)> {
        match self {
            Field::MenuSize | Field::WindowSize | Field::PlayerSize => Some((9, 22, 1)),
            Field::FontSize => Some((6, 40, 1)),
            Field::RowGap => Some((0, 30, 1)),
            Field::HistoryLimit => Some((10, 100_000, 100)),
            Field::FadeMs | Field::CrossfadeMs => Some((0, 10_000, 50)),
            Field::BufferMs => Some((40, 2000, 10)),
            Field::VisStrength => Some((10, 300, 5)),
            Field::VisBass => Some((0, 200, 5)),
            Field::VisSmooth => Some((0, 95, 5)),
            Field::TitleFormat | Field::Proxy | Field::SoundFont | Field::PlaylistDir => None,
        }
    }

    /// Checks `text` without changing anything.
    fn check(self, text: &str) -> Result<(), String> {
        let number = |what| text.trim().parse::<u32>().map(drop).map_err(|_| format!("{what}: enter a whole number"));
        match self {
            Field::MenuSize => number("Menu size"),
            Field::WindowSize => number("Window size"),
            Field::PlayerSize => number("Player size"),
            Field::FontSize => number("Font size"),
            Field::RowGap => number("Line spacing"),
            Field::HistoryLimit => number("History log count"),
            Field::FadeMs => number("Fade-out"),
            Field::CrossfadeMs => number("Crossfade"),
            Field::BufferMs => number("Output buffer"),
            Field::VisStrength => number("Strength"),
            Field::VisBass => number("Bass punch"),
            Field::VisSmooth => number("Smoothing"),
            Field::TitleFormat if text.trim().is_empty() => Err("Title format: must not be empty".into()),
            Field::SoundFont if !text.trim().is_empty() && !std::path::Path::new(text.trim()).is_file() => {
                Err("MIDI SoundFont: no such file (leave it empty for the system's)".into())
            }
            Field::PlaylistDir if !text.trim().is_empty() && !std::path::Path::new(text.trim()).is_dir() => {
                Err("Default Playlist Location: no such folder (leave it empty for none)".into())
            }
            Field::TitleFormat | Field::Proxy | Field::SoundFont | Field::PlaylistDir => Ok(()),
        }
    }

    /// Stores a checked value; numbers are kept in range by the settings.
    fn apply(self, model: &mut Model, text: &str) {
        let n = || text.trim().parse::<u32>().unwrap_or(0);
        match self {
            Field::MenuSize => model.settings_mut().menu_font_px = n().clamp(9, 22) as i32,
            Field::WindowSize => model.settings_mut().window_font_px = n().clamp(9, 22) as i32,
            Field::PlayerSize => model.settings_mut().player_font_px = n().clamp(9, 22) as i32,
            Field::FontSize => model.settings_mut().pe_fontsize = n().min(1000) as i32,
            Field::RowGap => model.settings_mut().row_gap = n().min(30) as i32,
            Field::HistoryLimit => model.set_history_limit(n()),
            Field::FadeMs => model.settings_mut().fade_ms = n(),
            Field::CrossfadeMs => model.settings_mut().crossfade_ms = n(),
            Field::BufferMs => model.settings_mut().buffer_ms = n(),
            Field::VisStrength => model.settings_mut().vis_strength = n().clamp(10, 300) as i32,
            Field::VisBass => model.settings_mut().vis_bass = n().min(200) as i32,
            Field::VisSmooth => model.settings_mut().vis_smooth = n().min(95) as i32,
            Field::Proxy => model.settings_mut().proxy = text.trim().to_string(),
            Field::PlaylistDir => model.settings_mut().playlist_dir = text.trim().to_string(),
            Field::SoundFont => model.settings_mut().soundfont = text.trim().to_string(),
            Field::TitleFormat => {
                if text != model.settings().titlefmt {
                    model.set_title_format(text);
                }
            }
        }
    }
}

#[cfg(linux_like)]
type FileTypes = crate::filetypes::Desktop;
/// Windows and macOS keep the choice to themselves.
#[cfg(not(linux_like))]
struct FileTypes;
#[cfg(not(linux_like))]
impl FileTypes {
    fn from_env() -> FileTypes {
        FileTypes
    }
}

/// The sections of Preferences, listed down its left side; each shows its
/// check boxes, then its typed values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Interface,
    Font,
    Playlist,
    Visualizer,
    Playback,
    Library,
    Desktop,
    Internet,
    Hotkeys,
}

impl Section {
    const ALL: [Section; 9] = [
        Section::Interface,
        Section::Font,
        Section::Playlist,
        Section::Visualizer,
        Section::Playback,
        Section::Library,
        Section::Desktop,
        Section::Internet,
        Section::Hotkeys,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::Interface => "Interface",
            Section::Font => "Font",
            Section::Playlist => "Playlist",
            Section::Visualizer => "Visualizer",
            Section::Playback => "Playback",
            Section::Library => "Media Library",
            Section::Desktop => "Desktop",
            Section::Internet => "Internet",
            Section::Hotkeys => "Hotkeys",
        }
    }

    /// The caption over the group of sections it starts, if it starts one.
    fn group(self) -> Option<&'static str> {
        match self {
            Section::Interface => Some("Look"),
            Section::Playback => Some("Sound"),
            Section::Desktop => Some("System"),
            _ => None,
        }
    }

    fn flags(self) -> &'static [Flag] {
        match self {
            Section::Interface => &[],
            Section::Font => &[],
            Section::Playlist => &[Flag::DimInactive, Flag::SingleClickButtons, Flag::ShowNumbers, Flag::ZeroPad],
            Section::Visualizer => &[Flag::VisGlow, Flag::VisBottom, Flag::VisRings, Flag::VisFlow],
            Section::Playback => &[Flag::AutoAdvance, Flag::EnqueueDefault, Flag::KeepScanOpen],
            Section::Library => &[Flag::HideExt],
            Section::Desktop => &[Flag::TrayIcon, Flag::MinimizeToTray, Flag::CloseToTray, Flag::NotifyTracks, Flag::GlobalHotkeys],
            Section::Internet => &[],
            Section::Hotkeys => &[],
        }
    }

    fn fields(self) -> &'static [Field] {
        match self {
            Section::Interface => &[Field::RowGap, Field::HistoryLimit],
            Section::Playlist => &[Field::FontSize, Field::TitleFormat],
            Section::Visualizer => &[Field::VisStrength, Field::VisBass, Field::VisSmooth],
            Section::Playback => &[Field::FadeMs, Field::CrossfadeMs, Field::BufferMs, Field::SoundFont],
            Section::Font => &[Field::MenuSize, Field::WindowSize, Field::PlayerSize],
            Section::Internet => &[Field::Proxy],
            Section::Library | Section::Desktop | Section::Hotkeys => &[],
        }
    }
}

pub struct Preferences {
    form: Form<Act>,
    /// Where the default players are chosen, and the check box of each
    /// group in [`Group::ALL`] order.
    #[cfg_attr(not(linux_like), allow(dead_code))]
    file_types: FileTypes,
    #[cfg(linux_like)]
    type_checks: [usize; 3],
    fields: Vec<(Field, usize)>,
    /// The devices to play on, and the list that shows them.
    devices: Vec<Device>,
    device_list: usize,
    /// The typefaces offered, and the list that shows them.
    font_list: usize,
    /// The chips of the quick playlist's name, and the line that shows the name they make.
    quick_chips: usize,
    quick_preview: usize,
    /// The switches of the visualizer's page, to be set by a preset.
    vis_flags: Vec<(Flag, usize)>,
    /// The gallery of themes, the kinds shown in it (all, light, dark), the themes in it (places in
    /// `theme::THEMES`) and the one in use.
    theme_gallery: usize,
    theme_shown: Vec<usize>,
    theme_sel: usize,
    fonts: Vec<(String, bool)>,
    status: usize,
    /// The folder the field of the default playlist location was last given, to see when a dialog changes it.
    playlist_dir_shown: String,
    /// Hotkeys: the list of shortcuts, one row to each in `keymap::BINDINGS`,
    /// and the line that says what is going on.
    hotkey_list: usize,
    hotkey_status: usize,
    /// The shortcut waiting for keys to be pressed, and whether they are
    /// added to its own.
    capturing: Option<(usize, bool)>,
}

/// The rows of the list of shortcuts: what each does, a tab (the list makes
/// two columns of it) and its keys.
pub fn hotkey_rows(keymap: &crate::keymap::Keymap) -> Vec<String> {
    use crate::keymap::{Scope, BINDINGS};
    BINDINGS
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let window = match b.scope {
                Scope::Global => "",
                Scope::Playlist => "Playlist: ",
            };
            let keys = keymap.text(i);
            format!("{window}{}\t{}", b.label, if keys.is_empty() { "(none)" } else { &keys })
        })
        .collect()
}

/// A theme as a card of the gallery: its name, and its window, panel and accent colour.
fn theme_item(t: &crate::theme::Palette) -> (String, [u32; 3]) {
    (t.name.to_string(), [t.window, t.panel, t.accent])
}

/// The captions in the list of sections: the section each stands in front of, and its words.
fn page_groups() -> Vec<(usize, String)> {
    Section::ALL.iter().enumerate().filter_map(|(n, sec)| sec.group().map(|g| (n, g.to_string()))).collect()
}

/// A card of `rows` rows with its top at `y`; returns where the next thing goes.
fn card(form: &mut Form<Act>, page: usize, x: i32, y: i32, w: i32, rows: i32) -> i32 {
    form.add_on(page, Rect::new(x, y, w, rows * crate::widgets::ROW_CARD), Widget::Card { rows });
    y + rows * crate::widgets::ROW_CARD + 18
}

/// The row of a switch: its name, what it does, and the switch at its right.
#[allow(clippy::too_many_arguments)]
fn switch(form: &mut Form<Act>, page: usize, x: i32, y: i32, w: i32, f: Flag, s: &Settings, indent: bool) -> usize {
    let row = Rect::new(x, y, w, crate::widgets::ROW_CARD);
    let switch = Widget::Switch { label: f.label().into(), desc: f.hint().into(), checked: f.get(s), action: Act::Flag(f), indent };
    form.add_on(page, row, switch)
}

/// The row of a field: its name and what it does at the left, a slider or a box at the right. Returns the control.
fn field_row(form: &mut Form<Act>, page: usize, x: i32, y: i32, w: i32, f: Field, s: &Settings) -> usize {
    let rh = crate::widgets::ROW_CARD;
    let (title, desc) = f.row();
    let (title, desc) = (title.to_string(), desc.to_string());
    match f.control() {
        Control::Slider(unit) => {
            let (min, max, step) = f.range().unwrap_or((0, 100, 1));
            let sw = 260;
            form.add_on(page, Rect::new(x, y, w - sw - 30, rh), Widget::Caption { title, desc });
            let value = f.get(s).trim().parse::<i64>().unwrap_or(min).clamp(min, max);
            form.add_on(page, Rect::new(x + w - 18 - sw, y, sw, rh), Widget::Slider { value, min, max, step, unit })
        }
        Control::Typed(bw) => {
            form.add_on(page, Rect::new(x, y, w - bw - 30, rh), Widget::Caption { title, desc });
            let text = f.get(s);
            form.add_on(page, Rect::new(x + w - 18 - bw, y + (rh - 28) / 2, bw, 28), Widget::Input { text, cursor: 0 })
        }
    }
}

/// The ready-made looks of the visualizer: its name and its strength, bass punch and smoothing in percent.
const VIS_PRESETS: [(&str, [i32; 3]); 4] =
    [("Subtle", [50, 50, 60]), ("Balanced", [100, 100, 50]), ("Strong", [180, 150, 40]), ("See the bass", [220, 200, 25])];

/// Rows the device list shows at once.
const DEVICE_ROWS: i32 = 4;

impl Preferences {
    fn new(s: &Settings, devices: Vec<Device>, file_types: FileTypes, keymap: &crate::keymap::Keymap) -> Preferences {
        Preferences::new_with(s, devices, crate::font::available(), file_types, keymap)
    }

    /// The window with the sound devices and the typefaces it lists given, not asked of the computer.
    fn new_with(
        s: &Settings,
        mut devices: Vec<Device>,
        typefaces: Vec<(String, bool)>,
        file_types: FileTypes,
        keymap: &crate::keymap::Keymap,
    ) -> Preferences {
        use crate::widgets::ROW_CARD as RH;
        let w = 740;
        let mut form = Form::new(w, 0);
        let labels = Section::ALL.map(|p| p.label().to_string()).to_vec();
        let groups = page_groups();
        let (x0, cw) = (200, w - 200 - 20);
        let mut bottom = 0;
        let mut fields = Vec::new();
        #[cfg(linux_like)]
        let mut type_checks = [0; 3];
        let mut device_list = 0;
        let mut font_list = 0;
        let (mut quick_chips, mut quick_preview) = (0, 0);
        let mut vis_flags: Vec<(Flag, usize)> = Vec::new();
        let mut theme_gallery = 0;
        let theme_sel = crate::theme::index_of(&s.theme);
        let theme_shown: Vec<usize> = (0..crate::theme::THEMES.len()).collect();
        let mut fonts: Vec<(String, bool)> = Vec::new();
        let (mut hotkey_list, mut hotkey_status) = (0, 0);
        for (page, section) in Section::ALL.into_iter().enumerate() {
            let title = if section == Section::Interface { "Theme" } else { section.label() };
            form.add_on(page, Rect::new(x0, 16, cw, 26), Widget::Heading { text: title.into() });
            let mut y = 56;
            // The switches of the section in one card, then its fields in another.
            if !section.flags().is_empty() {
                let rows = section.flags().len() as i32;
                let top = y;
                y = card(&mut form, page, x0, y, cw, rows);
                for (n, &f) in section.flags().iter().enumerate() {
                    let indent = f == Flag::ZeroPad;
                    let i = switch(&mut form, page, x0, top + n as i32 * RH, cw, f, s, indent);
                    if section == Section::Visualizer {
                        vis_flags.push((f, i));
                    }
                }
            }
            match section {
                Section::Interface => {
                    let counts = [0, 1, 2].map(|k| crate::theme::THEMES.iter().filter(|t| k == 0 || t.is_dark() == (k == 2)).count());
                    let tabs = vec![format!("All {}", counts[0]), format!("Light {}", counts[1]), format!("Dark {}", counts[2])];
                    form.add_on(
                        page,
                        Rect::new(x0 + cw - 252, 12, 252, 34),
                        Widget::Tabs { labels: tabs, selected: 0, action: Act::ThemeFilter },
                    );
                    let items = crate::theme::THEMES.iter().map(theme_item).collect();
                    let gallery = Widget::Gallery { items, selected: Some(theme_sel), action: Act::ThemePick };
                    let rows = crate::theme::THEMES.len().div_ceil(5) as i32;
                    let height = rows * crate::widgets::GALLERY_CELL_H + (rows - 1) * 12;
                    theme_gallery = form.add_on(page, Rect::new(x0, y, cw, height), gallery);
                    y += height + 8;
                    let hint = "The player changes as soon as you pick one.";
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: hint.into(), dim: true });
                    y += 36;
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: "LAYOUT".into(), dim: true });
                    y += 26;
                }
                Section::Library => {
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: "DEFAULT PLAYLIST LOCATION".into(), dim: true });
                    y += 26;
                    // Where the playlist dialogs start: a button picks the folder, the field shows it.
                    let top = y;
                    y = card(&mut form, page, x0, y, cw, 1);
                    let button = Widget::Button { label: "Set folder".into(), action: Act::SetPlaylistFolder, default: false };
                    form.add_on(page, Rect::new(x0 + 18, top + (RH - 28) / 2, BUTTON.0, 28), button);
                    let text = Field::PlaylistDir.get(s);
                    let cursor = text.chars().count();
                    let input = Rect::new(x0 + 18 + BUTTON.0 + 8, top + (RH - 28) / 2, cw - 36 - BUTTON.0 - 8, 28);
                    fields.push((Field::PlaylistDir, form.add_on(page, input, Widget::Input { text, cursor })));
                    // What Save Quick Playlist calls the file: the parts, dragged into the order they are written.
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: "PLAYLIST FILENAME FORMAT".into(), dim: true });
                    y += 26;
                    let tints: [[u32; 2]; 6] = [
                        [0xffe1e6, 0xa8183c],
                        [0xefe9e3, 0x5a4a4f],
                        [0xdfeafb, 0x1f4f9c],
                        [0xd9f1ef, 0x17635f],
                        [0xfde6cf, 0x8a4a10],
                        [0xebe5fa, 0x4b3a9a],
                    ];
                    let parts: Vec<(String, [u32; 2])> =
                        quickname::Part::ALL.iter().zip(tints).map(|(p, t)| (p.label().to_string(), t)).collect();
                    let on = quickname::parse_format(&s.quick_name_format)
                        .iter()
                        .filter_map(|p| quickname::Part::ALL.iter().position(|q| q == p))
                        .collect();
                    quick_chips = form.add_on(
                        page,
                        Rect::new(x0, y, cw, crate::widgets::CHIPS_H),
                        Widget::Chips { parts, on, action: Act::QuickChips },
                    );
                    y += crate::widgets::CHIPS_H + 10;
                    let top = y;
                    y = card(&mut form, page, x0, y, cw, 2);
                    let rh = crate::widgets::ROW_CARD;
                    form.add_on(
                        page,
                        Rect::new(x0, top, 240, rh),
                        Widget::Caption { title: "Separator".into(), desc: "Between the parts".into() },
                    );
                    let tabs = Widget::Tabs {
                        labels: vec!["_".into(), "-".into(), "space".into(), "none".into()],
                        selected: s.quick_name_sep.clamp(0, 3) as usize,
                        action: Act::QuickSep,
                    };
                    form.add_on(page, Rect::new(x0 + cw - 18 - 252, top + (rh - 34) / 2, 252, 34), tabs);
                    form.add_on(
                        page,
                        Rect::new(x0, top + rh, 240, rh),
                        Widget::Caption { title: "Preview of filename".into(), desc: "What the next one will be called".into() },
                    );
                    let facts = quickname::Facts::example(crate::model::now_parts());
                    let name = quickname::build(&quickname::parse_format(&s.quick_name_format), s.quick_name_sep, &facts);
                    quick_preview = form.add_on(
                        page,
                        Rect::new(x0 + 260, top + rh + (rh - 20) / 2, cw - 260 - 18, 20),
                        Widget::Label { text: format!("{name}.m3u"), dim: false },
                    );
                }
                Section::Hotkeys => {
                    let list = Widget::List { rows: vec![], selected: None, scroll: 0 };
                    // The last page: the list takes all the height the tallest page has left, down to the
                    // buttons under it (12 + 28 + 10 + 28), and never fewer than eleven rows.
                    let rows = ((bottom - y - 78 - 4) / ROW_H).max(11);
                    hotkey_list = form.add_on(page, Rect::new(x0, y, cw, 4 + rows * ROW_H), list);
                    form.set_rows(hotkey_list, hotkey_rows(keymap), Some(0));
                    let by = y + 4 + rows * ROW_H + 12;
                    for (n, (label, act)) in [
                        ("Change", Act::HotkeyChange),
                        ("Add", Act::HotkeyAdd),
                        ("Clear", Act::HotkeyClear),
                        ("Default", Act::HotkeyDefault),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let r = Rect::new(x0 + n as i32 * 90, by, BUTTON.0, 28);
                        form.add_on(page, r, Widget::Button { label: label.into(), action: act, default: false });
                    }
                    let r = Rect::new(x0, by + 38, BUTTON.0, 28);
                    form.add_on(page, r, Widget::Button { label: "All default".into(), action: Act::HotkeysAllDefault, default: false });
                    let note = "Pick a shortcut, then Change.";
                    hotkey_status =
                        form.add_on(page, Rect::new(x0 + 96, by + 38, cw - 96, 28), Widget::Label { text: note.into(), dim: true });
                    y = by + 38 + 28;
                }
                _ => {}
            }
            // The typed values: each a row of a card, a slider or a box at its right.
            let rows_of = section.fields().len() as i32;
            if rows_of > 0 {
                let top = y;
                y = card(&mut form, page, x0, y, cw, rows_of);
                for (n, &f) in section.fields().iter().enumerate() {
                    let row_y = top + n as i32 * RH;
                    fields.push((f, field_row(&mut form, page, x0, row_y, cw, f, s)));
                }
            }
            match section {
                Section::Visualizer => {
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: "PRESETS".into(), dim: true });
                    y += 26;
                    let bw = 118;
                    for (n, (name, _)) in VIS_PRESETS.iter().enumerate() {
                        let r = Rect::new(x0 + n as i32 * (bw + 10), y, bw, 30);
                        form.add_on(page, r, Widget::Button { label: (*name).into(), action: Act::VisPreset(n), default: false });
                    }
                    y += 30 + 14;
                    let note = "The light shows on the player bar while music plays. Apply to see a change of the sliders.";
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: note.into(), dim: true });
                    y += 24;
                }
                Section::Playback => {
                    if !devices.iter().any(|d| d.name == s.output_device) {
                        // Unplugged, or typed into the settings file: kept until changed.
                        devices.push(Device { label: format!("{} (not found)", s.output_device), name: s.output_device.clone() });
                    }
                    let current = devices.iter().position(|d| d.name == s.output_device);
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: "OUTPUT DEVICE".into(), dim: true });
                    y += 26;
                    let list = Widget::List { rows: vec![], selected: None, scroll: 0 };
                    device_list = form.add_on(page, Rect::new(x0, y, cw, DEVICE_ROWS * ROW_H + 4), list);
                    form.set_rows(device_list, devices.iter().map(|d| d.label.clone()).collect(), current);
                    y += DEVICE_ROWS * ROW_H + 10;
                }
                Section::Font => {
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: "TYPEFACE".into(), dim: true });
                    y += 26;
                    fonts = typefaces.clone();
                    let rows: Vec<String> =
                        fonts.iter().map(|(name, terminal)| format!("{name}\t{}", if *terminal { "Terminal" } else { "Text" })).collect();
                    let current = fonts.iter().position(|(name, _)| *name == s.font_family);
                    let list = Widget::List { rows: vec![], selected: None, scroll: 0 };
                    font_list = form.add_on(page, Rect::new(x0, y, cw, 6 * ROW_H + 4), list);
                    form.set_rows(font_list, rows, current);
                    y += 6 * ROW_H + 4 + 16;
                    // How the letters are drawn: the plain way unless one of these is switched on.
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: "TEXT RENDERING".into(), dim: true });
                    y += 26;
                    let flags = [Flag::Antialias, Flag::EvenSpacing, Flag::ClearType, Flag::StrongerText];
                    let top = y;
                    y = card(&mut form, page, x0, y, cw, flags.len() as i32);
                    for (n, &f) in flags.iter().enumerate() {
                        switch(&mut form, page, x0, top + n as i32 * RH, cw, f, s, false);
                    }
                }
                Section::Desktop => {
                    form.add_on(page, Rect::new(x0, y, cw, 20), Widget::Label { text: "OPEN WITH TR3WAVE".into(), dim: true });
                    y += 26;
                    #[cfg(linux_like)]
                    {
                        let top = y;
                        y = card(&mut form, page, x0, y, cw, 3);
                        let on = file_types.defaults();
                        type_checks = std::array::from_fn(|n| {
                            let label = Group::ALL[n].label().into();
                            let r = Rect::new(x0 + 18, top + n as i32 * RH + (RH - 20) / 2, cw - 36, 20);
                            form.add_on(page, r, Widget::Check { label, checked: on[n], action: Act::FileType })
                        });
                    }
                    #[cfg(windows)]
                    {
                        let top = y;
                        y = card(&mut form, page, x0, y, cw, 1);
                        let (title, desc) = ("Default player".to_string(), "Windows lets you pick it in its Settings".to_string());
                        form.add_on(page, Rect::new(x0, top, cw - BUTTON.0 - 50, RH), Widget::Caption { title, desc });
                        let r = Rect::new(x0 + cw - 18 - BUTTON.0 - 20, top + (RH - 28) / 2, BUTTON.0 + 20, 28);
                        form.add_on(page, r, Widget::Button { label: "Default apps".into(), action: Act::DefaultApps, default: false });
                    }
                    #[cfg(target_os = "macos")]
                    {
                        let top = y;
                        y = card(&mut form, page, x0, y, cw, 1);
                        let (title, desc) =
                            ("Default player".to_string(), "Choose tr3wave in Finder: Get Info, then Open with".to_string());
                        form.add_on(page, Rect::new(x0, top, cw, RH), Widget::Caption { title, desc });
                    }
                }
                _ => {}
            }
            bottom = bottom.max(y);
        }
        let y = bottom + 14;
        let status = form.add(Rect::new(x0, y, w - 3 * BUTTON.0 - 28 - x0, BUTTON.1), Widget::Label { text: String::new(), dim: false });
        button(&mut form, w - 3 * BUTTON.0 - 22, y, "Apply", Act::Apply, false);
        button(&mut form, w - 2 * BUTTON.0 - 16, y, "OK", Act::Ok, true);
        button(&mut form, w - BUTTON.0 - 10, y, "Cancel", Act::Close, false);
        form.h = y + BUTTON.1 + 14;
        // A field shows its caret only once it is clicked; the arrow keys
        // and the wheel change a number.
        form.set_quiet();
        for &(f, i) in &fields {
            if let (Some((least, most, step)), Control::Typed(_)) = (f.range(), f.control()) {
                form.number(i, least, most, step);
            }
        }
        // The list of sections runs down to the buttons, room to spare.
        form.add(Rect::new(10, 10, 170, form.h - 20), Widget::Pages { labels, selected: 0, action: Act::Section, groups });
        Preferences {
            form,
            file_types,
            #[cfg(linux_like)]
            type_checks,
            fields,
            devices,
            device_list,
            font_list,
            quick_chips,
            quick_preview,
            vis_flags,
            theme_gallery,
            theme_shown,
            theme_sel,
            fonts,
            status,
            playlist_dir_shown: s.playlist_dir.clone(),
            hotkey_list,
            hotkey_status,
            capturing: None,
        }
    }

    /// What field control `i` holds, as text: a slider's value, or what is typed.
    fn field_text(&self, i: usize) -> String {
        self.form.slider(i).map_or_else(|| self.form.text(i).to_string(), |v| v.to_string())
    }

    /// A ready-made look: the three sliders and the settings follow at once. "See the bass" also
    /// switches on the top glow and the rings when no style is on, so that there is something to see.
    fn vis_preset(&mut self, n: usize, model: &mut Model) {
        let Some(&(_, [strength, bass, smooth])) = VIS_PRESETS.get(n) else { return };
        let st = model.settings_mut();
        (st.vis_strength, st.vis_bass, st.vis_smooth) = (strength, bass, smooth);
        let none_on = !(st.vis_glow || st.vis_bottom || st.vis_rings || st.vis_flow);
        if none_on && n == VIS_PRESETS.len() - 1 {
            (st.vis_glow, st.vis_rings) = (true, true);
        }
        let (glow, bottom, rings, flow) = (st.vis_glow, st.vis_bottom, st.vis_rings, st.vis_flow);
        for &(f, i) in &self.vis_flags {
            self.form.set_checked(
                i,
                match f {
                    Flag::VisGlow => glow,
                    Flag::VisBottom => bottom,
                    Flag::VisRings => rings,
                    _ => flow,
                },
            );
        }
        for &(f, i) in &self.fields {
            let v = match f {
                Field::VisStrength => strength,
                Field::VisBass => bass,
                Field::VisSmooth => smooth,
                _ => continue,
            };
            self.form.set_slider(i, i64::from(v));
        }
        model.pl_dirty += 1;
    }

    /// Shows the name the next quick playlist will get, made from the playlist as it is (or an example).
    fn show_quick_name(&mut self, model: &Model) {
        let text = format!("{}.m3u", model.quick_name(false));
        self.form.set_label(self.quick_preview, text);
    }

    /// Shows the themes of one kind in the gallery: 0 all, 1 light, 2 dark.
    fn show_themes(&mut self, kind: usize) {
        self.theme_shown =
            crate::theme::THEMES.iter().enumerate().filter(|(_, t)| kind == 0 || t.is_dark() == (kind == 2)).map(|(n, _)| n).collect();
        let items = self.theme_shown.iter().map(|&n| theme_item(&crate::theme::THEMES[n])).collect();
        let pick = self.theme_shown.iter().position(|&n| n == self.theme_sel);
        self.form.set_gallery(self.theme_gallery, items, pick);
    }

    /// Makes the picked shortcut wait for the keys to give it.
    fn start_capture(&mut self, add: bool) {
        let Some(i) = self.form.selected(self.hotkey_list) else { return };
        self.capturing = Some((i, add));
        let what = crate::keymap::BINDINGS[i].label;
        let text = format!("Press the keys for {what} (Esc: cancel)");
        self.form.set_label(self.hotkey_status, text);
    }

    /// Writes the list of shortcuts again, with `pick` picked.
    fn show_hotkeys(&mut self, model: &Model, pick: usize, note: &str) {
        self.form.set_rows(self.hotkey_list, hotkey_rows(&model.keymap), Some(pick));
        self.form.set_label(self.hotkey_status, note.into());
    }

    /// A key was pressed while a shortcut waits for its keys. Whether the
    /// window used it.
    pub fn raw_key(&mut self, code: winit::keyboard::KeyCode, (ctrl, shift, alt): (bool, bool, bool), model: &mut Model) -> bool {
        let Some((i, add)) = self.capturing else { return false };
        if code == winit::keyboard::KeyCode::Escape {
            self.capturing = None;
            self.show_hotkeys(model, i, "Not changed.");
            return true;
        }
        // A modifier alone, or a key that cannot be a shortcut: go on waiting.
        let Some(chord) = crate::keymap::Chord::new(code, ctrl, shift, alt) else { return true };
        self.capturing = None;
        let lost = model.set_hotkey(i, chord, add);
        let (what, keys) = (crate::keymap::BINDINGS[i].label, chord.text());
        let note = match lost {
            Some(j) => format!("{keys} now runs {what}; it was {}.", crate::keymap::BINDINGS[j].label),
            None => format!("{keys} now runs {what}."),
        };
        self.show_hotkeys(model, i, &note);
        true
    }

    fn handle(&mut self, ev: Event<Act>, model: &mut Model) -> bool {
        if self.capturing.is_some() && !matches!(ev, Event::Edited | Event::None) {
            // Anything but a key ends the waiting.
            self.capturing = None;
            self.form.set_label(self.hotkey_status, "Pick a shortcut, then Change.".into());
        }
        match ev {
            Event::Clicked(Act::HotkeyChange) => {
                self.start_capture(false);
                true
            }
            Event::Clicked(Act::HotkeyAdd) => {
                self.start_capture(true);
                true
            }
            Event::Activated if self.form.is_shown(self.hotkey_list) => {
                self.start_capture(false);
                true
            }
            Event::Clicked(Act::HotkeyClear | Act::HotkeyDefault) => {
                if let Some(i) = self.form.selected(self.hotkey_list) {
                    let reset = ev == Event::Clicked(Act::HotkeyDefault);
                    model.change_hotkey(i, reset);
                    self.show_hotkeys(model, i, if reset { "Back to its own keys." } else { "No keys now." });
                }
                true
            }
            Event::Clicked(Act::HotkeysAllDefault) => {
                for i in 0..crate::keymap::BINDINGS.len() {
                    model.change_hotkey(i, true);
                }
                let pick = self.form.selected(self.hotkey_list).unwrap_or(0);
                self.show_hotkeys(model, pick, "All shortcuts have their own keys again.");
                true
            }
            Event::Toggled(Act::Flag(f), on) => {
                f.set(model, on);
                true
            }
            Event::Clicked(Act::VisPreset(n)) => {
                self.vis_preset(n, model);
                true
            }
            Event::Changed(Act::QuickChips) => {
                let parts: Vec<quickname::Part> =
                    self.form.chips_on(self.quick_chips).into_iter().map(|i| quickname::Part::ALL[i]).collect();
                model.settings_mut().quick_name_format = quickname::format_text(&parts);
                self.show_quick_name(model);
                true
            }
            Event::Picked(Act::QuickSep, n) => {
                model.settings_mut().quick_name_sep = n as i32;
                self.show_quick_name(model);
                true
            }
            Event::Picked(Act::ThemeFilter, kind) => {
                self.show_themes(kind);
                true
            }
            Event::Picked(Act::ThemePick, n) => {
                // The player takes the theme at once, as it does from the toolbar.
                if let Some(&t) = self.theme_shown.get(n) {
                    self.theme_sel = t;
                    model.settings_mut().theme = crate::theme::THEMES[t].name.to_string();
                    model.pl_dirty += 1;
                }
                true
            }
            Event::Clicked(Act::SetPlaylistFolder) => {
                model.request_dialog(crate::dialogs::DialogKind::PlaylistFolder);
                true
            }
            Event::Clicked(Act::Ok) => self.apply(model),
            Event::Clicked(Act::Apply) => {
                // The same as OK, and the window stays.
                if !self.apply(model) {
                    self.form.set_label(self.status, "Applied".into());
                }
                true
            }
            #[cfg(windows)]
            Event::Clicked(Act::DefaultApps) => {
                crate::filetypes::open_default_apps();
                true
            }
            Event::Clicked(_) | Event::Cancel => false,
            _ => true,
        }
    }

    /// A folder picked in the dialog shows in its field.
    fn refresh(&mut self, model: &Model) -> bool {
        let now = &model.settings().playlist_dir;
        if *now == self.playlist_dir_shown {
            return false;
        }
        self.playlist_dir_shown = now.clone();
        if let Some(&(_, i)) = self.fields.iter().find(|(f, _)| *f == Field::PlaylistDir) {
            self.form.set_text(i, now);
        }
        true
    }

    /// Stores the typed values when all are valid; otherwise shows the first
    /// problem and keeps the window open.
    fn apply(&mut self, model: &mut Model) -> bool {
        let checked = self.fields.iter().try_for_each(|&(f, i)| f.check(&self.field_text(i)));
        if let Err(e) = checked {
            self.form.set_label(self.status, e);
            return true;
        }
        for &(f, i) in &self.fields {
            f.apply(model, &self.field_text(i));
        }
        if let Some(d) = self.form.selected(self.device_list).and_then(|i| self.devices.get(i)) {
            model.settings_mut().output_device = d.name.clone();
        }
        model.settings_mut().theme = crate::theme::THEMES[self.theme_sel].name.to_string();
        if let Some((name, _)) = self.form.selected(self.font_list).and_then(|i| self.fonts.get(i)) {
            model.settings_mut().font_family = name.clone();
        }
        model.settings_mut().sanitize();
        model.push_engine_settings();
        model.pl_dirty += 1;
        // The rest is kept either way; a file that cannot be written says so.
        #[cfg(linux_like)]
        if let Err(e) = self.file_types.set(self.type_checks.map(|i| self.form.checked(i))) {
            self.form.set_label(self.status, e);
            return true;
        }
        false
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::UiReq;
    use crate::widgets::Key;
    use tr3wave_core::plformats::Item;

    pub(crate) fn songs(titles: &[&str]) -> Model {
        let mut m = Model::for_tests();
        let items = titles.iter().enumerate().map(|(i, t)| Item {
            location: format!("/music/{i}.mp3"),
            title: Some(t.to_string()),
            length_ms: None,
        });
        m.on_expanded(items.collect(), crate::model::AddMode::Append);
        m
    }

    pub(crate) fn type_text(p: &mut Panel, m: &mut Model, s: &str) -> bool {
        s.chars().all(|c| {
            let ev = p.form_mut().key(Key::Char(c));
            p.handle(ev, m)
        })
    }

    pub(crate) fn press(p: &mut Panel, m: &mut Model, k: Key) -> bool {
        let ev = p.form_mut().key(k);
        p.handle(ev, m)
    }

    /// Clicks the button for `act`.
    pub(crate) fn click_button(p: &mut Panel, m: &mut Model, act: Act) -> bool {
        let i = (0..).find(|&i| matches!(p.form().widget(i), Widget::Button { action, .. } if *action == act)).unwrap();
        let r = p.form().rect(i);
        p.form_mut().mouse_down(r.x + 2, r.y + 2, false);
        let ev = p.form_mut().mouse_up(r.x + 2, r.y + 2);
        p.handle(ev, m)
    }

    #[test]
    fn search_needs_every_word_in_any_case() {
        let titles = ["Pink Floyd - Time", "Floyd Cramer - Last Date", "Time After Time"];
        assert_eq!(search(titles.into_iter(), "time"), [0, 2]);
        assert_eq!(search(titles.into_iter(), "FLOYD time"), [0]);
        assert_eq!(search(titles.into_iter(), "  "), [0, 1, 2]);
        assert!(search(titles.into_iter(), "jazz").is_empty());
    }

    #[test]
    fn set_folder_in_the_library_section_asks_for_a_folder_and_shows_it_in_its_field() {
        let mut m = songs(&["Alpha"]);
        let dir = std::env::temp_dir();
        let mut p = Panel::open(PanelKind::Preferences, &m);
        assert!(p.handle(Event::Clicked(Act::SetPlaylistFolder), &mut m), "the window stays");
        assert!(matches!(m.ui.last(), Some(UiReq::Dialog(crate::dialogs::DialogKind::PlaylistFolder, _))));
        assert!(!p.refresh(&m), "nothing picked yet");
        m.on_dialog(crate::dialogs::DialogResult {
            kind: crate::dialogs::DialogKind::PlaylistFolder,
            values: vec![dir.to_string_lossy().into_owned()],
        });
        assert!(p.refresh(&m), "the folder is in the field");
        let Panel::Prefs(pr) = &p else { panic!() };
        let &(_, i) = pr.fields.iter().find(|(f, _)| *f == Field::PlaylistDir).unwrap();
        assert_eq!(pr.form.text(i), dir.to_string_lossy());
        // The playlist dialogs start there.
        m.request_dialog(crate::dialogs::DialogKind::LoadPlaylist);
        let Some(UiReq::Dialog(_, crate::dialogs::Request::Files { start, .. })) = m.ui.last() else { panic!("no dialog") };
        assert_eq!(start.as_deref(), Some(dir.as_path()));
        // A typed folder that is not there is refused on OK.
        let Panel::Prefs(pr) = &mut p else { panic!() };
        pr.form.set_text(i, "/no/such/folder/here");
        assert!(p.handle(Event::Clicked(Act::Ok), &mut m), "kept open with the problem shown");
    }

    #[test]
    fn save_quick_playlist_names_the_file_and_asks_for_the_folder_when_there_is_none() {
        use tr3wave_core::command::Command;
        let mut m = songs(&["Alpha", "Beta", "Gamma"]);
        m.exec(Command::PlSaveQuick);
        assert!(m.prefs_library, "no folder: Preferences opens on the Media Library page");
        assert!(matches!(m.ui.last(), Some(UiReq::Panel(PanelKind::Preferences))));
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let Panel::Prefs(pr) = &p else { panic!() };
        assert_eq!(pr.form.shown_page(), Section::ALL.iter().position(|&s| s == Section::Library).unwrap());
        m.prefs_library = false;
        p.show_library_page();
        let dir = std::env::temp_dir().join(format!("tr3wave-quick-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        m.settings_mut().playlist_dir = dir.to_string_lossy().into_owned();
        m.exec(Command::PlSaveQuick);
        m.exec(Command::PlSaveQuick);
        let mut names: Vec<String> =
            std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names.len(), 2, "the second does not overwrite the first: {names:?}");
        assert!(names[0].starts_with("Playlist_3tracks_") && names[0].ends_with(".m3u"), "{names:?}");
        let date = &names[0]["Playlist_3tracks_".len()..names[0].len() - 4];
        assert_eq!(date.len(), 10, "dd-mm-yyyy: {date}");
        assert!(!names[0].contains(' '));
    }

    #[test]
    fn file_info_lists_the_selected_entry() {
        let mut m = songs(&["Alpha", "Beta"]);
        m.playlist.select_only(1);
        let p = Panel::open(PanelKind::FileInfo, &m);
        let labels: Vec<String> = (0..4)
            .map(|i| match p.form().widget(i) {
                Widget::Label { text, .. } => text.clone(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(labels, ["Location", "/music/1.mp3", "Title", "Beta"]);
        let mut p = p;
        assert!(!press(&mut p, &mut m, Key::Enter));
    }

    /// Shows the section of Preferences control `i` is on, picking it on
    /// the left as a user would, and gives where the control is.
    fn reach(p: &mut Panel, m: &mut Model, i: usize) -> Rect {
        let Panel::Prefs(pr) = &*p else { panic!("not preferences") };
        let (page, r) = (pr.form.page_of(i), pr.form.rect(i));
        if let Some(page) = page {
            click(p, m, Rect::new(10, 12 + crate::widgets::page_top(&page_groups(), page), 1, 1));
        }
        r
    }

    fn check_index(p: &Panel, flag: Flag) -> usize {
        let Panel::Prefs(pr) = p else { panic!("not preferences") };
        (0..).find(|&i| matches!(pr.form.widget(i), Widget::Switch { action: Act::Flag(f), .. } if *f == flag)).unwrap()
    }

    /// Where the check box for `flag` is, its section shown.
    fn check_box(p: &mut Panel, m: &mut Model, flag: Flag) -> Rect {
        let i = check_index(p, flag);
        reach(p, m, i)
    }

    pub(crate) fn click(p: &mut Panel, m: &mut Model, r: Rect) -> bool {
        let ev = p.form_mut().mouse_down(r.x + 2, r.y + 2, false);
        p.handle(ev, m)
    }

    #[test]
    fn preference_check_boxes_apply_at_once() {
        let mut m = songs(&[]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let (dim, adv) = (m.settings().dim_inactive, m.settings().pladv);
        let r = check_box(&mut p, &mut m, Flag::DimInactive);
        click(&mut p, &mut m, r);
        let r = check_box(&mut p, &mut m, Flag::AutoAdvance);
        click(&mut p, &mut m, r);
        assert_eq!((m.settings().dim_inactive, m.settings().pladv), (!dim, !adv));
    }

    #[cfg(windows)]
    #[test]
    fn the_font_page_lists_the_typefaces_the_system_has_and_the_pick_is_kept_on_ok() {
        let mut m = songs(&[]);
        // The window's own typeface at the top of the list, so the rows to press are in view.
        m.settings_mut().font_family = "Segoe UI".into();
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let Panel::Prefs(pr) = &p else { unreachable!() };
        let names: Vec<&str> = pr.fonts.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"Segoe UI"), "the window's own typeface is on a Windows system: {names:?}");
        assert!(pr.fonts.iter().any(|(_, terminal)| *terminal), "terminal fonts are offered too (Consolas, Courier New)");
        assert!(pr.fonts.iter().any(|(n, t)| n == "Consolas" && *t) || pr.fonts.iter().any(|(n, t)| n == "Courier New" && *t));
        assert_eq!(pr.form.selected(pr.font_list), names.iter().position(|n| *n == m.settings().font_family), "the one in use is picked");
        let list = pr.font_list;
        let first_terminal = 1; // a row that is in view; the terminal ones are further down the list
        let wanted = pr.fonts[first_terminal].0.clone();
        let r = p.form().rect(list);
        let page = Section::ALL.iter().position(|&s| s == Section::Font).unwrap();
        p.form_mut().select_page(page);
        click(&mut p, &mut m, Rect::new(r.x + 10, r.y + 2 + first_terminal as i32 * ROW_H + 4, 1, 1));
        retype(&mut p, &mut m, Field::MenuSize, "15");
        retype(&mut p, &mut m, Field::WindowSize, "13");
        retype(&mut p, &mut m, Field::PlayerSize, "17");
        assert!(!press(&mut p, &mut m, Key::Enter), "OK closes it");
        assert_eq!(m.settings().font_family, wanted);
        let s = m.settings();
        assert_eq!((s.menu_font_px, s.window_font_px, s.player_font_px), (15, 13, 17), "the three sizes");
    }

    /// Presses the card of gallery theme `n` (its place among the ones shown).
    fn pick_theme(p: &mut Panel, m: &mut Model, n: usize) -> bool {
        let Panel::Prefs(pr) = &*p else { unreachable!() };
        let r = pr.form.rect(pr.theme_gallery);
        let w = (r.w - 4 * 12) / 5;
        let (col, row) = (n as i32 % 5, n as i32 / 5);
        let ev = p.form_mut().mouse_down(r.x + col * (w + 12) + 3, r.y + row * (crate::widgets::GALLERY_CELL_H + 12) + 3, false);
        p.handle(ev, m)
    }

    #[test]
    fn the_interface_page_shows_the_themes_as_cards_and_a_pick_takes_effect_at_once() {
        let mut m = songs(&[]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let Panel::Prefs(pr) = &mut p else { unreachable!() };
        assert_eq!((pr.theme_shown.len(), pr.theme_sel), (crate::theme::THEMES.len(), 0), "all of them, the one in use picked");
        let wanted = crate::theme::index_of("Midnight");
        assert!(pick_theme(&mut p, &mut m, wanted));
        assert_eq!(m.settings().theme, "Midnight", "no OK needed: the player changes when a card is pressed");
        let Panel::Prefs(pr) = &p else { unreachable!() };
        assert_eq!(pr.theme_sel, wanted);
        assert!(!press(&mut p, &mut m, Key::Enter), "OK closes it");
        assert_eq!(m.settings().theme, "Midnight", "and it stays");
    }

    #[test]
    fn the_theme_kinds_filter_the_cards() {
        let mut m = songs(&[]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let tabs = (0..).find(|&i| matches!(p.form().widget(i), Widget::Tabs { .. })).unwrap();
        let r = p.form().rect(tabs);
        // The third segment: the dark themes.
        let ev = p.form_mut().mouse_down(r.x + r.w * 5 / 6, r.y + r.h / 2, false);
        assert_eq!(ev, Event::Picked(Act::ThemeFilter, 2));
        p.handle(ev, &mut m);
        let Panel::Prefs(pr) = &p else { unreachable!() };
        let names: Vec<&str> = pr.theme_shown.iter().map(|&n| crate::theme::THEMES[n].name).collect();
        assert_eq!(names, ["Midnight", "Charcoal", "Terminal", "Nord", "Dracula", "Frappe"]);
        assert!(pick_theme(&mut p, &mut m, 2));
        assert_eq!(m.settings().theme, "Terminal", "a pick is a place among the cards shown");
        let ev = {
            let r = p.form().rect(tabs);
            p.form_mut().mouse_down(r.x + r.w / 6, r.y + r.h / 2, false)
        };
        p.handle(ev, &mut m);
        let Panel::Prefs(pr) = &p else { unreachable!() };
        assert_eq!(pr.theme_shown.len(), crate::theme::THEMES.len());
        assert_eq!(pr.theme_shown[pr.theme_sel], pr.theme_sel, "the theme in use is picked among them again");
    }

    #[test]
    fn a_slider_sets_its_field_and_ok_stores_it() {
        let mut m = songs(&[]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let Panel::Prefs(pr) = &p else { unreachable!() };
        let &(_, fade) = pr.fields.iter().find(|(f, _)| *f == Field::FadeMs).unwrap();
        let r = reach(&mut p, &mut m, fade);
        // Pressed at the far right of the track: the most.
        let track_right = r.x + 8 + (r.w - 8 - 76);
        let ev = p.form_mut().mouse_down(track_right + 2, r.y + r.h / 2, false);
        p.handle(ev, &mut m);
        p.form_mut().mouse_up(track_right, r.y);
        assert_eq!(p.form().slider(fade), Some(10_000));
        // Dragged to the middle: half, on a step.
        let ev = p.form_mut().mouse_down(r.x + 8, r.y + r.h / 2, false);
        p.handle(ev, &mut m);
        assert!(p.form_mut().drag(r.x + 8 + (r.w - 84) / 2, r.y));
        p.form_mut().mouse_up(0, 0);
        assert_eq!(p.form().slider(fade), Some(5_000));
        assert!(!press(&mut p, &mut m, Key::Enter), "OK closes it");
        assert_eq!(m.settings().fade_ms, 5_000);
    }

    #[test]
    fn each_section_shows_only_its_own_controls() {
        let mut m = songs(&[]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let _ = check_box(&mut p, &mut m, Flag::DimInactive);
        let enqueue = check_box(&mut p, &mut m, Flag::EnqueueDefault);
        let Panel::Prefs(pr) = &p else { unreachable!() };
        assert_eq!(pr.form.shown_page(), Section::ALL.iter().position(|&s| s == Section::Playback).unwrap());
        let dim = m.settings().dim_inactive;
        assert!(!m.settings().enqueue_default);
        click(&mut p, &mut m, enqueue);
        assert!(m.settings().enqueue_default && m.settings().dim_inactive == dim, "the box shown is the one ticked");
        for section in Section::ALL {
            for &f in section.flags() {
                let Panel::Prefs(pr) = &p else { unreachable!() };
                assert_eq!(pr.form.page_of(check_index(&p, f)), Section::ALL.iter().position(|&s| s == section), "{f:?}");
            }
        }
    }

    fn field(p: &Panel, f: Field) -> usize {
        let Panel::Prefs(pr) = p else { panic!("not preferences") };
        pr.fields.iter().find(|(g, _)| *g == f).unwrap().1
    }

    fn retype(p: &mut Panel, m: &mut Model, f: Field, text: &str) {
        let i = field(p, f);
        let r = reach(p, m, i);
        click(p, m, r);
        for _ in 0..100 {
            press(p, m, Key::Backspace);
        }
        type_text(p, m, text);
    }

    /// Presses the slider of `f` at the place of `value` on its track (past the ends: the least or the most).
    fn slide(p: &mut Panel, m: &mut Model, f: Field, value: i64) {
        let i = field(p, f);
        let r = reach(p, m, i);
        let (least, most, _) = f.range().unwrap();
        let track = Rect::new(r.x + 8, r.y, r.w - 8 - 76, r.h);
        let frac = (value - least) as f64 / (most - least) as f64;
        let x = track.x + (frac * f64::from(track.w)).round() as i32;
        // Pressed on the track, and dragged on past its end when the value is beyond it.
        let ev = p.form_mut().mouse_down(x.clamp(track.x, track.x + track.w), r.y + r.h / 2, false);
        p.handle(ev, m);
        p.form_mut().drag(x, r.y);
        let up = p.form_mut().mouse_up(x, r.y);
        p.handle(up, m);
    }

    #[test]
    fn typed_preferences_apply_on_ok_only_when_valid() {
        let mut m = songs(&["Alpha"]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        retype(&mut p, &mut m, Field::FontSize, "14");
        retype(&mut p, &mut m, Field::HistoryLimit, "soon");
        assert!(press(&mut p, &mut m, Key::Enter), "a bad number keeps the window open");
        assert_eq!(m.settings().pe_fontsize, 10);
        let status = match &p {
            Panel::Prefs(pr) => pr.form.widget(pr.status).clone(),
            _ => unreachable!(),
        };
        assert!(matches!(status, Widget::Label { text, .. } if text.contains("History log count")));
        retype(&mut p, &mut m, Field::HistoryLimit, "500");
        retype(&mut p, &mut m, Field::TitleFormat, "%title%!");
        slide(&mut p, &mut m, Field::FadeMs, 500);
        slide(&mut p, &mut m, Field::CrossfadeMs, 60_000);
        assert!(!press(&mut p, &mut m, Key::Enter));
        assert_eq!((m.settings().pe_fontsize, m.settings().fade_ms, m.settings().history_limit), (14, 500, 500));
        assert_eq!(m.settings().crossfade_ms, 10_000, "a slider goes no further than ten seconds");
        assert_eq!(m.settings().titlefmt, "%title%!");
    }

    #[test]
    fn the_interface_page_sets_the_line_spacing_of_the_lists() {
        let mut m = songs(&["Alpha"]);
        assert_eq!(m.settings().row_gap, 5);
        assert_eq!(m.settings().list_row_h(), m.settings().list_font_px() + 3, "the rows are as high as they have always been");
        m.settings_mut().row_gap = 0;
        assert!(m.settings().list_row_h() < m.settings().list_font_px(), "0 is closer than the text's size");
        m.settings_mut().row_gap = 5;
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let Panel::Prefs(pr) = &p else { unreachable!() };
        assert_eq!(pr.form.page_of(field(&p, Field::RowGap)), Section::ALL.iter().position(|&s| s == Section::Interface));
        assert_eq!(pr.form.slider(field(&p, Field::RowGap)), Some(5), "the slider starts at the present value");
        slide(&mut p, &mut m, Field::RowGap, 7);
        assert_eq!(m.settings().row_gap, 5, "applies on OK");
        assert!(!press(&mut p, &mut m, Key::Enter));
        assert_eq!(m.settings().row_gap, 7);
        assert_eq!(m.settings().list_row_h(), m.settings().list_row_least() + 7);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        slide(&mut p, &mut m, Field::RowGap, 99);
        assert!(!press(&mut p, &mut m, Key::Enter));
        assert_eq!(m.settings().row_gap, 30, "a slider goes no further than its most");
    }

    #[test]
    fn the_history_log_count_is_set_under_interface_and_trims_the_history() {
        let mut m = songs(&["Alpha"]);
        assert_eq!(m.settings().history_limit, 800, "800 plays unless changed");
        let path = m.paths.history_file();
        for i in 0..30 {
            m.history.record(&path, tr3wave_core::history::Played { at: i, location: format!("/{i}.mp3"), title: String::new() });
        }
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let Panel::Prefs(pr) = &p else { unreachable!() };
        assert_eq!(pr.form.page_of(field(&p, Field::HistoryLimit)), Section::ALL.iter().position(|&s| s == Section::Interface));
        let Widget::Input { text, .. } = pr.form.widget(field(&p, Field::HistoryLimit)) else { panic!() };
        assert_eq!(text, "800");
        retype(&mut p, &mut m, Field::HistoryLimit, "12");
        assert!(!press(&mut p, &mut m, Key::Enter));
        assert_eq!(m.settings().history_limit, 12);
        assert_eq!(m.history.len(), 12, "the oldest are dropped at once");
        let mut p = Panel::open(PanelKind::Preferences, &m);
        retype(&mut p, &mut m, Field::HistoryLimit, "1");
        assert!(!press(&mut p, &mut m, Key::Enter));
        assert_eq!(m.settings().history_limit, 10, "kept in range");
    }

    #[test]
    fn apply_stores_what_ok_stores_and_keeps_the_window_open() {
        let mut m = songs(&["Alpha"]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        retype(&mut p, &mut m, Field::FontSize, "14");
        let Panel::Prefs(pr) = &mut p else { unreachable!() };
        assert!(pr.handle(Event::Clicked(Act::Apply), &mut m), "still open");
        assert_eq!(m.settings().pe_fontsize, 14, "stored at once");
        // A bad value is refused, as with OK, and the window stays too.
        retype(&mut p, &mut m, Field::HistoryLimit, "soon");
        let Panel::Prefs(pr) = &mut p else { unreachable!() };
        assert!(pr.handle(Event::Clicked(Act::Apply), &mut m));
        let status = pr.form.widget(pr.status).clone();
        assert!(matches!(status, Widget::Label { text, .. } if text.contains("History log count")));
    }

    #[test]
    fn a_field_has_its_caret_only_when_clicked_and_a_number_follows_the_arrows_and_the_wheel() {
        let mut m = songs(&["Alpha"]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let i = field(&p, Field::HistoryLimit);
        let r = reach(&mut p, &mut m, i);
        assert_eq!(p.form().focused(), None, "no caret: nothing is clicked");
        let number = |p: &Panel| p.form().text(i).to_string();
        assert_eq!(number(&p), "800");
        press(&mut p, &mut m, Key::Up);
        assert_eq!(number(&p), "800", "the arrows do nothing to a field not clicked");
        click(&mut p, &mut m, r);
        assert_eq!(p.form().focused(), Some(i), "clicked: the caret shows");
        press(&mut p, &mut m, Key::Up);
        press(&mut p, &mut m, Key::Up);
        assert_eq!(number(&p), "1000", "up raises it by its step");
        press(&mut p, &mut m, Key::Down);
        assert_eq!(number(&p), "900", "down lowers it");
        // The wheel over the box: up raises, down lowers.
        let ev = p.form_mut().wheel_at(r.x + 3, r.y + 3, 2);
        assert_eq!(ev, Event::Edited);
        assert_eq!(number(&p), "1100");
        p.form_mut().wheel_at(r.x + 3, r.y + 3, -3);
        assert_eq!(number(&p), "800");
        for _ in 0..40 {
            p.form_mut().wheel_at(r.x + 3, r.y + 3, -1);
        }
        assert_eq!(number(&p), "10", "not below the least");
        // A click on something else lets go of the keyboard.
        let hide = check_index(&p, Flag::HideExt);
        let other = reach(&mut p, &mut m, hide);
        click(&mut p, &mut m, other);
        assert_eq!(p.form().focused(), None);
        // And OK stores what the number says.
        let r = reach(&mut p, &mut m, i);
        click(&mut p, &mut m, r);
        press(&mut p, &mut m, Key::Up);
        assert!(!press(&mut p, &mut m, Key::Enter));
        assert_eq!(m.settings().history_limit, 110);
    }

    /// Presses and lets go of the button of `act`.
    fn push(p: &mut Panel, m: &mut Model, act: Act) {
        let r = button_rect(p, act);
        let down = p.form_mut().mouse_down(r.x + 2, r.y + 2, false);
        p.handle(down, m);
        let up = p.form_mut().mouse_up(r.x + 2, r.y + 2);
        p.handle(up, m);
    }

    fn button_rect(p: &Panel, act: Act) -> Rect {
        let form = p.form();
        let i = (0..form.count_all()).find(|&i| matches!(form.widget(i), Widget::Button { action, .. } if *action == act)).unwrap();
        form.rect(i)
    }

    #[test]
    fn the_hotkeys_page_lists_every_shortcut_and_changes_the_keys_of_the_one_picked() {
        use crate::keymap::{Chord, BINDINGS};
        use winit::keyboard::KeyCode as K;
        let mut m = songs(&["Alpha"]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let Panel::Prefs(pr) = &p else { unreachable!() };
        let list = pr.hotkey_list;
        let Widget::List { rows, .. } = pr.form.widget(list) else { panic!() };
        assert_eq!(rows.len(), BINDINGS.len(), "a row for each shortcut");
        assert_eq!(rows[1], "Play\tX, Num5", "the name, a tab to the second column, the keys");
        // Pick Pause (the third row), press Change, then a key.
        let r = reach(&mut p, &mut m, list);
        click(&mut p, &mut m, Rect::new(r.x + 1, r.y + 2 * ROW_H + 2, 1, 1));
        push(&mut p, &mut m, Act::HotkeyChange);
        assert!(p.raw_key(K::ControlLeft, (true, false, false), &mut m), "a modifier alone: still waiting");
        assert!(p.raw_key(K::KeyY, (true, false, false), &mut m), "Ctrl+Y taken");
        let pause = BINDINGS.iter().position(|b| b.id == "pause").unwrap();
        assert_eq!(m.keymap.text(pause), "Ctrl+Y");
        assert_eq!(m.config.hotkey("pause"), Some("Ctrl+Y"), "kept in the ini file");
        assert!(!p.raw_key(K::KeyQ, (false, false, false), &mut m), "not waiting any more: the key is not used");
        let Panel::Prefs(pr) = &p else { unreachable!() };
        let Widget::List { rows, .. } = pr.form.widget(list) else { panic!() };
        assert!(rows[pause].ends_with("\tCtrl+Y"));
        // Add another, taking one from another shortcut.
        push(&mut p, &mut m, Act::HotkeyAdd);
        assert!(p.raw_key(K::KeyX, (false, false, false), &mut m));
        assert_eq!(m.keymap.text(pause), "Ctrl+Y, X");
        let play = BINDINGS.iter().position(|b| b.id == "play").unwrap();
        assert_eq!(m.keymap.text(play), "Num5", "Play lost X to Pause");
        assert_eq!(m.keymap.find(crate::keymap::Scope::Global, K::KeyX, false, false, false), Some(Command::Pause));
        // Esc leaves it as it is.
        push(&mut p, &mut m, Act::HotkeyChange);
        assert!(p.raw_key(K::Escape, (false, false, false), &mut m));
        assert_eq!(m.keymap.text(pause), "Ctrl+Y, X");
        // Clear, then Default.
        push(&mut p, &mut m, Act::HotkeyClear);
        assert_eq!(m.keymap.text(pause), "");
        assert_eq!(m.config.hotkey("pause"), Some(""));
        push(&mut p, &mut m, Act::HotkeyDefault);
        assert_eq!(m.keymap.text(pause), "C");
        assert_eq!(m.config.hotkey("pause"), None, "as it came: the ini file says nothing");
        // All back.
        push(&mut p, &mut m, Act::HotkeysAllDefault);
        assert!(BINDINGS.iter().enumerate().all(|(i, _)| m.keymap.is_default(i)));
        let _ = Chord::parse("A");
    }

    #[test]
    fn cancel_forgets_typed_preferences() {
        let mut m = songs(&[]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        retype(&mut p, &mut m, Field::FontSize, "30");
        assert!(!press(&mut p, &mut m, Key::Escape));
        assert_eq!(m.settings().pe_fontsize, 10);
    }

    fn device(name: &str, label: &str) -> Device {
        Device { name: name.into(), label: label.into() }
    }

    /// Preferences listing a default device and two cards.
    fn prefs_with_devices(m: &Model) -> Panel {
        let cards =
            vec![device("default", "Default device"), device("hdmi:CARD=NVidia,DEV=0", "HDMI"), device("front:CARD=Audio,DEV=0", "USB")];
        Panel::Prefs(Preferences::new(m.settings(), cards, test_types("devices"), &m.keymap))
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn preferences_say_where_a_mac_chooses_the_player() {
        let m = songs(&[]);
        let p = Panel::Prefs(Preferences::new(m.settings(), vec![], test_types("mac"), &m.keymap));
        let Panel::Prefs(pr) = &p else { unreachable!() };
        assert!(pr.form.labels().iter().any(|l| l.starts_with("Choose tr3wave in Finder")));
    }

    /// File types kept in a folder of the test's own.
    #[cfg(linux_like)]
    fn test_types(name: &str) -> FileTypes {
        let root = std::env::temp_dir().join(format!("tr3wave-prefs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        test_types_at(&root)
    }

    #[cfg(not(linux_like))]
    fn test_types(_: &str) -> FileTypes {
        FileTypes
    }

    #[cfg(linux_like)]
    fn type_check(p: &mut Panel, m: &mut Model, g: Group) -> Rect {
        let Panel::Prefs(pr) = &*p else { panic!("not preferences") };
        let i = pr.type_checks[Group::ALL.iter().position(|&x| x == g).unwrap()];
        reach(p, m, i)
    }

    #[cfg(linux_like)]
    #[test]
    fn ticked_file_types_open_with_tr3wave_after_ok() {
        let mut m = songs(&[]);
        let types = test_types("ok");
        let root = types.config.parent().unwrap().to_path_buf();
        let mut p = Panel::Prefs(Preferences::new(m.settings(), vec![], types, &m.keymap));
        let r = type_check(&mut p, &mut m, Group::Playlists);
        click(&mut p, &mut m, r);
        assert!(!root.exists(), "nothing written before OK");
        assert!(!press(&mut p, &mut m, Key::Enter));
        let Panel::Prefs(pr) = &p else { unreachable!() };
        assert_eq!(pr.file_types.defaults(), [false, true, false]);
        let reopened = Panel::Prefs(Preferences::new(m.settings(), vec![], test_types_at(&root), &m.keymap));
        let Panel::Prefs(pr) = &reopened else { unreachable!() };
        assert!(pr.form.checked(pr.type_checks[1]) && !pr.form.checked(pr.type_checks[0]), "shown ticked next time");
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(linux_like)]
    fn test_types_at(root: &std::path::Path) -> FileTypes {
        FileTypes { config: root.join("config"), data: root.join("data"), dirs: vec![], exe: Some("/usr/bin/tr3wave".into()) }
    }

    #[cfg(linux_like)]
    #[test]
    fn cancel_leaves_the_file_types() {
        let mut m = songs(&[]);
        let types = test_types("cancel");
        let root = types.config.parent().unwrap().to_path_buf();
        let mut p = Panel::Prefs(Preferences::new(m.settings(), vec![], types, &m.keymap));
        let r = type_check(&mut p, &mut m, Group::Audio);
        click(&mut p, &mut m, r);
        assert!(!press(&mut p, &mut m, Key::Escape));
        assert!(!root.exists());
    }

    fn device_rows(p: &Panel) -> (Vec<String>, Option<usize>) {
        let Panel::Prefs(pr) = p else { panic!("not preferences") };
        match pr.form.widget(pr.device_list) {
            Widget::List { rows, selected, .. } => (rows.clone(), *selected),
            _ => unreachable!(),
        }
    }

    /// Clicks the n-th row of the device list.
    fn pick_device(p: &mut Panel, m: &mut Model, row: i32) {
        let Panel::Prefs(pr) = &*p else { panic!("not preferences") };
        let r = reach(p, m, pr.device_list);
        click(p, m, Rect::new(r.x, r.y + row * ROW_H, r.w, ROW_H));
    }

    #[test]
    fn a_picked_device_is_kept_on_ok() {
        let mut m = songs(&[]);
        let mut p = prefs_with_devices(&m);
        assert_eq!(device_rows(&p), (vec!["Default device".into(), "HDMI".into(), "USB".into()], Some(0)));
        pick_device(&mut p, &mut m, 2);
        assert_eq!(m.settings().output_device, "default", "not before OK");
        assert!(!press(&mut p, &mut m, Key::Enter));
        assert_eq!(m.settings().output_device, "front:CARD=Audio,DEV=0");
        assert_eq!(device_rows(&prefs_with_devices(&m)).1, Some(2), "shown as chosen next time");
    }

    #[test]
    fn cancel_keeps_the_device() {
        let mut m = songs(&[]);
        let mut p = prefs_with_devices(&m);
        pick_device(&mut p, &mut m, 1);
        assert!(!press(&mut p, &mut m, Key::Escape));
        assert_eq!(m.settings().output_device, "default");
    }

    #[test]
    fn a_missing_device_stays_chosen_until_changed() {
        let mut m = songs(&[]);
        m.settings_mut().output_device = "usb-dac".into();
        let mut p = prefs_with_devices(&m);
        let (rows, selected) = device_rows(&p);
        assert_eq!((rows.last().map(String::as_str), selected), (Some("usb-dac (not found)"), Some(3)));
        assert!(!press(&mut p, &mut m, Key::Enter));
        assert_eq!(m.settings().output_device, "usb-dac");
    }

    #[test]
    fn numbers_are_kept_in_range() {
        let mut m = songs(&[]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        retype(&mut p, &mut m, Field::FontSize, "999");
        press(&mut p, &mut m, Key::Enter);
        assert_eq!(m.settings().pe_fontsize, 40);
    }

    #[test]
    fn the_filename_chips_are_added_dragged_and_taken_away_and_the_name_follows() {
        use crate::widgets::chip_slot;
        let mut m = songs(&["Air - One", "Air - Two", "Air - Three"]);
        let mut p = Panel::open(PanelKind::Preferences, &m);
        let page = Section::ALL.iter().position(|&s| s == Section::Library).unwrap();
        p.form_mut().select_page(page);
        let (preview, rect) = {
            let Panel::Prefs(pr) = &p else { unreachable!() };
            (pr.quick_preview, pr.form.rect(pr.quick_chips))
        };
        let shown = |p: &Panel| match p.form().widget(preview) {
            Widget::Label { text, .. } => text.clone(),
            _ => String::new(),
        };
        let centre = |below: bool, k: usize| {
            let s = chip_slot(rect, below, k);
            (s.x + s.w / 2, s.y + s.h / 2)
        };
        assert_eq!(m.settings().quick_name_format, "playlist,tracks,date", "the name it has always had");
        assert!(shown(&p).starts_with("Playlist_11tracks_"), "{}", shown(&p));
        // A click on a chip below adds it at the end: Generate name is the first one left.
        let (x, y) = centre(true, 0);
        let ev = p.form_mut().mouse_down(x, y, false);
        assert_eq!(ev, Event::Changed(Act::QuickChips));
        p.handle(ev, &mut m);
        assert_eq!(m.settings().quick_name_format, "playlist,tracks,date,generatename");
        // Dragging the last chip to the first place puts it first in the name.
        let (x, y) = centre(false, 3);
        p.form_mut().mouse_down(x, y, false);
        let (tx, ty) = centre(false, 0);
        assert!(p.form_mut().drag(tx, ty), "the chip follows the mouse");
        let ev = p.form_mut().mouse_up(tx, ty);
        assert_eq!(ev, Event::Changed(Act::QuickChips));
        p.handle(ev, &mut m);
        assert_eq!(m.settings().quick_name_format, "generatename,playlist,tracks,date");
        assert!(m.quick_name(false).starts_with("Air Mix_Playlist_3tracks_"), "{}", m.quick_name(false));
        assert!(shown(&p).starts_with("Air Mix_Playlist_3tracks_") && shown(&p).ends_with(".m3u"), "{}", shown(&p));
        // A click on a chip in the row takes it away.
        let (x, y) = centre(false, 1);
        p.form_mut().mouse_down(x, y, false);
        let ev = p.form_mut().mouse_up(x, y);
        p.handle(ev, &mut m);
        assert_eq!(m.settings().quick_name_format, "generatename,tracks,date");
        // The separator.
        let tabs = (0..).find(|&i| matches!(p.form().widget(i), Widget::Tabs { action: Act::QuickSep, .. })).unwrap();
        let r = p.form().rect(tabs);
        let ev = p.form_mut().mouse_down(r.x + r.w * 3 / 8, r.y + r.h / 2, false);
        assert_eq!(ev, Event::Picked(Act::QuickSep, 1));
        p.handle(ev, &mut m);
        assert_eq!(m.settings().quick_name_sep, 1);
        assert!(shown(&p).starts_with("Air Mix-3tracks-"), "{}", shown(&p));
    }
}
