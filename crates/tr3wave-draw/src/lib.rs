//! What the player draws with: a bitmap, rectangles, vector pictures from SVG,
//! mouse cursors and window shapes.

pub mod bitmap;
pub mod cursors;
pub mod mask;
pub mod rect;
pub mod svg;

pub use bitmap::{Bitmap, Rgba};
pub use cursors::{CursorImage, CursorKind};
pub use rect::Rect;
