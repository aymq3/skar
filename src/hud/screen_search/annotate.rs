use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use egui::{Color32, Pos2, Rect, Stroke, StrokeKind};
use image::{imageops, Rgba, RgbaImage};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke as SkiaStroke,
    Transform,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    None,
    Pen,
    Arrow,
    Rect,
    Text,
}

pub const PALETTE: [([u8; 4], &str); 6] = [
    ([239, 68, 68, 255], "Red"),
    ([250, 204, 21, 255], "Yellow"),
    ([34, 197, 94, 255], "Green"),
    ([56, 189, 248, 255], "Cyan"),
    ([255, 255, 255, 255], "White"),
    ([0, 0, 0, 255], "Black"),
];

pub const MIN_THICKNESS: f32 = 1.0;
pub const MAX_THICKNESS: f32 = 24.0;
pub const DEFAULT_THICKNESS: f32 = 4.0;

#[derive(Clone, Debug)]
pub enum Shape {
    Pen {
        points: Vec<[f32; 2]>,
        color: [u8; 4],
        width: f32,
    },
    Arrow {
        start: [f32; 2],
        end: [f32; 2],
        color: [u8; 4],
        width: f32,
    },
    Rect {
        min: [f32; 2],
        max: [f32; 2],
        color: [u8; 4],
        width: f32,
    },
    Text {
        pos: [f32; 2],
        text: String,
        color: [u8; 4],
        width: f32,
    },
}

#[derive(Clone, Debug)]
struct TextDraft {
    pos: [f32; 2],
    text: String,
    color: [u8; 4],
    width: f32,
}

pub struct AnnotationState {
    pub tool: Tool,
    pub color_index: usize,
    pub thickness: f32,
    pub shapes: Vec<Shape>,
    draft: Option<Shape>,
    editing_text: Option<TextDraft>,
}

impl Default for AnnotationState {
    fn default() -> Self {
        Self {
            tool: Tool::None,
            color_index: 0,
            thickness: DEFAULT_THICKNESS,
            shapes: Vec::new(),
            draft: None,
            editing_text: None,
        }
    }
}

impl AnnotationState {
    pub fn current_color(&self) -> [u8; 4] {
        PALETTE
            .get(self.color_index)
            .map(|(c, _)| *c)
            .unwrap_or(PALETTE[0].0)
    }

    pub fn is_typing(&self) -> bool {
        self.editing_text.is_some()
    }

    pub fn clear_shapes(&mut self) {
        self.shapes.clear();
        self.draft = None;
        self.editing_text = None;
    }

    pub fn undo(&mut self) -> bool {
        if self.editing_text.is_some() {
            self.editing_text = None;
            return true;
        }
        self.shapes.pop().is_some()
    }

    pub fn commit_text(&mut self) {
        if let Some(draft) = self.editing_text.take() {
            if !draft.text.is_empty() {
                self.shapes.push(Shape::Text {
                    pos: draft.pos,
                    text: draft.text,
                    color: draft.color,
                    width: draft.width,
                });
            }
        }
    }

    pub fn toggle_tool(&mut self, tool: Tool) {
        self.commit_text();
        self.tool = if self.tool == tool { Tool::None } else { tool };
    }

    pub fn set_color(&mut self, index: usize) {
        self.color_index = index;
        if let Some(draft) = &mut self.editing_text {
            if let Some((rgba, _)) = PALETTE.get(index) {
                draft.color = *rgba;
            }
        }
    }

    pub fn adjust_thickness(&mut self, delta_y: f32) {
        if self.tool == Tool::None || delta_y == 0.0 {
            return;
        }
        let step = if delta_y.abs() >= 20.0 {
            (delta_y / 20.0).round()
        } else {
            delta_y.signum()
        };
        self.thickness = (self.thickness + step).clamp(MIN_THICKNESS, MAX_THICKNESS);
    }

    pub fn begin_at(&mut self, px: [f32; 2]) {
        let color = self.current_color();
        let width = self.thickness;
        match self.tool {
            Tool::None => {}
            Tool::Pen => {
                self.draft = Some(Shape::Pen {
                    points: vec![px],
                    color,
                    width,
                });
            }
            Tool::Arrow => {
                self.draft = Some(Shape::Arrow {
                    start: px,
                    end: px,
                    color,
                    width,
                });
            }
            Tool::Rect => {
                self.draft = Some(Shape::Rect {
                    min: px,
                    max: px,
                    color,
                    width,
                });
            }
            Tool::Text => {
                self.commit_text();
                self.editing_text = Some(TextDraft {
                    pos: px,
                    text: String::new(),
                    color,
                    width,
                });
            }
        }
    }

