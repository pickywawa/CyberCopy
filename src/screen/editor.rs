use super::ink::{self, Mark, Tool};
use crate::history::Format;
use egui::{Color32 as C, *};
use egui_phosphor::regular as icon;
use image::RgbaImage;

const ACCENT: C = C::from_rgb(139, 119, 255);
const BAR: C = C::from_rgb(30, 31, 44);
const LINE: C = C::from_rgb(83, 84, 108);
const PALETTE: [C; 7] = [
    C::from_rgb(255, 66, 85),
    C::from_rgb(255, 185, 36),
    C::from_rgb(46, 218, 156),
    C::from_rgb(53, 167, 255),
    ACCENT,
    C::WHITE,
    C::BLACK,
];

pub struct Frozen {
    pub image: RgbaImage,
    /// Windows of the display, front to back, in display points.
    pub windows: Vec<Rect>,
    pub edges: super::shapes::Edges,
}
impl Frozen {
    pub fn new(image: RgbaImage, windows: Vec<Rect>) -> Self {
        let edges = super::shapes::Edges::new(&image);
        Self {
            image,
            windows,
            edges,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Cancel,
    Submit,
}
enum Drag {
    Region(Pos2, Option<Rect>),
    Move(Pos2, Rect),
    Resize(Pos2),
    Paint(Mark),
}
pub struct Editor {
    pub reading: Option<super::ocr::Reading>,
    pub shot: Frozen,
    pub region: Option<Rect>,
    pub mode: Format,
    pub marks: Vec<Mark>,
    tex: Option<TextureHandle>,
    blurs: Vec<(Rect, TextureHandle)>,
    tool: Tool,
    color: C,
    width: f32,
    arrow: usize,
    drag: Option<Drag>,
    typing: Option<Mark>,
    text_id: Id,
    /// Hover targets under the pointer, smallest first, and the one shown.
    targets: (Pos2, Vec<Rect>),
    level: usize,
    scroll: f32,
}
pub(super) fn panel(p: &Painter, r: Rect) {
    p.rect_filled(r.expand(3.), 14., C::from_black_alpha(35));
    p.rect(r, 11., BAR, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
}
fn button(ui: &mut Ui, r: Rect, label: &str, tip: &str, active: bool, sz: f32) -> bool {
    let b = Button::new(RichText::new(label).size(sz).color(if active {
        C::WHITE
    } else {
        C::from_rgb(220, 221, 240)
    }))
    .corner_radius(7.)
    .stroke(Stroke::NONE)
    .fill(if active {
        C::from_rgb(104, 83, 225)
    } else {
        C::TRANSPARENT
    });
    let res = ui
        .put(r, b)
        .on_hover_text(tip)
        .on_hover_cursor(CursorIcon::PointingHand);
    if res.hovered() && !active {
        ui.painter().rect_filled(r, 7., C::from_white_alpha(30));
    }
    res.clicked()
}
fn nearest(windows: &[Rect], p: Pos2) -> Option<Rect> {
    windows.iter().copied().find(|r| r.contains(p))
}
/// Pulls `p` onto window edges and shape edges closer than six points.
fn snap(shot: &Frozen, area: Rect, p: Pos2) -> Pos2 {
    let mut best = snap_windows(&shot.windows, p);
    let scale = shot.image.width() as f32 / area.width().max(1.);
    let lines = shot.edges.snap(p, scale, 6.);
    for i in 0..2 {
        if let Some(v) = lines[i]
            && (best[i] == p[i] || (v - p[i]).abs() < (best[i] - p[i]).abs())
        {
            best[i] = v;
        }
    }
    best
}
fn snap_windows(windows: &[Rect], p: Pos2) -> Pos2 {
    let mut best = p;
    let mut dist = vec2(6., 6.);
    for r in windows.iter().filter(|r| r.expand(6.).contains(p)) {
        for edge in [r.min, r.max] {
            for i in 0..2 {
                let d = (p[i] - edge[i]).abs();
                if d < dist[i] {
                    dist[i] = d;
                    best[i] = edge[i];
                }
            }
        }
        if r.shrink(6.).contains(p) {
            break;
        }
    }
    best
}
fn corners(r: Rect) -> [Pos2; 4] {
    [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ]
}
fn drag_rect(a: Pos2, mut b: Pos2, limit: Rect, square: bool) -> Rect {
    if square {
        let d = b - a;
        let n = d.abs().min_elem();
        b = a + vec2(n * d.x.signum(), n * d.y.signum());
    }
    Rect::from_two_pos(a, b).intersect(limit)
}
impl Editor {
    pub fn new(shot: Frozen, mode: Format) -> Self {
        let mode = if mode == Format::Ocr && !super::ocr::SUPPORTED {
            Format::Png
        } else {
            mode
        };
        Self {
            reading: None,
            shot,
            mode,
            region: None,
            marks: vec![],
            tex: None,
            blurs: vec![],
            tool: Tool::Select,
            color: PALETTE[0],
            width: 4.,
            arrow: 0,
            drag: None,
            typing: None,
            text_id: Id::NULL,
            targets: (pos2(f32::NAN, f32::NAN), vec![]),
            level: 0,
            scroll: 0.,
        }
    }
    /// Shows another display's frozen screen. Returns the previous one.
    pub fn replace_shot(&mut self, shot: Frozen) -> Frozen {
        self.clear();
        self.tex = None;
        self.targets = (pos2(f32::NAN, f32::NAN), vec![]);
        self.level = 0;
        std::mem::replace(&mut self.shot, shot)
    }
    pub fn selecting(&self) -> bool {
        self.region.is_none() && self.drag.is_none()
    }
    /// The shape, window or display highlighted under `p`.
    fn target(&mut self, p: Pos2, area: Rect) -> Option<Rect> {
        if self.targets.0 != p {
            let scale = self.shot.image.width() as f32 / area.width().max(1.);
            let shapes = self.shot.edges.around(p, scale);
            let list = super::shapes::targets(shapes, nearest(&self.shot.windows, p), area);
            if self.targets.1.first() != list.first() {
                self.level = 0;
            }
            self.targets = (p, list);
        }
        let list = &self.targets.1;
        list.get(self.level.min(list.len().saturating_sub(1)))
            .copied()
    }
    fn finish_text(&mut self) {
        if let Some(t) = self.typing.take()
            && !t.text.trim().is_empty()
        {
            self.marks.push(t);
        }
    }
    fn undo(&mut self) {
        if self.typing.take().is_some() {
            return;
        }
        if self.marks.pop().is_some_and(|m| m.tool == Tool::Blur) {
            self.blurs.pop();
        }
    }
    fn clear(&mut self) {
        self.reading = None;
        self.region = None;
        self.tool = Tool::Select;
        self.marks.clear();
        self.blurs.clear();
        self.typing = None;
        self.drag = None;
    }
    fn begin(&mut self, p: Pos2, area: Rect, alt: bool) {
        self.finish_text();
        let Some(r) = self.region else {
            let target = if alt { None } else { self.target(p, area) };
            self.drag = Some(Drag::Region(p, target));
            return;
        };
        if self.tool == Tool::Select {
            if let Some(c) = corners(r).into_iter().find(|c| c.distance(p) < 11.) {
                self.drag = Some(Drag::Resize(r.center() + (r.center() - c)));
            } else if r.contains(p) {
                self.drag = Some(Drag::Move(p, r));
            } else if self.marks.is_empty() {
                self.clear();
                self.begin(p, area, alt);
            }
        } else if r.contains(p) && area.contains(p) {
            let mark = Mark {
                tool: self.tool,
                points: vec![p],
                color: self.color,
                width: self.width,
                variant: self.arrow,
                text: String::new(),
            };
            if self.tool == Tool::Text {
                self.typing = Some(mark);
                self.text_id = Id::new(("capture-text", std::time::Instant::now()));
            } else {
                self.drag = Some(Drag::Paint(mark));
            }
        }
    }
    fn update(&mut self, p: Pos2, area: Rect, shift: bool, release: bool) {
        let Some(drag) = &mut self.drag else { return };
        match drag {
            Drag::Region(a, win) => {
                let r = if a.distance(p) < 4. {
                    *win
                } else {
                    Some(drag_rect(*a, p, area, shift))
                };
                self.region = r.filter(|r| r.width() >= 4. && r.height() >= 4.);
            }
            Drag::Move(start, r) => {
                let d = (p - *start).clamp(area.min - r.min, area.max - r.max);
                self.region = Some(r.translate(d));
            }
            Drag::Resize(a) => {
                let r = drag_rect(*a, p, area, shift);
                if r.size().min_elem() >= 4. {
                    self.region = Some(r);
                }
            }
            Drag::Paint(m) => {
                let r = self.region.unwrap();
                let mut p = p.clamp(r.min, r.max);
                if shift && matches!(m.tool, Tool::Box | Tool::Circle) {
                    let a = m.points[0];
                    let s = drag_rect(a, p, r, true);
                    p = s.center() + (s.center() - a);
                }
                if m.tool == Tool::Pen {
                    if m.points.last().unwrap().distance(p) > 0.4 {
                        m.points.push(p);
                    }
                } else {
                    m.points.truncate(1);
                    m.points.push(p);
                }
            }
        }
        if release
            && let Some(Drag::Paint(m)) = self.drag.take()
            && (m.tool == Tool::Pen || m.bounds().size().length() > 1.)
            && (m.tool != Tool::Blur || m.bounds().size().min_elem() >= 1.)
        {
            self.marks.push(m);
        }
    }
    pub fn draw(&mut self, ctx: &Context) -> Option<Action> {
        ctx.set_theme(ThemePreference::Dark);
        let action = CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| self.canvas(ui))
            .inner;
        if action == Some(Action::Submit) {
            self.finish_text();
        }
        action
    }

    fn canvas(&mut self, ui: &mut Ui) -> Option<Action> {
        let ctx = ui.ctx().clone();
        let mut action = None;
        let area = ui.max_rect();
        let (w, h) = self.shot.image.dimensions();
        let tex = self
            .tex
            .get_or_insert_with(|| {
                ctx.load_texture(
                    "screen",
                    ColorImage::from_rgba_unmultiplied([w as _, h as _], self.shot.image.as_raw()),
                    TextureOptions::NEAREST,
                )
            })
            .id();
        let (cursor, press, down, release, alt, shift, esc, enter, undo, wheel) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.modifiers.alt,
                i.modifiers.shift,
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
                i.modifiers.command && i.key_pressed(Key::Z),
                i.raw_scroll_delta.y,
            )
        });
        if self.selecting() {
            // Follow the pointer onto other displays even when it leaves this one.
            ctx.request_repaint_after(std::time::Duration::from_millis(40));
            self.scroll += wheel;
            if self.scroll.abs() >= 24. {
                let up = self.scroll > 0.;
                self.scroll = 0.;
                self.level = if up {
                    (self.level + 1).min(self.targets.1.len().saturating_sub(1))
                } else {
                    self.level.saturating_sub(1)
                };
            }
        }
        if esc {
            if self.typing.take().is_none() {
                action = Some(Action::Cancel);
            }
        } else if undo && self.typing.is_none() {
            self.undo();
        }
        let bars = self.region.map(|r| self.bars(area, r));
        let mut hit = self.drag.is_none()
            && cursor.is_some_and(|p| bars.is_some_and(|(b, c)| b.contains(p) || c.contains(p)));
        let ocr_panel = bars.map(|(b, _)| {
            let y = if b.top() > 240. {
                b.top() - 224.
            } else {
                b.bottom() + 8.
            };
            Rect::from_min_size(pos2(b.left(), y), vec2(b.width(), 216.))
        });
        if self.mode == Format::Ocr && self.drag.is_none() {
            hit |= cursor.is_some_and(|p| ocr_panel.is_some_and(|b| b.contains(p)));
        }
        let selecting =
            self.region.is_none() || matches!(self.drag, Some(Drag::Region(..) | Drag::Resize(..)));
        let mut point = cursor.unwrap_or(area.center()).clamp(area.min, area.max);
        if selecting && !alt {
            point = snap(&self.shot, area, point);
        }
        if cursor.is_some() && !hit {
            ctx.set_cursor_icon(
                if self.tool == Tool::Select
                    && !selecting
                    && self.region.is_some_and(|r| r.contains(point))
                {
                    CursorIcon::Move
                } else if self.tool == Tool::Text {
                    CursorIcon::Text
                } else {
                    CursorIcon::Crosshair
                },
            );
            if press {
                self.begin(point, area, alt);
            }
        }
        if down || release {
            self.update(point, area, shift, release);
        }
        let hover = if self.selecting() && !alt && cursor.is_some() {
            self.target(point, area)
        } else {
            None
        };
        let p = ui.painter().clone();
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        p.image(tex, area, uv, C::WHITE);
        p.rect_filled(area, 0., C::from_rgba_unmultiplied(12, 14, 24, 148));
        if let Some(r) = self.region.or(hover) {
            let inside = p.with_clip_rect(r);
            inside.image(
                tex,
                area,
                uv,
                if self.region.is_some() {
                    C::WHITE
                } else {
                    C::from_gray(202)
                },
            );
            for m in self
                .marks
                .iter()
                .filter(|m| m.tool == Tool::Blur)
                .skip(self.blurs.len())
            {
                let bounds = m.bounds().intersect(area);
                let [x, y, bw, bh] = ink::crop(bounds, area, [w, h]);
                if bw == 0 || bh == 0 {
                    continue;
                }
                let patch = image::imageops::crop_imm(&self.shot.image, x, y, bw, bh).to_image();
                let blurred =
                    image::imageops::fast_blur(&patch, (m.width + 3.) * w as f32 / area.width());
                self.blurs.push((
                    bounds,
                    ctx.load_texture(
                        "blur",
                        ColorImage::from_rgba_unmultiplied([bw as _, bh as _], &blurred),
                        TextureOptions::LINEAR,
                    ),
                ));
            }
            for (bounds, tex) in &self.blurs {
                inside.image(tex.id(), *bounds, uv, C::WHITE);
            }
            for m in self.marks.iter().chain(self.typing.iter()) {
                m.paint(&inside);
            }
            if let Some(Drag::Paint(m)) = &self.drag {
                if m.tool == Tool::Blur {
                    inside.rect_filled(m.bounds(), 2., C::from_gray(105));
                } else {
                    m.paint(&inside);
                }
            }
            p.rect_stroke(r, 0., Stroke::new(2.0_f32, ACCENT), StrokeKind::Inside);
            if self.region.is_some() {
                for corner in corners(r) {
                    p.circle_filled(corner, 4., C::WHITE);
                    p.circle_stroke(corner, 4., Stroke::new(1.0_f32, ACCENT));
                }
            }
            let [_, _, rw, rh] = ink::crop(r, area, [w, h]);
            let label = Rect::from_min_size(
                pos2(r.min.x.min(area.right() - 126.), (r.min.y - 32.).max(3.)),
                vec2(124., 25.),
            );
            p.rect_filled(label, 6., BAR);
            p.text(
                label.center(),
                Align2::CENTER_CENTER,
                format!("{rw} × {rh} px"),
                FontId::monospace(12.),
                C::WHITE,
            );
        }
        if self.region.is_none() && self.drag.is_none() {
            let hint = "Glisser pour cadrer    ·    Clic sur une forme ou une fenêtre    ·    Molette pour agrandir    ·    Option pour viser librement    ·    Échap";
            let text = p.layout_no_wrap(hint.into(), FontId::proportional(13.), C::WHITE);
            let bar = Rect::from_center_size(
                area.center_bottom() - vec2(0., 46.),
                vec2(text.size().x + 40., 40.),
            );
            panel(&p, bar);
            p.galley(bar.center() - text.size() / 2., text, C::WHITE);
        }
        if selecting && cursor.is_some() && !hit {
            // Mark the exact sampled pixel even when edge snapping offsets the pointer.
            p.circle_stroke(point, 4., Stroke::new(2.0_f32, C::BLACK));
            p.circle_stroke(point, 4., Stroke::new(1.0_f32, C::WHITE));
            magnify(&p, point, area, tex, &self.shot.image);
        }
        if let Some(r) = self.region
            && self.drag.is_none()
        {
            let (bar, options) = self.bars(area, r);
            if let Some(a) = self.toolbar(ui, bar, options) {
                action = Some(a);
            }
            if self.mode == Format::Ocr
                && self.region.is_some()
                && let Some(bounds) = ocr_panel
            {
                if self.reading.as_ref().is_none_or(|o| o.region != r) {
                    let [x, y, w, h] = ink::crop(r, area, [w, h]);
                    let mut img =
                        image::imageops::crop_imm(&self.shot.image, x, y, w, h).to_image();
                    ink::Layer::new(&self.marks, r, [w, h]).apply(&mut img);
                    self.reading = Some(super::ocr::Reading::start(r, img));
                }
                let reader = self.reading.as_mut().unwrap();
                reader.all |= enter;
                if reader.show(ui, bounds) {
                    action = Some(Action::Submit);
                }
            } else if enter && self.region.is_some() && self.mode != Format::Ocr {
                action = Some(Action::Submit);
            }
        }
        action
    }

    fn bars(&self, area: Rect, r: Rect) -> (Rect, Rect) {
        let w = 711.;
        let height = if self.tool == Tool::Select { 48. } else { 100. };
        let x = (r.center().x - w * 0.5).clamp(6., (area.width() - w - 6.).max(6.));
        let y = if r.bottom() + height + 14. < area.bottom() {
            r.bottom() + 12.
        } else if r.top() > height + 14. {
            r.top() - height - 12.
        } else {
            area.bottom() - height - 14.
        };
        let bar = Rect::from_min_size(pos2(x, y), vec2(w, 48.));
        let options = if height > 48. {
            Rect::from_center_size(bar.center_bottom() + vec2(0., 28.), vec2(482., 44.))
        } else {
            Rect::NOTHING
        };
        (bar, options)
    }
    fn toolbar(&mut self, ui: &mut Ui, bar: Rect, options: Rect) -> Option<Action> {
        let mut action = None;
        panel(ui.painter(), bar);
        let mut x = bar.left() + 8.;
        let mut slot = |width: f32| {
            let r = Rect::from_min_size(pos2(x, bar.top() + 7.), vec2(width, 34.));
            x += width + 3.;
            r
        };
        for mode in [Format::Png, Format::Gif, Format::Mp4, Format::Ocr] {
            if mode == Format::Ocr && !super::ocr::SUPPORTED {
                continue;
            }
            if button(
                ui,
                slot(52.),
                mode.label(),
                mode.label(),
                mode == self.mode,
                13.,
            ) {
                self.finish_text();
                self.reading = None;
                self.mode = mode;
                self.tool = Tool::Select;
            }
        }
        if self.mode == Format::Ocr {
            if button(ui, slot(86.), "Recadrer", "Nouvelle zone", false, 13.) {
                self.clear();
            }
            if button(ui, slot(84.), "Annuler", "Échap", false, 13.) {
                return Some(Action::Cancel);
            }
            return None;
        }
        slot(4.);
        for (t, g, tip) in [
            (
                Tool::Select,
                icon::CURSOR,
                "Déplacer ou redimensionner le cadre",
            ),
            (Tool::Pen, icon::PENCIL, "Stylo"),
            (Tool::Arrow, icon::ARROW_UP_RIGHT, "Flèche"),
            (Tool::Line, icon::LINE_SEGMENT, "Trait"),
            (Tool::Circle, icon::CIRCLE, "Ellipse · Maj pour un cercle"),
            (Tool::Box, icon::RECTANGLE, "Rectangle · Maj pour un carré"),
            (Tool::Blur, icon::DROP, "Flouter une zone"),
            (Tool::Text, icon::TEXT_T, "Texte · cliquer dans le cadre"),
        ] {
            if button(ui, slot(32.), g, tip, t == self.tool, 19.) {
                self.finish_text();
                self.tool = t;
            }
        }
        slot(3.);
        if button(
            ui,
            slot(31.),
            icon::ARROW_COUNTER_CLOCKWISE,
            if cfg!(target_os = "macos") {
                "Annuler le dernier tracé · Cmd + Z"
            } else {
                "Annuler le dernier tracé · Ctrl + Z"
            },
            false,
            19.,
        ) {
            self.undo();
        }
        if button(
            ui,
            slot(31.),
            icon::CROP,
            "Recommencer la sélection",
            false,
            19.,
        ) {
            self.clear();
            return None;
        }
        if button(ui, slot(31.), icon::X, "Fermer · Échap", false, 19.) {
            action = Some(Action::Cancel);
        }
        let label = if self.mode == Format::Png {
            "Capturer"
        } else {
            "Démarrer"
        };
        if button(ui, slot(76.), label, "Valider · Entrée", true, 13.) {
            action = Some(Action::Submit);
        }
        if options.is_positive() && self.tool != Tool::Select {
            panel(ui.painter(), options);
            let y = options.center().y;
            let x = options.left() + 16.;
            if self.tool != Tool::Blur {
                for (i, c) in PALETTE.iter().enumerate() {
                    let center = pos2(x + 23. * i as f32, y);
                    let res = ui
                        .interact(
                            Rect::from_center_size(center, Vec2::splat(22.)),
                            ui.id().with(("color", i)),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if res.clicked() {
                        self.color = *c;
                    }
                    ui.painter().circle_filled(center, 7.5, *c);
                    if *c == self.color {
                        ui.painter()
                            .circle_stroke(center, 10., Stroke::new(1.5_f32, C::WHITE));
                    }
                }
            } else {
                ui.painter().text(
                    pos2(x, y),
                    Align2::LEFT_CENTER,
                    "Intensité du flou",
                    FontId::proportional(13.),
                    C::WHITE,
                );
            }
            ui.put(
                Rect::from_center_size(pos2(x + 230., y), vec2(136., 30.)),
                Slider::new(&mut self.width, 1.0..=18.)
                    .integer()
                    .show_value(false),
            );
            let end = Rect::from_center_size(pos2(x + 381., y), vec2(152., 30.));
            if self.tool == Tool::Arrow {
                for (i, label) in [
                    icon::ARROW_RIGHT,
                    icon::ARROWS_HORIZONTAL,
                    icon::ARROW_FAT_RIGHT,
                ]
                .iter()
                .enumerate()
                {
                    if button(
                        ui,
                        Rect::from_center_size(
                            end.center() + vec2(i as f32 * 39. - 39., 0.),
                            vec2(36., 30.),
                        ),
                        label,
                        "Forme de la flèche",
                        i == self.arrow,
                        18.,
                    ) {
                        self.arrow = i;
                    }
                }
            } else if self.tool == Tool::Text {
                if let Some(t) = &mut self.typing {
                    t.color = self.color;
                    t.width = self.width;
                    let response = ui.put(
                        end,
                        TextEdit::singleline(&mut t.text)
                            .id(self.text_id)
                            .hint_text("Ton texte")
                            .char_limit(500),
                    );
                    if !response.has_focus() && !ui.input(|i| i.pointer.primary_down()) {
                        response.request_focus();
                    }
                } else {
                    ui.painter().text(
                        end.center(),
                        Align2::CENTER_CENTER,
                        "Clique dans la zone",
                        FontId::proportional(13.),
                        C::WHITE,
                    );
                }
            } else {
                ui.painter().line_segment(
                    [end.left_center() + vec2(6., 0.), end.center()],
                    Stroke::new(self.width, self.color),
                );
                ui.painter().text(
                    end.right_center() - vec2(6., 0.),
                    Align2::RIGHT_CENTER,
                    format!("{} px", self.width),
                    FontId::monospace(12.),
                    C::WHITE,
                );
            }
        }
        action
    }
}

