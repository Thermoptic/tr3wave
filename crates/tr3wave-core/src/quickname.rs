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

/// A name for a playlist, made up from its tracks (`(title shown, where the file is)`): the artist
/// that comes back most, two that share it, or else the folder they are in. A few words.
pub fn generate(tracks: &[(String, String)]) -> String {
    if tracks.is_empty() {
        return String::new();
    }
    let mut count: HashMap<String, (usize, String)> = HashMap::new();
    for (title, _) in tracks {
        if let Some(artist) = artist_of(title) {
            let entry = count.entry(artist.to_lowercase()).or_insert((0, artist));
            entry.0 += 1;
        }
    }
    let mut artists: Vec<(usize, String)> = count.into_values().collect();
    artists.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let total = tracks.len();
    let share = |n: usize| n * 100 / total;
    let name = match artists.as_slice() {
        [(n, a), ..] if share(*n) >= 60 => format!("{a} Mix"),
        [(n1, a), (n2, b), ..] if share(n1 + n2) >= 70 => format!("{a} and {b}"),
        [(_, a), (_, b), (_, c), ..] if share(artists.iter().take(3).map(|x| x.0).sum()) >= 50 => format!("{a}, {b} and {c}"),
        _ => match common_folder(tracks) {
            Some(folder) => folder,
            None => "Mixed Tracks".to_string(),
        },
    };
    clean(&name)
}

/// The artist of a title shown as `Artist - Title` (a track number in front of it is dropped).
fn artist_of(title: &str) -> Option<String> {
    let (artist, _) = title.split_once(" - ")?;
    let artist = artist.trim().trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ' ' | '-' | '_')).trim();
    (!artist.is_empty()).then(|| artist.to_string())
}

/// The name of the folder all the tracks are in, when they are in one.
fn common_folder(tracks: &[(String, String)]) -> Option<String> {
    let folder = |location: &str| -> Option<String> {
        if location.contains("://") {
            return None;
        }
        let parent = std::path::Path::new(location).parent()?;
        Some(parent.to_string_lossy().to_lowercase())
    };
    let first = folder(&tracks[0].1)?;
    if !tracks.iter().all(|(_, l)| folder(l).as_deref() == Some(first.as_str())) {
        return None;
    }
    let name = std::path::Path::new(&tracks[0].1).parent()?.file_name()?.to_string_lossy().replace(['_', '.'], " ");
    let name = name.trim().to_string();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts { tracks: 11, length_ms: 3_647_000, when: (2026, 12, 3, 14, 32), generated: "Air Mix".into() }
    }

    fn t(title: &str, location: &str) -> (String, String) {
        (title.to_string(), location.to_string())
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
    fn a_name_has_nothing_a_file_cannot_have() {
        assert_eq!(clean("AC/DC: Live?"), "ACDC Live");
        assert_eq!(clean("Name. "), "Name");
        assert_eq!(clean(&"x".repeat(200)).len(), 80);
        let facts = Facts { generated: "AC/DC Mix".into(), ..facts() };
        assert_eq!(build(&[Part::Generate], 0, &facts), "ACDC Mix");
    }
}
