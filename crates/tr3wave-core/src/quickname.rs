//! The name of the file "Save Quick Playlist" writes: built from the parts the user picked
//! (Preferences > Media Library > Playlist filename format), in the order they were put in.

use std::collections::HashMap;

/// One part of a quick playlist's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The plain word `Playlist`.
    Word,
    /// How many tracks: `11tracks`.
    Tracks,
    /// The day it was saved: `03-12-2026`.
    Date,
    /// The time of day: `14-32`.
    Time,
    /// How long it plays: `1h00m`, or `45m30s` when it is shorter than an hour.
    Length,
    /// A name made up from the tracks in it (`%generatename%`): a few words.
    Generate,
}

impl Part {
    /// Every part, in the order they are offered.
    pub const ALL: [Part; 6] = [Part::Generate, Part::Word, Part::Date, Part::Time, Part::Tracks, Part::Length];

    /// The word it is kept as in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Part::Word => "playlist",
            Part::Tracks => "tracks",
            Part::Date => "date",
            Part::Time => "time",
            Part::Length => "length",
            Part::Generate => "generatename",
        }
    }

    /// What the settings page calls it.
    pub fn label(self) -> &'static str {
        match self {
            Part::Word => "The word Playlist",
            Part::Tracks => "Number of tracks",
            Part::Date => "Date",
            Part::Time => "Time",
            Part::Length => "Total length",
            Part::Generate => "Generate name",
        }
    }

    pub fn from_id(id: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|p| p.id() == id.trim().trim_matches('%').to_lowercase())
    }
}

/// The parts kept in a setting `a,b,c`, in order; words nobody knows, and a part said twice, are left out.
pub fn parse_format(text: &str) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    for part in text.split(',').filter_map(Part::from_id) {
        if !out.contains(&part) {
            out.push(part);
        }
    }
    out
}

/// The parts written for the settings file.
pub fn format_text(parts: &[Part]) -> String {
    parts.iter().map(|p| p.id()).collect::<Vec<_>>().join(",")
}

/// What goes between the parts: `_`, `-`, a space or nothing, by the number kept in the settings.
pub fn separator(n: i32) -> &'static str {
    match n {
        1 => "-",
        2 => " ",
        3 => "",
        _ => "_",
    }
}

/// What a name is made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub tracks: usize,
    pub length_ms: u64,
    /// Year, month, day, hour and minute, local time.
    pub when: (i32, u32, u32, u32, u32),
    /// What `%generatename%` says.
    pub generated: String,
}

impl Facts {
    /// An example of a playlist saved at `when`, for the preview in Preferences.
    pub fn example(when: (i32, u32, u32, u32, u32)) -> Facts {
        Facts { tracks: 11, length_ms: 3_647_000, when, generated: "Air Mix".into() }
    }
}

/// The name, without `.m3u`. With no part chosen it is `Playlist`. A part that makes nothing
/// (a name that could not be made up) is left out.
pub fn build(parts: &[Part], sep: i32, facts: &Facts) -> String {
    let words: Vec<String> = parts
        .iter()
        .map(|p| match p {
            Part::Word => "Playlist".to_string(),
            Part::Tracks => format!("{}tracks", facts.tracks),
            Part::Date => format!("{:02}-{:02}-{:04}", facts.when.2, facts.when.1, facts.when.0),
            Part::Time => format!("{:02}-{:02}", facts.when.3, facts.when.4),
            Part::Length => length_text(facts.length_ms),
            Part::Generate => facts.generated.clone(),
        })
        .filter(|w| !w.is_empty())
        .collect();
    let name = clean(&words.join(separator(sep)));
    if name.is_empty() {
        "Playlist".into()
    } else {
        name
    }
}

/// `1h00m` for an hour or more, else `45m30s`.
pub fn length_text(ms: u64) -> String {
    let secs = ms / 1000;
    if secs >= 3600 {
        format!("{}h{:02}m", secs / 3600, secs % 3600 / 60)
    } else {
        format!("{}m{:02}s", secs / 60, secs % 60)
    }
}

/// A name a file can have: no characters Windows will not take, no dots or spaces at the end, not too long.
pub fn clean(name: &str) -> String {
    let kept: String =
        name.chars().filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()).collect();
    let kept = kept.trim().trim_end_matches(['.', ' ']).to_string();
    kept.chars().take(80).collect::<String>().trim_end().to_string()
}

/// What a track tells about itself, for making up a name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Track {
    /// The title as the playlist shows it (`Artist - Title` when nothing better is known).
    pub shown: String,
    /// Where the file is.
    pub location: String,
    /// From the tags, when they have been read.
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub year: Option<String>,
}

/// Folders that say nothing about what is in them.
const PLAIN_FOLDERS: [&str; 16] = [
    "music",
    "musik",
    "musique",
    "songs",
    "song",
    "audio",
    "mp3",
    "mp3s",
    "my music",
    "downloads",
    "download",
    "desktop",
    "documents",
    "temp",
    "tmp",
    "new folder",
];