fn magnify(p: &Painter, point: Pos2, area: Rect, id: TextureId, img: &RgbaImage) {
    let size = vec2(146., 174.);
    let x = if point.x + size.x + 23. < area.right() {
        point.x + 22.
    } else {
        point.x - size.x - 22.
    };
    let y = (point.y + 18.).min(area.bottom() - size.y - 10.).max(8.);
    let r = Rect::from_min_size(pos2(x, y), size);
    panel(p, r);
    let lens = Rect::from_min_size(r.min + vec2(8., 8.), Vec2::splat(130.));
    let dims = vec2(img.width() as f32, img.height() as f32);
    let pixel = ((point - area.min) * dims / area.size())
        .floor()
        .min(dims - Vec2::splat(1.));
    let uv = Rect::from_center_size(
        ((pixel + Vec2::splat(0.5)) / dims).to_pos2(),
        Vec2::splat(13.) / dims,
    );
    p.image(id, lens, uv, C::WHITE);
    for i in 0..=13 {
        let d = i as f32 * 10.;
        let stroke = Stroke::new(0.7_f32, C::from_black_alpha(80));
        p.vline(lens.left() + d, lens.y_range(), stroke);
        p.hline(lens.x_range(), lens.top() + d, stroke);
    }
    let center = Rect::from_center_size(lens.center(), Vec2::splat(10.));
    p.rect_stroke(
        center,
        0.,
        Stroke::new(3.0_f32, C::BLACK),
        StrokeKind::Outside,
    );
    p.rect_stroke(
        center,
        0.,
        Stroke::new(2.0_f32, C::WHITE),
        StrokeKind::Outside,
    );
    let [r0, g, b, _] = img.get_pixel(pixel.x as _, pixel.y as _).0;
    p.text(
        r.center_bottom() - vec2(0., 18.),
        Align2::CENTER_CENTER,
        format!("#{r0:02X}{g:02X}{b:02X}"),
        FontId::monospace(14.),
        C::WHITE,
    );
}
impl Editor {
    pub fn release_textures(&mut self) {
        self.tex = None;
        self.blurs.clear();
    }
}

