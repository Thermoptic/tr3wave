# Third-party material

tr3wave's own code is licensed under MIT OR Apache-2.0. Parts of it are
adapted from other projects under the same licences; they are listed here
with what was taken.

## Linamp

<https://github.com/sayoojkkarun/linamp>, Copyright (c) 2026 Sayooj K
Karun, MIT OR Apache-2.0.

tr3wave started from Linamp 0.1.0 and became a separate project. A large part of
the audio engine, the model and the playlist code is Linamp's, with later
changes on top; the git history keeps each change under its author.

## Ferramp

<https://github.com/SpankulatorX/ferramp>, Copyright (c) 2026 The Ferramp
contributors, MIT OR Apache-2.0.

| tr3wave | Taken from Ferramp |
|---|---|
| `crates/tr3wave-draw/src/cursors.rs` | the `.cur`/`.ani` decoding approach and which cursor shows over which control |
| `plformats::html` | the HTML playlist export and its colours |
| EQ "Default" preset (`Settings::eq_default`) | the Load/Save Default entries |
| bookmarks in `model.rs` | the feature, its menus and keys |
| `widgets.rs`, `panels.rs` (own dialogs) | the idea of drawing dialogs from a list of simple controls, and Jump to file's word search; the code was written for tr3wave |

## Fonts

JetBrains Mono (`apps/tr3wave/assets/fonts/`), Copyright 2020 The JetBrains Mono
Project Authors, SIL Open Font License 1.1; the licence is in
`apps/tr3wave/assets/fonts/JetBrainsMono-OFL.txt`.

Pixelify Sans (`apps/tr3wave/assets/fonts/`), Copyright 2021 The Pixelify Sans Project
Authors, SIL Open Font License 1.1; the licence is in
`apps/tr3wave/assets/fonts/PixelifySans-OFL.txt`. The file is the variable font of Google Fonts;
the program draws its default (regular) weight.

## Shipped with the Windows downloads

The Windows zip carries these beside `tr3wave.exe`, with their licences in
`licenses/` (`packaging/windows/fetch-libs.sh` fetches them).

| File | Project | Licence |
|---|---|---|
| `opus.dll` | [Opus](https://opus-codec.org), built by vcpkg | BSD-3-Clause |
| `libopenmpt.dll`, `openmpt-*.dll` | [libopenmpt](https://lib.openmpt.org), the official build, with mpg123, Ogg, Vorbis and zlib | BSD-3-Clause; LGPL-2.1 (mpg123); BSD (Ogg, Vorbis); zlib |
| `GeneralUser-GS.sf2` | [GeneralUser GS](https://www.schristiancollins.com/generaluser.php) by S. Christian Collins, the SoundFont for MIDI | GeneralUser GS License v2.0 (free to use and to ship in software) |
