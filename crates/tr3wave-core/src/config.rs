//! Persistent settings (`tr3wave.ini`, section `[tr3wave]`).
//!
//! Key names follow the original `winamp.ini` keys wherever the setting has
//! the same meaning.

use crate::eqf::Preset;
use crate::ini::Ini;
use std::io;
use std::path::{Path, PathBuf};

pub const SECTION: &str = "tr3wave";
/// The section of the Media Library folder tree: its groups and folders.
const FOLDER_TREE: &str = "FolderTree";
pub const DEFAULT_TITLE_FORMAT: &str = "[%artist% - ]$if2(%title%,$filepart(%filename%))";

pub trait IniValue: Sized {
    fn parse_ini(s: &str) -> Option<Self>;
    fn to_ini(&self) -> String;
}

impl IniValue for i32 {
    fn parse_ini(s: &str) -> Option<Self> {
        s.trim().parse().ok()
    }
    fn to_ini(&self) -> String {
        self.to_string()
    }
}

impl IniValue for u32 {
    fn parse_ini(s: &str) -> Option<Self> {
        s.trim().parse().ok()
    }
    fn to_ini(&self) -> String {
        self.to_string()
    }
}

impl IniValue for f32 {
    fn parse_ini(s: &str) -> Option<Self> {
        s.trim().parse().ok().filter(|v: &f32| v.is_finite())
    }
    fn to_ini(&self) -> String {
        self.to_string()
    }
}

impl IniValue for bool {
    fn parse_ini(s: &str) -> Option<Self> {
        match s.trim() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        }
    }
    fn to_ini(&self) -> String {
        if *self { "1" } else { "0" }.to_string()
    }
}

impl IniValue for String {
    fn parse_ini(s: &str) -> Option<Self> {
        Some(s.to_string())
    }
    fn to_ini(&self) -> String {
        self.clone()
    }
}

/// How classic skin pixels are scaled to the screen (`wsz_scaling`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scaling {
    /// Whole multiples only; a fractional size rounds down.
    Integer,
    /// Each screen pixel averages the skin pixels it covers: crisp edges,
    /// no uneven pixel steps at fractional sizes.
    Sharp,
    /// Each screen pixel copies the nearest skin pixel.
    Nearest,
}

impl IniValue for Scaling {
    fn parse_ini(s: &str) -> Option<Self> {
        match s.trim() {
            "integer" => Some(Scaling::Integer),
            "sharp" => Some(Scaling::Sharp),
            "nearest" => Some(Scaling::Nearest),
            _ => None,
        }
    }
    fn to_ini(&self) -> String {
        match self {
            Scaling::Integer => "integer",
            Scaling::Sharp => "sharp",
            Scaling::Nearest => "nearest",
        }
        .to_string()
    }
}

/// The screen edge a bar skin's main window sits at (`bar_edge`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarEdge {
    Top,
    Bottom,
}

/// Unset: the edge the skin chose.
impl IniValue for Option<BarEdge> {
    fn parse_ini(s: &str) -> Option<Self> {
        match s.trim() {
            "" => Some(None),
            "top" => Some(Some(BarEdge::Top)),
            "bottom" => Some(Some(BarEdge::Bottom)),
            _ => None,
        }
    }
    fn to_ini(&self) -> String {
        match self {
            None => "",
            Some(BarEdge::Top) => "top",
            Some(BarEdge::Bottom) => "bottom",
        }
        .to_string()
    }
}

/// The skin a new install starts with, shipped in the `skins` folder.
pub const DEFAULT_SKIN: &str = "Winamp_Classic_Amber.wsz";

/// The window sizes offered, in percent.
pub const ZOOMS: [i32; 7] = [100, 125, 150, 175, 200, 250, 300];

