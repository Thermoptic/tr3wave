//! tr3wave's own dialogs (Preferences, File info, Jump to file, …) as windows
//! of the one-window player. The dialogs themselves are `panels.rs`; this
//! gives each a window with round corners and no title bar, draws its form into it
//! and passes the mouse and keys on.

use crate::font::Font;
use crate::model::Model;
use crate::panels::{Panel, PanelKind};
use crate::pen::{dialog, screen, Pen};
use crate::platform::Surface;
use crate::scale::Scale;
use crate::shell::WINDOW_RADIUS;
use crate::widgets::{Event, Key as FormKey};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tr3wave_draw::Bitmap;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

/// One dialog in its window.
pub struct PanelHost {
    pub window: Arc<Window>,
    surface: Surface,
    pub panel: Panel,
    frame: Bitmap,
    /// The size the form is drawn at, in percent.
    pct: i32,
    /// The mouse, in the form's dialog pixels.
    cursor: (i32, i32),
    last_click: Option<(Instant, (i32, i32))>,
    /// When the window was made.
    opened: Instant,
}

/// A letter typed this soon after a window opens is the key that opened it, not the user typing.
const LEAK_WINDOW: Duration = Duration::from_millis(300);

fn is_leak(key: &FormKey, age: Duration) -> bool {
    matches!(key, FormKey::Char(_)) && age < LEAK_WINDOW
}

/// What a window event did to the dialog.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    /// The dialog is done: its window closes.
    Closed,
}

/// The keys a form understands.
fn form_key(key: &Key, text: Option<&str>, with_modifier: bool) -> Option<FormKey> {
    Some(match key {
        Key::Named(n) => match n {
            NamedKey::Enter => FormKey::Enter,
            NamedKey::Escape => FormKey::Escape,
            NamedKey::Tab => FormKey::Tab,
            NamedKey::Backspace => FormKey::Backspace,
            NamedKey::Delete => FormKey::Delete,
            NamedKey::ArrowLeft => FormKey::Left,
            NamedKey::ArrowRight => FormKey::Right,
            NamedKey::ArrowUp => FormKey::Up,
            NamedKey::ArrowDown => FormKey::Down,
            NamedKey::Home => FormKey::Home,
            NamedKey::End => FormKey::End,
            NamedKey::PageUp => FormKey::PageUp,
            NamedKey::PageDown => FormKey::PageDown,
            NamedKey::Space if !with_modifier => FormKey::Char(' '),
            _ => return None,
        },
        _ if with_modifier => return None,
        _ => FormKey::Char(text?.chars().next()?),
    })
}

