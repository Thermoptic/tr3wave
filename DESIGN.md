# tr3wave design

Status: draft, written with the owner before anything is built. Items marked
**(assumption)** are my reading and should be corrected. Items under "Later" are
deliberately not part of the first version.

## What tr3wave is

A desktop music player (Rust, Windows first) in **one window**: the player, the playlist
and a folder-tree media library put together in a single, modern-looking window.

The whole player is built around the folder tree of the Media Library: you add folders,
the player shows what is in them, and you play from there. Nothing is organised by tags.

## Principles

1. **Directory based.** The library is the file system. It lists folders and audio files
   by path and can sort them by name or date. It does not read ID3 or other tags to build
   views.
2. **One window.** No skins, no docked or floating windows, no `.wsz` or `.psz`.
3. **Reuse what works.** Engine, decoders, playlist, library database, history, EQ,
   ReplayGain, CUE and commands stay as they are. Only the front end changes.
4. **Small first version.** Everything not clearly wanted is left out and added later.

## Window layout

```
+--------------------------------------------------------------------------+
| menu bar                                                                 |
+--------------------------------------------------------------------------+
| toolbar: back/forward/up, path, sort                                     |
+----------------+---------------------------+-----------------------------+
| 1. Folders     | 2. Contents of the        | 3. Playlist                 |
|    (tree of    |    selected folder        |    (what is playing         |
|    added       |    (folders and audio     |     and what is next)       |
|    folders)    |     files)                |                             |
+----------------+---------------------------+-----------------------------+
| 4. Player bar: now playing, transport, seek, volume, EQ, speed           |
+--------------------------------------------------------------------------+
| status bar                                                               |
+--------------------------------------------------------------------------+
```

### 1. Folders (left)

- The folders you have added, as a tree. This is the Media Library folder tree
  (groups, folders, virtual Bookmarks and History folders).
- A `+` button adds a folder. Each folder shows its number of tracks.
- Selecting a folder fills column 2.

### 2. Contents (middle)

- The sub-folders and audio files of the selected folder, as the right-hand list of the
  library: folders first, then files, with a picture per row.
- Columns: name, and what the folder scan already knows (date, track count). **No tags.**
- Sortable by name and by date (ascending and descending).
- A file shown here is a file on disk; its name is what is shown.

### 3. Playlist (right)

- The playlist works as it always has: reorder, remove, save and load
  (`.m3u8`), the current track marked.
- It is **not** the contents of the selected folder. Column 2 is where you look, column 3
  is what plays.
- Putting things in it uses the existing rules **(assumption)**: double-click on a
  file plays it; double-click on a folder replaces the playlist with the folder's tracks
  and starts; dragging, Enter and the context menu add or insert as they always have.

### 4. Player bar (bottom)

- Now playing, play/pause/stop/previous/next, shuffle, repeat, seek bar with elapsed and
  total time, volume.
- Playback speed, equalizer and output device, which are already there.
- A-B repeat, if it exists as a command; otherwise Later.

### Menu bar and status bar

- A menu bar with the commands already there (file, edit, view, playback, tools,
  help) **(assumption)**; it is where Preferences and the other dialogs are opened from.
- A status bar with counts and the format of the playing file.

## Look

- Light, calm, rounded panels with a single accent colour (orange in the mockup).
- Clear type, generous row height, no texture and no skin graphics.
- The mockup is a picture of the direction, not a specification: colours, spacing and
  icons are decided when the first screen is built, and by looking at it.
- All drawing stays software (softbuffer, fontdue, resvg). The dialog toolkit
  (`widgets.rs`) is extended with the look above rather than replaced by a GPU toolkit.

## Behaviour that must keep working

Everything the engine and model already do: playback of all supported formats,
gapless/crossfade settings, ReplayGain, CUE sheets, EQ, history, bookmarks, the control
socket and command line, settings in `%APPDATA%\tr3wave`. Command ids stay stable.
`model.rs` stays independent of windowing.

## What goes away

- Skins: classic `.wsz`, vector `.psz`, the skin browser, Base16 skin palettes, the
  built-in skin dependency.
- The multi-window design: main window, separate playlist and library windows, docking,
  snapping, windowshade.
- Most of `app.rs`, `skinwin.rs`, `bind.rs` and the skin-driven drawing path. The
  one-window front end replaces them.

## Later (not in the first version)

Taken from the mockup and left out until wanted:

- Heart / favourite marker on the playing track.
- Grid view next to the list view in column 2.
- "Devices" section (drives, OneDrive, USB eject) in the folder tree.
- Search field, "Rescan" button, tag editing.
- Check boxes and a `...` menu on every playlist row.
- A summary header above the playlist (title, year, total length, bitrate).
- Swedish user interface. The mockup is in Swedish; the first version is in English
  **(assumption)** and translation is added later.

## Open questions

- Window frame: native Windows title bar, or a custom one with the menu bar in it as in
  the mockup?
- Do Preferences and the other dialogs stay as separate dialog windows in the first
  version, or must they fit inside the main window from the start? **(assumption: separate)**
- What do "Add to queue" and "Play next" mean when the playlist already is the queue?
  Left out until decided.
