<p align="center">
  <img src="assets/logo/png/tr3wave-256.png" alt="The tr3wave logo: a vinyl record in coral and pink with an orange label" width="128">
</p>

<h1 align="center">tr3wave</h1>

<p align="center">
A music player for Windows, written in Rust.<br>
One window with your folders, the files in them and the playlist, and a player bar at the foot.
</p>

<p align="center">
  <img src="assets/screenshot/tr3wave.png" alt="The tr3wave window in its own theme: the folders on the left, the albums and songs of the picked folder in the middle, the playlist on the right and the player bar below" width="860">
</p>

Free and open source, made in 2026 by Thermoptic Software. Home page: <https://thermoptic.github.io/tr3wave/>.

tr3wave has its own look and no title bar of the system: the window and its dialogs are drawn
by the program itself, with round corners. Folders are read from the disk as they are (no tags
are read and no library has to be scanned), so a folder you add is there at once.

## Download

Each release is a portable Windows zip on the
[Releases](https://github.com/Thermoptic/tr3wave/releases) page: unpack it anywhere (a memory
stick works) and start `tr3wave.exe`. Nothing is installed.

## The window

| Part | What it does |
| --- | --- |
| **Folders** (left) | The folders you added with **+**, in groups if you like, each able to open out to the folders inside it. |
| **Files** (middle) | The folders and music files inside the picked folder, by name or by date. |
| **Playlist** (right) | What plays: Name, Time and Modified, ordered by a click on a heading. |
| **Player bar** (foot) | Heart, shuffle, previous, play/pause, next, repeat, a seek bar and the volume. |
| **Menus and toolbar** (top) | File, Edit, View, Playback, Tools, Help; Play, Add to playlist and Clear; back, forward and up with the path of the folder; the equalizer; light and dark; full screen. |

The borders between the columns can be dragged, and a double click puts them back.

## Folders

- **Add a folder** with **+**, or **drag a folder in** from the file manager and drop it on the
  left column: it is kept for good. A right click removes it.
- **Groups** (Tools > Folders and groups) keep related folders together; the window of the
  same name has the same look as Preferences.
- **Open out** a folder in the left column with its arrow, level after level. What is open is
  kept between runs.
- **Bookmarks, History and My Playlists** can be shown as folders of their own (switched on in
  Folders & Groups). The heart in the player bar adds the playing track to the Bookmarks.
