<h1 align="center">tr3wave</h1>

A desktop music player for Windows, written in Rust. One window holds everything:
the folders you have added, the files in the folder you pick, the playlist and the
player controls, with its own look and no title bar of the system: the windows are
drawn by the program itself, with round corners.

## How it works

- **Left column, Folders.** The folders you added with **+**. Folders can be put in
  groups (Tools > Folders and groups).
- **Middle column.** The folders and music files inside the picked folder, read
  from the disk as they are (no tags are read), sorted by name or date. Double-click a
  folder to go in, `..` to go up.
- **Right column, Playlist.** What plays. Double-click a track to play it, drag tracks
  from the middle column into it, Delete removes, right-click for more.
- **Player bar.** A heart to bookmark the track, shuffle, previous, play/pause, next,
  repeat, a seek bar and the volume. The mouse wheel over the bar sets the volume; over
  the lists it scrolls them.
- **Menus** (File, Edit, View, Playback, Tools, Help), the toolbar (equalizer preset,
  light and dark theme, full screen), and right-click menus in the lists. The borders
  between the columns can be dragged. Preferences has 16 themes.

Keyboard: Enter plays what is picked, Shift+Enter adds it to the playlist, Z/X/C/V/B
are previous, play, pause, stop, next, Left/Right seek 5 seconds, R repeat, S shuffle.
All shortcuts can be changed under Tools > Preferences > Hotkeys.

## Formats

MP3, FLAC, Ogg Vorbis, WAV, AAC/M4A and more through Symphonia; Opus, tracker modules
and MIDI when the `libopus`, `libopenmpt` libraries and a SoundFont are there. ReplayGain,
an equalizer with presets, crossfade, playlists (`.m3u`, `.m3u8`, `.pls`) and CUE sheets.

## Settings

Kept in `%APPDATA%\tr3wave` (`tr3wave.ini`, the playlist `tr3wave.m3u8`). Start with
`/INIDIR=<folder>` to use another folder, for a test copy that leaves yours alone.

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