    pub fn update_drag(&mut self, px: [f32; 2]) {
        let Some(draft) = &mut self.draft else {
            return;
        };
        match draft {
            Shape::Pen { points, .. } => {
                if let Some(last) = points.last() {
                    let dx = px[0] - last[0];
                    let dy = px[1] - last[1];
                    if dx * dx + dy * dy >= 1.5 {
                        points.push(px);
                    }
                } else {
                    points.push(px);
                }
            }
            Shape::Arrow { end, .. } => {
                *end = px;
            }
            Shape::Rect { max, .. } => {
                *max = px;
            }
            Shape::Text { .. } => {}
        }
    }

    pub fn end_drag(&mut self) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        match draft {
            Shape::Pen { points, color, width } => {
                if !points.is_empty() {
                    self.shapes.push(Shape::Pen {
                        points,
                        color,
                        width,
                    });
                }
            }
            Shape::Arrow {
                start,
                end,
                color,
                width,
            } => {
                let dx = end[0] - start[0];
                let dy = end[1] - start[1];
                if dx * dx + dy * dy >= 4.0 {
                    self.shapes.push(Shape::Arrow {
                        start,
                        end,
                        color,
                        width,
                    });
                }
            }
            Shape::Rect {
                min,
                max,
                color,
                width,
            } => {
                let rmin = [min[0].min(max[0]), min[1].min(max[1])];
                let rmax = [min[0].max(max[0]), min[1].max(max[1])];
                if (rmax[0] - rmin[0]) >= 2.0 && (rmax[1] - rmin[1]) >= 2.0 {
                    self.shapes.push(Shape::Rect {
                        min: rmin,
                        max: rmax,
                        color,
                        width,
                    });
                }
            }
            Shape::Text { .. } => {}
        }
    }

    pub fn handle_text_input(&mut self, ctx: &egui::Context) {
        let Some(draft) = &mut self.editing_text else {
            return;
        };
        let mut commit = false;
        let mut cancel = false;
        ctx.input(|input| {
            for event in &input.events {
                if let egui::Event::Text(text) = event {
                    for ch in text.chars() {
                        if !ch.is_control() {
                            draft.text.push(ch);
                        }
                    }
                }
            }
            if input.key_pressed(egui::Key::Backspace) {
                draft.text.pop();
            }
            if input.key_pressed(egui::Key::Enter) {
                commit = true;
            }
            if input.key_pressed(egui::Key::Escape) {
                cancel = true;
            }
        });
        if cancel {
            self.editing_text = None;
        } else if commit {
            self.commit_text();
        }
    }

    pub fn paint_live(
        &self,
        painter: &egui::Painter,
        canvas: Rect,
        display_size: (u32, u32),
        time: f64,
    ) {
        let scale_x = canvas.width() / display_size.0.max(1) as f32;
        let scale_y = canvas.height() / display_size.1.max(1) as f32;
        let scale = (scale_x + scale_y) * 0.5;
        let to_canvas = |p: [f32; 2]| {
            Pos2::new(
                canvas.left() + p[0] * scale_x,
                canvas.top() + p[1] * scale_y,
            )
        };

        for shape in self.shapes.iter().chain(self.draft.iter()) {
            paint_shape(painter, shape, &to_canvas, scale);
        }

        if let Some(draft) = &self.editing_text {
            let pos = to_canvas(draft.pos);
            let color = Color32::from_rgba_unmultiplied(
                draft.color[0],
                draft.color[1],
                draft.color[2],
                draft.color[3],
            );
            let font_size = text_px_size(draft.width) * scale;
            let font_id = egui::FontId::proportional(font_size);
            let galley = painter.layout_no_wrap(draft.text.clone(), font_id, color);
            let text_w = galley.size().x;
            let line_h = galley.size().y.max(font_size);
            painter.galley(pos, galley, color);
            if ((time * 2.0) as u64).is_multiple_of(2) {
                let cx = pos.x + text_w + 1.0;
                painter.line_segment(
                    [Pos2::new(cx, pos.y), Pos2::new(cx, pos.y + line_h)],
                    Stroke::new(2.0_f32, color),
                );
            }
        }
    }
}