macro_rules! settings {
    ($( $(#[$doc:meta])* $field:ident : $ty:ty = $default:expr ),* $(,)?) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct Settings { $( $(#[$doc])* pub $field: $ty ),* }

        impl Default for Settings {
            fn default() -> Self { Self { $( $field: $default ),* } }
        }

        impl Settings {
            pub fn from_ini(ini: &Ini) -> Self {
                let mut s = Self::default();
                $(
                    if let Some(raw) = ini.get(SECTION, stringify!($field)) {
                        match <$ty as IniValue>::parse_ini(raw) {
                            Some(v) => s.$field = v,
                            None => log::warn!("config: ignoring bad value {:?} for {}", raw, stringify!($field)),
                        }
                    }
                )*
                s.sanitize();
                s
            }

            pub fn write_ini(&self, ini: &mut Ini) {
                $( ini.set(SECTION, stringify!($field), self.$field.to_ini()); )*
            }
        }
    };
}

settings! {
    // Window placement (logical pixels at 1x).
    wx: i32 = 100,
    wy: i32 = 100,
    // The media library window.
    /// The media library shows the folder tree, which reads file names,
    /// not the tags (Preferences > Media Library > Media Library Type).
    ml_foldertree: bool = false,
    /// The one-window player: the size of its client area in logical pixels,
    /// where its outer corner was on the screen (-32768: not kept yet), and
    /// whether it was maximised.
    shell_w: i32 = 1100,
    shell_h: i32 = 700,
    shell_x: i32 = -32768,
    shell_y: i32 = -32768,
    shell_max: bool = false,
    /// The widths of the folder column and the contents column in dialog
    /// pixels, as dragged; 0 leaves it to the window's width.
    shell_tree_w: i32 = 0,
    /// The typeface of the whole window (a family name the system has).
    font_family: String = "JetBrains Mono".to_string(),
    /// The colours of the window and its dialogs: the name of one of the themes.
    theme: String = "tr3wave".to_string(),
    /// The size of the text, in dialog pixels: the menu bar, the toolbar and
    /// the menus; the three columns; and the player bar.
    menu_font_px: i32 = 12,
    window_font_px: i32 = 12,
    player_font_px: i32 = 12,
    shell_contents_w: i32 = 0,
    /// The folder tree writes file names without their extension.
    ml_hide_ext: bool = true,
    /// Text: letters placed on thirds of a pixel, so that the spaces between them are even.
    font_even_spacing: bool = false,
    /// Text: ClearType-style edges, using the red, green and blue parts of each pixel of an LCD screen.
    font_cleartype: bool = false,
    /// Text: edges smoothed by antialiasing; off, every pixel of a letter is ink or none (for pixel fonts).
    font_antialias: bool = true,
    /// Text: thin strokes drawn darker, so that small letters stay distinct.
    font_stronger: bool = false,
    /// Save Quick Playlist: the parts of the file name, in order (`playlist,tracks,date`).
    quick_name_format: String = "playlist,tracks,date".to_string(),
    /// What goes between the parts: 0 `_`, 1 `-`, 2 a space, 3 nothing.
    quick_name_sep: i32 = 0,
    /// The PortableMusic folder was taken out of the left column by the user: it does not come back by itself.
    portable_music_hidden: bool = false,
    /// Look for new and changed files in the library's folders at start.
    ml_scan_at_start: bool = true,
    // Playback.
    /// 0..=255, Winamp scale.
    volume: i32 = 200,
    /// -127..=127, 0 = centre.
    balance: i32 = 0,
    shuffle: bool = false,
    repeat: bool = false,
    /// Auto-advance to the next track (Shift+R toggles "manual advance").
    pladv: bool = true,
    /// Playlist index to resume at.
    plpos: i32 = 0,
    /// The track that was playing or paused when the player was closed, and
    /// how far into it (in ms): Play starts there again, the first time.
    resume_loc: String = String::new(),
    resume_ms: u32 = 0,
    /// The output device, by the name the sound system gives it.
    output_device: String = "default".to_string(),
    buffer_ms: u32 = 150,
    fade_ms: u32 = 1000,
    /// How long one track fades into the next, 0 = gapless.
    crossfade_ms: u32 = 0,
    /// Enter and a double click in the library add to the playlist, without playing, instead of
    /// replacing it and playing.
    enqueue_default: bool = false,
    // Window behaviour.
    snap: bool = true,
    aot: bool = false,
    /// Windows drawn at `zoom` instead of 1x ("Double Size", Ctrl+D).
    dsize: bool = false,
    /// The size "Double Size" switches to, in percent (125..=300).
    zoom: i32 = 200,
    wsz_scaling: Scaling = Scaling::Sharp,
    /// On a Wayland desktop, be a Wayland program even where X11 programs
    /// run too (Xwayland). Where they do not, and on COSMIC, tr3wave
    /// always is one.
    wayland: bool = false,
    dim_inactive: bool = true,
    /// The picture buttons of the playlist and the library (ADD, REM, SEL,
    /// MISC, LIST) work in one go: press and hold, drag to an item, let go
    /// to choose it. Off, a click leaves the menu open to click an item.
    pl_single_click: bool = false,
    // Main window.
    timeleftmode: bool = false,
    // Equalizer.
    use_eq: bool = false,
    autoload_eq: bool = false,
    /// The name of the preset last loaded, shown on the toolbar; empty when none has been.
    eq_preset: String = String::new(),
    eq_limiter: bool = true,
    /// 0 = Winamp bands (60Hz..16kHz), 1 = ISO bands (31Hz..16kHz).
    eq_frequencies: i32 = 0,
    /// Ten comma separated band values, 0..=63 where 0 = +12 dB.
    eq_data: String = "31,31,31,31,31,31,31,31,31,31".to_string(),
    /// Preamp, 0..=63 where 0 = +12 dB.
    preamp: i32 = 31,
    /// The user's "Default" equalizer preset (Presets > Load/Save > Default).
    eq_default_data: String = "31,31,31,31,31,31,31,31,31,31".to_string(),
    eq_default_preamp: i32 = 31,
    // Playlist.
    pe_fontsize: i32 = 10,
    /// The space between the lines of text of the playlist and the library
    /// (Preferences > Interface). 0 is the closest the lines can be, with a
    /// pixel between the capital letters; 5 is how the rows have always been.
    row_gap: i32 = 5,
    /// How many played tracks the History window keeps (Preferences > Interface).
    history_limit: i32 = 800,
    /// Where the Load and Save playlist dialogs start (Preferences > Media Library); empty: where the last file was.
    playlist_dir: String = String::new(),
    /// Copy playlist to device: the folder last used, and how the files are named: 0 keep the names, 1 playlist
    /// order (`001_` in front), 2 random order (shuffled, then `001_` in front).
    copy_dir: String = String::new(),
    copy_naming: i32 = 0,
    shownumsinpl: bool = true,
    zeropadplnum: bool = false,
    titlefmt: String = DEFAULT_TITLE_FORMAT.to_string(),
    // Skins.
    // ReplayGain.
    replaygain: bool = false,
    /// 0 = track, 1 = album.
    replaygain_mode: i32 = 0,
    replaygain_preamp: f32 = 0.0,
    replaygain_non_rg_gain: f32 = -6.0,
    /// The scan window stays open until OK when the scan ends.
    rg_scan_keep_open: bool = true,
    // Desktop.
    /// An icon in the system tray (StatusNotifierItem on Linux).
    tray_icon: bool = true,
    /// Minimizing hides the windows; the tray icon brings them back.
    minimize_to_tray: bool = false,
    /// The close button of the window hides it in the system tray instead of quitting; File > Exit or Exit in
    /// the tray's menu quits.
    close_to_tray: bool = false,
    /// The visualizer on the player bar: a glow along its top edge, one along its bottom edge, rings that
    /// spread from the play button, and the colour of the heart, the play button and the time bar pulsing
    /// to the music.
    vis_glow: bool = false,
    vis_bottom: bool = false,
    vis_rings: bool = false,
    vis_flow: bool = false,
    /// How big the visualizer is, in percent (100 is the usual).
    vis_strength: i32 = 100,
    /// How much the bass counts in it, in percent: 0 not at all, 200 twice as much.
    vis_bass: i32 = 100,
    /// How slowly it falls back after a loud moment, in percent.
    vis_smooth: i32 = 50,
    /// A desktop notification when the track changes.
    notify_tracks: bool = false,
    /// Ctrl+Alt+Insert/Home/End/PgUp/PgDn and arrows from any program.
    global_hotkeys: bool = false,
    // Network.
    proxy: String = String::new(),
    // MIDI.
    /// The SoundFont that plays MIDI files, empty for the system's.
    soundfont: String = String::new(),
}

impl Settings {
    /// The size of the playlist's and the library's text.
    pub fn list_font_px(&self) -> i32 {
        self.pe_fontsize
    }

    /// The height of a row of the playlist and the library when the lines
    /// are as close as they can be: the capital letters and a pixel.
    pub fn list_row_least(&self) -> i32 {
        (self.list_font_px() * 2 / 3 + 2).max(5)
    }

    /// The height of a row of the playlist and the library: the least, and the gap.
    pub fn list_row_h(&self) -> i32 {
        self.list_row_least() + self.row_gap.clamp(0, 30)
    }

    /// Brings every value into its allowed range.
    pub fn sanitize(&mut self) {
        self.volume = self.volume.clamp(0, 255);
        self.copy_naming = self.copy_naming.clamp(0, 2);
        self.balance = self.balance.clamp(-127, 127);
        self.preamp = self.preamp.clamp(0, 63);
        self.shell_w = self.shell_w.clamp(760, 16_000);
        self.shell_h = self.shell_h.clamp(480, 16_000);
        self.shell_tree_w = self.shell_tree_w.clamp(0, 4000);
        self.menu_font_px = self.menu_font_px.clamp(9, 22);
        self.window_font_px = self.window_font_px.clamp(9, 22);
        self.quick_name_sep = self.quick_name_sep.clamp(0, 3);
        self.vis_strength = self.vis_strength.clamp(10, 300);
        self.vis_bass = self.vis_bass.clamp(0, 200);
        self.vis_smooth = self.vis_smooth.clamp(0, 95);
        self.player_font_px = self.player_font_px.clamp(9, 22);
        self.shell_contents_w = self.shell_contents_w.clamp(0, 4000);
        self.pe_fontsize = self.pe_fontsize.clamp(6, 40);
        self.row_gap = self.row_gap.clamp(0, 30);
        self.history_limit = self.history_limit.clamp(10, 100_000);
        self.zoom = self.zoom.clamp(125, 300);
        self.buffer_ms = self.buffer_ms.clamp(40, 2000);
        self.crossfade_ms = self.crossfade_ms.min(10_000);
        if self.output_device.trim().is_empty() {
            self.output_device = "default".to_string();
        }
    }

    /// The ten EQ bands as 0..=63 values (missing entries are flat).
    pub fn eq_bands(&self) -> [u8; 10] {
        parse_bands(&self.eq_data)
    }

    pub fn set_eq_bands(&mut self, bands: &[u8; 10]) {
        self.eq_data = format_bands(bands);
    }

    /// The user's "Default" equalizer preset; flat until one is saved.
    pub fn eq_default(&self) -> Preset {
        Preset { name: "Default".into(), bands: parse_bands(&self.eq_default_data), preamp: self.eq_default_preamp.clamp(0, 63) as u8 }
    }

    pub fn set_eq_default(&mut self, p: &Preset) {
        self.eq_default_data = format_bands(&p.bands);
        self.eq_default_preamp = p.preamp as i32;
    }
}

/// Ten comma-separated band values (0..=63); missing or bad ones are flat.
fn parse_bands(s: &str) -> [u8; 10] {
    let mut bands = [31u8; 10];
    for (slot, part) in bands.iter_mut().zip(s.split(',')) {
        if let Ok(v) = part.trim().parse::<u8>() {
            *slot = v.min(63);
        }
    }
    bands
}

fn format_bands(bands: &[u8; 10]) -> String {
    bands.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
}

/// Where tr3wave keeps its files.
#[derive(Clone, Debug)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    /// Read-only folders that packages install skins and plug-ins into,
    /// after `data_dir` in precedence; none on Windows or in portable mode.
    pub share_dirs: Vec<PathBuf>,
}

impl Paths {
    /// Resolves the system's directories; a `tr3wave.ini` next to the executable selects
    /// portable mode, and `override_dir` (from `/INIDIR=`) wins over both.
    pub fn resolve(override_dir: Option<PathBuf>) -> Self {
        if let Some(dir) = override_dir {
            return Self { config_dir: dir.clone(), data_dir: dir, share_dirs: Vec::new() };
        }
        // Portable: everything is kept beside the program, so the folder can be moved (to a memory
        // stick, say) with its settings. Where that folder cannot be written to (a program folder
        // of the system), the system's own folder is used as before.
        if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
            let kept_here = exe_dir.join("tr3wave.ini").is_file();
            if kept_here || writable(&exe_dir) {
                let paths = Self { config_dir: exe_dir.clone(), data_dir: exe_dir.clone(), share_dirs: Vec::new() };
                if !kept_here {
                    // The first run beside the program: what was kept in the system's folder comes along.
                    copy_own_files(&Self::system().config_dir, &exe_dir);
                }
                return paths;
            }
        }
        let mut paths = Self::system();
        if let Ok(exe) = std::env::current_exe() {
            paths.add_program_dirs(&exe);
        }
        paths
    }

    /// Also reads what sits beside the program: its `skins` folder, where
    /// anyone can drop skins, and, for a build run from a checkout's
    /// `target`, the checkout's own.
    fn add_program_dirs(&mut self, exe: &Path) {
        let Some(dir) = exe.parent() else { return };
        let checkout = dir.parent().filter(|t| t.file_name().is_some_and(|n| n == "target")).and_then(Path::parent);
        for d in std::iter::once(dir).chain(checkout) {
            if d != self.data_dir && !self.share_dirs.iter().any(|s| s == d) {
                self.share_dirs.push(d.to_path_buf());
            }
        }
    }

    /// Everything in `%APPDATA%\tr3wave`, as Winamp keeps it.
    #[cfg(windows)]
    fn system() -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData").join("Roaming")).join("tr3wave");
        Self { config_dir: dir.clone(), data_dir: dir, share_dirs: Vec::new() }
    }

    /// `~/Library/Application Support/tr3wave`, and the app bundle's
    /// resources for what comes with it.
    #[cfg(target_os = "macos")]
    fn system() -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
        macos_paths(&home, std::env::current_exe().ok().as_deref())
    }

    /// The XDG directories.
    #[cfg(all(not(windows), not(target_os = "macos")))]
    fn system() -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let xdg = |var: &str, fallback: &str| {
            std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(fallback))
        };
        Self {
            config_dir: xdg("XDG_CONFIG_HOME", ".config").join("tr3wave"),
            data_dir: xdg("XDG_DATA_HOME", ".local/share").join("tr3wave"),
            share_dirs: share_dirs(std::env::var_os("XDG_DATA_DIRS")),
        }
    }

    pub fn ini_file(&self) -> PathBuf {
        self.config_dir.join("tr3wave.ini")
    }
    pub fn playlist_file(&self) -> PathBuf {
        self.config_dir.join("tr3wave.m3u8")
    }
    pub fn bookmarks_file(&self) -> PathBuf {
        self.config_dir.join("bookmarks.m3u8")
    }
    pub fn history_file(&self) -> PathBuf {
        self.config_dir.join("history.txt")
    }
    pub fn replaygain_file(&self) -> PathBuf {
        self.config_dir.join("replaygain.txt")
    }
    /// The folders of the folder tree library, one to a line.
    pub fn foldertree_file(&self) -> PathBuf {
        self.config_dir.join("foldertree.txt")
    }
    pub fn library_file(&self) -> PathBuf {
        self.config_dir.join("library.txt")
    }
    pub fn eq_library(&self) -> PathBuf {
        self.config_dir.join("tr3wave.q1")
    }
    pub fn eq_auto_library(&self) -> PathBuf {
        self.config_dir.join("tr3wave_auto.q1")
    }
    /// The user's skins folder, where skins are installed to.
    pub fn skins_dir(&self) -> PathBuf {
        self.data_dir.join("skins")
    }
    /// The user's fonts folder.
    pub fn fonts_dir(&self) -> PathBuf {
        self.data_dir.join("fonts")
    }
    /// Every folder fonts are read from, the user's first, as for skins:
    /// also the `fonts` folder beside the program.
    pub fn fonts_dirs(&self) -> Vec<PathBuf> {
        self.with_shared("fonts")
    }
    /// The user's plug-ins folder.
    pub fn plugins_dir(&self) -> PathBuf {
        self.data_dir.join("plugins")
    }
    /// Every folder skins are read from, the user's first: of two with the
    /// same name, the first one wins.
    pub fn skins_dirs(&self) -> Vec<PathBuf> {
        self.with_shared("skins")
    }
    /// Every folder plug-ins are read from, the user's first, as for skins.
    pub fn plugins_dirs(&self) -> Vec<PathBuf> {
        self.with_shared("plugins")
    }
    fn with_shared(&self, sub: &str) -> Vec<PathBuf> {
        std::iter::once(&self.data_dir).chain(&self.share_dirs).map(|d| d.join(sub)).collect()
    }
}

