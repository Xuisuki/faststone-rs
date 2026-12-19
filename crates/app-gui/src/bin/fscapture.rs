#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use faststone_capture::{
    capture_active_window, capture_primary_screen, copy_image_to_clipboard, format_hex_rgb,
    pick_pixel_color, stitch_vertical_frames, HotkeyAction, HotkeyBridge, StitchOptions,
};
use faststone_codecs::{encode_image, EncodeSettings, OutputFormat};
use faststone_ui::capture_ui::CaptureEditorState;
use faststone_ui::i18n::{t, Lang};
use faststone_ui::icons::{toolbar_icon_btn, IconKind};
use faststone_ui::os_integration::{open_screen_recording_settings, spawn_sibling};
use faststone_ui::theme::{apply_skin, install_system_fonts, palette, Skin};
use faststone_ui::updater::AutoUpdater;
use image::{DynamicImage, RgbaImage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputTarget {
    Editor,
    Clipboard,
    AutoSaveFile,
    SendToResizer,
}

impl OutputTarget {
    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Editor => t(lang, "В редактор", "To Editor"),
            Self::Clipboard => t(lang, "В буфер", "To Clipboard"),
            Self::AutoSaveFile => t(lang, "В файл (авто)", "Auto-Save"),
            Self::SendToResizer => t(lang, "В сжатие", "To Resizer"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingCapture {
    FullScreen,
    ActiveWindow,
    RegionRect,
    RegionFreehand,
    ScrollFrame,
}

struct LiveRegionOverlay {
    full_img: RgbaImage,
    texture: Option<egui::TextureHandle>,
    freehand: bool,
    drag_start: Option<Pos2>,
    drag_now: Option<Pos2>,
    lasso_pts: Vec<Pos2>,
}

struct CaptureWidgetApp {
    skin: Skin,
    lang: Lang,
    output_target: OutputTarget,

    // Delayed trigger so the floating widget hides cleanly before taking the screenshot
    pending: Option<(PendingCapture, Instant)>,

    // Live fullscreen borderless Crosshair + 4x Loupe overlay
    overlay: Option<LiveRegionOverlay>,

    // Scrolling frames accumulator
    scroll_frames: Vec<RgbaImage>,

    // Pop-up Editor viewport (opens ONLY after a capture completes)
    show_editor: bool,
    editor: CaptureEditorState,

    // Permission / error notice viewport
    error_popup: Option<String>,
    hotkeys: Option<HotkeyBridge>,
    updater: AutoUpdater,
}

impl CaptureWidgetApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_system_fonts(&cc.egui_ctx);
        let skin = Skin::ClassicLight;
        apply_skin(&cc.egui_ctx, skin);

        let hotkeys = HotkeyBridge::register_defaults().ok();
        let mut updater = AutoUpdater::default();
        updater.check_now(true);
        Self {
            skin,
            lang: Lang::Ru,
            output_target: OutputTarget::Editor,
            pending: None,
            overlay: None,
            scroll_frames: Vec::new(),
            show_editor: false,
            editor: CaptureEditorState::default(),
            error_popup: None,
            hotkeys,
            updater,
        }
    }

    fn schedule_capture(&mut self, ctx: &egui::Context, kind: PendingCapture) {
        // Temporarily hide widget so it never appears inside the captured screenshot
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.pending = Some((kind, Instant::now() + Duration::from_millis(140)));
    }

    fn deliver_captured_image(&mut self, img: RgbaImage, desc: &str) {
        match self.output_target {
            OutputTarget::Editor => {
                self.editor.load_image(img, desc);
                self.show_editor = true;
            }
            OutputTarget::Clipboard => {
                let dyn_img = DynamicImage::ImageRgba8(img);
                if let Err(e) = copy_image_to_clipboard(&dyn_img) {
                    self.error_popup = Some(format!("Clipboard error: {e}"));
                }
            }
            OutputTarget::AutoSaveFile => {
                let dir = dirs::picture_dir()
                    .or_else(dirs::desktop_dir)
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("FastStone_Captures");
                let _ = std::fs::create_dir_all(&dir);
                let path = dir.join(format!(
                    "capture_{}.png",
                    chrono::Local::now().format("%Y%m%d_%H%M%S")
                ));
                let dyn_img = DynamicImage::ImageRgba8(img);
                let enc = EncodeSettings {
                    format: OutputFormat::Png,
                    ..Default::default()
                };
                match encode_image(&dyn_img, &enc, None)
                    .map_err(anyhow::Error::from)
                    .and_then(|b| Ok(std::fs::write(&path, b)?))
                {
                    Ok(()) => {}
                    Err(e) => self.error_popup = Some(format!("Auto-save error: {e}")),
                }
            }
            OutputTarget::SendToResizer => {
                let tmp = std::env::temp_dir().join(format!(
                    "fscapture_{}.png",
                    chrono::Local::now().format("%Y%m%d_%H%M%S")
                ));
                if DynamicImage::ImageRgba8(img).save(&tmp).is_ok() {
                    let _ = spawn_sibling("fsresizer", &[tmp]);
                }
            }
        }
    }

    fn execute_pending(&mut self, ctx: &egui::Context, kind: PendingCapture) {
        match kind {
            PendingCapture::FullScreen => {
                let res = capture_primary_screen();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                match res {
                    Ok(img) => {
                        let (w, h) = img.dimensions();
                        self.deliver_captured_image(img, &format!("Full Screen ({w}×{h})"));
                    }
                    Err(e) => self.error_popup = Some(format!("{e}")),
                }
            }
            PendingCapture::ActiveWindow => {
                let res = capture_active_window();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                match res {
                    Ok(img) => {
                        let (w, h) = img.dimensions();
                        self.deliver_captured_image(img, &format!("Active Window ({w}×{h})"));
                    }
                    Err(e) => self.error_popup = Some(format!("{e}")),
                }
            }
            PendingCapture::RegionRect | PendingCapture::RegionFreehand => {
                match capture_primary_screen() {
                    Ok(img) => {
                        self.overlay = Some(LiveRegionOverlay {
                            full_img: img,
                            texture: None,
                            freehand: kind == PendingCapture::RegionFreehand,
                            drag_start: None,
                            drag_now: None,
                            lasso_pts: Vec::new(),
                        });
                    }
                    Err(e) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        self.error_popup = Some(format!("{e}"));
                    }
                }
            }
            PendingCapture::ScrollFrame => {
                let res = capture_primary_screen();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                match res {
                    Ok(img) => self.scroll_frames.push(img),
                    Err(e) => self.error_popup = Some(format!("{e}")),
                }
            }
        }
    }

    fn render_region_overlay_viewport(&mut self, ctx: &egui::Context) {
        let Some(mut ov) = self.overlay.take() else {
            return;
        };

        let vp_id = egui::ViewportId::from_hash_of("fscapture_live_crosshair_overlay");
        let builder = egui::ViewportBuilder::default()
            .with_title("FastStone Region Capture")
            .with_decorations(false)
            .with_fullscreen(true)
            .with_always_on_top();

        let mut finished_crop: Option<RgbaImage> = None;
        let mut cancelled = false;
        let lang = self.lang;

        ctx.show_viewport_immediate(vp_id, builder, |ui, _class| {
            let ov_ctx = ui.ctx().clone();
            if ov.texture.is_none() {
                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                    [ov.full_img.width() as usize, ov.full_img.height() as usize],
                    ov.full_img.as_raw(),
                );
                ov.texture = Some(ov_ctx.load_texture(
                    "fscapture_frozen_screen",
                    color_img,
                    egui::TextureOptions::NEAREST,
                ));
            }

            if ui.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.secondary_clicked()) {
                cancelled = true;
            }

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(Color32::BLACK))
                .show(ui, |ui| {
                    let screen = ui.max_rect();
                    let resp = ui.allocate_rect(screen, Sense::click_and_drag());
                    let painter = ui.painter();

                    let Some(ref tex) = ov.texture else {
                        return;
                    };

                    // 1. Frozen desktop background at exact 1:1 display geometry
                    painter.image(
                        tex.id(),
                        screen,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );

                    // Handle pointer drag
                    if resp.drag_started() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            ov.drag_start = Some(p);
                            ov.drag_now = Some(p);
                            if ov.freehand {
                                ov.lasso_pts.clear();
                                ov.lasso_pts.push(p);
                            }
                        }
                    }
                    if resp.dragged() {
                        if let Some(p) = resp.interact_pointer_pos() {
                            ov.drag_now = Some(p);
                            if ov.freehand {
                                ov.lasso_pts.push(p);
                            }
                        }
                    }

                    // Compute live selection rect (in screen points)
                    let sel_rect = if ov.freehand && ov.lasso_pts.len() >= 2 {
                        let mut min_x = f32::MAX;
                        let mut min_y = f32::MAX;
                        let mut max_x = f32::MIN;
                        let mut max_y = f32::MIN;
                        for p in &ov.lasso_pts {
                            min_x = min_x.min(p.x);
                            min_y = min_y.min(p.y);
                            max_x = max_x.max(p.x);
                            max_y = max_y.max(p.y);
                        }
                        Some(Rect::from_min_max(Pos2::new(min_x, min_y), Pos2::new(max_x, max_y)))
                    } else if let (Some(a), Some(b)) = (ov.drag_start, ov.drag_now) {
                        Some(Rect::from_two_pos(a, b))
                    } else {
                        None
                    };

                    // 2. Dim outside selection, keeping selected area crystal clear (100% bright!)
                    let veil = Color32::from_rgba_unmultiplied(0, 0, 0, 95);
                    if let Some(sel) = sel_rect {
                        let s = sel.intersect(screen);
                        // Top, Bottom, Left, Right dark veil strips around selection
                        painter.rect_filled(
                            Rect::from_min_max(screen.min, Pos2::new(screen.max.x, s.min.y)),
                            0.0,
                            veil,
                        );
                        painter.rect_filled(
                            Rect::from_min_max(Pos2::new(screen.min.x, s.max.y), screen.max),
                            0.0,
                            veil,
                        );
                        painter.rect_filled(
                            Rect::from_min_max(Pos2::new(screen.min.x, s.min.y), Pos2::new(s.min.x, s.max.y)),
                            0.0,
                            veil,
                        );
                        painter.rect_filled(
                            Rect::from_min_max(Pos2::new(s.max.x, s.min.y), Pos2::new(screen.max.x, s.max.y)),
                            0.0,
                            veil,
                        );

                        // Crisp red selection border (classic FastStone Capture look!)
                        painter.rect_stroke(
                            s,
                            0.0,
                            Stroke::new(1.5, Color32::from_rgb(245, 45, 45)),
                            StrokeKind::Outside,
                        );
                        if ov.freehand && ov.lasso_pts.len() >= 2 {
                            painter.add(egui::Shape::line(
                                ov.lasso_pts.clone(),
                                Stroke::new(2.0, Color32::from_rgb(255, 220, 40)),
                            ));
                        }
                    } else {
                        painter.rect_filled(screen, 0.0, veil);
                    }

                    // 3. Fullscreen Red Crosshair + Live 4x Pixel Magnifier Loupe right next to cursor!
                    if let Some(cursor) = ui.input(|i| i.pointer.hover_pos()) {
                        let ch_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(245, 50, 50, 210));
                        painter.line_segment(
                            [Pos2::new(screen.min.x, cursor.y), Pos2::new(screen.max.x, cursor.y)],
                            ch_stroke,
                        );
                        painter.line_segment(
                            [Pos2::new(cursor.x, screen.min.y), Pos2::new(cursor.x, screen.max.y)],
                            ch_stroke,
                        );

                        // Map cursor screen position -> exact pixel in full_img (HiDPI/Retina safe)
                        let u = ((cursor.x - screen.min.x) / screen.width().max(1.0)).clamp(0.0, 1.0);
                        let v = ((cursor.y - screen.min.y) / screen.height().max(1.0)).clamp(0.0, 1.0);
                        let img_w = ov.full_img.width() as f32;
                        let img_h = ov.full_img.height() as f32;
                        let px_x = (u * img_w).min(img_w - 1.0) as u32;
                        let px_y = (v * img_h).min(img_h - 1.0) as u32;
                        let rgba = pick_pixel_color(&ov.full_img, px_x, px_y)
                            .unwrap_or([0, 0, 0, 255]);

                        // Position 4x Loupe next to cursor (flip near right/bottom screen edges)
                        let loupe_w = 148.0;
                        let loupe_h = 178.0;
                        let ox = if cursor.x + 22.0 + loupe_w > screen.max.x {
                            cursor.x - 22.0 - loupe_w
                        } else {
                            cursor.x + 22.0
                        };
                        let oy = if cursor.y + 22.0 + loupe_h > screen.max.y {
                            cursor.y - 22.0 - loupe_h
                        } else {
                            cursor.y + 22.0
                        };
                        let card = Rect::from_min_size(Pos2::new(ox, oy), Vec2::new(loupe_w, loupe_h));
                        painter.rect(
                            card,
                            CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(24, 28, 34, 240),
                            Stroke::new(1.5, Color32::from_rgb(220, 225, 232)),
                            StrokeKind::Inside,
                        );

                        // Zoomed pixel viewport (32x32 actual pixels magnified to 136x120)
                        let zoom_rect = Rect::from_min_size(
                            Pos2::new(card.min.x + 6.0, card.min.y + 6.0),
                            Vec2::new(loupe_w - 12.0, 114.0),
                        );
                        let half_u = 18.0 / img_w.max(1.0);
                        let half_v = 15.0 / img_h.max(1.0);
                        let uv = Rect::from_min_max(
                            Pos2::new((u - half_u).clamp(0.0, 1.0), (v - half_v).clamp(0.0, 1.0)),
                            Pos2::new((u + half_u).clamp(0.0, 1.0), (v + half_v).clamp(0.0, 1.0)),
                        );
                        painter.image(tex.id(), zoom_rect, uv, Color32::WHITE);
                        painter.rect_stroke(
                            zoom_rect,
                            0.0,
                            Stroke::new(1.0, Color32::GRAY),
                            StrokeKind::Inside,
                        );
                        // Center pixel reticle inside loupe
                        let zc = zoom_rect.center();
                        painter.line_segment(
                            [Pos2::new(zoom_rect.min.x, zc.y), Pos2::new(zoom_rect.max.x, zc.y)],
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 60, 60, 190)),
                        );
                        painter.line_segment(
                            [Pos2::new(zc.x, zoom_rect.min.y), Pos2::new(zc.x, zoom_rect.max.y)],
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 60, 60, 190)),
                        );

                        // Live readout: selection W×H, (X, Y), RGB HEX
                        let dim_text = if let Some(sel) = sel_rect {
                            let sw = ((sel.width() / screen.width().max(1.0)) * img_w).round() as u32;
                            let sh = ((sel.height() / screen.height().max(1.0)) * img_h).round() as u32;
                            format!("{sw} × {sh} px")
                        } else {
                            t(lang, "Тяните ЛКМ (Esc — отмена)", "Drag LMB (Esc cancel)").to_string()
                        };
                        painter.text(
                            Pos2::new(card.min.x + 8.0, zoom_rect.max.y + 6.0),
                            egui::Align2::LEFT_TOP,
                            dim_text,
                            egui::FontId::proportional(11.5),
                            Color32::from_rgb(255, 224, 96),
                        );
                        painter.text(
                            Pos2::new(card.min.x + 8.0, zoom_rect.max.y + 24.0),
                            egui::Align2::LEFT_TOP,
                            format!("({px_x}, {px_y})  {}", format_hex_rgb(rgba)),
                            egui::FontId::monospace(10.5),
                            Color32::LIGHT_GRAY,
                        );
                        painter.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(card.max.x - 20.0, zoom_rect.max.y + 24.0),
                                Vec2::splat(12.0),
                            ),
                            1.0,
                            Color32::from_rgb(rgba[0], rgba[1], rgba[2]),
                        );
                    }

                    // Finalize crop on drag release
                    if resp.drag_stopped() {
                        if let Some(sel) = sel_rect {
                            let s = sel.intersect(screen);
                            if s.width() >= 4.0 && s.height() >= 4.0 {
                                let sx = ((s.min.x - screen.min.x) / screen.width().max(1.0)
                                    * ov.full_img.width() as f32)
                                    .round() as u32;
                                let sy = ((s.min.y - screen.min.y) / screen.height().max(1.0)
                                    * ov.full_img.height() as f32)
                                    .round() as u32;
                                let sw = ((s.width() / screen.width().max(1.0))
                                    * ov.full_img.width() as f32)
                                    .round() as u32;
                                let sh = ((s.height() / screen.height().max(1.0))
                                    * ov.full_img.height() as f32)
                                    .round() as u32;

                                let cx = sx.min(ov.full_img.width().saturating_sub(1));
                                let cy = sy.min(ov.full_img.height().saturating_sub(1));
                                let cw = sw.max(1).min(ov.full_img.width() - cx);
                                let ch = sh.max(1).min(ov.full_img.height() - cy);

                                finished_crop = Some(
                                    image::imageops::crop_imm(&ov.full_img, cx, cy, cw, ch)
                                        .to_image(),
                                );
                            }
                        }
                    }
                });
        });

        if let Some(cropped) = finished_crop {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            let (w, h) = cropped.dimensions();
            self.deliver_captured_image(cropped, &format!("Region Capture ({w}×{h})"));
        } else if cancelled {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        } else {
            self.overlay = Some(ov);
        }
    }

    fn render_editor_viewport(&mut self, ctx: &egui::Context) {
        if !self.show_editor {
            return;
        }
        let vp_id = egui::ViewportId::from_hash_of("fscapture_popup_editor");
        let builder = egui::ViewportBuilder::default()
            .with_title("FastStone Capture Editor RS")
            .with_inner_size([1020.0, 680.0])
            .with_min_inner_size([720.0, 480.0]);

        ctx.show_viewport_immediate(vp_id, builder, |ui, _class| {
            if ui.input(|i| i.viewport().close_requested()) {
                self.show_editor = false;
            }
            self.editor.poll_timers(ui.ctx());
            if let Some(path) = self.editor.ui(ui, self.skin, self.lang) {
                let _ = spawn_sibling("fsresizer", &[path]);
            }
        });
    }

    fn render_error_viewport(&mut self, ctx: &egui::Context) {
        let Some(err_msg) = self.error_popup.clone() else {
            return;
        };
        let vp_id = egui::ViewportId::from_hash_of("fscapture_error_popup");
        let builder = egui::ViewportBuilder::default()
            .with_title(t(self.lang, "FastStone Capture — Доступ к экрану", "FastStone Capture — Notice"))
            .with_inner_size([460.0, 165.0])
            .with_always_on_top();

        ctx.show_viewport_immediate(vp_id, builder, |ui, _class| {
            if ui.input(|i| i.viewport().close_requested()) {
                self.error_popup = None;
            }
            egui::CentralPanel::default().show(ui, |ui| {
                ui.label(RichText::new(&err_msg).strong());
                ui.add_space(6.0);
                #[cfg(target_os = "macos")]
                {
                    ui.label(t(
                        self.lang,
                        "На macOS выдайте разрешение: Системные настройки → Конфиденциальность → Запись экрана.",
                        "On macOS grant permission in System Settings → Privacy & Security → Screen Recording.",
                    ));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(t(self.lang, "Открыть настройки macOS", "Open Screen Recording Settings")).clicked() {
                            open_screen_recording_settings();
                        }
                        if ui.button("OK").clicked() {
                            self.error_popup = None;
                        }
                    });
                }
                #[cfg(not(target_os = "macos"))]
                {
                    if ui.button("OK").clicked() {
                        self.error_popup = None;
                    }
                }
            });
        });
    }
    fn render_update_viewport(&mut self, ctx: &egui::Context) {
        if self.updater.should_exit_for_install {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !self.updater.show_dialog {
            return;
        }
        let vp_id = egui::ViewportId::from_hash_of("fscapture_update_popup");
        let builder = egui::ViewportBuilder::default()
            .with_title(t(self.lang, "Обновление FastStoneRS", "FastStoneRS Update"))
            .with_inner_size([460.0, 260.0])
            .with_always_on_top();

        ctx.show_viewport_immediate(vp_id, builder, |ui, _class| {
            if ui.input(|i| i.viewport().close_requested()) {
                self.updater.show_dialog = false;
            }
            egui::CentralPanel::default().show(ui, |ui| {
                self.updater.ui_modal(ui.ctx(), self.skin, self.lang);
            });
        });
    }
}

