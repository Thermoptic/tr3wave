# Changelog

All notable changes to tr3wave are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.4.0] - 2026-12-18

### Added

- **Remove from Bookmarks** in the right-click menu of a track in the Bookmarks folder (middle column): the
  picked tracks are taken out of the bookmarks.
- A **cross** at the right of the Jump button closes the search bar.
- A **double click on a folder in the left column** opens it out or folds it in.
- **Drag tracks onto a playlist file**: pick tracks in the playlist (right column), drag them over an `.m3u` or
  `.m3u8` file in the folder column (it is outlined) and let go: the tracks are added at the end of that file,
  which is otherwise left as it is (comments, line ends, encoding). A track the file has already is not
  added twice, and a notice says what happened (*Added 3 tracks to Mix.m3u*). Other playlist formats come
  later. While you drag, a small note follows the pointer; over a playlist file it says *Add track to m3u*,
  over anything that cannot be added to (a track, a folder) it says *Can't add to this file* and letting go
  does nothing.

### Changed

- "Remove … from the list" is in the right-click menu of the left column (a folder or empty space) only, not
  when you right-click a track in the middle column. For the Bookmarks and History folders it says their
  names, not "tr3wave:bookmarks".
- Shuffle and Repeat in the player bar are much fainter when off, so it is easy to see when they are on.
- The dialogs (Preferences, Copy playlist to device, Folders & Groups and the rest) use the **Menu size** of
  Preferences > Font for their text, as the menus do.

## [1.3.0] - 2026-12-05

### Added

- **Antialiasing** under Preferences > Font > Text rendering. It is on, as before; off, every pixel of a
  letter is all ink or none, which keeps pixel fonts sharp.
- **Notices**: what you do in the player is said in the toolbar, where the folder's path is. The path gives
  way and the text is typed out letter by letter, very fast, in the accent colour, stays for three seconds and
  then the path comes back. Examples: *Shuffle enabled*, *Track added to bookmarks*, *Playlist copied to
  clipboard*, *Equalizer disabled*, *Playlist cleared*, *Volume 40%*.
- A track that is a bookmark has a full heart in the folder column instead of the note.
- **Enqueue as default action** under Preferences > Playback. When it is on, Enter and a double click on a
  track in the folder column add it to the end of the playlist without clearing it or starting to play, and
  Shift+Enter plays instead. It is off to begin with. It replaces the old "enqueue" box under Media Library,
  which the one-window player did not obey.
- **Pixelify Sans comes with the program** (SIL Open Font License, `apps/tr3wave/assets/fonts`) as a pixel typeface to try: it is in the Font list of Preferences, among the text typefaces, on any computer.

### Fixed

- No white title bar appears at the top in full screen, or after leaving it, when another window is picked:
  the player always keeps the whole window as its own drawing and Windows paints no frame on it.

### Changed

- **Visualizer**: *Flowing colour* is now *Pulsing colour*. The heart, the play button and the time bar keep
  the colour of the theme and, all at once, lift it to a lighter shade of itself with every beat and the bass.
- **Visualizer**: beats are found on the newest few milliseconds of the low bass (a kick) instead of the long
  spectrum window, so the rings, glows and the pulsing colour land on the kick and not a moment after it; the
  colour pulse is short, up on the hit and gone in about a tenth of a second.

## [1.2.0] - 2026-12-03

### Added

- **Visualizer** under Preferences > Look: the player bar shows the music as light, in four styles that can be
  used together: *Top glow* and *Bottom glow* along the edges, *Rings from the play button* (a ring spreads out
  on every beat) and *Flowing colour*: the colour of the heart, the play button and the time bar ripples and
  shifts like rain on a puddle, never in one direction (orange to pink and back, or a darker and a lighter shade of the accent in a theme of single colours),
  faster in loud music. Three sliders set
  *Strength*, *Bass punch* (how much the bass and the beats count) and *Smoothing* (how slowly it falls back), and
  four presets (Subtle, Balanced, Strong, See the bass) set them at once. It listens to what is played (a
  spectrum of the last 2048 samples, a beat found in the bass) and moves about thirty times a second; all four are
  off to begin with. The glows run the whole width of the bar and thin out smoothly to nothing at both ends, so
  they never stop in a hard line or reach the rounded corners.
- **Close to the tray** under Preferences > Desktop: the close button of the window (and Alt+F4) hides it in the
  system tray instead of quitting. File > Exit and Exit in the tray icon's menu quit as before.
