//! The search bar at the bottom of a column (the J key): you type, and the column shows only what
//! matches. Enter, Shift+Enter and the arrow keys work as they do without the bar (Enter plays or opens
//! the pick, Shift+Enter adds it to the playlist); the Jump button goes to the pick and plays it, and the
//! whole list comes back; Esc closes the bar.
//!
//! This file holds what is common to the three columns: which column, the text, and what a key
//! means. How each column filters and draws itself is in the column's own file.

use crate::widgets::Key;

/// The three columns that can be searched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Col {
    /// ROOTWIN, the folders added.
    Tree,
    /// FOLDERWIN, the contents of the folder picked.
    Contents,
    /// PLAYLISTWIN.
    Playlist,
}

/// The height of the bar itself.
pub const BAR_H: i32 = 34;
/// The room the bar takes at the bottom of its column: the bar and the gap above it.
pub const FIND_H: i32 = BAR_H + 8;
/// The width of the Jump button at the right end of the bar.
pub const BUTTON_W: i32 = 64;

/// The search that is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Find {
    pub col: Col,
    pub text: String,
}

/// What a key did to the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    /// Nothing for the search; the key is not one it knows.
    None,
    /// The text changed: the column must filter again.
    Edited,
    /// The pick moves (arrow keys, Page keys, Home and End).
    Move(Key),
    /// Enter: what Enter does to the pick without the bar (the bar stays open).
    Enter,
    /// Escape: close the search and leave things as they were.
    Close,
}

impl Find {
    pub fn new(col: Col) -> Find {
        Find { col, text: String::new() }
    }

    /// A key typed while the search is open.
    pub fn key(&mut self, key: Key) -> Out {
        match key {
            Key::Char(c) if !c.is_control() => {
                self.text.push(c);
                Out::Edited
            }
            Key::Backspace => match self.text.pop() {
                Some(_) => Out::Edited,
                None => Out::None,
            },
            Key::Escape => Out::Close,
            Key::Enter => Out::Enter,
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End => Out::Move(key),
            _ => Out::None,
        }
    }
}

/// Whether `title` has every word of `query` in it, in any case; an empty query matches all.
pub fn words_match(title: &str, query: &str) -> bool {
    let title = title.to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| title.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_typed_backspace_takes_one_back_enter_is_passed_on_and_escape_ends_it() {
        let mut f = Find::new(Col::Playlist);
        assert_eq!(f.key(Key::Char('a')), Out::Edited);
        assert_eq!(f.key(Key::Char(' ')), Out::Edited);
        assert_eq!(f.key(Key::Char('b')), Out::Edited);
        assert_eq!(f.text, "a b");
        assert_eq!(f.key(Key::Backspace), Out::Edited);
        assert_eq!(f.text, "a ");
        assert_eq!(f.key(Key::Down), Out::Move(Key::Down));
        assert_eq!(f.key(Key::Enter), Out::Enter);
        assert_eq!(f.key(Key::Escape), Out::Close);
        assert_eq!(f.key(Key::Char('\n')), Out::None, "a control character is not text");
        assert_eq!(f.key(Key::Tab), Out::None);
        let mut empty = Find::new(Col::Tree);
        assert_eq!(empty.key(Key::Backspace), Out::None, "nothing to take back");
    }

    #[test]
    fn a_title_matches_when_it_has_every_word_in_any_case() {
        assert!(words_match("Air - Sing Sang Sung", "sang air"));
        assert!(words_match("Air - Sing Sang Sung", "  "));
        assert!(!words_match("Air - Sing Sang Sung", "air love"));
    }
}
