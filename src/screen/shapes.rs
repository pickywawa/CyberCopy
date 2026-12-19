//! Rectangular shapes found in a frozen screen: buttons, fields, cards,
//! panels. Works on edge bitmaps computed once per capture.
use egui::{Pos2, Rect, pos2};
use image::RgbaImage;

/// Smallest color step, per channel, counted as an edge.
const STEP: i16 = 12;
/// Share of a side that must lie on an edge for a shape to count.
const COVER: f32 = 0.82;
/// Edges kept in each direction from the pointer.
const DEPTH: usize = 4;

/// Edge bitmaps of a frozen screen, in pixels.
pub struct Edges {
    w: usize,
    h: usize,
    /// Bit (x, y): pixel (x, y) differs from (x, y + 1). Row-major.
    rows: Vec<u64>,
    /// Bit (y, x): pixel (x, y) differs from (x + 1, y). Column-major.
    cols: Vec<u64>,
    row_words: usize,
    col_words: usize,
}

fn step(a: &[u8], b: &[u8]) -> bool {
    (0..3).any(|i| (i16::from(a[i]) - i16::from(b[i])).abs() >= STEP)
}

impl Edges {
    pub fn new(img: &RgbaImage) -> Self {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let (row_words, col_words) = (w.div_ceil(64), h.div_ceil(64));
        let mut rows = vec![0u64; row_words * h];
        let mut cols = vec![0u64; col_words * w];
        let px = img.as_raw();
        let at = |x: usize, y: usize| &px[(y * w + x) * 4..(y * w + x) * 4 + 3];
        for y in 0..h {
            for x in 0..w {
                if y + 1 < h && step(at(x, y), at(x, y + 1)) {
                    rows[y * row_words + x / 64] |= 1 << (x % 64);
                }
                if x + 1 < w && step(at(x, y), at(x + 1, y)) {
                    cols[x * col_words + y / 64] |= 1 << (y % 64);
                }
            }
        }
        Self {
            w,
            h,
            rows,
            cols,
            row_words,
            col_words,
        }
    }

    fn row(&self, y: usize, x: usize) -> bool {
        y < self.h && x < self.w && self.rows[y * self.row_words + x / 64] >> (x % 64) & 1 == 1
    }
    fn col(&self, x: usize, y: usize) -> bool {
        x < self.w && y < self.h && self.cols[x * self.col_words + y / 64] >> (y % 64) & 1 == 1
    }
    /// Edge between rows `y` and `y + 1`, one pixel of tolerance.
    fn row_near(&self, y: usize, x: usize) -> bool {
        self.row(y, x) || (y > 0 && self.row(y - 1, x)) || self.row(y + 1, x)
    }
    fn col_near(&self, x: usize, y: usize) -> bool {
        self.col(x, y) || (x > 0 && self.col(x - 1, y)) || self.col(x + 1, y)
    }

    /// Length of the horizontal edge through (x, y), counted up to `max`.
    fn run_row(&self, y: usize, x: usize, max: usize) -> usize {
        if !self.row(y, x) {
            return 0;
        }
        let mut n = 1;
        let (mut l, mut r) = (x, x);
        while n < max {
            let grow_l = l > 0 && self.row_near(y, l - 1);
            let grow_r = r + 1 < self.w && self.row_near(y, r + 1);
            if !grow_l && !grow_r {
                break;
            }
            if grow_l {
                l -= 1;
                n += 1;
            }
            if grow_r {
                r += 1;
                n += 1;
            }
        }
        n
    }
    fn run_col(&self, x: usize, y: usize, max: usize) -> usize {
        if !self.col(x, y) {
            return 0;
        }
        let mut n = 1;
        let (mut t, mut b) = (y, y);
        while n < max {
            let grow_t = t > 0 && self.col_near(x, t - 1);
            let grow_b = b + 1 < self.h && self.col_near(x, b + 1);
            if !grow_t && !grow_b {
                break;
            }
            if grow_t {
                t -= 1;
                n += 1;
            }
            if grow_b {
                b += 1;
                n += 1;
            }
        }
        n
    }