/// A name for a playlist, made up from its tracks. It looks for what most of them share, in this
/// order: an album, the artist that comes back most, two or three artists that share the list, a
/// genre (with the decade), the decade, the folder they are in; else it says they are mixed.
pub fn generate(tracks: &[Track]) -> String {
    if tracks.is_empty() {
        return String::new();
    }
    let total = tracks.len();
    let share = |n: usize| n * 100 / total;
    let artists = ranked(tracks.iter().filter_map(artist_of));
    let album = dominant(tracks.iter().filter_map(|t| t.album.as_deref().map(str::trim).filter(|a| !a.is_empty()).map(String::from)));
    let decade = dominant(tracks.iter().filter_map(|t| decade_of(t.year.as_deref()?)));
    let genre = dominant(tracks.iter().filter_map(|t| t.genre.as_deref().map(str::trim).filter(|g| !g.is_empty()).map(String::from)));
    let name = match artists.as_slice() {
        [(n, a), ..] if share(*n) >= 60 => match &album {
            Some((album, k)) if share(*k) >= 80 => format!("{a} {album}"),
            _ => format!("{a} Mix"),
        },
        _ if album.as_ref().is_some_and(|(_, k)| share(*k) >= 80) => album.as_ref().map(|(a, _)| a.clone()).unwrap_or_default(),
        [(n1, a), (n2, b), ..] if share(n1 + n2) >= 70 => format!("{a} and {b}"),
        [(_, a), (_, b), (_, c), ..] if share(artists.iter().take(3).map(|x| x.0).sum()) >= 50 => format!("{a}, {b} and {c}"),
        _ => match (&genre, &decade) {
            (Some((genre, k)), decade) if share(*k) >= 60 => match decade {
                Some((d, n)) if share(*n) >= 60 => format!("{d} {genre} Mix"),
                _ => format!("{genre} Mix"),
            },
            (_, Some((d, n))) if share(*n) >= 60 => format!("{d} Mix"),
            _ => common_folder(tracks).unwrap_or_else(|| "Mixed Tracks".to_string()),
        },
    };
    clean(&name)
}

/// The artist of a track: from its tags, else from a title shown as `Artist - Title` (a track
/// number in front of it is dropped).
fn artist_of(t: &Track) -> Option<String> {
    if let Some(a) = t.artist.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        return Some(a.to_string());
    }
    let (artist, _) = t.shown.split_once(" - ")?;
    let artist = artist.trim().trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ' ' | '-' | '_')).trim();
    (!artist.is_empty()).then(|| artist.to_string())
}

/// `90s` for a year in the nineties; None for something that is not a year.
fn decade_of(year: &str) -> Option<String> {
    let y: u32 = year.trim().get(..4)?.parse().ok()?;
    (1900..2100).contains(&y).then(|| format!("{:02}s", y % 100 / 10 * 10))
}

/// The values by how often they come, the most often first (a tie: by name); case is ignored.
fn ranked(values: impl Iterator<Item = String>) -> Vec<(usize, String)> {
    let mut count: HashMap<String, (usize, String)> = HashMap::new();
    for v in values {
        count.entry(v.to_lowercase()).or_insert((0, v)).0 += 1;
    }
    let mut v: Vec<(usize, String)> = count.into_values().collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    v
}

/// The value that comes most often, and how many times.
fn dominant(values: impl Iterator<Item = String>) -> Option<(String, usize)> {
    ranked(values).into_iter().next().map(|(n, v)| (v, n))
}

