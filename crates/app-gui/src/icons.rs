use egui::{Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::theme::{palette, Skin};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Folder,
    FolderUp,
    Refresh,
    Save,
    Copy,
    Paste,
    PlayConvert,
    Settings,
    Sliders,
    Resize,
    RotateLeft,
    RotateRight,
    FlipH,
    Crop,
    Compare,
    Fullscreen,
    Magnifier,
    EyeDropper,
    CaptureScreen,
    CaptureWindow,
    CaptureRegion,
    CaptureScroll,
    DrawPencil,
    Arrow,
    Pixelate,
    StepBadge,
    Undo,
    Redo,
    Trash,
    BatchResizer,
    ViewerGrid,
    FloatingBar,
}

/// Crisp vector-rendered FastStone classic colorful icon button (1:1 Windows desktop toolbar look).
pub fn toolbar_icon_btn(
    ui: &mut Ui,
    skin: Skin,
    icon: IconKind,
    label: Option<&str>,
    tooltip: &str,
    active: bool,
) -> Response {
    let p = palette(skin);
    let icon_sz = 18.0;
    let text_w = label
        .map(|s| s.chars().count() as f32 * 6.8 + 6.0)
        .unwrap_or(0.0);
    let desired = Vec2::new(icon_sz + 10.0 + text_w, 26.0);

    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let painter = ui.painter();

    if active {
        painter.rect(
            rect,
            CornerRadius::same(2),
            p.selection_bg,
            Stroke::new(1.0, p.selection_border),
            StrokeKind::Inside,
        );
    } else if resp.hovered() {
        painter.rect(
            rect,
            CornerRadius::same(2),
            p.button_hover,
            Stroke::new(1.0, p.accent),
            StrokeKind::Inside,
        );
    }

    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.min.x + 5.0, rect.center().y - icon_sz * 0.5),
        Vec2::splat(icon_sz),
    );
    draw_icon(painter, icon_rect, icon, skin);

    if let Some(txt) = label {
        painter.text(
            Pos2::new(icon_rect.max.x + 5.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            txt,
            egui::FontId::proportional(12.0),
            p.text,
        );
    }

    resp.on_hover_text(tooltip)
}