    fn cover_row(&self, y: usize, x0: usize, x1: usize) -> f32 {
        let hits = (x0..x1).filter(|&x| self.row_near(y, x)).count();
        hits as f32 / (x1 - x0).max(1) as f32
    }
    fn cover_col(&self, x: usize, y0: usize, y1: usize) -> f32 {
        let hits = (y0..y1).filter(|&y| self.col_near(x, y)).count();
        hits as f32 / (y1 - y0).max(1) as f32
    }

    /// Edges crossed when walking from `from` in one direction, nearest first.
    fn walk(
        &self,
        from: usize,
        end: usize,
        back: bool,
        min_run: usize,
        hit: impl Fn(usize, usize) -> usize,
    ) -> Vec<usize> {
        let mut found = vec![];
        let mut i = from;
        loop {
            if back {
                if i == 0 {
                    break;
                }
                i -= 1;
            } else {
                i += 1;
                if i >= end {
                    break;
                }
            }
            if hit(i, min_run) >= min_run && found.last().is_none_or(|&l: &usize| l.abs_diff(i) > 3)
            {
                found.push(i);
                if found.len() == DEPTH {
                    break;
                }
            }
        }
        found
    }

    /// Shapes around `p` (points), smallest first. `scale` is pixels per point.
    pub fn around(&self, p: Pos2, scale: f32) -> Vec<Rect> {
        if self.w == 0 || p.x < 0. || p.y < 0. {
            return vec![];
        }
        let (px, py) = ((p.x * scale) as usize, (p.y * scale) as usize);
        if px >= self.w || py >= self.h {
            return vec![];
        }
        let min_run = (14. * scale) as usize;
        let min_side = (8. * scale) as usize;
        let up = self.walk(py, self.h, true, min_run, |y, m| self.run_row(y, px, m));
        let down = self.walk(py.saturating_sub(1), self.h, false, min_run, |y, m| {
            self.run_row(y, px, m)
        });
        let left = self.walk(px, self.w, true, min_run, |x, m| self.run_col(x, py, m));
        let right = self.walk(px.saturating_sub(1), self.w, false, min_run, |x, m| {
            self.run_col(x, py, m)
        });
        let mut shapes: Vec<Rect> = vec![];
        for &t in &up {
            for &b in &down {
                // Boundaries sit between pixel rows: a shape spans t+1 ..= b.
                let (y0, y1) = (t + 1, b + 1);
                if y1 <= y0 + min_side {
                    continue;
                }
                for &l in &left {
                    for &r in &right {
                        let (x0, x1) = (l + 1, r + 1);
                        if x1 <= x0 + min_side {
                            continue;
                        }
                        // Rounded corners leave the ends of each side bare.
                        let ix = ((x1 - x0) / 8).min((12. * scale) as usize);
                        let iy = ((y1 - y0) / 8).min((12. * scale) as usize);
                        let (sx0, sx1, sy0, sy1) = (x0 + ix, x1 - ix, y0 + iy, y1 - iy);
                        if self.cover_row(t, sx0, sx1) < COVER
                            || self.cover_row(b, sx0, sx1) < COVER
                            || self.cover_col(l, sy0, sy1) < COVER
                            || self.cover_col(r, sy0, sy1) < COVER
                        {
                            continue;
                        }
                        // A line crossing the whole shape splits it: keep the parts.
                        let inner = |list: &[usize], edge: usize| {
                            list.iter()
                                .take_while(|&&e| e != edge)
                                .copied()
                                .collect::<Vec<_>>()
                        };
                        if inner(&up, t)
                            .into_iter()
                            .chain(inner(&down, b))
                            .any(|y| self.cover_row(y, sx0, sx1) >= COVER)
                            || inner(&left, l)
                                .into_iter()
                                .chain(inner(&right, r))
                                .any(|x| self.cover_col(x, sy0, sy1) >= COVER)
                        {
                            continue;
                        }
                        let rect = Rect::from_min_max(
                            pos2(x0 as f32 / scale, y0 as f32 / scale),
                            pos2(x1 as f32 / scale, y1 as f32 / scale),
                        );
                        if !shapes.iter().any(|s| same(*s, rect)) {
                            shapes.push(rect);
                        }
                    }
                }
            }
        }
        shapes.sort_by(|a, b| a.area().total_cmp(&b.area()));
        shapes
    }

