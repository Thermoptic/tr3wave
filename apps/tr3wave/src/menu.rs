//! The items of the menus: what they say and what they do.

use crate::dialogs::DialogKind;
use tr3wave_core::Command;

#[derive(Debug, Clone)]
pub enum MenuAction {
    Cmd(Command),
    EqBands(bool),
    EqLimiter,
    ReplayGain(Option<i32>),
    EqPreset(usize, bool),
    EqDialog(DialogKind),
    PlaySelected,
    PlayBookmark(usize),
}

#[derive(Debug, Clone)]
pub struct MenuItem {
    pub label: String,
    pub accel: String,
    pub action: Option<MenuAction>,
    pub checked: bool,
    pub sub: Vec<MenuItem>,
    pub separator: bool,
}

impl MenuItem {
    pub fn action(label: &str, accel: &str, action: MenuAction) -> Self {
        Self { label: label.into(), accel: accel.into(), action: Some(action), checked: false, sub: vec![], separator: false }
    }
    pub fn cmd(label: &str, accel: &str, c: Command) -> Self {
        Self::action(label, accel, MenuAction::Cmd(c))
    }
    pub fn sub(label: &str, items: Vec<MenuItem>) -> Self {
        Self { label: label.into(), accel: String::new(), action: None, checked: false, sub: items, separator: false }
    }
    pub fn label(label: &str) -> Self {
        Self { label: label.into(), accel: String::new(), action: None, checked: false, sub: vec![], separator: false }
    }
    pub fn sep() -> Self {
        Self { label: String::new(), accel: String::new(), action: None, checked: false, sub: vec![], separator: true }
    }
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }
    pub fn enabled(&self) -> bool {
        !self.separator && (self.action.is_some() || !self.sub.is_empty())
    }
}

pub const FONT_PX: u32 = 12;