- **Undo Clear the playlist** in the right-click menu of the playlist: when the playlist has been emptied (the
  Clear button, or every row selected and deleted) it brings every track back, in the same order. The item is
  grey unless the playlist was just emptied and nothing has been added since.
- **Playlist filename format** under Preferences > Media Library: Save Quick Playlist names its file from
  the parts you pick, in the order you drag them. The parts are chips: *Generate name*, *The word
  Playlist*, *Date*, *Time*, *Number of tracks* and *Total length*. Click a chip in the row to take it
  away, click one below to add it, drag a chip to put it elsewhere. A separator (`_`, `-`, a space or
  nothing) goes between them, and a preview shows the name the next file will get. *Generate name*
  makes up a few words from the tracks, from their tags when they are read: an album ("Justice Cross"),
  the artist that comes back most ("Air Mix"), two that share the list ("Air and Justice"), three
  ("A, B and C"), a genre and decade ("90s Electronic Mix"), or else the folder they are in (not a folder
  that says nothing, like Music or Downloads), or "Mixed Tracks". The default is what it
  always was, `Playlist_<n>tracks_<dd-mm-yyyy>.m3u`.

### Changed

- The Edge glow follows the music much more: it is dark in quiet music, brighter and deeper the louder it is, and
  flashes on every beat. Strength lifts all of it and Bass punch decides how much the bass and the beats count.
- Toolbar: the back, forward and up buttons and the path sit the same distance (8 pixels) from Clear and from
  one another, and the buttons in the right corner lost the dot and sit close together.
- **Shift+Tab** moves the keys to the left column, the folder list; **Tab** then goes to the middle column,
  on to the playlist and back to the middle column. Both can be changed under Preferences > Hotkeys. While
  the folder list has the keys, the other two columns show no selected row.
- Jump (J): Enter no longer ends the search. With the bar open the keys work as usual: Enter plays a
  track or opens a folder, Shift+Enter adds a track or a folder to the playlist, the arrow keys move
  the pick, and Esc closes the bar. Opening a folder clears what was typed. The Jump button still goes
  to the pick, plays it and closes the bar.
- A long name in the playlist and in the middle column goes on until the time or the date begins, no
  longer stopping at an edge a good way before it.
- The toolbar buttons (Play, Add to playlist, Clear) are as wide as their words, with the same space on
  both sides of the picture and the words in each, so the words sit in the middle.

### Added

- Copy playlist to device shows five examples of the new names instead of two, in a taller box.
- **Text rendering** under Preferences > Font, three switches, all off by default so the text looks as before:
  *Even letter spacing* (letters placed on thirds of a pixel, so none run together),
  *ClearType-style text* (the red, green and blue parts of each pixel used one by one, sharper on an
  LCD screen) and *Stronger text* (thin strokes drawn darker). The list of typefaces shows six rows.

## [1.1.0] - 2026-12-01

### Changed

- The About text: the version, a short joke, that it is free and open source, made in 2026 by Thermoptic
  Software, and the address of the home page.
- The menus (the main menus and the right-click menus) no longer end their items with three dots, and nor do the buttons (Browse, Change) and the status texts.
- JetBrains Mono, the typeface that comes with the program, is the default typeface of the window
  (a settings file that names another typeface keeps it).
- The row numbers of the playlist have two digits: 01 to 09.
- The Modified column, in the folder list and in the playlist, shows the date only, not the time of day.
- Only the column that has the keys shows its selected rows. Tab and a click move the mark to the
  other column: the row marked there last is shown again, or the top row if none was.
- **tr3wave** is the first theme in the list and the default theme (a settings file that names
  another theme keeps it).

### Added

- **PortableMusic folder**: beside `tr3wave.exe` the player makes a folder `PortableMusic` with a note,
  `put_music_here.txt`. Music (or folders of it) put there shows up by itself as a folder called
  PortableMusic at the foot of the left column when the player starts, read from the folder the
  player lives in, so the music travels with the player on a USB stick. Under Tools > Folders and
  groups it is a row like the others (it can be renamed, not moved to another path) and a switch
  "Portable Music folder" under "Also in the column" hides or shows it; hiding it takes nothing off
  the disk. The switch is grey, with a note saying why, until there is music in the folder.
