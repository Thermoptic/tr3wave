//! Keeping the player portable: the files it keeps for itself (settings, the playlist, the
//! history ...) are written with the drive letter of the program turned into `%DRIVE%`, and read
//! back with the drive the program runs from now. A music folder on the memory stick the player
//! lives on is then found again when the stick gets another letter in another computer.
//!
//! Only the player's own files are written so (see [`packs`]); a playlist saved for other
//! programs keeps its real paths.

use std::borrow::Cow;
use std::path::Path;
use std::sync::OnceLock;

/// What stands for the drive of the program in the files kept.
pub const TOKEN: &str = "%DRIVE%";

/// The files that are kept with `%DRIVE%`.
const OWN_FILES: [&str; 7] =
    ["tr3wave.ini", "tr3wave.m3u8", "bookmarks.m3u8", "history.txt", "replaygain.txt", "foldertree.txt", "library.txt"];

/// The drive the program runs from, as `E:` (Windows only).
pub fn drive() -> Option<&'static str> {
    static DRIVE: OnceLock<Option<String>> = OnceLock::new();
    DRIVE.get_or_init(|| drive_of(&std::env::current_exe().ok()?)).as_deref()
}

/// The drive letter at the start of `path`, as `E:`.
fn drive_of(path: &Path) -> Option<String> {
    let s = path.to_str()?;
    let s = s.strip_prefix(r"\\?\").unwrap_or(s);
    let mut chars = s.chars();
    let (letter, colon) = (chars.next()?, chars.next()?);
    (letter.is_ascii_alphabetic() && colon == ':').then(|| format!("{}:", letter.to_ascii_uppercase()))
}

/// Whether `path` is one of the player's own files, kept with `%DRIVE%`.
pub fn packs(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| OWN_FILES.contains(&n))
}

/// `text` with `drive` (`E:`) turned into [`TOKEN`] wherever a path starts with it.
pub fn pack_with<'a>(drive: &str, text: &'a str) -> Cow<'a, str> {
    let mut out = Cow::Borrowed(text);
    for letter in [drive.to_string(), drive.to_lowercase()] {
        for slash in ['\\', '/'] {
            let from = format!("{letter}{slash}");
            if out.contains(&from) {
                out = Cow::Owned(out.replace(&from, &format!("{TOKEN}{slash}")));
            }
        }
    }
    out
}

/// `text` with [`TOKEN`] turned into `drive` (`E:`).
pub fn unpack_with<'a>(drive: &str, text: &'a str) -> Cow<'a, str> {
    if text.contains(TOKEN) {
        Cow::Owned(text.replace(TOKEN, drive))
    } else {
        Cow::Borrowed(text)
    }
}

/// What to write in `path`: its text with the drive of the program as [`TOKEN`] when it is one of
/// the player's own files.
pub fn pack<'a>(path: &Path, text: &'a str) -> Cow<'a, str> {
    match drive() {
        Some(d) if packs(path) => pack_with(d, text),
        _ => Cow::Borrowed(text),
    }
}

/// What was read from a file the player keeps: [`TOKEN`] turned into the drive it runs from now.
pub fn unpack(text: &str) -> Cow<'_, str> {
    match drive() {
        Some(d) => unpack_with(d, text),
        None => Cow::Borrowed(text),
    }
}

/// The text of one of the player's own files, with the drive of the program put back.
pub fn read_text(path: &Path) -> std::io::Result<String> {
    let text = std::fs::read_to_string(path)?;
    Ok(unpack(&text).into_owned())
}

/// The name of the folder beside the program that holds music to carry along.
pub const MUSIC_FOLDER: &str = "PortableMusic";

/// What `put_music_here.txt` says.
const MUSIC_NOTE: &str = "PortableMusic
=============

Put your music in this folder: MP3 files (or any other format the player supports) and
folders with music, as many levels deep as you like.

When tr3wave starts it looks in this folder, and if there is music in it a folder called
PortableMusic shows up at the bottom of the left column, with everything you put here.

The player reads the music from the folder it lives in, so you can copy the whole tr3wave
folder to a USB stick and play it on any Windows computer, with all your settings.

To hide the folder from the column: Tools > Folders and groups > Also in the column.
That only hides it; nothing is deleted from the stick.
";

/// The folder for music to carry along: `PortableMusic` beside the program.
pub fn music_dir() -> Option<std::path::PathBuf> {
    if let Some(dir) = MUSIC_DIR_FOR_TESTS.with(|d| d.borrow().clone()) {
        return Some(dir);
    }
    Some(std::env::current_exe().ok()?.parent()?.join(MUSIC_FOLDER))
}

