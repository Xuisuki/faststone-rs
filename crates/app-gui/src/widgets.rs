use egui::{
    Color32, CornerRadius, Frame, Margin, Pos2, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::theme::{palette, Skin};

/// Authentic Win32 / FastStone GroupBox where the title sits directly ON the top border line
/// breaking the stroke cleanly (1-to-1 with Delphi TGroupBox / Win32 GROUPBOX).
pub fn group_box<R>(
    ui: &mut Ui,
    skin: Skin,
    title: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let p = palette(skin);
    let mut result = None;

    ui.scope(|ui| {
        let outer_resp = Frame::NONE
            .fill(Color32::TRANSPARENT)
            .inner_margin(Margin {
                left: 8,
                right: 8,
                top: 12,
                bottom: 7,
            })
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                result = Some(add_contents(ui));
            });

        let r = outer_resp.response.rect;
        let box_rect = Rect::from_min_max(Pos2::new(r.min.x, r.min.y + 6.0), r.max);
        let painter = ui.painter();

        // Crisp 1px GroupBox frame
        painter.rect_stroke(
            box_rect,
            CornerRadius::same(2),
            Stroke::new(1.0, p.border),
            StrokeKind::Inside,
        );

        // Title cutout pill matching panel background so text cleanly interrupts the top border
        let font = egui::FontId::proportional(12.0);
        let galley = painter.layout_no_wrap(title.to_string(), font, p.accent);
        let title_pos = Pos2::new(box_rect.min.x + 9.0, box_rect.min.y - galley.size().y * 0.5);
        let bg_rect = Rect::from_min_size(
            Pos2::new(title_pos.x - 3.0, title_pos.y),
            Vec2::new(galley.size().x + 6.0, galley.size().y),
        );
        painter.rect_filled(bg_rect, 0.0, p.panel_bg);
        painter.galley(title_pos, galley, p.accent);
    });

    result.unwrap()
}

/// Authentic Win32 / Delphi TabStrip with raised active white tab merging seamlessly into the tab page.
pub fn win32_tab_strip<T: Copy + PartialEq>(
    ui: &mut Ui,
    skin: Skin,
    current: &mut T,
    tabs: &[(T, &str)],
) {
    let p = palette(skin);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for &(val, label) in tabs {
            let active = *current == val;
            let font = egui::FontId::proportional(12.5);
            let text_w = label.chars().count() as f32 * 7.2 + 22.0;
            let height = if active { 25.0 } else { 22.0 };
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_w, 25.0), Sense::click());
            let tab_rect = Rect::from_min_max(
                Pos2::new(rect.min.x, rect.max.y - height),
                rect.max,
            );
            let painter = ui.painter();
            let fill = if active {
                p.surface_bg
            } else if resp.hovered() {
                p.button_hover
            } else {
                p.header_bg
            };
            painter.rect_filled(
                tab_rect,
                CornerRadius {
                    nw: 2,
                    ne: 2,
                    sw: 0,
                    se: 0,
                },
                fill,
            );
            // Left, top, right borders
            let stroke = Stroke::new(1.0, if active { p.border } else { p.border });
            painter.line_segment([tab_rect.left_bottom(), tab_rect.left_top()], stroke);
            painter.line_segment([tab_rect.left_top(), tab_rect.right_top()], stroke);
            painter.line_segment([tab_rect.right_top(), tab_rect.right_bottom()], stroke);
            if !active {
                painter.line_segment([tab_rect.left_bottom(), tab_rect.right_bottom()], stroke);
            } else {
                // Blue accent line on active tab top (Win10/FastStone polish)
                painter.line_segment(
                    [
                        Pos2::new(tab_rect.min.x + 1.0, tab_rect.min.y + 1.0),
                        Pos2::new(tab_rect.max.x - 1.0, tab_rect.min.y + 1.0),
                    ],
                    Stroke::new(2.0, p.accent),
                );
            }
            painter.text(
                tab_rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                font,
                if active { p.text } else { p.text_muted },
            );
            if resp.clicked() {
                *current = val;
            }
        }
        // Extend baseline to the right edge of the tab bar
        let rem = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [
                Pos2::new(rem.min.x, rem.max.y),
                Pos2::new(rem.max.x, rem.max.y),
            ],
            Stroke::new(1.0, p.border),
        );
    });
}

/// Classic Win32 beveled button with crisp 1px border and subtle top highlight.
pub fn win32_button(ui: &mut Ui, skin: Skin, text: &str, size: Vec2, primary: bool) -> Response {
    let p = palette(skin);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();

    let (fill, border_col, text_col) = if primary {
        let f = if resp.is_pointer_button_down_on() {
            Color32::from_rgb(0, 90, 165)
        } else if resp.hovered() {
            Color32::from_rgb(16, 134, 232)
        } else {
            p.accent
        };
        (f, Color32::from_rgb(0, 84, 153), Color32::WHITE)
    } else {
        let f = if resp.is_pointer_button_down_on() {
            p.selection_bg
        } else if resp.hovered() {
            p.button_hover
        } else {
            p.button_bg
        };
        let b = if resp.hovered() || resp.is_pointer_button_down_on() {
            p.accent
        } else {
            p.border
        };
        (f, b, p.text)
    };

    painter.rect(
        rect,
        CornerRadius::same(2),
        fill,
        Stroke::new(1.0, border_col),
        StrokeKind::Inside,
    );
    // Subtle top bevel highlight for classic Win7/Win10 desktop crispness
    if !primary && skin != Skin::Dark {
        painter.line_segment(
            [
                Pos2::new(rect.min.x + 1.0, rect.min.y + 1.0),
                Pos2::new(rect.max.x - 1.0, rect.min.y + 1.0),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 170)),
        );
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(if primary { 13.0 } else { 12.0 }),
        text_col,
    );
    resp
}

/// Shaded classic header bar above File Explorer / Input List / Preview panes.
pub fn pane_header(ui: &mut Ui, skin: Skin, title: &str) {
    let p = palette(skin);
    Frame::NONE
        .fill(p.header_bg)
        .stroke(Stroke::new(1.0, p.border))
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(title).strong().size(12.0).color(p.text));
        });
}

/// Classic table column header bar (`Name | Size | Type`).
pub fn column_header(ui: &mut Ui, skin: Skin, cols: &[(&str, f32)]) {
    let p = palette(skin);
    Frame::NONE
        .fill(p.header_bg)
        .stroke(Stroke::new(1.0, p.border))
        .inner_margin(Margin::symmetric(4, 2))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                for (i, &(title, width)) in cols.iter().enumerate() {
                    if i > 0 {
                        ui.separator();
                    }
                    ui.allocate_ui(Vec2::new(width, 16.0), |ui| {
                        ui.label(RichText::new(title).small().strong().color(p.text));
                    });
                }
            });
        });
}

/// Recessed list container matching Win32 ListView / TreeView white interior.
pub fn list_box<R>(ui: &mut Ui, skin: Skin, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(skin);
    let mut result = None;
    Frame::NONE
        .fill(p.surface_bg)
        .stroke(Stroke::new(1.0, p.border))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            result = Some(add_contents(ui));
        });
    result.unwrap()
}

/// Classic segmented Status Bar cell.
pub fn status_cell(ui: &mut Ui, skin: Skin, text: &str) {
    let p = palette(skin);
    Frame::NONE
        .fill(p.status_bg)
        .stroke(Stroke::new(1.0, p.border))
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).color(p.text));
        });
}