- **Portable**: settings, lists and the playlist are kept beside `tr3wave.exe`, so the folder can be
  moved to a memory stick with everything it remembers. The first run takes along what was kept in
  `%APPDATA%	r3wave`. Paths on the drive of the program are kept without the drive letter
  (`%DRIVE%`), so they are found again when the drive gets another letter. Where the program's
  folder cannot be written to, the system's folder is used as before.
- Tab moves the selection with a quick animation (about a sixth of a second): the mark drains from one
  column towards the other side while it fills the other column from its near edge, like water poured
  between two vessels.
- Three themes with the colours of Base16 schemes, in the style of tr3wave: **Dracula**,
  **Frappe** (Catppuccin Frappe, dark) and **Latte** (Catppuccin Latte, light). They keep
  the gradient accent, running from the scheme's orange to its pink or mauve.

- A theme called **tr3wave**: a warm light ground whose accent is a gradient from orange to pink,
  as in the logo. Buttons, the play disc, the seek bar, switches and icons in the accent are all
  painted with it (text in the accent stays one colour).

### Changed

- The headings of the dialogs are no longer drawn in a fake bold: regular weight, led by a
  round dot in the accent colour.

- **The Hotkeys list fills its page**: it runs down to the buttons under it, showing 25 shortcuts at a time instead of 11, as far as the tallest page of Preferences gives room.
- **J opens a search bar, not a window.** It sits at the foot of the column that has the keys (ROOTWIN, FOLDERWIN or PLAYLISTWIN), with a field and a *Jump* button. You type at once and the column shows only the rows that have every word you typed, the first one picked; the arrow keys, Page keys, Home and End move the pick. Enter or *Jump* goes to the pick and plays it (in ROOTWIN it shows that folder), the bar goes away and the whole list comes back with the pick marked; Esc closes the bar and leaves things as they were. In PLAYLISTWIN the rows keep their own numbers while they are filtered, and a double click on a match goes to it. The old Jump to file windows are gone; the menu items and the key (`J`) are the same.
- **Jump to file, the same search in the library, and History have the look of Preferences**: a title and a line under it, margins of 28, a search field, a rounded list and buttons, close together with margins of 16, instead of the cramped label that was cut to "Search fo…".
- **Selected rows are a soft tint with no edge** in FOLDERWIN and PLAYLISTWIN: the thin accent outline round the row the keyboard is on is gone. The rows keep their round corners.
- **PLAYERWIN fine-tuning**: the name of the track sits one pixel lower and the folder line below it four pixels lower, the volume slider is longer (117 pixels) and further from the right edge (23 pixels), and the triangle in the play button is one pixel further right.

### Added

- **Tab switches between FOLDERWIN and PLAYLISTWIN**: the keys (arrows, Enter, Delete and so on) go to the other column, and Tab in ROOTWIN goes to FOLDERWIN. It is a shortcut like the others, *Switch between the files and the playlist* under Window in Preferences > Hotkeys, and can be changed there (`Command::SwitchColumn`, id 50058).
- **Drag files and folders into the player from another window** (the Windows file manager, say). Dropped on ROOTWIN, a folder is added to the folders for good (remove it with a right click as before). Dropped on FOLDERWIN, PLAYLISTWIN or anywhere else, files and folders go to the playlist, a folder as all the tracks in it (the playlist never holds folders); over PLAYLISTWIN they go in at the row under the pointer, otherwise last. Files that are not tracks, playlists or CUE sheets are left out.
- **Random order** in Copy playlist to device, as a third choice beside *Keep filenames* and *Playlist order*: the files are shuffled first and then numbered `001_`, `002_` … in the new order, for a player (a shuffle iPod, say) whose order should not follow the playlist. The preview shows the order that will be used; picking Random order again deals a new one. The setting `copy_numbered` is now `copy_naming` (0 keep, 1 playlist order, 2 random order).

### Removed

- **Media Library type** is gone from Preferences. The window always shows the folder tree, so the choice between it and a tag library did nothing.

### Fixed

- **The J that opens Jump to file no longer lands in the search field**: a letter arriving in the first moments after a dialog opens is the key that opened it and is left out, so the field starts empty.
- **Copy playlist to clipboard** is back: in the right-click menu of an empty place in PLAYLISTWIN (and of a track), and in the Tools menu. It puts every file of the playlist on the clipboard as files, to paste into a folder of the file manager; web addresses have no file and are left out.

### Fixed