pub fn text_px_size(thickness: f32) -> f32 {
    12.0 + thickness * 3.0
}

fn arrow_geometry(start: [f32; 2], end: [f32; 2], width: f32) -> Option<([f32; 2], [[f32; 2]; 3])> {
    let dx = end[0] - start[0];
    let dy = end[1] - start[1];
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;
    let head_len = {
        // Short arrows: keep the head within the shaft (clamp panics if min > max).
        let max_head = len * 0.65;
        (width * 3.5).clamp(10.0_f32.min(max_head), max_head)
    };
    let head_half = head_len * 0.45;
    let shaft_end = [end[0] - ux * head_len * 0.7, end[1] - uy * head_len * 0.7];
    let left = [
        end[0] - ux * head_len + px * head_half,
        end[1] - uy * head_len + py * head_half,
    ];
    let right = [
        end[0] - ux * head_len - px * head_half,
        end[1] - uy * head_len - py * head_half,
    ];
    Some((shaft_end, [end, left, right]))
}

fn paint_shape(
    painter: &egui::Painter,
    shape: &Shape,
    to_canvas: &impl Fn([f32; 2]) -> Pos2,
    scale: f32,
) {
    match shape {
        Shape::Pen {
            points,
            color,
            width,
        } => {
            if points.is_empty() {
                return;
            }
            let c = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
            let w = (width * scale).max(1.0);
            if points.len() == 1 {
                painter.circle_filled(to_canvas(points[0]), w * 0.5, c);
            } else {
                let pts: Vec<Pos2> = points.iter().copied().map(to_canvas).collect();
                painter.add(egui::Shape::line(pts, Stroke::new(w, c)));
            }
        }
        Shape::Arrow {
            start,
            end,
            color,
            width,
        } => {
            let c = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
            let w = (width * scale).max(1.0);
            if let Some((shaft_end, tri)) = arrow_geometry(*start, *end, *width) {
                painter.line_segment([to_canvas(*start), to_canvas(shaft_end)], Stroke::new(w, c));
                painter.add(egui::Shape::convex_polygon(
                    vec![to_canvas(tri[0]), to_canvas(tri[1]), to_canvas(tri[2])],
                    c,
                    Stroke::NONE,
                ));
            }
        }
        Shape::Rect {
            min,
            max,
            color,
            width,
        } => {
            let c = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
            let w = (width * scale).max(1.0);
            let p1 = to_canvas(*min);
            let p2 = to_canvas(*max);
            let rect = Rect::from_two_pos(p1, p2);
            painter.rect_stroke(rect, 0.0, Stroke::new(w, c), StrokeKind::Middle);
        }
        Shape::Text {
            pos,
            text,
            color,
            width,
        } => {
            let c = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
            let font_size = text_px_size(*width) * scale;
            painter.text(
                to_canvas(*pos),
                egui::Align2::LEFT_TOP,
                text,
                egui::FontId::proportional(font_size),
                c,
            );
        }
    }
}