/// The name of the folder all the tracks are in, when there is one and it says something.
fn common_folder(tracks: &[Track]) -> Option<String> {
    let folder = |location: &str| -> Option<String> {
        if location.contains("://") {
            return None;
        }
        Some(std::path::Path::new(location).parent()?.to_string_lossy().to_lowercase())
    };
    let first = folder(&tracks[0].location)?;
    if !tracks.iter().all(|t| folder(&t.location).as_deref() == Some(first.as_str())) {
        return None;
    }
    let name = std::path::Path::new(&tracks[0].location).parent()?.file_name()?.to_string_lossy().replace(['_', '.'], " ");
    let name = name.trim().to_string();
    (!name.is_empty() && !PLAIN_FOLDERS.contains(&name.to_lowercase().as_str())).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts { tracks: 11, length_ms: 3_647_000, when: (2026, 12, 3, 14, 32), generated: "Air Mix".into() }
    }

    fn t(title: &str, location: &str) -> Track {
        Track { shown: title.to_string(), location: location.to_string(), ..Track::default() }
    }

    fn tagged(artist: &str, album: &str, genre: &str, year: &str) -> Track {
        let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
        Track {
            shown: "x".into(),
            location: "/m/x.mp3".into(),
            artist: some(artist),
            album: some(album),
            genre: some(genre),
            year: some(year),
        }
    }

    #[test]
    fn the_name_is_the_parts_in_their_order_with_the_separator_between() {
        let f = facts();
        assert_eq!(build(&[Part::Word, Part::Tracks, Part::Date], 0, &f), "Playlist_11tracks_03-12-2026", "how it has always been written");
        assert_eq!(build(&[Part::Generate, Part::Date], 0, &f), "Air Mix_03-12-2026", "the made-up name first when it is first");
        assert_eq!(build(&[Part::Date, Part::Time, Part::Length], 1, &f), "03-12-2026-14-32-1h00m");
        assert_eq!(build(&[Part::Generate, Part::Tracks], 2, &f), "Air Mix 11tracks");
        assert_eq!(build(&[Part::Word, Part::Tracks], 3, &f), "Playlist11tracks");
        assert_eq!(build(&[], 0, &f), "Playlist", "no part: a name all the same");
        let none = Facts { generated: String::new(), ..f };
        assert_eq!(build(&[Part::Generate, Part::Word], 0, &none), "Playlist", "a name that could not be made up is left out");
    }

    #[test]
    fn the_parts_are_kept_as_words_and_read_back() {
        let parts = [Part::Generate, Part::Date, Part::Tracks];
        assert_eq!(format_text(&parts), "generatename,date,tracks");
        assert_eq!(parse_format("generatename,date,tracks"), parts);
        assert_eq!(parse_format("%generatename%, DATE ,date,nonsense,tracks"), parts, "any case, once each, no strangers");
        assert!(parse_format("").is_empty());
        assert_eq!(length_text(45_000), "0m45s");
        assert_eq!(length_text(2_730_000), "45m30s");
        assert_eq!(length_text(3_660_000), "1h01m");
    }

    #[test]
    fn a_made_up_name_has_a_few_words_from_the_tracks() {
        let air: Vec<_> = (0..5).map(|i| t(&format!("Air - Song {i}"), &format!("/m/air/{i}.mp3"))).collect();
        assert_eq!(generate(&air), "Air Mix");
        let mut two = air.clone();
        two.truncate(3);
        two.extend((0..3).map(|i| t(&format!("01 Justice - Track {i}"), &format!("/m/j/{i}.mp3"))));
        assert_eq!(generate(&two), "Air and Justice", "two that share it, a track number in front is dropped");
        let three = vec![t("A - 1", "/a/1"), t("B - 1", "/b/1"), t("C - 1", "/c/1")];
        assert_eq!(generate(&three), "A, B and C");
        let many: Vec<_> = (0..12).map(|i| t(&format!("Artist {i} - Song"), &format!("/m/{i}/x.mp3"))).collect();
        assert_eq!(generate(&many), "Mixed Tracks");
        let folder = vec![t("no artist here", "/music/Summer_Hits/1.mp3"), t("nor here", "/music/Summer_Hits/2.mp3")];
        assert_eq!(generate(&folder), "Summer Hits", "no artists: the folder they are in");
        assert_eq!(generate(&[]), "");
    }

    #[test]
    fn the_tags_are_used_and_a_folder_that_says_nothing_is_not() {
        // Everything in D:\Music: the folder says nothing, the tags do.
        let loose = |n: u32| Track { shown: format!("song {n}"), location: format!("D:\\Music\\{n}.mp3"), ..Track::default() };
        let nothing: Vec<_> = (0..4).map(loose).collect();
        assert_eq!(generate(&nothing), "Mixed Tracks", "not \"Music\"");
        let rock: Vec<_> =
            (0..5).map(|i| Track { genre: Some("Electronic".into()), year: Some(format!("199{i}-05-01")), ..loose(i) }).collect();
        assert_eq!(generate(&rock), "90s Electronic Mix");
        let decade_only: Vec<_> = (0..4).map(|i| Track { year: Some("2004".into()), ..loose(i) }).collect();
        assert_eq!(generate(&decade_only), "00s Mix");
        let album: Vec<_> = (0..5).map(|i| Track { artist: Some("Justice".into()), album: Some("Cross".into()), ..loose(i) }).collect();
        assert_eq!(generate(&album), "Justice Cross", "one artist, one album");
        let tags: Vec<_> = (0..4).map(|_| tagged("Daft Punk", "", "", "")).collect();
        assert_eq!(generate(&tags), "Daft Punk Mix", "the artist from the tag, with no \" - \" in the title");
        let an_album: Vec<_> = ["A", "B", "C", "D", "E", "F"]
            .iter()
            .map(|a| Track { artist: Some(a.to_string()), album: Some("Compilation".into()), ..loose(1) })
            .collect();
        assert_eq!(generate(&an_album), "Compilation", "many artists on one album: the album");
    }

    #[test]
    fn a_name_has_nothing_a_file_cannot_have() {
        assert_eq!(clean("AC/DC: Live?"), "ACDC Live");
        assert_eq!(clean("Name. "), "Name");
        assert_eq!(clean(&"x".repeat(200)).len(), 80);
        let facts = Facts { generated: "AC/DC Mix".into(), ..facts() };
        assert_eq!(build(&[Part::Generate], 0, &facts), "ACDC Mix");
    }
}