impl PanelHost {
    /// Opens the dialog `kind` in a window of its own, unless one is open already.
    pub fn open(event_loop: &ActiveEventLoop, kind: PanelKind, model: &Model, font: &mut Font, scale: f64) -> Option<PanelHost> {
        let panel = Panel::open(kind, model);
        let pct = ((scale * 100.0).round() as i32).clamp(100, 300);
        let (w, h) = (screen(pct, panel.form().w), screen(pct, panel.form().h));
        let attributes = Window::default_attributes()
            .with_title(panel.title())
            // No title bar of the system: round corners, as the player has, and a press on bare
            // background moves the window.
            .with_decorations(false)
            .with_transparent(true)
            .with_window_icon(crate::logo::small())
            .with_inner_size(PhysicalSize::new(w as u32, h as u32))
            .with_resizable(false);
        let window = Arc::new(event_loop.create_window(attributes).ok()?);
        let surface = Surface::soft(&window).ok()?;
        let mut host = PanelHost {
            window,
            surface,
            panel,
            frame: Bitmap::new(w, h, 0),
            pct,
            cursor: (0, 0),
            last_click: None,
            opened: Instant::now(),
        };
        host.render(font, model.settings().menu_font_px);
        Some(host)
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// Draws the form, in a window as big as the form now needs.
    /// `text_px` is the size of the text, the player's "Menu size".
    pub fn render(&mut self, font: &mut Font, text_px: i32) {
        self.pct = ((self.window.scale_factor() * 100.0).round() as i32).clamp(100, 300);
        let form = self.panel.form();
        let (w, h) = (screen(self.pct, form.w), screen(self.pct, form.h));
        if (w, h) != (self.frame.w, self.frame.h) {
            self.frame = Bitmap::new(w, h, 0);
            let _ = self.window.request_inner_size(PhysicalSize::new(w as u32, h as u32));
        }
        crate::pen::set_size(text_px);
        self.panel.form().draw(&mut Pen::new(&mut self.frame, font, self.pct));
        crate::pen::set_size(crate::menu::FONT_PX as i32);
        // The window's own edge, with the corners the present step makes round.
        let radius = screen(self.pct, WINDOW_RADIUS);
        let edge = tr3wave_draw::bitmap::mix(crate::theme::WINDOW(), crate::theme::TEXT(), 0.24);
        crate::gfx::stroke_round(&mut self.frame, 0, 0, w, h, radius, screen(self.pct, 1).max(1), edge);
        let frame = &self.frame;
        self.surface.present((frame.w, frame.h), |buf| {
            Scale::ONE.present(frame, buf, frame.w as usize, frame.h as usize);
            crate::gfx::round_corners(buf, frame.w as usize, frame.h as usize, radius);
        });
    }

    /// An event for the dialog's window.
    pub fn event(&mut self, ev: WindowEvent, mods: ModifiersState, model: &mut Model, font: &mut Font) -> Outcome {
        let (x, y) = self.cursor;
        // A shortcut waiting for its keys takes the key as it is.
        if let WindowEvent::KeyboardInput { event, .. } = &ev {
            if let (ElementState::Pressed, PhysicalKey::Code(code)) = (event.state, event.physical_key) {
                if self.panel.raw_key(code, (mods.control_key(), mods.shift_key(), mods.alt_key()), model) {
                    self.render(font, model.settings().menu_font_px);
                    return Outcome::Open;
                }
            }
        }
        let form = self.panel.form_mut();
        let out = match ev {
            WindowEvent::CloseRequested => Event::Cancel,
            WindowEvent::RedrawRequested | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Resized(_) => {
                self.render(font, model.settings().menu_font_px);
                return Outcome::Open;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (dialog(self.pct, position.x as i32), dialog(self.pct, position.y as i32));
                let dragged = self.panel.form_mut().drag(self.cursor.0, self.cursor.1);
                if self.panel.mouse_drag(self.cursor.0, self.cursor.1) || dragged {
                    self.render(font, model.settings().menu_font_px);
                }
                return Outcome::Open;
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let now = Instant::now();
                let double = self.last_click.is_some_and(|(t, at)| now - t < Duration::from_millis(400) && at == (x, y));
                self.last_click = Some((now, (x, y)));
                let bare = form.is_bare(x, y);
                let ev = form.mouse_down(x, y, double);
                self.panel.mouse_press(x, y);
                if bare {
                    // Nothing there to press: the window follows the mouse.
                    let _ = self.window.drag_window();
                }
                ev
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                let ev = form.mouse_up(x, y);
                self.panel.mouse_release();
                ev
            }
            WindowEvent::MouseWheel { delta, .. } => form.wheel_at(
                x,
                y,
                match delta {
                    MouseScrollDelta::LineDelta(_, y) => y.round() as i32,
                    MouseScrollDelta::PixelDelta(p) => (p.y / 20.0).round() as i32,
                },
            ),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match form_key(&event.logical_key, event.text.as_deref(), mods.control_key() || mods.alt_key()) {
                    // The letter of the shortcut that opened the window arrives here too: left out.
                    Some(k) if is_leak(&k, self.opened.elapsed()) => return Outcome::Open,
                    Some(k) => form.key(k),
                    None => return Outcome::Open,
                }
            }
            _ => return Outcome::Open,
        };
        if !self.panel.handle(out, model) {
            return Outcome::Closed;
        }
        self.render(font, model.settings().menu_font_px);
        Outcome::Open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dialog drawn at x1 with the light look, the way its window shows it.
    fn drawn(kind: PanelKind, page: Option<usize>) -> Bitmap {
        let mut model = Model::for_tests();
        model.settings_mut().row_gap = 5;
        let mut panel =
            if kind == PanelKind::Preferences { Panel::preferences_with_fixed_lists(&model) } else { Panel::open(kind, &model) };
        if let Some(n) = page {
            panel.form_mut().select_page(n);
        }
        let mut font = Font::load("Segoe UI");
        let form = panel.form();
        let mut frame = Bitmap::new(form.w, form.h, 0);
        form.draw(&mut Pen::new(&mut frame, &mut font, 100));
        frame
    }

    #[test]
    fn the_text_of_a_dialog_has_the_size_of_the_menu_size_setting() {
        let model = Model::for_tests();
        let dark = |px: i32| {
            let panel = Panel::open(PanelKind::Preferences, &model);
            let mut font = Font::load("Segoe UI");
            let form = panel.form();
            let mut frame = Bitmap::new(form.w, form.h, 0xffffff);
            crate::pen::set_size(px);
            form.draw(&mut Pen::new(&mut frame, &mut font, 100));
            crate::pen::set_size(crate::menu::FONT_PX as i32);
            (0..form.w)
                .flat_map(|x| (0..form.h).map(move |y| (x, y)))
                .map(|(x, y)| 255 - (frame.get(x, y).unwrap() & 0xff) as u64)
                .sum::<u64>()
        };
        assert!(dark(18) > dark(12), "bigger text puts more ink in the dialog");
    }

    #[test]
    fn the_dialogs_are_light_with_rounded_controls_and_an_orange_ok() {
        let frame = drawn(PanelKind::Preferences, Some(2));
        let form_w = frame.w;
        assert_eq!(frame.get(form_w - 5, 5), Some(crate::theme::WINDOW()), "the dialog is the window's colour");
        // The OK button is the default one: the accent, with a rounded corner.
        let mut orange = 0;
        for y in 0..frame.h {
            for x in 0..frame.w {
                orange += (frame.get(x, y) == Some(crate::theme::ACCENT())) as i32;
            }
        }
        assert!(orange > 500, "OK is orange, {orange} pixels");
        #[cfg(windows)]
        {
            crate::gfx::tests::check("dialog-preferences-playlist.png", &frame);
            crate::gfx::tests::check("dialog-preferences-interface.png", &drawn(PanelKind::Preferences, Some(0)));
            crate::gfx::tests::check("dialog-folders.png", &drawn(PanelKind::FolderEditor, None));
            for (n, name) in
                [(1, "font"), (3, "visualizer"), (4, "playback"), (5, "library"), (6, "desktop"), (7, "internet"), (8, "hotkeys")]
            {
                crate::gfx::tests::check(&format!("dialog-preferences-{name}.png"), &drawn(PanelKind::Preferences, Some(n)));
            }
            crate::gfx::tests::check("dialog-copy-device.png", &drawn(PanelKind::CopyToDevice, None));
            // With a folder and two files, named in the order of the playlist.
            let mut model = Model::for_tests();
            for f in ["Cargo.toml", "src/main.rs"] {
                model.playlist.push(tr3wave_core::playlist::Entry::new(format!("{}/{f}", env!("CARGO_MANIFEST_DIR"))));
            }
            model.settings_mut().copy_dir = r"E:\Music\Phone".into();
            model.settings_mut().copy_naming = 1;
            let panel = Panel::open(PanelKind::CopyToDevice, &model);
            let mut font = Font::load("Segoe UI");
            let mut frame = Bitmap::new(panel.form().w, panel.form().h, 0);
            panel.form().draw(&mut Pen::new(&mut frame, &mut font, 100));
            crate::gfx::tests::check("dialog-copy-device-filled.png", &frame);
        }
    }

    #[test]
    fn the_letter_that_opened_a_window_is_left_out_but_later_typing_and_control_keys_are_not() {
        let early = Duration::from_millis(20);
        assert!(is_leak(&FormKey::Char('j'), early), "the J of the shortcut");
        assert!(!is_leak(&FormKey::Char('j'), Duration::from_millis(900)), "typing a moment later");
        assert!(!is_leak(&FormKey::Backspace, early) && !is_leak(&FormKey::Escape, early), "keys that are not letters");
    }

    #[test]
    fn keys_become_form_keys_and_letters_need_no_modifier() {
        assert_eq!(form_key(&Key::Named(NamedKey::Enter), None, false), Some(FormKey::Enter));
        assert_eq!(form_key(&Key::Named(NamedKey::Space), None, false), Some(FormKey::Char(' ')));
        assert_eq!(form_key(&Key::Named(NamedKey::Space), None, true), None, "Ctrl+Space is no typing");
        assert_eq!(form_key(&Key::Character("a".into()), Some("a"), false), Some(FormKey::Char('a')));
        assert_eq!(form_key(&Key::Character("a".into()), Some("a"), true), None, "Ctrl+A is a shortcut, not a letter");
        assert_eq!(form_key(&Key::Named(NamedKey::F5), None, false), None);
    }
}