impl Editor {
    pub(super) fn demo_selection(&mut self, area: Rect) {
        let r = area.shrink2(area.size() * 0.19);
        self.region = Some(r);
        self.tool = Tool::Arrow;
        let a = r.min + r.size() * vec2(0.33, 0.49);
        let b = r.min + r.size() * vec2(0.62, 0.20);
        for (tool, points, text, color) in [
            (Tool::Arrow, vec![a, b], "", PALETTE[0]),
            (Tool::Text, vec![a - vec2(116., 4.)], "Soleil", BAR),
        ] {
            self.marks.push(Mark {
                tool,
                points,
                text: text.into(),
                color,
                width: 5.,
                variant: 0,
            });
        }
    }
}

impl Editor {
    pub(super) fn demo_lens(&self, ctx: &Context, area: Rect) {
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("demo lens")));
        magnify(
            &p,
            area.min + area.size() * vec2(0.69, 0.27),
            area,
            self.tex.as_ref().unwrap().id(),
            &self.shot.image,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(p: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    fn frame(ctx: &Context, edit: &mut Editor, events: Vec<Event>) -> Option<Action> {
        let mut action = None;
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 768.))),
                ..Default::default()
            },
            |ctx| action = edit.draw(ctx).or(action),
        );
        action
    }
    fn drag(ctx: &Context, edit: &mut Editor, a: Pos2, b: Pos2) {
        frame(ctx, edit, vec![Event::PointerMoved(a), event(a, true)]);
        frame(ctx, edit, vec![Event::PointerMoved(b), event(b, false)]);
        frame(ctx, edit, vec![]);
    }
    fn key(k: Key, cmd: bool) -> Event {
        Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers {
                command: cmd,
                ..Default::default()
            },
        }
    }
    #[test]
    fn click_window_draw_undo_and_submit() {
        let ctx = Context::default();
        let win = Rect::from_min_max(pos2(100., 100.), pos2(824., 500.));
        let mut edit = Editor::new(
            Frozen::new(RgbaImage::new(1024, 768), vec![win]),
            Format::Gif,
        );
        let edge = pos2(97., 154.);
        assert_eq!(snap_windows(&[win], edge), pos2(100., 154.));
        frame(&ctx, &mut edit, vec![]);
        drag(&ctx, &mut edit, edge, edge);
        assert_eq!(edit.region, Some(win));
        let (bar, _) = edit.bars(Rect::from_min_size(Pos2::ZERO, vec2(1024., 768.)), win);
        let click = |e: &mut Editor, x| {
            let p = bar.left_center() + vec2(x, 0.);
            drag(&ctx, e, p, p);
        };
        // Without OCR the tools move one mode button (52 + 3 points) to the left.
        let shift = if super::super::ocr::SUPPORTED {
            0.
        } else {
            55.
        };
        click(&mut edit, 144.);
        assert_eq!(edit.mode, Format::Mp4);
        click(&mut edit, 286. - shift);
        assert_eq!(edit.tool, Tool::Pen);
        drag(&ctx, &mut edit, pos2(163., 221.), pos2(300., 300.));
        assert_eq!(edit.marks.len(), 1);
        assert_eq!(edit.marks[0].tool, Tool::Pen);
        click(&mut edit, 539. - shift);
        assert!(edit.marks.is_empty());
        click(&mut edit, 497. - shift);
        assert_eq!(edit.tool, Tool::Text);
        let origin = pos2(425., 350.);
        drag(&ctx, &mut edit, origin, origin);
        frame(&ctx, &mut edit, vec![Event::Text("Essai".into())]);
        assert_eq!(
            frame(&ctx, &mut edit, vec![key(Key::Enter, false)]),
            Some(Action::Submit)
        );
        assert_eq!(edit.marks[0].text, "Essai");
    }
    #[test]
    fn free_region_in_reverse_and_cancel() {
        let ctx = Context::default();
        let mut edit = Editor::new(Frozen::new(RgbaImage::new(1024, 768), vec![]), Format::Png);
        frame(&ctx, &mut edit, vec![]);
        let a = pos2(630., 400.);
        let b = pos2(120., 85.);
        drag(&ctx, &mut edit, a, b);
        assert_eq!(edit.region, Some(Rect::from_two_pos(a, b)));
        assert_eq!(
            frame(&ctx, &mut edit, vec![key(Key::Escape, false)]),
            Some(Action::Cancel)
        );
    }
}
