# Build plan: the first screen

Status: draft. Follows `DESIGN.md`. Nothing here is built yet.

## Goal

One window that opens in the new look and shows the three columns, the player bar and
the status bar with **real data**: the folders you added, the contents of the selected
folder, the playlist, and a player that actually plays. It is the first thing the owner
can start and look at.

Not in this screen: the menu bar's full contents, dialogs, drag between columns,
anything under "Later" in `DESIGN.md`.

## What the code gives us (surveyed)

- `model.rs` holds all state and commands and does not need a window, but it still owns
  a `Skin` (`Model::skin`, built-in vector skin, `skin_*` settings) and `bind.rs`
  decides what the skin windows show. The new front end must not depend on that.
- `widgets.rs` + `pen.rs` are a skin-independent toolkit already: `Form`, `Widget`,
  `Rect`, `Key`, and a `Pen` that draws in "dialog pixels" scaled by a percentage, with
  text set at the target size. This is the base to build the new drawing on.
- `foldertree.rs` (`FolderTree`) holds **both** lists, the roots on the left and the
  entries on the right, plus sorting, selection, drag-carry and the virtual
  Bookmarks and History folders. It draws and hit-tests into one `Place` (a rectangle
  from the skin) through `Parts::new(at, ..)`, with colours from the skin's `PlColors`.
  `library.rs` (`LibraryPane`) wraps it with the search and the database view.
- The playlist is drawn by the skin window code (`skinwin.rs` / `bind.rs`), not by a
  reusable widget; the new playlist column needs its own drawing over the model's list.
- `headless.rs` renders windows to PNG and `tests/golden/` compares them, but only for
  skin windows. The new window needs its own render path to be testable without a display.
- `app.rs` (2650 lines) is winit event handling for many windows. The new window gets a
  new, small file; `app.rs` is left alone until the old path is removed.

## Approach

Build the new window **next to** the old ones, behind a command-line switch, and make it
the default only when it can do what the old main window does. The old code stays
runnable and testable until then, so nothing is broken in between. The skin code is
deleted in a separate, later step.

## Steps

Each step ends with `cargo test -p tr3wave -p tr3wave-core -p tr3wave-draw` passing and,
from step 2, a golden PNG that is looked at.

### 1. Theme and drawing primitives

New `theme.rs`: the light palette and one accent colour (colour, spacing, radius and row
height as constants; no skin). New drawing helpers on top of `Pen`/`Canvas`: rounded
filled rectangle (anti-aliased), thin border, a few icons drawn as vector paths with
resvg (play, pause, stop, previous, next, shuffle, repeat, folder, file, chevron).
Check: a unit test draws each and compares to a golden.

### 2. The window with static content

New `shell.rs`: one winit window with softbuffer, resize, DPI scale, close and minimise,
and a layout function that turns the window size into the rectangles of the menu bar,
toolbar, three columns, player bar and status bar (column widths fixed at first, the
splitters come later). The panels are drawn empty with their headings. A
`--render-shell=<dir>` option draws the same frame to a PNG without a window.
Open question to settle first: native title bar or custom (see `DESIGN.md`). **Start
with the native title bar**; a custom one can replace it without touching the rest.
Check: golden `shell-empty.png`, and `--shell` opens and resizes.

### 3. Player bar, wired to the model

Draw now playing, transport buttons, seek bar, elapsed/total time, volume, in the new
look. Hit-testing for the buttons and sliders; each click calls an existing command
through `Model::exec` (ids unchanged). Show the file name as the title for now.
Check: golden with a playing state (as `headless.rs` fakes it today); in the running
exe, play, pause, seek and volume work on a real file.

### 4. Columns 1 and 2: the folder tree

First version reuses `FolderTree` as it is: give it one `Place` that covers columns 1
and 2 and a `PlColors` from the new theme. That gives working roots, entries, sort,
selection and Bookmarks/History at once, with the old proportions and plain rows.
Then restyle in place: draw the two lists in their own rounded panels (split
`FolderTree::draw` into `draw_roots` and `draw_entries` with a rectangle each, and make
`Parts` take two rectangles instead of one). Add the `+` button (existing
`add_root`) and the per-folder track counts.
Check: existing foldertree tests still pass; golden `shell-tree.png` from a temp folder
tree made by the test (unique names, see CLAUDE.md).

### 5. Column 3: the playlist

New drawing of the model's playlist: number, title, length, the current track marked,
scrolling, selection, double-click to play, delete, reorder with the keyboard. Titles
come from what the playlist already holds (as today). Drag-reordering comes later.
Check: golden with a short playlist and a current track; model-level tests are the
existing playlist tests.

### 6. Connecting the columns

Double-click or Enter on a file or folder in column 2 plays it through the same
commands the old library uses (`library_play`, `AddMode`). The selected folder follows
the playlist's current track where it does that today. Status bar: counts and the
format of the playing file.
Check: a test that drives the model with a sequence of events (select folder, activate,
playlist now holds the folder's files).

### 7. Menu bar, keyboard and settings

Menu bar from the existing menu item lists (`menu.rs`, `Model::*_menu`); shortcuts from
`keymap.rs`/`shortcuts.rs`; window size, position and column widths saved in
`tr3wave.ini` (new lines in the `settings!` macro with defaults, clamped in
`sanitize()`). Preferences and the other dialogs open as separate windows as today.

### 8. Make it the default

`tr3wave.exe` starts the new window; the old windows stay behind a switch for one
release. After that, a separate change removes skins, docking, `skinwin.rs`, `bind.rs`,
the skin dependency and the settings and tests that go with them, and the golden images
of the old windows.

## Risks

- **Model still owns a skin.** Steps 1–6 can ignore it, but the dialogs and the
  `PlColors` the tree needs come from it. Step 4 supplies colours from the theme to
  avoid touching it; removing it is step 8.
- **`FolderTree` and `Place`.** Hit-testing uses the same `Parts` as drawing, so the
  split in step 4 must change both together or clicks land on the wrong row.
- **Software drawing speed.** Large windows with rounded, anti-aliased panels redraw a
  lot of pixels. Draw only what changed (dirty rectangles) if a full redraw is slow on
  the owner's machine; measure before optimising.
- **Disk.** A debug build with tests is 3 GB or more (see CLAUDE.md); use
  `CARGO_INCREMENTAL=0`.
- **Fonts.** The mockup's typeface is not specified; pick one that fontdue renders
  cleanly at small sizes and bundle it.

## How the owner looks at it

After each of steps 2 to 7: say which exe was rebuilt (`target\release\tr3wave.exe`,
started with `--shell` until step 8 and with `/INIDIR=<dir>` so a real profile is not
touched), what was seen working, and what was not checked.

## To decide before step 2

1. Native or custom title bar (recommendation: native for now).
2. Accent colour and typeface (the mockup's orange and a clean sans, to be adjusted by eye).
3. Whether the window opens with the library visible even if no folder has been added
   (recommendation: yes, with an empty state that says "Add a folder with +").