thread_local! {
    static MUSIC_DIR_FOR_TESTS: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Puts the music folder somewhere else for the calling thread (for tests); `None` gives it back.
pub fn set_music_dir_for_tests(dir: Option<std::path::PathBuf>) {
    MUSIC_DIR_FOR_TESTS.with(|d| *d.borrow_mut() = dir);
}

/// Makes the folder `dir` and the note in it when they are not there. Nothing is done where
/// the place cannot be written to.
pub fn ensure_music_dir(dir: &Path) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let note = dir.join("put_music_here.txt");
    if !note.exists() {
        // With Windows line ends, for Notepad.
        let _ = std::fs::write(note, MUSIC_NOTE.replace('\n', "\r\n"));
    }
}

/// Whether there is a music file in `dir` or in a folder inside it (a few levels down).
pub fn has_music(dir: &Path) -> bool {
    fn look(dir: &Path, depth: u32) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else { return false };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if depth > 0 && look(&path, depth - 1) {
                    return true;
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| crate::audio_extensions().any(|x| x.eq_ignore_ascii_case(e)))
            {
                return true;
            }
        }
        false
    }
    look(dir, 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_on_the_drive_of_the_program_is_kept_without_the_letter() {
        let text = "E:\\Music\\a.mp3\ne:/music/b.mp3\nD:\\Other\\c.mp3\nfolder|0||E:\\Music";
        let packed = pack_with("E:", text);
        assert_eq!(packed, "%DRIVE%\\Music\\a.mp3\n%DRIVE%/music/b.mp3\nD:\\Other\\c.mp3\nfolder|0||%DRIVE%\\Music");
        assert_eq!(unpack_with("F:", &packed), "F:\\Music\\a.mp3\nF:/music/b.mp3\nD:\\Other\\c.mp3\nfolder|0||F:\\Music");
        assert_eq!(unpack_with("E:", &packed).to_lowercase(), text.replace("e:/", "E:/").to_lowercase());
    }

    #[test]
    fn text_without_the_drive_is_left_alone() {
        assert!(matches!(pack_with("E:", "no paths here"), Cow::Borrowed(_)));
        assert!(matches!(unpack_with("E:", "no paths here"), Cow::Borrowed(_)));
    }

    #[test]
    fn only_the_players_own_files_are_packed() {
        assert!(packs(Path::new(r"C:\x\tr3wave.ini")) && packs(Path::new("history.txt")));
        assert!(!packs(Path::new("My Playlist.m3u8")) && !packs(Path::new("Playlist_3tracks.m3u")));
    }

    #[test]
    fn the_music_folder_is_made_with_its_note_and_music_in_it_is_found() {
        let dir = std::env::temp_dir().join(format!("tr3wave-music-{}", std::process::id())).join(MUSIC_FOLDER);
        ensure_music_dir(&dir);
        let note = dir.join("put_music_here.txt");
        assert!(std::fs::read_to_string(&note).unwrap().contains("USB stick"), "the note explains it");
        std::fs::write(&note, "mine").unwrap();
        ensure_music_dir(&dir);
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "mine", "a note that is there stays");
        assert!(!has_music(&dir), "the note is not music");
        std::fs::create_dir_all(dir.join("Album").join("CD 1")).unwrap();
        std::fs::write(dir.join("Album").join("cover.jpg"), b"x").unwrap();
        assert!(!has_music(&dir), "a picture is not music");
        std::fs::write(dir.join("Album").join("CD 1").join("01 Song.MP3"), b"x").unwrap();
        assert!(has_music(&dir), "a song in a folder in a folder");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn the_drive_is_the_letter_of_the_path() {
        assert_eq!(drive_of(Path::new(r"e:\Programs\tr3wave\tr3wave.exe")).as_deref(), Some("E:"));
        assert_eq!(drive_of(Path::new(r"\\?\F:\x.exe")).as_deref(), Some("F:"));
        assert_eq!(drive_of(Path::new("/usr/bin/tr3wave")), None);
    }

    #[test]
    fn an_own_file_is_written_with_the_token_and_read_back_with_the_drive() {
        let Some(d) = drive() else { return };
        let dir = std::env::temp_dir().join(format!("tr3wave-pack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (own, other) = (dir.join("history.txt"), dir.join("My Playlist.m3u8"));
        let line = format!("{d}\\Music\\a.mp3\n");
        crate::config::write_atomic(&own, line.as_bytes()).unwrap();
        crate::config::write_atomic(&other, line.as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(&own).unwrap(), "%DRIVE%\\Music\\a.mp3\n", "kept without the letter");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), line, "a playlist for other programs is as it was");
        assert_eq!(read_text(&own).unwrap(), line, "read with the drive it runs from");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
