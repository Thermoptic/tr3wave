# Building

tr3wave is built for Windows 10 or 11 (x86_64) first. The sound, window and file
code for Linux and macOS is still in the tree but is not checked.

## What you need

| Need | Version |
|---|---|
| Rust toolchain (`rustc`, `cargo`) | 1.96 or newer, from [rustup](https://rustup.rs) |
| Internet access | for `cargo` to fetch crates on the first build |

Nothing else is needed to build. Three libraries are loaded at run time when they
are beside `tr3wave.exe`, and without them only the matching formats are missing:

| File | For |
|---|---|
| `opus.dll` | Opus |
| `libopenmpt.dll` and its helpers | tracker modules (`.mod`, `.xm`, `.it`, ...) |
| `GeneralUser-GS.sf2` (or any SoundFont, set in Preferences > Playback) | MIDI |

`packaging/windows/fetch-libs.sh <folder>` fetches them (Git Bash, `curl`, `unzip`,
`sha256sum` and vcpkg are needed).

## Build and run

```powershell
cargo build --release          # target\release\tr3wave.exe
cargo test -p tr3wave -p tr3wave-core -p tr3wave-draw
```

Close the player before building: a running exe is locked. A release build is about
1.5 GB on disk and a debug build with tests 3 GB or more; set `CARGO_INCREMENTAL=0` and
delete `target\debug` if the disk fills up.

While developing, start with a settings folder of its own so a real profile is not
touched:

```powershell
target\release\tr3wave.exe /INIDIR=E:\temp\tr3wave-dev
```

Settings are kept in `%APPDATA%\tr3wave` (`tr3wave.ini`, `tr3wave.m3u8`).

## Drawing the window without a display

```powershell
target\release\tr3wave.exe --render=out
```

writes PNG files of the window in several states into `out`. The tests compare the same
pictures with the ones in `apps/tr3wave/tests/golden-shell/`.
