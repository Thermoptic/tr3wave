//! The logo, a record on a transparent ground: the icon of the window and of
//! its taskbar button. The exe has it as a resource (`build.rs`), the tray and
//! the media card use the PNG files. All of them are drawn from
//! `assets/logo/tr3wave.svg` (and `tr3wave-small.svg` for the tiny sizes) by
//! `make_the_logo_files` below.

use winit::window::Icon;

static PNGS: [(i32, &[u8]); 5] = [
    (16, include_bytes!("../../../assets/logo/png/tr3wave-16.png")),
    (24, include_bytes!("../../../assets/logo/png/tr3wave-24.png")),
    (32, include_bytes!("../../../assets/logo/png/tr3wave-32.png")),
    (48, include_bytes!("../../../assets/logo/png/tr3wave-48.png")),
    (64, include_bytes!("../../../assets/logo/png/tr3wave-64.png")),
];
static PNG_32: &[u8] = include_bytes!("../../../assets/logo/png/tr3wave-32.png");
static PNG_64: &[u8] = include_bytes!("../../../assets/logo/png/tr3wave-64.png");

fn icon(png: &[u8]) -> Option<Icon> {
    let img = image::load_from_memory(png).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

/// Draws the logo `size` pixels square with its corner at `(x, y)`, from the nearest picture at least that big.
pub fn draw(frame: &mut tr3wave_draw::Bitmap, x: i32, y: i32, size: i32) {
    use std::sync::OnceLock;
    static DECODED: OnceLock<Vec<(i32, image::RgbaImage)>> = OnceLock::new();
    let pictures =
        DECODED.get_or_init(|| PNGS.iter().filter_map(|(n, png)| Some((*n, image::load_from_memory(png).ok()?.to_rgba8()))).collect());
    let Some((_, img)) = pictures.iter().find(|(n, _)| *n >= size).or(pictures.last()) else { return };
    let k = img.width() as f32 / size.max(1) as f32;
    for dy in 0..size {
        for dx in 0..size {
            // The average of the source pixels this pixel covers (a box), so a smaller drawing stays smooth.
            let (x0, x1) = ((dx as f32 * k).floor() as u32, (((dx + 1) as f32 * k).ceil() as u32).min(img.width()));
            let (y0, y1) = ((dy as f32 * k).floor() as u32, (((dy + 1) as f32 * k).ceil() as u32).min(img.height()));
            let (mut r, mut g, mut b, mut a, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in y0..y1.max(y0 + 1) {
                for sx in x0..x1.max(x0 + 1) {
                    let p = img.get_pixel(sx.min(img.width() - 1), sy.min(img.height() - 1));
                    let al = p[3] as f32 / 255.0;
                    (r, g, b, a, n) = (r + p[0] as f32 * al, g + p[1] as f32 * al, b + p[2] as f32 * al, a + al, n + 1.0);
                }
            }
            if a <= 0.0 {
                continue;
            }
            let color = ((r / a).round() as u32) << 16 | ((g / a).round() as u32) << 8 | (b / a).round() as u32;
            if let Some(under) = frame.get(x + dx, y + dy) {
                frame.set(x + dx, y + dy, tr3wave_draw::bitmap::mix(under, color, a / n));
            }
        }
    }
}

/// The icon for the title bar.
pub fn small() -> Option<Icon> {
    icon(PNG_32)
}

/// The icon for the taskbar and for Alt+Tab.
pub fn large() -> Option<Icon> {
    icon(PNG_64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use tr3wave_draw::svg::Svgs;
    use tr3wave_draw::Rect;

    const SIZES: [i32; 7] = [16, 24, 32, 48, 64, 128, 256];

    fn logo_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/logo")
    }

    /// An .ico of PNG images, each (size, data): a header, one directory entry each, then the data.
    fn ico(images: &[(i32, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend([0u8, 0, 1, 0]);
        out.extend((images.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * images.len() as u32;
        for (n, png) in images {
            let side = (*n % 256) as u8; // 0 stands for 256
            out.extend([side, side, 0, 0, 1, 0, 32, 0]);
            out.extend((png.len() as u32).to_le_bytes());
            out.extend(offset.to_le_bytes());
            offset += png.len() as u32;
        }
        for (_, png) in images {
            out.extend(png);
        }
        out
    }

    /// Redraws the PNG files and `tr3wave.ico` from the two SVGs:
    /// `cargo test -p tr3wave make_the_logo_files -- --ignored`.
    #[test]
    #[ignore = "writes the logo files in assets/logo"]
    fn make_the_logo_files() {
        let dir = logo_dir();
        let mut svgs = Svgs::default();
        let big = svgs.add(&std::fs::read(dir.join("tr3wave.svg")).unwrap(), None).unwrap();
        let small = svgs.add(&std::fs::read(dir.join("tr3wave-small.svg")).unwrap(), None).unwrap();
        std::fs::create_dir_all(dir.join("png")).unwrap();
        let mut images = Vec::new();
        for n in SIZES {
            // The small drawing has no grooves and no shine, which would be a smudge at 16 and 24.
            let picture = svgs.raster(if n <= 24 { small } else { big }, Rect { x: 0, y: 0, w: 256, h: 256 }, n, n).unwrap();
            // The pixels come premultiplied; PNG wants them straight.
            let rgba: Vec<u8> = picture
                .px
                .iter()
                .flat_map(|p| {
                    let [a, r, g, b] = p.to_be_bytes();
                    let straight = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
                    [straight(r), straight(g), straight(b), a]
                })
                .collect();
            let path = dir.join(format!("png/tr3wave-{n}.png"));
            image::save_buffer(&path, &rgba, n as u32, n as u32, image::ColorType::Rgba8).unwrap();
            images.push((n, std::fs::read(&path).unwrap()));
        }
        std::fs::write(dir.join("tr3wave.ico"), ico(&images)).unwrap();
    }

    #[test]
    fn the_logo_files_have_every_size_and_a_transparent_ground() {
        let dir = logo_dir();
        let ico = std::fs::read(dir.join("tr3wave.ico")).unwrap();
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]) as usize, SIZES.len(), "one picture to each size");
        for (i, n) in SIZES.into_iter().enumerate() {
            assert_eq!(ico[6 + 16 * i] as i32, n % 256, "size {n} in the directory");
            let png = image::open(dir.join(format!("png/tr3wave-{n}.png"))).unwrap().to_rgba8();
            assert_eq!(png.dimensions(), (n as u32, n as u32));
            assert_eq!(png.get_pixel(0, 0)[3], 0, "{n}: the corner is see-through");
            let mid = n as u32 / 2;
            assert_eq!(png.get_pixel(n as u32 / 10 + 1, mid)[3], 255, "{n}: the record is solid");
        }
        let big = image::open(dir.join("png/tr3wave-256.png")).unwrap().to_rgba8();
        assert_eq!(big.get_pixel(128, 128)[3], 0, "the hole of the record is see-through");
    }

    #[test]
    fn the_window_gets_its_icons() {
        assert!(small().is_some() && large().is_some());
    }
}
