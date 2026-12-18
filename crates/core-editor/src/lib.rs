use image::{DynamicImage, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolKind {
    Select,
    Arrow,
    Line,
    Rect,
    FilledRect,
    Ellipse,
    Highlight,
    Pixelate,
    Blur,
    StepNumber,
    Text,
    Freehand,
    Crop,
    ColorPicker,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Annotation {
    Arrow {
        start: [f32; 2],
        end: [f32; 2],
        color: [u8; 4],
        thickness: f32,
    },
    Line {
        start: [f32; 2],
        end: [f32; 2],
        color: [u8; 4],
        thickness: f32,
    },
    Rect {
        min: [f32; 2],
        max: [f32; 2],
        color: [u8; 4],
        thickness: f32,
        filled: bool,
    },
    Ellipse {
        min: [f32; 2],
        max: [f32; 2],
        color: [u8; 4],
        thickness: f32,
    },
    Highlight {
        min: [f32; 2],
        max: [f32; 2],
        color: [u8; 4],
    },
    Pixelate {
        min: [f32; 2],
        max: [f32; 2],
        block_size: u32,
    },
    Blur {
        min: [f32; 2],
        max: [f32; 2],
        radius: u32,
    },
    StepNumber {
        pos: [f32; 2],
        number: u32,
        color: [u8; 4],
        radius: f32,
    },
    Text {
        pos: [f32; 2],
        text: String,
        color: [u8; 4],
        scale: u32,
        bg_color: Option<[u8; 4]>,
    },
    Freehand {
        points: Vec<[f32; 2]>,
        color: [u8; 4],
        thickness: f32,
    },
}

#[derive(Clone)]
struct EditorSnapshot {
    base_image: RgbaImage,
    annotations: Vec<Annotation>,
    step_counter: u32,
}

pub struct EditorDocument {
    pub base_image: RgbaImage,
    pub annotations: Vec<Annotation>,
    pub step_counter: u32,
    undo_stack: Vec<EditorSnapshot>,
    redo_stack: Vec<EditorSnapshot>,
}

impl EditorDocument {
    pub fn new(img: RgbaImage) -> Self {
        Self {
            base_image: img,
            annotations: Vec::new(),
            step_counter: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn from_dynamic(img: &DynamicImage) -> Self {
        Self::new(img.to_rgba8())
    }

    fn save_undo(&mut self) {
        if self.undo_stack.len() >= 40 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(EditorSnapshot {
            base_image: self.base_image.clone(),
            annotations: self.annotations.clone(),
            step_counter: self.step_counter,
        });
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(EditorSnapshot {
                base_image: self.base_image.clone(),
                annotations: self.annotations.clone(),
                step_counter: self.step_counter,
            });
            self.base_image = prev.base_image;
            self.annotations = prev.annotations;
            self.step_counter = prev.step_counter;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(EditorSnapshot {
                base_image: self.base_image.clone(),
                annotations: self.annotations.clone(),
                step_counter: self.step_counter,
            });
            self.base_image = next.base_image;
            self.annotations = next.annotations;
            self.step_counter = next.step_counter;
            true
        } else {
            false
        }
    }

    pub fn push_annotation(&mut self, ann: Annotation) {
        self.save_undo();
        if let Annotation::StepNumber { number, .. } = ann {
            self.step_counter = self.step_counter.max(number + 1);
        }
        self.annotations.push(ann);
    }

    pub fn clear_annotations(&mut self) {
        if !self.annotations.is_empty() {
            self.save_undo();
            self.annotations.clear();
            self.step_counter = 1;
        }
    }

    pub fn crop(&mut self, x: u32, y: u32, w: u32, h: u32) {
        let img = self.flatten();
        let (iw, ih) = img.dimensions();
        let cx = x.min(iw.saturating_sub(1));
        let cy = y.min(ih.saturating_sub(1));
        let cw = w.max(1).min(iw - cx);
        let ch = h.max(1).min(ih - cy);

        self.save_undo();
        self.base_image = image::imageops::crop_imm(&img, cx, cy, cw, ch).to_image();
        self.annotations.clear();
    }

    pub fn rotate_cw90(&mut self) {
        let flat = self.flatten();
        self.save_undo();
        self.base_image = image::imageops::rotate90(&flat);
        self.annotations.clear();
    }

    pub fn rotate_ccw90(&mut self) {
        let flat = self.flatten();
        self.save_undo();
        self.base_image = image::imageops::rotate270(&flat);
        self.annotations.clear();
    }

    pub fn flip_horizontal(&mut self) {
        let flat = self.flatten();
        self.save_undo();
        self.base_image = image::imageops::flip_horizontal(&flat);
        self.annotations.clear();
    }

    pub fn flip_vertical(&mut self) {
        let flat = self.flatten();
        self.save_undo();
        self.base_image = image::imageops::flip_vertical(&flat);
        self.annotations.clear();
    }

    pub fn apply_brightness_contrast(&mut self, brightness: i32, contrast: f32) {
        let flat = self.flatten();
        self.save_undo();
        let mut dyn_img = DynamicImage::ImageRgba8(flat);
        if brightness != 0 {
            dyn_img = dyn_img.brighten(brightness);
        }
        if contrast.abs() > 0.01 {
            dyn_img = dyn_img.adjust_contrast(contrast);
        }
        self.base_image = dyn_img.to_rgba8();
        self.annotations.clear();
    }

    /// Render the base image + all annotations into a single RGBA raster.
    pub fn flatten(&self) -> RgbaImage {
        let mut img = self.base_image.clone();
        for ann in &self.annotations {
            render_annotation(&mut img, ann);
        }
        img
    }
}

fn normalize_rect(a: [f32; 2], b: [f32; 2], w: u32, h: u32) -> (u32, u32, u32, u32) {
    let x0 = a[0].min(b[0]).clamp(0.0, w as f32) as u32;
    let y0 = a[1].min(b[1]).clamp(0.0, h as f32) as u32;
    let x1 = a[0].max(b[0]).clamp(0.0, w as f32) as u32;
    let y1 = a[1].max(b[1]).clamp(0.0, h as f32) as u32;
    (x0, y0, x1, y1)
}

fn blend_px(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 4]) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let sa = color[3] as f32 / 255.0;
    if sa <= 0.001 {
        return;
    }
    let dst = img.get_pixel_mut(x as u32, y as u32);
    if sa >= 0.999 {
        *dst = Rgba(color);
        return;
    }
    let inv = 1.0 - sa;
    dst[0] = (color[0] as f32 * sa + dst[0] as f32 * inv) as u8;
    dst[1] = (color[1] as f32 * sa + dst[1] as f32 * inv) as u8;
    dst[2] = (color[2] as f32 * sa + dst[2] as f32 * inv) as u8;
    dst[3] = 255;
}

fn draw_disc(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, color: [u8; 4]) {
    let ri = r.ceil() as i32;
    let r2 = r * r;
    let cxi = cx.round() as i32;
    let cyi = cy.round() as i32;
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            if (dx * dx + dy * dy) as f32 <= r2 {
                blend_px(img, cxi + dx, cyi + dy, color);
            }
        }
    }
}