pub fn render(base: &RgbaImage, crop: (u32, u32, u32, u32), shapes: &[Shape]) -> RgbaImage {
    let (cx, cy, cw, ch) = crop;
    let mut cropped = imageops::crop_imm(base, cx, cy, cw, ch).to_image();
    if shapes.is_empty() || cw == 0 || ch == 0 {
        return cropped;
    }

    let Some(mut pixmap) = Pixmap::new(cw, ch) else {
        return cropped;
    };
    for (dst, src) in pixmap
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(cropped.as_raw().as_chunks::<4>().0.iter())
    {
        let a = src[3] as f32 / 255.0;
        dst[0] = (src[0] as f32 * a).round() as u8;
        dst[1] = (src[1] as f32 * a).round() as u8;
        dst[2] = (src[2] as f32 * a).round() as u8;
        dst[3] = src[3];
    }

    let ox = cx as f32;
    let oy = cy as f32;
    let shift = |p: [f32; 2]| (p[0] - ox, p[1] - oy);

    let mut text_shapes = Vec::new();
    for shape in shapes {
        match shape {
            Shape::Pen {
                points,
                color,
                width,
            } => {
                if points.is_empty() {
                    continue;
                }
                let paint = solid_paint(*color);
                if points.len() == 1 {
                    let (x, y) = shift(points[0]);
                    if let Some(path) = PathBuilder::from_circle(x, y, (*width * 0.5).max(0.5)) {
                        pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                    }
                } else {
                    let mut pb = PathBuilder::new();
                    let (x0, y0) = shift(points[0]);
                    pb.move_to(x0, y0);
                    for &pt in &points[1..] {
                        let (x, y) = shift(pt);
                        pb.line_to(x, y);
                    }
                    if let Some(path) = pb.finish() {
                        let stroke = round_stroke(*width);
                        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                    }
                }
            }
            Shape::Arrow {
                start,
                end,
                color,
                width,
            } => {
                let Some((shaft_end, tri)) = arrow_geometry(*start, *end, *width) else {
                    continue;
                };
                let paint = solid_paint(*color);
                let mut pb = PathBuilder::new();
                let (sx, sy) = shift(*start);
                let (ex, ey) = shift(shaft_end);
                pb.move_to(sx, sy);
                pb.line_to(ex, ey);
                if let Some(path) = pb.finish() {
                    let stroke = round_stroke(*width);
                    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }

                let mut head = PathBuilder::new();
                let (t0x, t0y) = shift(tri[0]);
                let (t1x, t1y) = shift(tri[1]);
                let (t2x, t2y) = shift(tri[2]);
                head.move_to(t0x, t0y);
                head.line_to(t1x, t1y);
                head.line_to(t2x, t2y);
                head.close();
                if let Some(path) = head.finish() {
                    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                }
            }
            Shape::Rect {
                min,
                max,
                color,
                width,
            } => {
                let (x0, y0) = shift([min[0].min(max[0]), min[1].min(max[1])]);
                let (x1, y1) = shift([min[0].max(max[0]), min[1].max(max[1])]);
                if let Some(rect) = tiny_skia::Rect::from_ltrb(x0, y0, x1, y1) {
                    let path = PathBuilder::from_rect(rect);
                    let paint = solid_paint(*color);
                    let stroke = SkiaStroke {
                        width: *width,
                        line_cap: LineCap::Square,
                        line_join: LineJoin::Miter,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
            Shape::Text {
                pos,
                text,
                color,
                width,
            } => {
                text_shapes.push((shift(*pos), text.as_str(), *color, *width));
            }
        }
    }

    for (dst, src) in cropped
        .as_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(pixmap.data().as_chunks::<4>().0.iter())
    {
        let a = src[3];
        if a == 0 {
            dst.copy_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            dst.copy_from_slice(src);
        } else {
            let af = a as f32 / 255.0;
            dst[0] = (src[0] as f32 / af).min(255.0).round() as u8;
            dst[1] = (src[1] as f32 / af).min(255.0).round() as u8;
            dst[2] = (src[2] as f32 / af).min(255.0).round() as u8;
            dst[3] = a;
        }
    }

    if !text_shapes.is_empty() {
        if let Ok(font) = FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT) {
            for ((tx, ty), text, color, width) in text_shapes {
                draw_text(&mut cropped, &font, tx, ty, text, color, text_px_size(width));
            }
        }
    }

    cropped
}

fn solid_paint(color: [u8; 4]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(color[0], color[1], color[2], color[3]));
    paint.anti_alias = true;
    paint
}

fn round_stroke(width: f32) -> SkiaStroke {
    SkiaStroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }
}