pub fn draw_icon(painter: &egui::Painter, r: Rect, kind: IconKind, skin: Skin) {
    let p = palette(skin);
    let w = r.width();
    let h = r.height();
    let pt = |nx: f32, ny: f32| Pos2::new(r.min.x + nx * w, r.min.y + ny * h);

    let gold = Color32::from_rgb(232, 180, 44);
    let gold_dark = Color32::from_rgb(172, 126, 20);
    let blue = Color32::from_rgb(25, 118, 210);
    let blue_light = Color32::from_rgb(125, 190, 248);
    let green = Color32::from_rgb(46, 152, 68);
    let red = Color32::from_rgb(214, 58, 52);
    let teal = Color32::from_rgb(0, 145, 155);
    let dark = p.text;

    match kind {
        IconKind::Folder => {
            let tab = Rect::from_min_max(pt(0.08, 0.18), pt(0.48, 0.34));
            painter.rect_filled(tab, 1.0, gold);
            let body = Rect::from_min_max(pt(0.08, 0.30), pt(0.92, 0.85));
            painter.rect(body, 1.5, gold, Stroke::new(1.0, gold_dark), StrokeKind::Inside);
        }
        IconKind::FolderUp => {
            draw_icon(painter, r, IconKind::Folder, skin);
            let s = Stroke::new(1.8, blue);
            painter.line_segment([pt(0.5, 0.76), pt(0.5, 0.38)], s);
            painter.line_segment([pt(0.32, 0.54), pt(0.5, 0.38)], s);
            painter.line_segment([pt(0.68, 0.54), pt(0.5, 0.38)], s);
        }
        IconKind::Refresh => {
            let s = Stroke::new(1.8, green);
            painter.circle_stroke(pt(0.5, 0.5), w * 0.32, s);
            painter.line_segment([pt(0.75, 0.24), pt(0.84, 0.44)], s);
            painter.line_segment([pt(0.62, 0.42), pt(0.84, 0.44)], s);
        }
        IconKind::Save => {
            let body = Rect::from_min_max(pt(0.12, 0.12), pt(0.88, 0.88));
            painter.rect(body, 1.5, blue, Stroke::new(1.0, Color32::from_rgb(16, 78, 145)), StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(pt(0.24, 0.14), pt(0.70, 0.40)), 0.5, Color32::WHITE);
            painter.rect_filled(Rect::from_min_max(pt(0.24, 0.56), pt(0.76, 0.86)), 0.5, Color32::from_rgb(235, 242, 250));
        }
        IconKind::Copy => {
            let back = Rect::from_min_max(pt(0.14, 0.12), pt(0.66, 0.72));
            let front = Rect::from_min_max(pt(0.34, 0.28), pt(0.86, 0.88));
            painter.rect(back, 1.0, Color32::WHITE, Stroke::new(1.1, blue), StrokeKind::Inside);
            painter.rect(front, 1.0, Color32::from_rgb(232, 244, 255), Stroke::new(1.1, blue), StrokeKind::Inside);
        }
        IconKind::Paste => {
            let board = Rect::from_min_max(pt(0.18, 0.20), pt(0.82, 0.88));
            painter.rect(board, 1.5, gold, Stroke::new(1.0, gold_dark), StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(pt(0.34, 0.10), pt(0.66, 0.26)), 1.0, dark);
            painter.rect_filled(Rect::from_min_max(pt(0.28, 0.34), pt(0.72, 0.78)), 0.5, Color32::WHITE);
        }
        IconKind::PlayConvert => {
            let pts = vec![pt(0.22, 0.16), pt(0.84, 0.50), pt(0.22, 0.84)];
            painter.add(egui::Shape::convex_polygon(pts, green, Stroke::new(1.0, Color32::from_rgb(24, 100, 38))));
        }
        IconKind::Settings => {
            painter.circle_stroke(pt(0.5, 0.5), w * 0.28, Stroke::new(2.2, blue));
            painter.circle_filled(pt(0.5, 0.5), w * 0.12, p.panel_bg);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let p0 = pt(0.5 + a.cos() * 0.30, 0.5 + a.sin() * 0.30);
                let p1 = pt(0.5 + a.cos() * 0.44, 0.5 + a.sin() * 0.44);
                painter.line_segment([p0, p1], Stroke::new(2.0, blue));
            }
        }
        IconKind::Sliders => {
            for (y, kx) in [(0.26, 0.36), (0.50, 0.68), (0.74, 0.45)] {
                painter.line_segment([pt(0.12, y), pt(0.88, y)], Stroke::new(1.5, p.text_muted));
                painter.rect_filled(
                    Rect::from_center_size(pt(kx, y), Vec2::new(4.0, 6.0)),
                    1.0,
                    blue,
                );
            }
        }
        IconKind::Resize => {
            let big = Rect::from_min_max(pt(0.10, 0.10), pt(0.90, 0.90));
            let small = Rect::from_min_max(pt(0.10, 0.44), pt(0.56, 0.90));
            painter.rect(big, 1.0, Color32::TRANSPARENT, Stroke::new(1.2, p.text_muted), StrokeKind::Inside);
            painter.rect(small, 1.0, blue_light, Stroke::new(1.2, blue), StrokeKind::Inside);
            painter.line_segment([pt(0.56, 0.44), pt(0.84, 0.16)], Stroke::new(1.6, red));
        }
        IconKind::RotateLeft => {
            let s = Stroke::new(1.8, blue);
            painter.circle_stroke(pt(0.52, 0.54), w * 0.28, s);
            painter.line_segment([pt(0.24, 0.28), pt(0.24, 0.52)], s);
            painter.line_segment([pt(0.24, 0.52), pt(0.46, 0.48)], s);
        }
        IconKind::RotateRight => {
            let s = Stroke::new(1.8, blue);
            painter.circle_stroke(pt(0.48, 0.54), w * 0.28, s);
            painter.line_segment([pt(0.76, 0.28), pt(0.76, 0.52)], s);
            painter.line_segment([pt(0.76, 0.52), pt(0.54, 0.48)], s);
        }
        IconKind::FlipH => {
            let s = Stroke::new(1.5, teal);
            painter.line_segment([pt(0.5, 0.12), pt(0.5, 0.88)], Stroke::new(1.2, p.text_muted));
            painter.line_segment([pt(0.14, 0.50), pt(0.40, 0.24)], s);
            painter.line_segment([pt(0.14, 0.50), pt(0.40, 0.76)], s);
            painter.line_segment([pt(0.86, 0.50), pt(0.60, 0.24)], s);
            painter.line_segment([pt(0.86, 0.50), pt(0.60, 0.76)], s);
        }
        IconKind::Crop => {
            let s = Stroke::new(1.8, teal);
            painter.line_segment([pt(0.26, 0.10), pt(0.26, 0.74)], s);
            painter.line_segment([pt(0.26, 0.74), pt(0.90, 0.74)], s);
            painter.line_segment([pt(0.10, 0.26), pt(0.74, 0.26)], s);
            painter.line_segment([pt(0.74, 0.26), pt(0.74, 0.90)], s);
        }
        IconKind::Compare => {
            let left = Rect::from_min_max(pt(0.10, 0.16), pt(0.46, 0.84));
            let right = Rect::from_min_max(pt(0.54, 0.16), pt(0.90, 0.84));
            painter.rect(left, 1.0, blue_light, Stroke::new(1.2, blue), StrokeKind::Inside);
            painter.rect(right, 1.0, Color32::from_rgb(180, 232, 190), Stroke::new(1.2, green), StrokeKind::Inside);
        }
        IconKind::Fullscreen => {
            let s = Stroke::new(1.8, dark);
            painter.line_segment([pt(0.14, 0.36), pt(0.14, 0.14)], s);
            painter.line_segment([pt(0.14, 0.14), pt(0.36, 0.14)], s);
            painter.line_segment([pt(0.86, 0.36), pt(0.86, 0.14)], s);
            painter.line_segment([pt(0.86, 0.14), pt(0.64, 0.14)], s);
            painter.line_segment([pt(0.14, 0.64), pt(0.14, 0.86)], s);
            painter.line_segment([pt(0.14, 0.86), pt(0.36, 0.86)], s);
            painter.line_segment([pt(0.86, 0.64), pt(0.86, 0.86)], s);
            painter.line_segment([pt(0.86, 0.86), pt(0.64, 0.86)], s);
        }
        IconKind::Magnifier => {
            painter.circle(pt(0.42, 0.42), w * 0.26, Color32::from_rgba_unmultiplied(150, 210, 255, 90), Stroke::new(1.8, blue));
            painter.line_segment([pt(0.62, 0.62), pt(0.88, 0.88)], Stroke::new(2.4, dark));
        }
        IconKind::EyeDropper => {
            painter.line_segment([pt(0.20, 0.80), pt(0.62, 0.38)], Stroke::new(2.2, teal));
            painter.line_segment([pt(0.56, 0.32), pt(0.80, 0.16)], Stroke::new(3.2, red));
        }
        IconKind::CaptureScreen => {
            let mon = Rect::from_min_max(pt(0.10, 0.14), pt(0.90, 0.72));
            painter.rect(mon, 1.5, blue_light, Stroke::new(1.4, blue), StrokeKind::Inside);
            painter.line_segment([pt(0.50, 0.72), pt(0.50, 0.86)], Stroke::new(2.0, dark));
            painter.line_segment([pt(0.30, 0.86), pt(0.70, 0.86)], Stroke::new(2.0, dark));
        }
        IconKind::CaptureWindow => {
            let win = Rect::from_min_max(pt(0.12, 0.16), pt(0.88, 0.84));
            painter.rect(win, 1.0, Color32::WHITE, Stroke::new(1.2, blue), StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(pt(0.12, 0.16), pt(0.88, 0.34)), 0.5, blue);
        }
        IconKind::CaptureRegion => {
            let r_box = Rect::from_min_max(pt(0.16, 0.16), pt(0.84, 0.84));
            painter.rect(r_box, 0.0, Color32::from_rgba_unmultiplied(235, 52, 52, 35), Stroke::new(1.6, red), StrokeKind::Inside);
            painter.line_segment([pt(0.50, 0.06), pt(0.50, 0.24)], Stroke::new(1.4, red));
            painter.line_segment([pt(0.50, 0.76), pt(0.50, 0.94)], Stroke::new(1.4, red));
            painter.line_segment([pt(0.06, 0.50), pt(0.24, 0.50)], Stroke::new(1.4, red));
            painter.line_segment([pt(0.76, 0.50), pt(0.94, 0.50)], Stroke::new(1.4, red));
        }
        IconKind::CaptureScroll => {
            let page = Rect::from_min_max(pt(0.16, 0.10), pt(0.72, 0.90));
            painter.rect(page, 1.0, Color32::WHITE, Stroke::new(1.2, dark), StrokeKind::Inside);
            let s = Stroke::new(1.8, green);
            painter.line_segment([pt(0.84, 0.18), pt(0.84, 0.82)], s);
            painter.line_segment([pt(0.74, 0.68), pt(0.84, 0.82)], s);
            painter.line_segment([pt(0.94, 0.68), pt(0.84, 0.82)], s);
        }
        IconKind::DrawPencil => {
            painter.line_segment([pt(0.18, 0.82), pt(0.74, 0.26)], Stroke::new(2.8, gold));
            painter.line_segment([pt(0.14, 0.86), pt(0.26, 0.74)], Stroke::new(2.0, dark));
            painter.line_segment([pt(0.72, 0.28), pt(0.84, 0.16)], Stroke::new(2.8, red));
        }
        IconKind::Arrow => {
            let s = Stroke::new(2.0, red);
            painter.line_segment([pt(0.16, 0.82), pt(0.82, 0.18)], s);
            painter.line_segment([pt(0.48, 0.18), pt(0.82, 0.18)], s);
            painter.line_segment([pt(0.82, 0.52), pt(0.82, 0.18)], s);
        }
        IconKind::Pixelate => {
            let cols = [blue, blue_light, teal, gold];
            for row in 0..3 {
                for col in 0..3 {
                    let c = cols[(row * 3 + col) % cols.len()];
                    let cell = Rect::from_min_max(
                        pt(0.14 + col as f32 * 0.24, 0.14 + row as f32 * 0.24),
                        pt(0.38 + col as f32 * 0.24, 0.38 + row as f32 * 0.24),
                    );
                    painter.rect_filled(cell, 0.0, c);
                }
            }
        }
        IconKind::StepBadge => {
            painter.circle_filled(pt(0.5, 0.5), w * 0.38, red);
            painter.text(
                pt(0.5, 0.5),
                egui::Align2::CENTER_CENTER,
                "1",
                egui::FontId::proportional(11.0),
                Color32::WHITE,
            );
        }
        IconKind::Undo => {
            let s = Stroke::new(1.8, blue);
            painter.line_segment([pt(0.22, 0.44), pt(0.76, 0.44)], s);
            painter.line_segment([pt(0.76, 0.44), pt(0.76, 0.76)], s);
            painter.line_segment([pt(0.22, 0.44), pt(0.42, 0.26)], s);
            painter.line_segment([pt(0.22, 0.44), pt(0.42, 0.62)], s);
        }
        IconKind::Redo => {
            let s = Stroke::new(1.8, blue);
            painter.line_segment([pt(0.78, 0.44), pt(0.24, 0.44)], s);
            painter.line_segment([pt(0.24, 0.44), pt(0.24, 0.76)], s);
            painter.line_segment([pt(0.78, 0.44), pt(0.58, 0.26)], s);
            painter.line_segment([pt(0.78, 0.44), pt(0.58, 0.62)], s);
        }
        IconKind::Trash => {
            let s = Stroke::new(1.4, red);
            painter.line_segment([pt(0.20, 0.24), pt(0.80, 0.24)], s);
            let bin = Rect::from_min_max(pt(0.26, 0.26), pt(0.74, 0.86));
            painter.rect(bin, 1.0, Color32::TRANSPARENT, s, StrokeKind::Inside);
            painter.line_segment([pt(0.42, 0.38), pt(0.42, 0.76)], s);
            painter.line_segment([pt(0.58, 0.38), pt(0.58, 0.76)], s);
        }
        IconKind::BatchResizer => {
            let a = Rect::from_min_max(pt(0.10, 0.12), pt(0.62, 0.64));
            let b = Rect::from_min_max(pt(0.38, 0.36), pt(0.90, 0.88));
            painter.rect(a, 1.0, gold, Stroke::new(1.0, gold_dark), StrokeKind::Inside);
            painter.rect(b, 1.0, blue_light, Stroke::new(1.2, blue), StrokeKind::Inside);
        }
        IconKind::ViewerGrid => {
            for r_i in 0..2 {
                for c_i in 0..2 {
                    let cell = Rect::from_min_max(
                        pt(0.12 + c_i as f32 * 0.42, 0.12 + r_i as f32 * 0.42),
                        pt(0.46 + c_i as f32 * 0.42, 0.46 + r_i as f32 * 0.42),
                    );
                    painter.rect(cell, 1.0, blue_light, Stroke::new(1.1, blue), StrokeKind::Inside);
                }
            }
        }
        IconKind::FloatingBar => {
            let strip = Rect::from_min_max(pt(0.08, 0.32), pt(0.92, 0.68));
            painter.rect(strip, 2.0, p.header_bg, Stroke::new(1.2, blue), StrokeKind::Inside);
            painter.circle_filled(pt(0.26, 0.50), 2.2, red);
            painter.circle_filled(pt(0.50, 0.50), 2.2, green);
            painter.circle_filled(pt(0.74, 0.50), 2.2, blue);
        }
    }
}
