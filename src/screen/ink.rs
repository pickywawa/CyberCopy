use ab_glyph::{Font, FontRef, ScaleFont};
use egui::{Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use image::{RgbaImage, imageops};
use tiny_skia as sk;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Pen,
    Arrow,
    Line,
    Circle,
    Box,
    Blur,
    Text,
}
#[derive(Clone)]
pub struct Mark {
    pub tool: Tool,
    pub points: Vec<Pos2>,
    pub color: Color32,
    pub width: f32,
    pub variant: usize,
    pub text: String,
}
impl Mark {
    pub fn bounds(&self) -> Rect {
        Rect::from_two_pos(self.points[0], *self.points.last().unwrap())
    }
    pub fn font(&self) -> f32 {
        14. + self.width * 2.
    }
    fn paths(&self) -> Vec<Vec<Pos2>> {
        let a = self.points[0];
        let b = *self.points.last().unwrap();
        let r = self.bounds();
        match self.tool {
            Tool::Box => vec![vec![a, pos2(b.x, a.y), b, pos2(a.x, b.y), a]],
            Tool::Circle => {
                let n = (r.size().length() * 0.55).clamp(36., 360.) as usize;
                vec![
                    (0..=n)
                        .map(|i| {
                            r.center()
                                + r.size()
                                    * 0.5
                                    * Vec2::angled(std::f32::consts::TAU * i as f32 / n as f32)
                        })
                        .collect(),
                ]
            }
            Tool::Arrow => {
                let v = (b - a).normalized() * (10. + self.width * 2.).min(a.distance(b) * 0.45);
                let wing = v.rot90() * 0.55;
                let mut out = vec![vec![a, b], vec![b - v + wing, b, b - v - wing]];
                if self.variant == 1 {
                    out.push(vec![a + v + wing, a, a + v - wing]);
                }
                if self.variant == 2 {
                    out[1].push(b - v + wing);
                }
                out
            }
            Tool::Line => vec![vec![a, b]],
            Tool::Pen if a == b && self.points.len() <= 2 => vec![vec![a, a + vec2(0.1, 0.)]],
            Tool::Pen => vec![self.points.clone()],
            _ => vec![],
        }
    }
    pub fn paint(&self, p: &egui::Painter) {
        if self.tool == Tool::Text {
            p.text(
                self.points[0],
                egui::Align2::LEFT_TOP,
                &self.text,
                egui::FontId::proportional(self.font()),
                self.color,
            );
        } else {
            for path in self.paths() {
                p.add(egui::Shape::line(path, Stroke::new(self.width, self.color)));
            }
        }
    }
}

pub fn crop(rect: Rect, area: Rect, [w, h]: [u32; 2]) -> [u32; 4] {
    let scale = vec2(w as f32, h as f32) / area.size();
    let pt = |p: Pos2| ((p.clamp(area.min, area.max) - area.min) * scale).round();
    let (a, b) = (pt(rect.min), pt(rect.max));
    [
        a.x as u32,
        a.y as u32,
        (b.x - a.x).max(0.) as u32,
        (b.y - a.y).max(0.) as u32,
    ]
}

pub fn blur(img: &mut RgbaImage, [x, y, w, h]: [u32; 4], sigma: f32) {
    if w == 0 || h == 0 {
        return;
    }
    let region = imageops::crop_imm(img, x, y, w, h).to_image();
    let blurred = imageops::fast_blur(&region, sigma);
    imageops::replace(img, &blurred, x.into(), y.into());
}