- The full screen button and F11 now work from a maximized window: it goes back to normal for a moment and then fills the whole screen, over the taskbar, and when the full screen ends the window is maximized again. (Checked by starting maximized, pressing F11 and reading the window's size: 1920x1080 at 0,0, then back to the work area.)

### Fixed

- The red close button (and the grey hover of the other two window buttons) is now rounded to fit the window's own corner: four pixels in from the edge, with a radius four less than the window's, so both curves share a centre.

### Fixed

- The Modified date is no longer cut off in FOLDERWIN and PLAYLISTWIN, whatever the typeface and text size: the date column grows with the text. In PLAYLISTWIN there is also more room between Time and Modified.

### Added

- **Three neutral light themes**: *Clean* (white and black), *Graphite* (light grey with a dark grey accent) and *Grey* (mid grey), in Preferences > Interface. The theme gallery grows to a fourth row; the kinds are now Light 12 and Dark 4.
- **Copy playlist to device…** (Tools, and the right-click menus of PLAYLISTWIN): a window to copy every file of the playlist to a folder. Browse picks the folder, and the field beside it shows the path and can be edited. Two choices in a row of segments, one at a time: *Keep filenames* (the files are copied as they are; a second file of the same name gets ` (2)` so none is written over another) and *Playlist order* (`001_`, `002_` … in front of the names, in the order of the playlist, so a player that sorts by name plays them in that order). *Copy files* is grey until a folder is named; *Cancel* stops a copy under way, or closes the window. The copying runs in the background with a count in the window, a file that cannot be copied is counted and the rest go on, a file is never copied onto itself, and web addresses and missing files are left out. The folder and the choice are remembered (`copy_dir`, `copy_numbered`). Buttons that cannot be used now are greyed in every dialog. The window has a title ("18 songs to copy"), margins of 28 pixels all round, and a preview of the first two files under the rule picked (`Intro.mp3 → 001_Intro.mp3`). New in the dialog toolkit: a heading, a preview box, and a row of segments in a tray; text fields have a wider margin inside.
- **The mouse wheel goes by where the pointer is**: over ROOTWIN, FOLDERWIN or PLAYLISTWIN it scrolls the list, over PLAYERWIN it sets the volume (up is louder, about 4 % a notch).
- **Order the playlist by its headings**: a press on Name, Time or Modified in PLAYLISTWIN orders the list by it, and a second press turns the order round. An arrow shows which heading and which way (up: A to Z, shortest and oldest first). The date starts with the newest. Tracks with no time or date (streams) come last either way, and the track that plays stays the one that plays.

### Changed

- **The dialogs have no title bar of the system**: Preferences, Folders & Groups, Copy playlist to device, File info, Jump to file, History and the others are drawn with round corners and a thin edge, as the player is. A press on bare background (not on a button, field or list) moves the window. Esc, OK, Cancel and Close close them as before.
- **Folders & Groups has the same look as Preferences and Copy playlist to device**: a title, margins of 28 pixels, captions over cards, the name and path of the picked row as rows in a card, and switches (with a line saying what each does) for the Bookmarks, History and Playlist folders. The Playlist folder switch is greyed out, with the reason under it, until a Default Playlist Location is set. The window is wider (720 pixels). Greyed-out switches are drawn paler.
- **Preferences has a new look.** The list of sections has captions (Look, Sound, System). Every setting is a row in a card with its name, a line saying what it does, and its control at the right: switches instead of check boxes, and sliders (with the value in a chip) for line spacing, fade-out, crossfade and output buffer. Numbers and text are still typed in a box. The Interface page shows the 13 themes as small pictures of the window in a grid, with a choice of All, Light and Dark; a theme is taken at once when its card is pressed. Apply, OK and Cancel are as before for the typed values and sliders; switches and themes apply at once. New in the dialog toolkit: cards, captions, switches, sliders, a gallery of colour schemes, and captions between the sections.
- **Dragging in PLAYLISTWIN moves the tracks** instead of picking rows: press a track and drag, and a line shows where it will stand when you let go (the list scrolls at its top and bottom edge). Several picked tracks are carried together, in their order; a press on one of them keeps them all picked, and letting go without moving picks just that one. Picking several is as in Explorer: click one, then Shift+click another to pick all between, Ctrl+click to add or take away one. Letting go outside the playlist leaves the order as it was. The track that plays stays the one that plays.
- PLAYERWIN has no stop button any more (the Stop command and its key stay). The play triangle is moved two pixels to the left, so it sits in the middle of the round button.
- **No title bar of the system, and round corners.** The window draws its own top row: the logo, the menus, an empty stretch and then minimize, maximize (restore) and close. The empty stretch moves the window when it is dragged and maximizes it on a double click. The edges and corners (6 pixels) change the size. The corners of the window are round (14 pixels, drawn smooth over the desktop); a maximized window (or the full screen) fills the screen with square corners and no outline. The status bar at the bottom ("18 items", the format of the file) is gone; the messages the player flashed there (BOOKMARK ADDED and so on) are not shown anywhere now.

### Fixed

- In Folders & Groups the two boxes "Show Bookmarks folder" and "Show History folder" are one above the other, so the text is not cut off in a wide typeface.

### Changed

- **A new icon: a record** in coral and crimson with an orange label, on a transparent ground, in the sizes 16, 24, 32, 48, 64, 128 and 256. It is the icon of `tr3wave.exe`, of the window and its taskbar button, of the tray and of the media card. The files are `assets/logo/tr3wave.svg` (and `tr3wave-small.svg` for 16 and 24), `png/` and `tr3wave.ico`; `cargo test -p tr3wave make_the_logo_files -- --ignored` redraws them.

### Fixed

- The orange frame round the picked row (and other rounded outlines) now follows the corner arc all the way; before, it lost the pixels along the diagonal and the corners looked cut.

### Added

- **The equalizer in the toolbar**, in the right corner: a switch that turns it on or off, a button for loading presets by themselves with the file (auto), and a drop-down that names the preset in use and, when pressed, lists every preset at once (no Load submenu). A dot sets them apart from the light/dark and full screen buttons. A menu taller than the window (such as 19 presets in a small window) shows what fits, opens at the ticked item and scrolls with the wheel. The preset in use is kept in `tr3wave.ini` (`eq_preset`). Playback > Equalizer presets is still there for saving, deleting and EQF files.
- **Two buttons in the toolbar's right corner**: one for the light or dark look and one for the full screen. The first is a moon in a light theme: a press picks a dark theme at random and the moon becomes a sun; a press on the sun picks a light theme at random. The second is the same as View > Fullscreen (F11) and shows the way back while the window fills the screen.
- **PLAYLISTWIN has column names**, as FOLDERWIN has: Name, Time and Modified (when the file was last changed, written as in the folder list; blank for a stream). The Modified column is left out when the column is narrow.
- **View > Fullscreen** (F11): the window fills the screen, with a tick in the menu while it does. Esc leaves it. It is not kept between runs.
- **"Show Playlist Folder"** in Folders & Groups, under the Bookmarks and History boxes: it puts a folder called My Playlists, the Default Playlist Location, in the left column. The box is greyed out, with a note under it, until a Default Playlist Location is set under Preferences > Media Library. (The toolkit's check boxes can now be greyed out.)
- **A heart in PLAYERWIN**, left of the name of the track: an outline while the track is not a bookmark; a press fills it and adds the track to the Bookmarks, a second press empties it and takes the track away (`Command::ToggleBookmark`). The name of the track starts after the heart, its second line sits closer to the first, and the seek bar is moved a little to the right.
- **Drop-down lists take the arrow keys**: with the focus on a closed drop-down (click it or Tab to it), Up and Down change the pick without opening it.
- **Themes**: thirteen colour palettes (Ember, Ocean, Forest, Violet, Rose, Amber, Midnight, Charcoal, Terminal, Peach, Tangerine, Bondi Blue, Nord), chosen from a drop-down list under Preferences > Interface. They change the colours of the window and its dialogs at once (`theme` in `tr3wave.ini`). `tr3wave --render=<dir>` also writes a picture of each theme.
- **JetBrains Mono comes with the program** (SIL Open Font License, `apps/tr3wave/assets/fonts`), so it is in the Font list of Preferences on any computer, among the terminal typefaces.
- **Drag to pick several rows**, as in the file manager: hold the mouse down on a row of FOLDERWIN or PLAYLISTWIN and move over the rows to pick them (the list scrolls when the mouse goes above or below it). In FOLDERWIN you can also begin in the empty space below the rows (Ctrl keeps what was picked); dragging an unpicked row sideways out of the column still carries it to the playlist.

### Changed

- **tr3wave opens one window**: a menu bar and toolbar on top, three columns (added folders, the contents of the selected folder, the playlist), the player bar at the bottom and a status bar, in a new light look with an orange accent. Folders are read by directory structure only, without tags. The old skinned windows, skins, docking, the old visualizer, the classic main-window menu and the title-bar click shortcuts are gone. The window's size, place and maximised state are kept (`shell_*` in `tr3wave.ini`).

### Changed

- The dialogs (Preferences, File info, History, Jump to file, Folders & Groups) have the new light look: the window's colour, rounded fields and buttons, an orange default button and ticks, soft selections.

### Added

- Right-click on a picked file or folder in the middle column offers **Show in the file manager** (the folder opens with it picked) and **Copy as files** (paste into a folder in Explorer).
- **Font** page in Preferences: pick the typeface of the whole window from the ones the system has, text fonts (Segoe UI, Calibri, Arial, Verdana, Tahoma, Trebuchet MS, Candara, Corbel, Bahnschrift, Georgia, Cambria) and terminal fonts (Cascadia Mono and Code, Consolas, Lucida Console, Courier New, JetBrains Mono, Fira Code and Mono, Source Code Pro, IBM Plex Mono, Hack, Roboto Mono, Ubuntu Mono, DejaVu Sans Mono, Inconsolata). Three sizes under the same page set the text size of the menus and toolbar (Menu size), the three columns (Window size) and the player bar (Player size), 9 to 22, 12 by default. It applies at once on Apply or OK and is kept as `font_family` in `tr3wave.ini`.
- Filter the folder on screen (Ctrl+F, or Edit > Filter the folder): type part of a name and only the matching files and folders stay in the middle column. Enter keeps the filter, Escape clears it, and it follows you into other folders.
- Back, forward and up buttons in the toolbar, with the path of the folder on screen beside them. Alt+Left, Alt+Right and Alt+Up do the same from the keyboard, and so do a mouse's side buttons.
- Minimize, Always on top (Ctrl+A) and bringing the window back (a second start, the tray) work in the one window; Minimize to tray hides it.
- Folders open out in the folder column: an arrow before each folder shows the folders inside it, level after level. A click on a folder in the list shows it in the middle column and lights it; Right/Left open and fold with the keyboard (Left on an inner folder goes to the one it is in). What is open is kept between runs.
- The borders between the columns can be dragged (the cursor turns into a resize arrow); a double click puts them back. The widths are kept in `tr3wave.ini` (`shell_tree_w`, `shell_contents_w`).
- Right-click menus in the one window: on a track in the playlist (play, remove, crop, file info, bookmark, ReplayGain, copy, save, sort), on empty space in the playlist (save, clear, sort) and in the two folder columns (play, add to the playlist, add folder, jump to file, folders and groups, remove folder). The row under the mouse is picked first.

### Changed (names)

- The README, the documents, the crates (`tr3wave-core`, `tr3wave-audio`, `tr3wave-draw`) and the folders are tr3wave's own. The old name is gone from the code, the texts and the settings. The environment variable that writes the golden pictures is `TR3WAVE_BLESS`.

### Removed

- The check for a newer version over the web, and the plug-in host with its settings and window (the `plugins` and `visualizers` build options). The update check was off by default. The winit dependency is the released 0.30 from crates.io.
- The packaging for other systems, the old installer, the skins, and the documents about them.
- Commands, shortcuts and settings that belonged to the old windows: windowshade, double size, easy move, the window toggles, the visualizer keys, the equalizer window's keys, and the saved positions and sizes of the old windows. Old lines for them in `tr3wave.ini` are ignored.

- Skins (`.wsz`, `.psz`), the skin browser, the Gallery and the Skin Museum, the multi-window layout and docking, the bar mode, `/SKIN=` and `--classic`. `/RENDER=<dir>` now draws the one window. The Preferences pages Windows, Font and Shortcuts are gone with them.
- The Options menu: ReplayGain and the equalizer's bands and limiter are in the Playback menu, the title format is in Preferences.

### Added

- **Save Quick Playlist** in the playlist's right-click menu: saves the playlist as `Playlist_<tracks>tracks_<dd-mm-yyyy>.m3u` (for example `Playlist_14tracks_24-11-2026.m3u`) in the Default Playlist Location, without asking. With no location set, Preferences opens on the Media Library page to set it.

### Added

- **Default Playlist Location** (Preferences > Media Library): a Set folder button opens the system's folder dialog, and the chosen path shows in the field beside it (it can be typed too). The Load playlist and Save playlist dialogs start in that folder.