impl eframe::App for CaptureWidgetApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.updater.poll(ctx);
        if let Some(ref hk) = self.hotkeys {
            for action in hk.poll_actions() {
                match action {
                    HotkeyAction::CaptureFullScreen => {
                        self.schedule_capture(ctx, PendingCapture::FullScreen)
                    }
                    HotkeyAction::CaptureActiveWindow => {
                        self.schedule_capture(ctx, PendingCapture::ActiveWindow)
                    }
                    HotkeyAction::CaptureRegion => {
                        self.schedule_capture(ctx, PendingCapture::RegionRect)
                    }
                }
            }
        }

        if let Some((kind, deadline)) = self.pending {
            if Instant::now() >= deadline {
                self.pending = None;
                self.execute_pending(ctx, kind);
            } else {
                ctx.request_repaint_after(Duration::from_millis(25));
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = palette(self.skin);

        // Secondary viewports (Live Crosshair Overlay, Pop-Up Editor, Error Dialog, Updater)
        self.render_region_overlay_viewport(&ctx);
        self.render_editor_viewport(&ctx);
        self.render_error_viewport(&ctx);
        self.render_update_viewport(&ctx);

        // Primary Window = Compact Borderless Floating FastStone Capture Widget Strip!
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(p.panel_bg)
                    .stroke(Stroke::new(1.0, p.accent))
                    .inner_margin(egui::Margin::symmetric(4, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    // Draggable grip handle (1-to-1 with FastStone Capture left drag bar)
                    let (grip_rect, grip_resp) =
                        ui.allocate_exact_size(Vec2::new(14.0, 26.0), Sense::click_and_drag());
                    let painter = ui.painter();
                    for row in 0..4 {
                        for col in 0..2 {
                            let dot = Pos2::new(
                                grip_rect.min.x + 3.0 + col as f32 * 5.0,
                                grip_rect.min.y + 5.0 + row as f32 * 5.0,
                            );
                            painter.circle_filled(dot, 1.2, p.text_muted);
                        }
                    }
                    if grip_resp.is_pointer_button_down_on() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    grip_resp.on_hover_text(t(
                        self.lang,
                        "Перетащить виджет FastStone Capture",
                        "Drag FastStone Capture widget",
                    ));

                    // 1. Capture Active Window
                    if toolbar_icon_btn(
                        ui,
                        self.skin,
                        IconKind::CaptureWindow,
                        None,
                        t(self.lang, "Захват активного окна (Ctrl+Shift+2)", "Capture Active Window"),
                        false,
                    )
                    .clicked()
                    {
                        self.schedule_capture(&ctx, PendingCapture::ActiveWindow);
                    }

                    // 2. Capture Rectangular Region (Live Crosshair + 4x Loupe!)
                    if toolbar_icon_btn(
                        ui,
                        self.skin,
                        IconKind::CaptureRegion,
                        None,
                        t(
                            self.lang,
                            "Прямоугольная область (Перекрестие + Лупа 4×, Ctrl+Shift+3)",
                            "Capture Rectangular Region (Crosshair + 4x Loupe)",
                        ),
                        false,
                    )
                    .clicked()
                    {
                        self.schedule_capture(&ctx, PendingCapture::RegionRect);
                    }

                    // 3. Capture Freehand Region (Lasso)
                    if toolbar_icon_btn(
                        ui,
                        self.skin,
                        IconKind::DrawPencil,
                        None,
                        t(self.lang, "Произвольная область (Лассо)", "Capture Freehand Region"),
                        false,
                    )
                    .clicked()
                    {
                        self.schedule_capture(&ctx, PendingCapture::RegionFreehand);
                    }

                    // 4. Capture Full Screen
                    if toolbar_icon_btn(
                        ui,
                        self.skin,
                        IconKind::CaptureScreen,
                        None,
                        t(self.lang, "Весь экран (Ctrl+Shift+1)", "Capture Full Screen"),
                        false,
                    )
                    .clicked()
                    {
                        self.schedule_capture(&ctx, PendingCapture::FullScreen);
                    }

                    // 5. Scrolling Capture (+Frame / Stitch)
                    let scroll_lbl = if self.scroll_frames.is_empty() {
                        None
                    } else {
                        Some(format!("{}", self.scroll_frames.len()))
                    };
                    if toolbar_icon_btn(
                        ui,
                        self.skin,
                        IconKind::CaptureScroll,
                        scroll_lbl.as_deref(),
                        t(self.lang, "Добавить кадр скролла", "Capture Scrolling Frame"),
                        false,
                    )
                    .clicked()
                    {
                        self.schedule_capture(&ctx, PendingCapture::ScrollFrame);
                    }
                    if !self.scroll_frames.is_empty() {
                        if ui
                            .small_button(t(self.lang, "Сшить", "Stitch"))
                            .clicked()
                        {
                            match stitch_vertical_frames(
                                &self.scroll_frames,
                                &StitchOptions::default(),
                            ) {
                                Ok(stitched) => {
                                    let n = self.scroll_frames.len();
                                    self.scroll_frames.clear();
                                    self.deliver_captured_image(
                                        stitched,
                                        &format!("Stitched {n} frames"),
                                    );
                                }
                                Err(e) => self.error_popup = Some(format!("Stitch error: {e}")),
                            }
                        }
                    }

                    ui.separator();

                    // Output Target Selector (To Editor / Clipboard / Auto-Save / Resizer)
                    egui::ComboBox::from_id_salt("fscapture_out_target")
                        .width(96.0)
                        .selected_text(self.output_target.label(self.lang))
                        .show_ui(ui, |ui| {
                            for tgt in [
                                OutputTarget::Editor,
                                OutputTarget::Clipboard,
                                OutputTarget::AutoSaveFile,
                                OutputTarget::SendToResizer,
                            ] {
                                ui.selectable_value(
                                    &mut self.output_target,
                                    tgt,
                                    tgt.label(self.lang),
                                );
                            }
                        });

                    if self.updater.available.is_some() {
                        if ui
                            .small_button(RichText::new("↑").strong().color(p.accent))
                            .on_hover_text(t(self.lang, "Доступно обновление FastStoneRS", "Update available"))
                            .clicked()
                        {
                            self.updater.show_dialog = true;
                        }
                    }

                    if ui.small_button(self.lang.code()).clicked() {
                        self.lang = self.lang.toggle();
                    }

                    // Close Widget button
                    if ui
                        .small_button("×")
                        .on_hover_text(t(self.lang, "Закрыть виджет", "Close Widget"))
                        .clicked()
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
    }
}

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .init();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("FastStone Capture RS")
        .with_inner_size([368.0, 38.0])
        .with_position([40.0, 48.0])
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top();
    if let Some(icon) = faststone_ui::app_icon::load_window_icon(
        faststone_ui::app_icon::FSCAPTURE_ICON_PNG,
    ) {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "FastStone Capture RS",
        native_options,
        Box::new(|cc| Ok(Box::new(CaptureWidgetApp::new(cc)))),
    )
}