// Compile the stationary drawings once. Only blur regions and nonempty spans
// are composited on each recording frame.
pub struct Layer {
    blur: Vec<([u32; 4], f32)>,
    spans: Vec<(usize, Vec<u8>)>,
}
impl Layer {
    pub fn new(marks: &[Mark], area: Rect, dim: [u32; 2]) -> Self {
        let [w, h] = dim;
        let mut layer = Self {
            blur: vec![],
            spans: vec![],
        };
        let scale = vec2(w as f32, h as f32) / area.size();
        let pt = |p: Pos2| (p - area.min) * scale;
        let mut bitmap = None;
        for m in marks {
            if m.tool == Tool::Blur {
                layer.blur.push((
                    crop(m.bounds(), area, dim),
                    ((m.width + 3.) * scale.x).max(2.),
                ));
                continue;
            }
            let pix = bitmap.get_or_insert_with(|| sk::Pixmap::new(w, h).unwrap());
            let mut paint = sk::Paint::default();
            let [r, g, b, _] = m.color.to_array();
            paint.set_color_rgba8(r, g, b, 255);
            if m.tool == Tool::Text {
                let font = FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).unwrap();
                let font = font.as_scaled(m.font() * scale.y);
                let origin = pt(m.points[0]);
                let mut x = origin.x;
                let mut previous = None;
                for ch in m.text.chars() {
                    let mut glyph = font.scaled_glyph(ch);
                    if let Some(id) = previous {
                        x += font.kern(id, glyph.id);
                    }
                    previous = Some(glyph.id);
                    glyph.position = ab_glyph::point(x, origin.y + font.ascent());
                    x += font.h_advance(glyph.id);
                    if let Some(outline) = font.outline_glyph(glyph) {
                        let p = outline.px_bounds().min;
                        outline.draw(|dx, dy, a| {
                            let x = p.x as i32 + dx as i32;
                            let y = p.y as i32 + dy as i32;
                            if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 && a > 0. {
                                let data = &mut pix.data_mut()
                                    [4 * (y as usize * w as usize + x as usize)..][..4];
                                for (v, c) in data.iter_mut().zip([r, g, b, 255]) {
                                    *v = (*v as f32 * (1. - a) + c as f32 * a).round() as u8;
                                }
                            }
                        });
                    }
                }
                continue;
            }
            let stroke = sk::Stroke {
                width: m.width * scale.x,
                line_join: sk::LineJoin::Round,
                line_cap: sk::LineCap::Round,
                ..Default::default()
            };
            for path in m.paths() {
                let mut builder = sk::PathBuilder::new();
                for (i, p) in path.into_iter().map(pt).enumerate() {
                    if i == 0 {
                        builder.move_to(p.x, p.y)
                    } else {
                        builder.line_to(p.x, p.y)
                    }
                }
                if let Some(path) = builder.finish() {
                    pix.stroke_path(&path, &paint, &stroke, sk::Transform::identity(), None);
                }
            }
        }
        if let Some(pix) = bitmap {
            for (row, data) in pix.data().chunks_exact(w as usize * 4).enumerate() {
                if let Some(left) = data.as_chunks::<4>().0.iter().position(|p| p[3] != 0) {
                    let end = data
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .rposition(|p| p[3] != 0)
                        .unwrap()
                        + 1;
                    layer.spans.push((
                        4 * (row * w as usize + left),
                        data[4 * left..4 * end].to_vec(),
                    ));
                }
            }
        }
        layer
    }
    pub fn apply(&self, frame: &mut RgbaImage) {
        for &(rect, sigma) in &self.blur {
            blur(frame, rect, sigma);
        }
        for (start, bytes) in &self.spans {
            for (dst, src) in frame.as_mut()[*start..]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(bytes.as_chunks::<4>().0)
            {
                for i in 0..3 {
                    dst[i] = src[i]
                        .saturating_add((u16::from(dst[i]) * u16::from(255 - src[3]) / 255) as u8);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retina_crop_and_annotations() {
        let area = Rect::from_min_size(pos2(11., 13.), vec2(100., 80.));
        let dim = [200, 160];
        let r = Rect::from_min_max(pos2(21., 23.), pos2(71., 53.));
        assert_eq!(crop(r, area, dim), [20, 20, 100, 60]);
        for tool in [
            Tool::Pen,
            Tool::Arrow,
            Tool::Box,
            Tool::Circle,
            Tool::Line,
            Tool::Text,
            Tool::Blur,
        ] {
            let mark = Mark {
                tool,
                points: vec![r.min, r.max],
                width: 3.,
                variant: 1,
                text: "Été".into(),
                color: Color32::RED,
            };
            let mut frame = RgbaImage::from_fn(200, 160, |x, _| {
                image::Rgba([0, (x % 2 * 255) as u8, 0, 255])
            });
            let original = frame.clone();
            Layer::new(&[mark], area, dim).apply(&mut frame);
            assert_ne!(frame.as_raw(), original.as_raw(), "{tool:?}");
            assert_eq!(frame[(0, 0)], original[(0, 0)]);
        }
    }
}