fn draw_thick_line(img: &mut RgbaImage, p0: [f32; 2], p1: [f32; 2], thickness: f32, color: [u8; 4]) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = (dx * dx + dy * dy).sqrt();
    let steps = dist.ceil().max(1.0) as i32;
    let r = (thickness * 0.5).max(0.8);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        draw_disc(img, p0[0] + dx * t, p0[1] + dy * t, r, color);
    }
}

fn render_annotation(img: &mut RgbaImage, ann: &Annotation) {
    let (w, h) = img.dimensions();
    match ann {
        Annotation::Line {
            start,
            end,
            color,
            thickness,
        } => {
            draw_thick_line(img, *start, *end, *thickness, *color);
        }
        Annotation::Arrow {
            start,
            end,
            color,
            thickness,
        } => {
            draw_thick_line(img, *start, *end, *thickness, *color);
            let dx = end[0] - start[0];
            let dy = end[1] - start[1];
            let len = (dx * dx + dy * dy).sqrt().max(1.0);
            let ux = dx / len;
            let uy = dy / len;
            let head_len = (thickness * 4.2).clamp(12.0, 40.0);
            let angle = 0.45_f32;
            let cos_a = angle.cos();
            let sin_a = angle.sin();
            let left = [
                end[0] - head_len * (ux * cos_a - uy * sin_a),
                end[1] - head_len * (ux * sin_a + uy * cos_a),
            ];
            let right = [
                end[0] - head_len * (ux * cos_a + uy * sin_a),
                end[1] - head_len * (-ux * sin_a + uy * cos_a),
            ];
            draw_thick_line(img, *end, left, *thickness, *color);
            draw_thick_line(img, *end, right, *thickness, *color);
        }
        Annotation::Rect {
            min,
            max,
            color,
            thickness,
            filled,
        } => {
            let (x0, y0, x1, y1) = normalize_rect(*min, *max, w, h);
            if *filled {
                for y in y0..y1 {
                    for x in x0..x1 {
                        blend_px(img, x as i32, y as i32, *color);
                    }
                }
            } else {
                let p00 = [x0 as f32, y0 as f32];
                let p10 = [x1 as f32, y0 as f32];
                let p11 = [x1 as f32, y1 as f32];
                let p01 = [x0 as f32, y1 as f32];
                draw_thick_line(img, p00, p10, *thickness, *color);
                draw_thick_line(img, p10, p11, *thickness, *color);
                draw_thick_line(img, p11, p01, *thickness, *color);
                draw_thick_line(img, p01, p00, *thickness, *color);
            }
        }
        Annotation::Ellipse {
            min,
            max,
            color,
            thickness,
        } => {
            let cx = (min[0] + max[0]) * 0.5;
            let cy = (min[1] + max[1]) * 0.5;
            let rx = ((max[0] - min[0]).abs() * 0.5).max(1.0);
            let ry = ((max[1] - min[1]).abs() * 0.5).max(1.0);
            let steps = ((rx + ry) * 3.0).clamp(32.0, 720.0) as usize;
            let r = (thickness * 0.5).max(1.0);
            for i in 0..steps {
                let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
                draw_disc(img, cx + rx * a.cos(), cy + ry * a.sin(), r, *color);
            }
        }
        Annotation::Highlight { min, max, color } => {
            let (x0, y0, x1, y1) = normalize_rect(*min, *max, w, h);
            let mut c = *color;
            c[3] = c[3].min(110);
            for y in y0..y1 {
                for x in x0..x1 {
                    blend_px(img, x as i32, y as i32, c);
                }
            }
        }
        Annotation::Pixelate {
            min,
            max,
            block_size,
        } => {
            let (x0, y0, x1, y1) = normalize_rect(*min, *max, w, h);
            let bs = (*block_size).max(4);
            let mut by = y0;
            while by < y1 {
                let mut bx = x0;
                while bx < x1 {
                    let ex = (bx + bs).min(x1);
                    let ey = (by + bs).min(y1);
                    let mut sum = [0u64; 4];
                    let mut count = 0u64;
                    for y in by..ey {
                        for x in bx..ex {
                            let p = img.get_pixel(x, y).0;
                            sum[0] += p[0] as u64;
                            sum[1] += p[1] as u64;
                            sum[2] += p[2] as u64;
                            sum[3] += p[3] as u64;
                            count += 1;
                        }
                    }
                    if count > 0 {
                        let avg = Rgba([
                            (sum[0] / count) as u8,
                            (sum[1] / count) as u8,
                            (sum[2] / count) as u8,
                            (sum[3] / count) as u8,
                        ]);
                        for y in by..ey {
                            for x in bx..ex {
                                img.put_pixel(x, y, avg);
                            }
                        }
                    }
                    bx += bs;
                }
                by += bs;
            }
        }
        Annotation::Blur { min, max, radius } => {
            let (x0, y0, x1, y1) = normalize_rect(*min, *max, w, h);
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            let crop = image::imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image();
            let blurred = image::imageops::blur(&crop, (*radius).max(2) as f32);
            image::imageops::overlay(img, &blurred, x0 as i64, y0 as i64);
        }
        Annotation::StepNumber {
            pos,
            number,
            color,
            radius,
        } => {
            let r = radius.max(12.0);
            draw_disc(img, pos[0], pos[1], r + 2.0, [255, 255, 255, 255]);
            draw_disc(img, pos[0], pos[1], r, *color);
            let label = number.to_string();
            let scale = ((r / 7.5).round() as u32).max(1);
            let tw = (label.len() as u32) * 6 * scale;
            let th = 7 * scale;
            draw_tiny_text(
                img,
                (pos[0] - tw as f32 * 0.5) as i32,
                (pos[1] - th as f32 * 0.5) as i32,
                &label,
                scale,
                [255, 255, 255, 255],
            );
        }
        Annotation::Text {
            pos,
            text,
            color,
            scale,
            bg_color,
        } => {
            let s = (*scale).clamp(1, 16);
            if let Some(bg) = bg_color {
                let pad = (4 * s) as i32;
                let tw = (text.chars().count() as u32 * 6 * s) as i32;
                let th = (7 * s) as i32;
                let x0 = (pos[0] as i32 - pad).max(0);
                let y0 = (pos[1] as i32 - pad).max(0);
                let x1 = (pos[0] as i32 + tw + pad).min(w as i32);
                let y1 = (pos[1] as i32 + th + pad).min(h as i32);
                for y in y0..y1 {
                    for x in x0..x1 {
                        blend_px(img, x, y, *bg);
                    }
                }
            }
            draw_tiny_text(img, pos[0] as i32, pos[1] as i32, text, s, *color);
        }
        Annotation::Freehand {
            points,
            color,
            thickness,
        } => {
            for pair in points.windows(2) {
                draw_thick_line(img, pair[0], pair[1], *thickness, *color);
            }
        }
    }
}

