# Testing

## Checked on

| | |
|---|---|
| OS | Windows 10 Home, x86_64 |
| Rust | 1.96 |
| CI | GitHub Actions, Windows Server 2025: fmt, clippy and the tests |

Not checked: other operating systems, other CPUs, high display scaling.

## Automated

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test -p tr3wave -p tr3wave-core -p tr3wave-draw
```

The tests cover the settings and their round trips, title formatting, playlists and
their file formats, equalizer presets and filters, ReplayGain, CUE sheets, the media
library database, the model's commands, the layout of the window and its dialogs,
and the audio engine on small generated files.

## Pictures

The window, the player bar and the dialogs are drawn into pictures that are compared
with the ones in `apps/tr3wave/tests/golden-shell/`. When a drawing change is meant,
write the new ones and look at them before committing:

```powershell
$env:TR3WAVE_BLESS = 1; cargo test -p tr3wave
```

## By hand

What no test reaches: mouse input in the running window (dragging, resizing, the
wheel), real sound output, media keys and the system tray. Start the player with
`/INIDIR=<folder>` so a real profile is left alone.
