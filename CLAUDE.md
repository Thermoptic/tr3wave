# tr3wave

tr3wave is a desktop music player (Rust, Windows first): **one window** that holds the
player, the playlist and the folder-tree media library, with its own look and way of being
used. The design is decided in `DESIGN.md`; the build plan is `BUILDPLAN.md`. The one-window
player is built and is the only window; the dialogs are separate windows drawn by the
program itself (round corners, no title bar of the system).

The owner writes and reads Swedish. **Reply in Swedish**; code, comments, commit
messages and docs stay in English.

## Names of the window's parts

The owner's names, used in talk, code and docs:

- **ROOTWIN**: the left column, the added folders (`Layout.tree`).
- **FOLDERWIN**: the middle column, the contents of the picked folder (`Layout.contents`).
- **PLAYLISTWIN**: the right column, the playlist (`Layout.playlist`).
- **PLAYERWIN**: the player bar at the bottom (`Layout.bar`).

The menu bar and toolbar have no names yet.

## Names in the program

The program is `tr3wave.exe`, settings live in `%APPDATA%\tr3wave` (`tr3wave.ini`,
`tr3wave.m3u8`, `tr3wave.q1`), window class and control socket are `tr3wave`. The icon is a
record on a transparent ground, `assets/logo/tr3wave.svg`; the PNGs and `tr3wave.ico` come
from `cargo test -p tr3wave make_the_logo_files -- --ignored`.

## Layout

Workspace (`Cargo.toml`): three library crates and one app.

- `crates/tr3wave-core`: settings (`config.rs`, the `settings!` macro, `ini.rs`), commands
  (`command.rs`, ids must stay stable), playlist and playlist formats, tags, ReplayGain,
  CUE, the media library database, history (`history.rs`), EQ files.
- `crates/tr3wave-audio`: engine (own thread), decoders (symphonia plus optional Opus,
  libopenmpt, MIDI), output devices, DSP/EQ, cover art, tags.
- `crates/tr3wave-draw`: drawing basics only (`Bitmap`, `Rect`, `svg::Svgs`, cursors, window
  shapes).
- `apps/tr3wave`: the application (binary `tr3wave`). Key files:
  - `model.rs`: all state and command handling, **independent of windowing**. Keep it so.
  - The one window: `shellwin.rs` (window, events, media keys, hotkeys, control socket),
    `shell.rs` (layout, drawing of the whole window, `render_all`), `shellbar.rs` (player
    bar), `shellplaylist.rs`, `foldertree_shell.rs` (the two folder columns),
    `shellmenu.rs` (menu bar), `shellpanel.rs` (hosts the dialogs as windows),
    `theme.rs` (colours, sizes, the 20 themes), `gfx.rs` (rounded shapes, vector icons),
    `pen.rs`.
  - `foldertree.rs`: the Media Library folder tree (groups, folders, virtual Bookmarks and
    History folders, right list, sorting, dragging). `library.rs`: the library pane around it.
  - `widgets.rs`: the software-drawn dialog toolkit (`Form`, `Widget::{List,Input,Check,
    Switch,Slider,Gallery,Card,Caption,Button,Label,Heading,Pages,...}`, `Event`).
    `panels.rs`: Preferences and other dialogs. `folderedit.rs`: the Folders & Groups
    editor. `devcopy.rs`: Copy playlist to device.
  - `platform/`: per-OS window code. The one-window player uses only `Surface` and the
    console hook; the rest (taskbar bar, docking helpers, Wayland/X11/macOS) is kept for
    the ports and is `allow(dead_code)`.
  - Golden images of the window are in `apps/tr3wave/tests/golden-shell/`.

All drawing is software (softbuffer, fontdue, resvg); there is no GPU toolkit.

## Build and test

```powershell
cargo build --release          # target\release\tr3wave.exe
cargo test -p tr3wave -p tr3wave-core -p tr3wave-draw
```

- Close the player before `cargo build --release`: a running exe is locked.
- The disk fills up. A release build is about 1.5 GB, a debug build with tests 3 GB or
  more. Use `CARGO_INCREMENTAL=0`; if you get "no space on device", delete
  `target\debug\incremental` (or all of `target\debug`), it is rebuilt on demand.
- Golden images: when a drawing change is meant, re-bless with
  `TR3WAVE_BLESS=1 cargo test -p tr3wave`, then look at the changed PNGs.
- The picture of the player in the README (`assets/screenshot/tr3wave.png`, tr3wave theme, made-up
  music, no visualizer) comes from `cargo test -p tr3wave make_the_screenshot -- --ignored`.
- Headless render: `target\release\tr3wave.exe --render=<dir>` (writes PNGs of the window).
- While developing use a separate settings folder (`/INIDIR=<dir>`) so a real profile is
  not touched.
- Tests that use temp folders must use unique names (an earlier flaky test came from
  shared ones).

## Ways of working (from the owner)

- Commit and push every finished change to `origin/main` of `Thermoptic/tr3wave` (private)
  without asking; the owner often just says "commit push". Commit messages end with
  `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Keep `CHANGELOG.md` current for notable changes.
- Show pages and artifacts by starting Brave (`brave.exe <url>` via `Start-Process`), not
  the built-in browser pane.
- A feature is not "done" until it is tested; say plainly what was not checked (for
  example "not seen in the running player"). The owner restarts the exe to look: always
  tell them which exe to start and that it was rebuilt.
- Leave untracked folders that are not part of the project alone.
- Do not publish or create things under the owner's accounts (GitHub repos, releases)
  without an explicit yes.

## Conventions worth knowing

- Settings: add a line to the `settings!` macro in `config.rs` with a default; clamp in
  `sanitize()`. Preferences fields are `Field`/`Flag`/`Section` in `panels.rs`.
- New commands need an id in `command.rs` and an arm in `Model::exec`.
- Rows in a `Widget::List` may start with `ROW_FOLDER`/`ROW_GROUP`/`ROW_CHILD` to get a
  picture.
- Dialogs (Preferences, Folders & Groups, Copy playlist to device, ...) open as separate
  windows with round corners and no title bar of the system (`shellpanel.rs`); a press on
  bare background moves them. Settings dialogs are rows in cards: see `panels.rs`.
- Releases are portable Windows zips made by hand (`gh release create`).