fn draw_tiny_text(img: &mut RgbaImage, x: i32, y: i32, text: &str, scale: u32, color: [u8; 4]) {
    for (idx, ch) in text.chars().enumerate() {
        let g = glyph_5x7(ch);
        let gx = x + (idx as i32) * 6 * (scale as i32);
        for (row, &bits) in g.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            blend_px(
                                img,
                                gx + col * scale as i32 + sx as i32,
                                y + row as i32 * scale as i32 + sy as i32,
                                color,
                            );
                        }
                    }
                }
            }
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        ' ' => [0x00; 7],
        _ => [0x1F, 0x11, 0x15, 0x15, 0x15, 0x11, 0x1F],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_annotations_pixelate_crop_undo_redo() {
        let base = RgbaImage::from_pixel(300, 200, Rgba([20, 40, 60, 255]));
        let mut doc = EditorDocument::new(base);
        doc.push_annotation(Annotation::Arrow {
            start: [10.0, 10.0],
            end: [100.0, 100.0],
            color: [255, 0, 0, 255],
            thickness: 4.0,
        });
        doc.push_annotation(Annotation::StepNumber {
            pos: [150.0, 100.0],
            number: 1,
            color: [220, 40, 40, 255],
            radius: 16.0,
        });
        doc.push_annotation(Annotation::Pixelate {
            min: [180.0, 20.0],
            max: [260.0, 80.0],
            block_size: 8,
        });

        let flat = doc.flatten();
        assert_eq!(flat.dimensions(), (300, 200));
        // Arrow endpoint should be red
        assert_eq!(flat.get_pixel(100, 100).0, [255, 0, 0, 255]);

        assert!(doc.undo());
        assert_eq!(doc.annotations.len(), 2);
        assert!(doc.redo());
        assert_eq!(doc.annotations.len(), 3);

        doc.crop(50, 50, 100, 80);
        assert_eq!(doc.base_image.dimensions(), (100, 80));
        assert!(doc.undo());
        assert_eq!(doc.base_image.dimensions(), (300, 200));
    }
}
