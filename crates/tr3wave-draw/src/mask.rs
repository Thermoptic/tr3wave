//! Window shapes.

/// Rasterizes polygons (even-odd per polygon, union across polygons) into a
/// `w*h` mask. Winamp treats points as pixel corners.
pub fn region_mask(polys: &[Vec<(i32, i32)>], w: i32, h: i32) -> Vec<bool> {
    let mut mask = vec![false; (w.max(0) * h.max(0)) as usize];
    for poly in polys {
        for y in 0..h {
            let sy = y as f32 + 0.5;
            let mut xs = Vec::new();
            for i in 0..poly.len() {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                let (ay, by) = (a.1 as f32, b.1 as f32);
                if (ay <= sy && by > sy) || (by <= sy && ay > sy) {
                    xs.push(a.0 as f32 + (sy - ay) / (by - ay) * (b.0 - a.0) as f32);
                }
            }
            xs.sort_by(f32::total_cmp);
            for [a, b] in xs.as_chunks::<2>().0 {
                let x0 = (a - 0.5).ceil().max(0.0) as i32;
                let x1 = ((b - 0.5).ceil() as i32).min(w);
                for x in x0..x1 {
                    mask[(y * w + x) as usize] = true;
                }
            }
        }
    }
    mask
}