fn draw_text(
    img: &mut RgbaImage,
    font: &FontRef<'_>,
    start_x: f32,
    start_y: f32,
    text: &str,
    color: [u8; 4],
    font_size: f32,
) {
    let scale = PxScale::from(font_size);
    let scaled = font.as_scaled(scale);
    let line_height = scaled.height() + scaled.line_gap();
    let img_w = img.width() as i32;
    let img_h = img.height() as i32;

    for (line_idx, line) in text.split('\n').enumerate() {
        let mut cursor_x = start_x;
        let baseline_y = start_y + scaled.ascent() + line_idx as f32 * line_height;
        let mut prev_glyph = None;

        for ch in line.chars() {
            let gid = scaled.glyph_id(ch);
            if let Some(prev) = prev_glyph {
                cursor_x += scaled.kern(prev, gid);
            }
            let glyph = gid.with_scale_and_position(scale, ab_glyph::point(cursor_x, baseline_y));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                let bx = bounds.min.x.floor() as i32;
                let by = bounds.min.y.floor() as i32;
                outlined.draw(|gx, gy, cov| {
                    let px = bx + gx as i32;
                    let py = by + gy as i32;
                    if px >= 0 && py >= 0 && px < img_w && py < img_h {
                        let alpha = (cov.clamp(0.0, 1.0) * (color[3] as f32 / 255.0)).clamp(0.0, 1.0);
                        if alpha > 0.0 {
                            let dst = img.get_pixel_mut(px as u32, py as u32);
                            let inv = 1.0 - alpha;
                            let r = (color[0] as f32 * alpha + dst[0] as f32 * inv).round() as u8;
                            let g = (color[1] as f32 * alpha + dst[1] as f32 * inv).round() as u8;
                            let b = (color[2] as f32 * alpha + dst[2] as f32 * inv).round() as u8;
                            let a = (255.0 * (alpha + (dst[3] as f32 / 255.0) * inv)).round() as u8;
                            *dst = Rgba([r, g, b, a]);
                        }
                    }
                });
            }
            cursor_x += scaled.h_advance(gid);
            prev_glyph = Some(gid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_thick_arrows_do_not_panic() {
        for len in [1.0_f32, 2.0, 5.0, 14.0, 16.0, 300.0] {
            for width in [1.0_f32, 4.0, 24.0] {
                let _ = arrow_geometry([10.0, 10.0], [10.0 + len, 10.0], width);
            }
        }
    }

    fn blank_base(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, Rgba([10, 20, 30, 255]))
    }

    #[test]
    fn rectangle_edge_takes_color_and_center_keeps_base() {
        let base = blank_base(100, 100);
        let red = [239, 68, 68, 255];
        let shapes = vec![Shape::Rect {
            min: [20.0, 20.0],
            max: [80.0, 80.0],
            color: red,
            width: 4.0,
        }];
        let out = render(&base, (0, 0, 100, 100), &shapes);
        assert_eq!(out.get_pixel(20, 50).0, red);
        assert_eq!(out.get_pixel(50, 50).0, [10, 20, 30, 255]);
    }

    #[test]
    fn pen_stroke_and_arrow_change_pixels_along_path() {
        let base = blank_base(100, 100);
        let green = [34, 197, 94, 255];
        let yellow = [250, 204, 21, 255];
        let shapes = vec![
            Shape::Pen {
                points: vec![[10.0, 10.0], [50.0, 10.0]],
                color: green,
                width: 4.0,
            },
            Shape::Arrow {
                start: [10.0, 60.0],
                end: [80.0, 60.0],
                color: yellow,
                width: 4.0,
            },
        ];
        let out = render(&base, (0, 0, 100, 100), &shapes);
        assert_eq!(out.get_pixel(30, 10).0, green);
        assert_eq!(out.get_pixel(40, 60).0, yellow);
        assert_eq!(out.get_pixel(73, 60).0, yellow);
        assert_ne!(out.get_pixel(79, 60).0, [10, 20, 30, 255]);
    }

    #[test]
    fn text_changes_some_pixels() {
        let base = blank_base(120, 60);
        let white = [255, 255, 255, 255];
        let shapes = vec![Shape::Text {
            pos: [10.0, 10.0],
            text: "Skar".into(),
            color: white,
            width: 4.0,
        }];
        let out = render(&base, (0, 0, 120, 60), &shapes);
        let changed = out
            .pixels()
            .filter(|p| p.0 != [10, 20, 30, 255])
            .count();
        assert!(changed > 0);
    }

    #[test]
    fn shapes_outside_crop_are_clipped_without_panicking() {
        let base = blank_base(100, 100);
        let red = [239, 68, 68, 255];
        let shapes = vec![
            Shape::Rect {
                min: [-50.0, -50.0],
                max: [150.0, 150.0],
                color: red,
                width: 6.0,
            },
            Shape::Pen {
                points: vec![[0.0, 0.0], [99.0, 99.0]],
                color: red,
                width: 4.0,
            },
            Shape::Arrow {
                start: [0.0, 50.0],
                end: [200.0, 50.0],
                color: red,
                width: 4.0,
            },
            Shape::Text {
                pos: [90.0, 90.0],
                text: "Overflow".into(),
                color: red,
                width: 4.0,
            },
        ];
        let out = render(&base, (25, 25, 50, 50), &shapes);
        assert_eq!(out.dimensions(), (50, 50));
    }
}