- **PortableMusic**: music in the `PortableMusic` folder beside `tr3wave.exe` shows up as a folder
  at the foot of the list by itself (see [Portable](#portable)).
- **Filter** the folder on screen with Ctrl+F: only the files and folders with your words stay.
- **Back, forward and up** are buttons in the toolbar, beside the path of the folder, and
  Alt+Left, Alt+Right and Alt+Up (or a mouse's side buttons) do the same.
- **Show in the file manager** and **Copy as files** are in the right-click menu of a file
  or folder.

## Playing and the playlist

- **Double-click** a track to play it, **Enter** plays what is picked and **Shift+Enter** adds
  it to the playlist.
- **Drag in from anywhere**: files and folders dropped from another window go to the playlist,
  at the row under the pointer. A folder becomes all the tracks in it, because the playlist
  holds tracks only.
- **Drag to reorder.** Press a track and drag it (or several picked ones, together) to
  another place; a line shows where it will land and the list scrolls at its edges. Pick
  several with Shift or Ctrl and a click, as in the file manager, or by dragging over the rows.
- **Undo a clear**: if the playlist is emptied by mistake (Clear, or every row deleted), right-click
  the empty playlist and choose **Undo Clear the playlist** to get every track back.
- **Order the list** by a click on Name, Time or Modified; a second click turns the order round.
  Rows are numbered 01, 02 ... and Modified shows the date only.
- **Tab** moves the keys between the files and the playlist. Only the column that has the keys
  shows its selected rows: the mark drains out of one column and fills the other in a split
  second, and Tab brings back the row marked last there (or the top one).
- **Save** the playlist, or **Save Quick Playlist** in one click to your Default Playlist
  Location (see [File names of quick playlists](#file-names-of-quick-playlists)).
  **Copy playlist to clipboard** puts every file on the clipboard to paste into a folder.

## File names of quick playlists

*Preferences > Media Library > Playlist filename format* decides what **Save Quick Playlist**
calls its file. The name is built from parts, shown as chips:

| Part | Gives, for example |
| --- | --- |
| **Generate name** | a few words made up from the tracks: `Air Mix`, `Air and Justice`, `Justice Cross`, `90s Electronic Mix` |
| **The word Playlist** | `Playlist` |
| **Date** | `03-12-2026` |
| **Time** | `14-32` |
| **Number of tracks** | `11tracks` |
| **Total length** | `1h00m` |

Click a chip in the row to take it away, click one under it to add it, and **drag** the chips to
put them in the order they are written. Pick what goes between them (`_`, `-`, a space or nothing),
and **Preview of filename** shows the name the next file will get. To begin with it is
`Playlist_<tracks>tracks_<date>.m3u`.

*Generate name* looks at the tags of the tracks (and at the titles when the tags are not read
yet) for what most of them share: an album, the artist that comes back most, two or three
artists, a genre and decade, or the folder they are in (never a folder that says nothing, like
Music or Downloads); if there is nothing, `Mixed Tracks`.

## Jump: search a column

Press **J** and a search bar appears at the foot of the column you are in (folders, files or
playlist). Type, and the column shows only the rows that have every word you typed. The player
goes on working as usual while the bar is open: the arrow keys move the pick, **Enter** plays a
track or opens a folder, and **Shift+Enter** adds a track or a folder to the playlist. The
**Jump** button goes to the pick and plays it, the bar goes away and the whole list comes back
with the track marked. **Esc** closes the bar and leaves things as they were.

## Copy playlist to device

*Tools > Copy playlist to device* copies every file of the playlist to a folder, for a phone,
a memory stick or an MP3 player. Pick the folder with **Browse** (or type its path), then how
the files are named:

- **Keep filenames**: copied as they are; a second file of the same name gets ` (2)`.
- **Playlist order**: `001_`, `002_` … in front of the names, so a player that sorts by name
  plays them in the order of the playlist.
- **Random order**: the files are shuffled first and then numbered, for a player that should
  not play them in a row (a shuffle iPod, say).

A preview shows five examples of the new names. The copying runs in the background with a count
in the window and can be stopped. A file that
cannot be copied is counted and the rest go on, and a file is never copied onto itself.

## The player bar

A heart bookmarks the playing track. The **mouse wheel goes by where the pointer is**: over the
bar it sets the volume, over a column it scrolls that column. The **equalizer** is in the
toolbar, with a switch, automatic loading of presets, and a list of every preset. The
**moon/sun** button picks a dark or a light theme, and the **full screen** button is the same as
F11 (Esc leaves it).

## Look and settings

- **20 themes**, fourteen light and six dark: tr3wave (the default; gradient accent) first, then the light ones: Ember, Ocean, Forest, Violet, Rose, Amber, Peach, Tangerine, Bondi Blue, Clean, Graphite, Grey and Latte, then the dark ones: Midnight, Charcoal, Terminal, Nord, Dracula and Frappe (Latte, Dracula and Frappe in Base16 colours). They change the window and its dialogs at once.
- **Fonts**: pick the typeface of the whole window from the ones the system has. JetBrains
  Mono comes with the program and is the default, and the text size of the menus, the columns
  and the player bar is set separately. Three switches under Preferences > Font, off to begin
  with, make small text clearer: *even letter spacing* (letters on thirds of a pixel, so none run
  together), *ClearType-style text* (sharper edges on an LCD screen) and *stronger text* (thin
  strokes drawn darker).
- **Visualizer** (Preferences > Look): the player bar shows the music as light. A *Top glow*, a *Bottom
  glow*, *Rings from the play button* (one for every beat) and *Pulsing colour* (the colour of the heart, the
  play button and the time bar pulses to the music) can be switched on together; sliders for *Strength*, *Bass punch* and *Smoothing* and the presets **Subtle**,
  **Balanced**, **Strong** and **See the bass** decide how much there is to see.
- **Preferences** has sections in groups (Look, Sound, System): every setting is a row with
  its name, a line saying what it does and its control, with switches, sliders and a gallery of
  themes.
- **Tray**: *Icon in the system tray*, *Minimize to the tray* and *Close to the tray* (Preferences >
  Desktop) keep the player by the clock. With the last one the close button hides the window; quit
  with File > Exit or Exit in the tray icon's menu.
- **Dialogs** (Preferences, Folders & Groups, Copy playlist to device, File info, History) are
  separate windows with round corners; a press on bare background moves them.

## Keyboard

| Key | Does |
| --- | --- |
| Enter / Shift+Enter | Play what is picked / add it to the playlist |
| Z, X, C, V, B | Previous, play, pause, stop, next |
| Left, Right | Seek 5 seconds |
| R, S | Repeat, shuffle |
| Tab | The next column: from the folders to the files, then the playlist (and back to the files) |
| Shift+Tab | The folder list (left column) |
| J | Search the column you are in |
| Ctrl+F | Filter the folder on screen |
| F11 | Full screen |
| Alt+Left, Alt+Right, Alt+Up | Back, forward, up in the folders |

All shortcuts can be changed under Tools > Preferences > Hotkeys.

## Formats

MP3, FLAC, Ogg Vorbis, WAV, AAC/M4A and more through Symphonia; Opus, tracker modules and MIDI
when the `libopus`, `libopenmpt` libraries and a SoundFont are there. ReplayGain, an equalizer
with presets, crossfade, playlists (`.m3u`, `.m3u8`, `.pls`) and CUE sheets.

## Portable

tr3wave is portable: everything it keeps (settings, theme, the folders you added, the playlist,
bookmarks, history) is written to files **beside `tr3wave.exe`**. Copy the whole folder to a
memory stick and it remembers everything in another computer. The first time it runs beside its
own folder it takes along what an earlier version kept in `%APPDATA%\tr3wave` (that copy is left
as it was).

- Paths on the same drive as the program are kept without the drive letter, so a music folder
  that sits on the memory stick is found again when the stick gets another letter.
- **PortableMusic**: put music (or folders of it) in the `PortableMusic` folder beside
  `tr3wave.exe` and a folder of the same name shows up at the foot of the left column when the
  player starts. The music is read from the player's own folder, so it travels with it. Hide it
  under Tools > Folders and groups > Also in the column (nothing is deleted).
- Music on another drive is kept with its real path, and is found only where that drive is.
- If the folder cannot be written to (a program folder of the system), the settings are kept in
  `%APPDATA%\tr3wave` as before. Start with `/INIDIR=<folder>` to use any other folder, for a test
  copy that leaves yours alone.

## Settings files

Kept beside the program: `tr3wave.ini`, the playlist `tr3wave.m3u8`, `bookmarks.m3u8`,
`history.txt` and the equalizer presets `tr3wave.q1`.

## Build

```powershell
cargo build --release          # target\release\tr3wave.exe
cargo test -p tr3wave -p tr3wave-core -p tr3wave-draw
```

`tr3wave.exe --render=<folder>` draws the window into PNG files without a display.
Run `tr3wave.exe --help` for the command line (play, pause, add files, and so on; a
second start passes them to the running player).

See [DESIGN.md](DESIGN.md) for how the window was designed, [BUILDPLAN.md](BUILDPLAN.md) for
how it was built, and [CHANGELOG.md](CHANGELOG.md) for what changed.

## Licence

MIT or Apache-2.0, at your option. Third-party notices are in
[THIRD_PARTY.md](THIRD_PARTY.md).