/// The folders on macOS for the home folder `home` and the program `exe`:
/// settings and data in one folder, as on Windows; what a `tr3wave.app`
/// carries in its `Resources`, but only for a program inside a bundle.
#[cfg(any(target_os = "macos", test))]
fn macos_paths(home: &Path, exe: Option<&Path>) -> Paths {
    let dir = home.join("Library").join("Application Support").join("tr3wave");
    let named = |p: &Path, n: &str| p.file_name().is_some_and(|f| f == n);
    let contents = exe.and_then(Path::parent).filter(|d| named(d, "MacOS")).and_then(Path::parent).filter(|d| named(d, "Contents"));
    let share_dirs = contents.map(|c| c.join("Resources").join("tr3wave")).into_iter().collect();
    Paths { config_dir: dir.clone(), data_dir: dir, share_dirs }
}

/// `tr3wave` in each of `$XDG_DATA_DIRS`, where packages put what they
/// install. As the XDG spec says, relative entries are ignored, and unset
/// or empty means `/usr/local/share:/usr/share`.
#[cfg(all(not(windows), any(not(target_os = "macos"), test)))]
fn share_dirs(var: Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let var = var.filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in std::env::split_paths(&var).filter(|p| p.is_absolute()) {
        let dir = PathBuf::from_iter(dir.components()).join("tr3wave");
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Settings plus the parsed file they came from, so unknown keys survive a save.
pub struct Config {
    pub settings: Settings,
    ini: Ini,
    path: PathBuf,
}

impl Config {
    pub fn load(path: PathBuf) -> Self {
        let mut ini = match std::fs::read(&path) {
            Ok(bytes) => Ini::parse_bytes(&portable_bytes(&bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ini::new(),
            Err(e) => {
                log::warn!("config: cannot read {}: {e}", path.display());
                Ini::new()
            }
        };
        move_youtube_settings(&mut ini);
        Self { settings: Settings::from_ini(&ini), ini, path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What the ini file says about a keyboard shortcut (`[Hotkeys]`): its
    /// keys joined with `;`, empty for no keys; none when it is as it came.
    pub fn hotkey(&self, id: &str) -> Option<&str> {
        self.ini.get("Hotkeys", id)
    }

    pub fn set_hotkey(&mut self, id: &str, keys: &str) {
        self.ini.set("Hotkeys", id, keys);
    }

    /// The shortcut is as it came again: the ini file says nothing of it.
    pub fn clear_hotkey(&mut self, id: &str) {
        self.ini.remove("Hotkeys", id);
    }

    /// A thing the player remembers to come back to (`[State]`): where the
    /// Media Library was, and the like.
    pub fn state(&self, key: &str) -> Option<&str> {
        self.ini.get("State", key)
    }

    /// Remembers `value` under `key`; an empty value forgets the key.
    pub fn set_state(&mut self, key: &str, value: &str) {
        if value.is_empty() {
            self.ini.remove("State", key);
        } else {
            self.ini.set("State", key, value);
        }
    }

    /// The folder tree of the Media Library as lines (`[FolderTree]`, keys
    /// `item1`, `item2`, ...), in order; none when it was never saved.
    pub fn folder_tree(&self) -> Option<Vec<String>> {
        if !self.ini.has_section(FOLDER_TREE) {
            return None;
        }
        Some((1..).map_while(|n| self.ini.get(FOLDER_TREE, &format!("item{n}"))).map(String::from).collect())
    }

    /// Replaces the folder tree kept in the ini file.
    pub fn set_folder_tree(&mut self, lines: &[String]) {
        let mut n = 1;
        while self.ini.remove(FOLDER_TREE, &format!("item{n}")).is_some() {
            n += 1;
        }
        // An empty tree still has its section: it was saved, not never saved.
        self.ini.set(FOLDER_TREE, "items", lines.len().to_string());
        for (i, line) in lines.iter().enumerate() {
            self.ini.set(FOLDER_TREE, &format!("item{}", i + 1), line.clone());
        }
    }

    /// A copy of the plug-ins' settings and grants, for a loading thread.
    pub fn plugins(&self) -> PluginConfig {
        PluginConfig(self.ini.clone())
    }

    pub fn set_plugin_value(&mut self, id: &str, key: &str, value: &str) {
        self.ini.set(&format!("plugin.{id}"), key, value);
    }

    /// Stores how far the user narrowed what plug-in `id` may do.
    pub fn set_plugin_limit(&mut self, id: &str, key: &str, value: &str) {
        self.ini.set(&format!("limits.{id}"), key, value);
    }

    pub fn set_plugin_grant(&mut self, id: &str, grant: &str) {
        self.ini.set("plugins", id, grant);
    }

    /// Writes atomically (temp file + rename).
    pub fn save(&mut self) -> io::Result<()> {
        self.settings.write_ini(&mut self.ini);
        write_atomic(&self.path, self.ini.to_string_pretty().as_bytes())
    }
}

/// YouTube left the core for the `youtube` plug-in: its old settings
/// (key, default, plug-in key) become the plug-in's, unless they were
/// left at their default or the plug-in has its own already.
const MOVED_TO_YOUTUBE: [(&str, &str, &str); 3] =
    [("ytdlp_path", "yt-dlp", "yt-dlp"), ("ffmpeg_path", "ffmpeg", "ffmpeg"), ("ytdlp_format", "bestaudio[ext=m4a]/bestaudio", "format")];

fn move_youtube_settings(ini: &mut Ini) {
    for (old, default, new) in MOVED_TO_YOUTUBE {
        let Some(value) = ini.remove(SECTION, old) else { continue };
        if value != default && ini.get("plugin.youtube", new).is_none() {
            ini.set("plugin.youtube", new, value);
        }
    }
}

/// Plug-in settings (`[plugin.<id>]`) and the permissions the user allowed
/// each plug-in (`[plugins]`).
#[derive(Clone, Debug, Default)]
pub struct PluginConfig(Ini);

impl PluginConfig {
    /// The user's value for setting `key` of plug-in `id`.
    pub fn value(&self, id: &str, key: &str) -> Option<&str> {
        self.0.get(&format!("plugin.{id}"), key)
    }

    /// How far the user narrowed what plug-in `id` may do. Apart from its
    /// settings, so that no manifest can write or read these.
    pub fn limit(&self, id: &str, key: &str) -> Option<&str> {
        self.0.get(&format!("limits.{id}"), key)
    }

    /// The permissions allowed to plug-in `id`, as the plug-in host writes
    /// them; empty when it is off.
    pub fn grant(&self, id: &str) -> &str {
        self.0.get("plugins", id).unwrap_or("")
    }
}

/// Whether files can be made in `dir`.
fn writable(dir: &Path) -> bool {
    let probe = dir.join(".tr3wave-write-test");
    let ok = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(&probe).is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Copies the settings and lists the player keeps from `from` to `to`, once, when the player
/// starts beside its own folder for the first time. Nothing is taken out of `from`.
fn copy_own_files(from: &Path, to: &Path) {
    let Ok(entries) = std::fs::read_dir(from) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let wanted = path.is_file() && name.to_str().is_some_and(|n| crate::portable::packs(&path) || n.ends_with(".q1"));
        if wanted && !to.join(&name).exists() {
            let _ = std::fs::copy(&path, to.join(&name));
        }
    }
}

/// The bytes of one of the player's own files with the drive of the program put back (see [`crate::portable`]).
fn portable_bytes(bytes: &[u8]) -> Vec<u8> {
    match std::str::from_utf8(bytes) {
        Ok(text) => crate::portable::unpack(text).into_owned().into_bytes(),
        Err(_) => bytes.to_vec(),
    }
}

pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp~");
    // The player's own files keep the drive of the program as `%DRIVE%`, so the folder can be moved.
    match std::str::from_utf8(data) {
        Ok(text) if crate::portable::packs(path) => std::fs::write(&tmp, crate::portable::pack(path, text).as_bytes())?,
        _ => std::fs::write(&tmp, data)?,
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_keeps_settings_in_application_support() {
        let home = Path::new("/Users/u");
        let p = macos_paths(home, Some(Path::new("/Users/u/bin/tr3wave")));
        let support = PathBuf::from("/Users/u/Library/Application Support/tr3wave");
        assert_eq!((p.config_dir.clone(), p.data_dir.clone()), (support.clone(), support));
        assert!(p.share_dirs.is_empty());
    }

    #[test]
    fn the_skins_folder_beside_the_program_is_read() {
        let mut p = Paths { config_dir: "/c".into(), data_dir: "/d".into(), share_dirs: vec!["/usr/share/tr3wave".into()] };
        p.add_program_dirs(Path::new("/opt/tr3wave/tr3wave"));
        assert_eq!(p.skins_dirs().last(), Some(&PathBuf::from("/opt/tr3wave/skins")));
        let mut q = Paths { config_dir: "/c".into(), data_dir: "/d".into(), share_dirs: vec![] };
        q.add_program_dirs(Path::new("/src/tr3wave/target/debug/tr3wave"));
        assert_eq!(q.skins_dirs(), [PathBuf::from("/d/skins"), "/src/tr3wave/target/debug/skins".into(), "/src/tr3wave/skins".into()]);
        let mut portable = Paths { config_dir: "/p".into(), data_dir: "/p".into(), share_dirs: vec![] };
        portable.add_program_dirs(Path::new("/p/tr3wave"));
        assert_eq!(portable.skins_dirs(), [PathBuf::from("/p/skins")], "no folder twice");
    }

    #[test]
    fn an_app_bundle_shares_its_resources() {
        let p = macos_paths(Path::new("/Users/u"), Some(Path::new("/Applications/tr3wave.app/Contents/MacOS/tr3wave")));
        assert_eq!(p.share_dirs, [PathBuf::from("/Applications/tr3wave.app/Contents/Resources/tr3wave")]);
    }

    #[test]
    fn defaults_and_round_trip() {
        let mut s = Settings { volume: 123, titlefmt: "%title%".into(), zoom: 150, wsz_scaling: Scaling::Nearest, ..Default::default() };
        s.set_eq_bands(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 63]);
        let mut ini = Ini::new();
        s.write_ini(&mut ini);
        let back = Settings::from_ini(&Ini::parse(&ini.to_string_pretty()));
        assert_eq!(back, s);
        assert_eq!(back.eq_bands()[9], 63);
    }

    #[test]
    fn eq_default_preset_is_flat_until_saved() {
        let mut s = Settings::default();
        let flat = s.eq_default();
        assert_eq!((flat.name.as_str(), flat.bands, flat.preamp), ("Default", [31; 10], 31));
        let mine = Preset { name: "x".into(), bands: [0, 1, 2, 3, 4, 5, 6, 7, 8, 63], preamp: 20 };
        s.set_eq_default(&mine);
        let mut ini = Ini::new();
        s.write_ini(&mut ini);
        let back = Settings::from_ini(&Ini::parse(&ini.to_string_pretty())).eq_default();
        assert_eq!((back.bands, back.preamp), (mine.bands, mine.preamp));
    }

    #[test]
    fn bad_values_fall_back() {
        let ini = Ini::parse("[tr3wave]\nvolume=999\nbalance=abc\nshuffle=1\n");
        let s = Settings::from_ini(&ini);
        assert_eq!(s.volume, 255);
        assert_eq!(s.balance, 0);
        assert!(s.shuffle);
    }

    #[cfg(not(windows))]
    #[test]
    fn packages_install_into_the_xdg_data_dirs() {
        let dirs = |v: Option<&str>| share_dirs(v.map(Into::into));
        let usr = [PathBuf::from("/usr/local/share/tr3wave"), PathBuf::from("/usr/share/tr3wave")];
        assert_eq!(dirs(None), usr);
        assert_eq!(dirs(Some("")), usr);
        assert_eq!(
            dirs(Some("/opt/x:relative:/usr/share/:/usr/share")),
            [PathBuf::from("/opt/x/tr3wave"), PathBuf::from("/usr/share/tr3wave")]
        );
        let p = Paths { config_dir: "/c".into(), data_dir: "/d".into(), share_dirs: vec!["/usr/share/tr3wave".into()] };
        assert_eq!(p.skins_dirs(), [PathBuf::from("/d/skins"), PathBuf::from("/usr/share/tr3wave/skins")]);
        assert_eq!(p.plugins_dirs(), [PathBuf::from("/d/plugins"), PathBuf::from("/usr/share/tr3wave/plugins")]);
    }

    #[test]
    fn a_portable_or_ini_dir_setup_ignores_the_system_folders() {
        let p = Paths::resolve(Some("/x".into()));
        assert_eq!(p.skins_dirs(), [PathBuf::from("/x/skins")]);
    }

    #[test]
    fn the_first_run_beside_the_program_takes_the_players_files_along_and_leaves_the_rest() {
        let base = std::env::temp_dir().join(format!("tr3wave-portable-{}", std::process::id()));
        let (from, to) = (base.join("system"), base.join("beside"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(from.join("skins")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        for f in ["tr3wave.ini", "tr3wave.m3u8", "history.txt", "tr3wave.q1", "notes.txt"] {
            std::fs::write(from.join(f), f).unwrap();
        }
        std::fs::write(to.join("history.txt"), "newer").unwrap();
        assert!(writable(&to) && !to.join(".tr3wave-write-test").exists(), "the probe leaves nothing");
        copy_own_files(&from, &to);
        assert_eq!(std::fs::read_to_string(to.join("tr3wave.ini")).unwrap(), "tr3wave.ini");
        assert!(to.join("tr3wave.m3u8").is_file() && to.join("tr3wave.q1").is_file());
        assert!(!to.join("notes.txt").exists() && !to.join("skins").exists(), "only the player's own files");
        assert_eq!(std::fs::read_to_string(to.join("history.txt")).unwrap(), "newer", "nothing is overwritten");
        assert!(from.join("tr3wave.ini").is_file(), "the system's copy stays");
        assert!(!writable(&base.join("no").join("such")), "a folder that is not there cannot be written to");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn save_preserves_unknown_keys() {
        let dir = std::env::temp_dir().join(format!("tr3wave-cfg-{}", std::process::id()));
        let path = dir.join("tr3wave.ini");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "[tr3wave]\nfuture_key=7\n[Other]\nx=1\n").unwrap();
        let mut cfg = Config::load(path.clone());
        cfg.settings.repeat = true;
        cfg.save().unwrap();
        let ini = Ini::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(ini.get("tr3wave", "future_key"), Some("7"));
        assert_eq!(ini.get("Other", "x"), Some("1"));
        assert_eq!(ini.get("tr3wave", "repeat"), Some("1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn plugin_settings_and_grants_survive_a_save() {
        let dir = std::env::temp_dir().join(format!("tr3wave-cfg-pl-{}", std::process::id()));
        let path = dir.join("tr3wave.ini");
        let mut cfg = Config::load(path.clone());
        assert_eq!((cfg.plugins().grant("youtube"), cfg.plugins().value("youtube", "format")), ("", None));
        cfg.set_plugin_grant("youtube", "exec=yt-dlp;net=");
        cfg.set_plugin_value("youtube", "format", "bestaudio");
        cfg.save().unwrap();
        let plugins = Config::load(path).plugins();
        assert_eq!(plugins.grant("youtube"), "exec=yt-dlp;net=");
        assert_eq!(plugins.value("youtube", "format"), Some("bestaudio"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_youtube_settings_move_to_the_plugin() {
        let dir = std::env::temp_dir().join(format!("tr3wave-cfg-yt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tr3wave.ini");
        let old = "[tr3wave]\nytdlp_path=/opt/yt-dlp\nffmpeg_path=ffmpeg\nytdlp_format=best\n[plugin.youtube]\nformat=worst\n";
        std::fs::write(&path, old).unwrap();
        let mut cfg = Config::load(path.clone());
        let plugins = cfg.plugins();
        // A changed value moves; a default one is left to the plug-in's own
        // default; a value already set for the plug-in wins.
        assert_eq!(plugins.value("youtube", "yt-dlp"), Some("/opt/yt-dlp"));
        assert_eq!(plugins.value("youtube", "ffmpeg"), None);
        assert_eq!(plugins.value("youtube", "format"), Some("worst"));
        cfg.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("ytdlp") && !text.contains("ffmpeg_path"), "{text}");
        let again = Config::load(path).plugins();
        assert_eq!((again.value("youtube", "yt-dlp"), again.value("youtube", "format")), (Some("/opt/yt-dlp"), Some("worst")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