    /// Nearest edge line to `p` within `reach` points, per axis.
    pub fn snap(&self, p: Pos2, scale: f32, reach: f32) -> [Option<f32>; 2] {
        if self.w == 0 || p.x < 0. || p.y < 0. {
            return [None, None];
        }
        let (px, py) = ((p.x * scale) as usize, (p.y * scale) as usize);
        if px >= self.w || py >= self.h {
            return [None, None];
        }
        let min_run = (14. * scale) as usize;
        let reach = (reach * scale) as usize;
        let mut best = [None, None];
        for d in 0..=reach {
            for x in [px.checked_sub(d), Some(px + d)].into_iter().flatten() {
                if best[0].is_none() && self.run_col(x, py, min_run) >= min_run {
                    best[0] = Some((x + 1) as f32 / scale);
                }
            }
            for y in [py.checked_sub(d), Some(py + d)].into_iter().flatten() {
                if best[1].is_none() && self.run_row(y, px, min_run) >= min_run {
                    best[1] = Some((y + 1) as f32 / scale);
                }
            }
        }
        best
    }
}

fn same(a: Rect, b: Rect) -> bool {
    (a.min - b.min).abs().max_elem() < 3. && (a.max - b.max).abs().max_elem() < 3.
}

/// Hover targets under `p`: shapes, then the window, then the whole display.
pub fn targets(shapes: Vec<Rect>, window: Option<Rect>, display: Rect) -> Vec<Rect> {
    let mut all: Vec<Rect> = shapes
        .into_iter()
        .filter(|s| window.is_none_or(|w| w.expand(2.).contains_rect(*s)))
        .filter(|s| s.area() < display.area() * 0.9)
        .collect();
    all.extend(window);
    all.push(display);
    let mut out: Vec<Rect> = vec![];
    for r in all {
        if !out.iter().any(|o| same(*o, r)) {
            out.push(r);
        }
    }
    out.sort_by(|a, b| a.area().total_cmp(&b.area()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn screen() -> RgbaImage {
        // A white page with a gray card holding a blue button, at 2x.
        let mut img = RgbaImage::from_pixel(800, 600, Rgba([255, 255, 255, 255]));
        for (x0, y0, x1, y1, c) in [
            (100, 100, 700, 500, [235, 236, 240]),
            (300, 300, 500, 380, [91, 62, 230]),
        ] {
            for y in y0..y1 {
                for x in x0..x1 {
                    img.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
                }
            }
        }
        img
    }

    #[test]
    fn finds_nested_shapes() {
        let edges = Edges::new(&screen());
        let shapes = edges.around(pos2(200., 170.), 2.);
        assert_eq!(shapes.len(), 2, "{shapes:?}");
        assert_eq!(
            shapes[0],
            Rect::from_min_max(pos2(150., 150.), pos2(250., 190.))
        );
        assert_eq!(
            shapes[1],
            Rect::from_min_max(pos2(50., 50.), pos2(350., 250.))
        );
        let outside = edges.around(pos2(20., 20.), 2.);
        assert!(outside.is_empty(), "{outside:?}");
    }

    #[test]
    fn snaps_to_nearby_edges() {
        let edges = Edges::new(&screen());
        let [x, y] = edges.snap(pos2(147., 170.), 2., 6.);
        assert_eq!(x, Some(150.));
        assert_eq!(y, None);
    }

    #[test]
    fn targets_grow_from_shape_to_display() {
        let display = Rect::from_min_max(pos2(0., 0.), pos2(400., 300.));
        let window = Rect::from_min_max(pos2(40., 40.), pos2(360., 260.));
        let shape = Rect::from_min_max(pos2(150., 150.), pos2(250., 190.));
        let t = targets(vec![shape, window], Some(window), display);
        assert_eq!(t, vec![shape, window, display]);
    }
}
