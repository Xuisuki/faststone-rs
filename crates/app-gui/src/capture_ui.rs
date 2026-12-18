use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use faststone_capture::{
    capture_active_window, capture_primary_screen, capture_window, copy_image_to_clipboard,
    format_hex_rgb, list_windows, paste_image_from_clipboard, pick_pixel_color,
    stitch_vertical_frames, StitchOptions, WindowInfo,
};
use faststone_codecs::{encode_image, EncodeSettings, OutputFormat};
use faststone_editor::{Annotation, EditorDocument, ToolKind};
use image::{DynamicImage, RgbaImage};

use crate::i18n::{t, Lang};
use crate::icons::{toolbar_icon_btn, IconKind};
use crate::theme::{palette, Skin};
use crate::widgets::{group_box, pane_header, status_cell};

pub struct CaptureEditorState {
    pub doc: Option<EditorDocument>,
    texture: Option<egui::TextureHandle>,
    dirty_texture: bool,

    pub show_floating_strip: bool,
    pub tool: ToolKind,
    pub stroke_color: [u8; 4],
    pub thickness: f32,
    pub pixelate_block: u32,
    pub blur_radius: u32,
    pub text_input: String,
    pub text_scale: u32,
    pub zoom: f32,

    drag_start: Option<[f32; 2]>,
    drag_current: Option<[f32; 2]>,
    freehand_pts: Vec<[f32; 2]>,

    windows_cache: Vec<WindowInfo>,
    selected_window_id: Option<u32>,
    delayed_capture_at: Option<Instant>,
    delayed_region_mode: bool,

    scrolling_frames: Vec<RgbaImage>,
    pub picked_color: Option<[u8; 4]>,
    pub status_msg: String,

    pub save_format: OutputFormat,
    pub save_quality: u8,
}

impl Default for CaptureEditorState {
    fn default() -> Self {
        Self {
            doc: None,
            texture: None,
            dirty_texture: false,
            show_floating_strip: false,
            tool: ToolKind::Arrow,
            stroke_color: [225, 42, 42, 255],
            thickness: 4.0,
            pixelate_block: 12,
            blur_radius: 8,
            text_input: "Note".to_string(),
            text_scale: 3,
            zoom: 1.0,
            drag_start: None,
            drag_current: None,
            freehand_pts: Vec::new(),
            windows_cache: Vec::new(),
            selected_window_id: None,
            delayed_capture_at: None,
            delayed_region_mode: false,
            scrolling_frames: Vec::new(),
            picked_color: None,
            status_msg: String::new(),
            save_format: OutputFormat::Png,
            save_quality: 88,
        }
    }
}

impl CaptureEditorState {
    pub fn load_image(&mut self, img: RgbaImage, msg: impl Into<String>) {
        self.doc = Some(EditorDocument::new(img));
        self.dirty_texture = true;
        self.zoom = 1.0;
        self.status_msg = msg.into();
    }

    pub fn capture_full_now(&mut self) {
        match capture_primary_screen() {
            Ok(img) => {
                let (w, h) = img.dimensions();
                self.load_image(img, format!("Captured full screen ({w}x{h})"));
            }
            Err(e) => {
                self.status_msg = format!("Capture error (check OS Screen Recording): {e}");
            }
        }
    }

    pub fn capture_active_window_now(&mut self) {
        match capture_active_window() {
            Ok(img) => {
                let (w, h) = img.dimensions();
                self.load_image(img, format!("Captured active window ({w}x{h})"));
            }
            Err(e) => {
                self.status_msg = format!("Active window capture error: {e}");
            }
        }
    }

    pub fn capture_region_workflow(&mut self) {
        self.capture_full_now();
        if self.doc.is_some() {
            self.tool = ToolKind::Crop;
            self.status_msg = "Drag on screenshot to crop region".to_string();
        }
    }

    pub fn add_scroll_frame(&mut self) {
        match capture_primary_screen() {
            Ok(img) => {
                self.scrolling_frames.push(img);
                self.status_msg = format!(
                    "Scroll frame #{} captured — scroll & repeat, then click Stitch",
                    self.scrolling_frames.len()
                );
            }
            Err(e) => self.status_msg = format!("Scroll frame error: {e}"),
        }
    }

    pub fn stitch_scroll_now(&mut self) {
        if self.scrolling_frames.is_empty() {
            return;
        }
        match stitch_vertical_frames(&self.scrolling_frames, &StitchOptions::default()) {
            Ok(stitched) => {
                let (w, h) = stitched.dimensions();
                let n = self.scrolling_frames.len();
                self.scrolling_frames.clear();
                self.load_image(stitched, format!("Stitched {n} scroll frames ({w}x{h})"));
            }
            Err(e) => self.status_msg = format!("Stitch error: {e}"),
        }
    }

    pub fn poll_timers(&mut self, ctx: &egui::Context) {
        if let Some(deadline) = self.delayed_capture_at {
            if Instant::now() >= deadline {
                self.delayed_capture_at = None;
                let region = self.delayed_region_mode;
                self.delayed_region_mode = false;
                if region {
                    self.capture_region_workflow();
                } else {
                    self.capture_full_now();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        if self.dirty_texture {
            if let Some(ref doc) = self.doc {
                let flat = doc.flatten();
                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                    [flat.width() as usize, flat.height() as usize],
                    flat.as_raw(),
                );
                self.texture = Some(ctx.load_texture(
                    "capture_editor_canvas",
                    color_img,
                    egui::TextureOptions::LINEAR,
                ));
            }
            self.dirty_texture = false;
        }
    }

    /// Signature FastStone Capture Floating Mini-Strip (Always-on-Top independent OS viewport).
    /// Returns true if a capture was triggered so main window can switch to Capture Editor tab.
    pub fn show_floating_strip_viewport(
        &mut self,
        ctx: &egui::Context,
        skin: Skin,
        lang: Lang,
    ) -> bool {
        if !self.show_floating_strip {
            return false;
        }
        let mut triggered = false;
        let vp_id = egui::ViewportId::from_hash_of("faststone_floating_capture_strip");
        let builder = egui::ViewportBuilder::default()
            .with_title("FastStone Capture")
            .with_inner_size([360.0, 42.0])
            .with_resizable(false)
            .with_always_on_top();

        ctx.show_viewport_immediate(vp_id, builder, |ui, _class| {
            if ui.input(|i| i.viewport().close_requested()) {
                self.show_floating_strip = false;
            }
            egui::CentralPanel::default().show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::CaptureWindow,
                        None,
                        t(lang, "Захват активного окна", "Capture Active Window"),
                        false,
                    )
                    .clicked()
                    {
                        self.capture_active_window_now();
                        triggered = true;
                    }
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::CaptureRegion,
                        None,
                        t(lang, "Захват области", "Capture Rectangular Region"),
                        false,
                    )
                    .clicked()
                    {
                        self.capture_region_workflow();
                        triggered = true;
                    }
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::CaptureScreen,
                        None,
                        t(lang, "Захват всего экрана", "Capture Full Screen"),
                        false,
                    )
                    .clicked()
                    {
                        self.capture_full_now();
                        triggered = true;
                    }
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::CaptureScroll,
                        Some(&format!("+{}", self.scrolling_frames.len())),
                        t(lang, "Добавить кадр скролла", "Capture Scrolling Frame"),
                        false,
                    )
                    .clicked()
                    {
                        self.add_scroll_frame();
                    }
                    if !self.scrolling_frames.is_empty()
                        && ui
                            .small_button(t(lang, "Сшить", "Stitch"))
                            .clicked()
                    {
                        self.stitch_scroll_now();
                        triggered = true;
                    }
                    ui.separator();
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::Paste,
                        None,
                        t(lang, "Вставить из буфера", "Paste from Clipboard"),
                        false,
                    )
                    .clicked()
                    {
                        if let Ok(img) = paste_image_from_clipboard() {
                            self.load_image(img.to_rgba8(), "Pasted from clipboard");
                            triggered = true;
                        }
                    }
                    if ui.small_button("3s").on_hover_text(t(lang, "Захват с задержкой 3с", "3s Delayed Capture")).clicked() {
                        self.delayed_capture_at = Some(Instant::now() + Duration::from_secs(3));
                        self.delayed_region_mode = false;
                        triggered = true;
                    }
                });
            });
        });

        triggered
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, skin: Skin, lang: Lang) -> Option<PathBuf> {
        let mut send_to_batch: Option<PathBuf> = None;
        let p = palette(skin);

        // Standard desktop editor shortcuts (Ctrl/Cmd + Z/Y/C)
        if let Some(ref mut doc) = self.doc {
            let (undo_k, redo_k, copy_k) = ui.input(|i| {
                let cmd = i.modifiers.ctrl || i.modifiers.command;
                (
                    cmd && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    cmd && (i.key_pressed(egui::Key::Y)
                        || (i.modifiers.shift && i.key_pressed(egui::Key::Z))),
                    cmd && i.key_pressed(egui::Key::C),
                )
            });
            if undo_k && doc.can_undo() {
                doc.undo();
                self.dirty_texture = true;
            }
            if redo_k && doc.can_redo() {
                doc.redo();
                self.dirty_texture = true;
            }
            if copy_k {
                let flat = DynamicImage::ImageRgba8(doc.flatten());
                if copy_image_to_clipboard(&flat).is_ok() {
                    self.status_msg = t(lang, "Скопировано в буфер обмена", "Copied to clipboard").into();
                }
            }
        }

        // Classic FastStone Capture Icon Toolbar
        egui::Panel::top("capture_classic_toolbar")
            .exact_size(36.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::FloatingBar,
                        Some(t(lang, "Мини-панель", "Floating Bar")),
                        t(lang, "Открыть плавающую мини-панель FastStone Capture поверх окон", "Toggle Always-on-Top FastStone Capture strip"),
                        self.show_floating_strip,
                    )
                    .clicked()
                    {
                        self.show_floating_strip = !self.show_floating_strip;
                    }
                    ui.separator();
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::CaptureScreen,
                        Some(t(lang, "Экран", "Screen")),
                        t(lang, "Весь экран (Ctrl+Shift+1)", "Full Screen"),
                        false,
                    )
                    .clicked()
                    {
                        self.capture_full_now();
                    }
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::CaptureRegion,
                        Some(t(lang, "Область", "Region")),
                        t(lang, "Выделить область (Ctrl+Shift+3)", "Region Crop"),
                        false,
                    )
                    .clicked()
                    {
                        self.capture_region_workflow();
                    }
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::CaptureWindow,
                        Some(t(lang, "Окно", "Window")),
                        t(lang, "Активное окно (Ctrl+Shift+2)", "Active Window"),
                        false,
                    )
                    .clicked()
                    {
                        self.capture_active_window_now();
                    }
                    if ui
                        .button("3s")
                        .on_hover_text(t(lang, "Скриншот через 3 секунды", "3s Delayed Screenshot"))
                        .clicked()
                    {
                        self.delayed_capture_at = Some(Instant::now() + Duration::from_secs(3));
                        self.delayed_region_mode = false;
                        self.status_msg = t(lang, "Захват через 3 секунды...", "Capturing in 3s...").into();
                    }

                    ui.separator();
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::CaptureScroll,
                        Some(&format!("+{}", self.scrolling_frames.len())),
                        t(lang, "Сделать кадр для длинного скриншота", "Add Scrolling Frame"),
                        false,
                    )
                    .clicked()
                    {
                        self.add_scroll_frame();
                    }
                    if !self.scrolling_frames.is_empty() {
                        if ui.button(t(lang, "Сшить скролл", "Stitch")).clicked() {
                            self.stitch_scroll_now();
                        }
                        if ui.button("×").clicked() {
                            self.scrolling_frames.clear();
                        }
                    }

                    ui.separator();
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::Refresh,
                        None,
                        t(lang, "Обновить список окон", "Refresh Open Windows"),
                        false,
                    )
                    .clicked()
                    {
                        if let Ok(w) = list_windows() {
                            self.windows_cache = w;
                            self.selected_window_id = self.windows_cache.first().map(|x| x.id);
                        }
                    }
                    if !self.windows_cache.is_empty() {
                        let sel_label = self
                            .windows_cache
                            .iter()
                            .find(|w| Some(w.id) == self.selected_window_id)
                            .map(|w| format!("{}: {}", w.app_name, w.title))
                            .unwrap_or_else(|| "Window".to_string());
                        egui::ComboBox::from_id_salt("cap_win_combo")
                            .width(150.0)
                            .selected_text(sel_label)
                            .show_ui(ui, |ui| {
                                for w in &self.windows_cache {
                                    ui.selectable_value(
                                        &mut self.selected_window_id,
                                        Some(w.id),
                                        format!("{} — {}", w.app_name, w.title),
                                    );
                                }
                            });
                        if ui.button(t(lang, "Снять", "Grab")).clicked() {
                            if let Some(id) = self.selected_window_id {
                                if let Ok(img) = capture_window(id) {
                                    self.load_image(img, format!("Captured window #{id}"));
                                }
                            }
                        }
                    }

                    ui.separator();
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::Paste,
                        None,
                        t(lang, "Вставить из буфера", "Paste Clipboard"),
                        false,
                    )
                    .clicked()
                    {
                        if let Ok(img) = paste_image_from_clipboard() {
                            self.load_image(img.to_rgba8(), "Pasted from clipboard");
                        }
                    }

                    if let Some(ref mut doc) = self.doc {
                        ui.separator();
                        if toolbar_icon_btn(ui, skin, IconKind::Undo, None, "Undo", false).clicked()
                            && doc.can_undo()
                        {
                            doc.undo();
                            self.dirty_texture = true;
                        }
                        if toolbar_icon_btn(ui, skin, IconKind::Redo, None, "Redo", false).clicked()
                            && doc.can_redo()
                        {
                            doc.redo();
                            self.dirty_texture = true;
                        }
                        if toolbar_icon_btn(ui, skin, IconKind::RotateRight, None, "Rotate 90° CW", false).clicked() {
                            doc.rotate_cw90();
                            self.dirty_texture = true;
                        }
                        if toolbar_icon_btn(ui, skin, IconKind::FlipH, None, "Flip Horizontal", false).clicked() {
                            doc.flip_horizontal();
                            self.dirty_texture = true;
                        }
                        if toolbar_icon_btn(ui, skin, IconKind::Copy, Some(t(lang, "Копировать", "Copy")), "Copy to Clipboard", false).clicked() {
                            let flat = DynamicImage::ImageRgba8(doc.flatten());
                            match copy_image_to_clipboard(&flat) {
                                Ok(()) => self.status_msg = t(lang, "Скопировано в буфер обмена", "Copied to clipboard").into(),
                                Err(e) => self.status_msg = format!("Clipboard error: {e}"),
                            }
                        }
                        if toolbar_icon_btn(ui, skin, IconKind::Save, Some(t(lang, "Сохранить", "Save As")), "Save Annotated Image", false).clicked() {
                            let default_name = format!(
                                "screenshot_{}.{}",
                                chrono::Local::now().format("%Y%m%d_%H%M%S"),
                                self.save_format.extension()
                            );
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name(&default_name)
                                .save_file()
                            {
                                let flat = DynamicImage::ImageRgba8(doc.flatten());
                                let mut enc = EncodeSettings::default();
                                enc.format = self.save_format;
                                enc.jpeg.quality = self.save_quality;
                                enc.webp.quality = self.save_quality as f32;
                                if let Ok(bytes) = encode_image(&flat, &enc, None) {
                                    if std::fs::write(&path, bytes).is_ok() {
                                        self.status_msg = format!("Saved {}", path.display());
                                    }
                                }
                            }
                        }
                        if toolbar_icon_btn(ui, skin, IconKind::BatchResizer, Some(t(lang, "В сжатие", "To Batch")), "Send to Batch Compressor", false).clicked() {
                            let tmp = std::env::temp_dir().join(format!(
                                "fsrs_capture_{}.png",
                                chrono::Local::now().format("%Y%m%d_%H%M%S")
                            ));
                            if DynamicImage::ImageRgba8(doc.flatten()).save(&tmp).is_ok() {
                                send_to_batch = Some(tmp);
                            }
                        }
                    }
                });
            });

        // Left FastStone Draw Palette
        egui::Panel::left("capture_draw_tools")
            .exact_size(196.0)
            .show(ui, |ui| {
                pane_header(ui, skin, t(lang, "FastStone Draw — Аннотации", "FastStone Draw"));
                let tools = [
                    (ToolKind::Arrow, t(lang, "Стрелка", "Arrow")),
                    (ToolKind::Line, t(lang, "Линия", "Line")),
                    (ToolKind::Rect, t(lang, "Прямоугольник", "Rectangle")),
                    (ToolKind::FilledRect, t(lang, "Залитый блок", "Filled Box")),
                    (ToolKind::Ellipse, t(lang, "Эллипс", "Ellipse")),
                    (ToolKind::Highlight, t(lang, "Маркер", "Highlighter")),
                    (ToolKind::Pixelate, t(lang, "Мозаика (Скрыть)", "Pixelate (Privacy)")),
                    (ToolKind::Blur, t(lang, "Размытие (Blur)", "Blur (Privacy)")),
                    (ToolKind::StepNumber, t(lang, "Шаги (1, 2, 3...)", "Step Badge (1,2,3)")),
                    (ToolKind::Text, t(lang, "Текст", "Text Label")),
                    (ToolKind::Freehand, t(lang, "Карандаш", "Freehand Pen")),
                    (ToolKind::Crop, t(lang, "Обрезка (Crop)", "Crop Region")),
                    (ToolKind::ColorPicker, t(lang, "Пипетка цвета", "Color Picker")),
                ];
                for (kind, label) in tools {
                    ui.selectable_value(&mut self.tool, kind, label);
                }

                ui.add_space(6.0);
                group_box(ui, skin, t(lang, "Параметры кисти", "Tool Properties"), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(t(lang, "Цвет:", "Color:"));
                        ui.color_edit_button_srgba_unmultiplied(&mut self.stroke_color);
                    });
                    ui.add(egui::Slider::new(&mut self.thickness, 1.0..=20.0).text("px"));
                    if self.tool == ToolKind::Pixelate {
                        ui.add(egui::Slider::new(&mut self.pixelate_block, 4..=48).text("Mosaic"));
                    } else if self.tool == ToolKind::Blur {
                        ui.add(egui::Slider::new(&mut self.blur_radius, 2..=30).text("Blur"));
                    } else if self.tool == ToolKind::Text {
                        ui.text_edit_singleline(&mut self.text_input);
                        ui.add(egui::Slider::new(&mut self.text_scale, 1..=10).text("Scale"));
                    }
                    if let Some(rgba) = self.picked_color {
                        let hex = format_hex_rgb(rgba);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("■").color(Color32::from_rgb(rgba[0], rgba[1], rgba[2])));
                            ui.label(&hex);
                            if ui.small_button("Copy").clicked() {
                                ui.ctx().copy_text(hex);
                            }
                        });
                    }
                });

                ui.add_space(6.0);
                group_box(ui, skin, t(lang, "Экспорт и масштаб", "Export & Zoom"), |ui| {
                    ui.add(egui::Slider::new(&mut self.zoom, 0.15..=4.0).text("Zoom"));
                    egui::ComboBox::from_label("Fmt")
                        .selected_text(self.save_format.extension().to_uppercase())
                        .show_ui(ui, |ui| {
                            for &f in &[OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::WebP, OutputFormat::Avif] {
                                ui.selectable_value(&mut self.save_format, f, f.extension().to_uppercase());
                            }
                        });
                    ui.add(egui::Slider::new(&mut self.save_quality, 1..=100).text("Q"));
                    if let Some(ref mut doc) = self.doc {
                        if ui.button(t(lang, "Очистить аннотации", "Clear Annotations")).clicked() {
                            doc.clear_annotations();
                            self.dirty_texture = true;
                        }
                    }
                });
            });

        // Bottom classic Status Bar
        egui::Panel::bottom("capture_status_classic")
            .exact_size(24.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some(ref doc) = self.doc {
                        status_cell(
                            ui,
                            skin,
                            &format!(
                                "{} x {} px",
                                doc.base_image.width(),
                                doc.base_image.height()
                            ),
                        );
                        status_cell(
                            ui,
                            skin,
                            &format!("{} ann | {:.0}%", doc.annotations.len(), self.zoom * 100.0),
                        );
                    }
                    if !self.status_msg.is_empty() {
                        status_cell(ui, skin, &self.status_msg);
                    }
                });
            });

        // Center Canvas
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(ref tex) = self.texture else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(t(
                            lang,
                            "Нажмите «Экран», «Область», «Окно» или откройте плавающую «Мини-панель».\nГорячие клавиши: Ctrl+Shift+1 (Экран), Ctrl+Shift+2 (Окно), Ctrl+Shift+3 (Область)",
                            "Click 'Screen', 'Region', 'Window', or open the Always-on-Top 'Floating Bar'.\nGlobal Hotkeys: Ctrl+Shift+1 (Screen), Ctrl+Shift+2 (Window), Ctrl+Shift+3 (Region)",
                        ))
                        .color(p.text_muted),
                    );
                });
                return;
            };

            let img_size = tex.resolution_vec2();
            let display_size = img_size * self.zoom;

            egui::ScrollArea::both().show(ui, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(display_size, Sense::click_and_drag());

                ui.painter().image(
                    tex.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );

                let to_img = |pt: Pos2| -> [f32; 2] {
                    [
                        ((pt.x - rect.min.x) / self.zoom).clamp(0.0, img_size.x),
                        ((pt.y - rect.min.y) / self.zoom).clamp(0.0, img_size.y),
                    ]
                };
                let to_screen = |pt: [f32; 2]| -> Pos2 {
                    Pos2::new(rect.min.x + pt[0] * self.zoom, rect.min.y + pt[1] * self.zoom)
                };

                if response.clicked() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let ip = to_img(pos);
                        if let Some(ref mut doc) = self.doc {
                            match self.tool {
                                ToolKind::StepNumber => {
                                    let num = doc.step_counter;
                                    doc.push_annotation(Annotation::StepNumber {
                                        pos: ip,
                                        number: num,
                                        color: self.stroke_color,
                                        radius: 16.0,
                                    });
                                    self.dirty_texture = true;
                                }
                                ToolKind::Text => {
                                    if !self.text_input.is_empty() {
                                        doc.push_annotation(Annotation::Text {
                                            pos: ip,
                                            text: self.text_input.clone(),
                                            color: self.stroke_color,
                                            scale: self.text_scale,
                                            bg_color: Some([0, 0, 0, 175]),
                                        });
                                        self.dirty_texture = true;
                                    }
                                }
                                ToolKind::ColorPicker => {
                                    let flat = doc.flatten();
                                    if let Some(c) =
                                        pick_pixel_color(&flat, ip[0] as u32, ip[1] as u32)
                                    {
                                        self.picked_color = Some(c);
                                        self.stroke_color = c;
                                        self.status_msg = format!("Picked {}", format_hex_rgb(c));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }

                if response.drag_started() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let ip = to_img(pos);
                        self.drag_start = Some(ip);
                        self.drag_current = Some(ip);
                        if self.tool == ToolKind::Freehand {
                            self.freehand_pts.clear();
                            self.freehand_pts.push(ip);
                        }
                    }
                }
                if response.dragged() {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let ip = to_img(pos);
                        self.drag_current = Some(ip);
                        if self.tool == ToolKind::Freehand {
                            self.freehand_pts.push(ip);
                        }
                    }
                }

                if let (Some(s), Some(e)) = (self.drag_start, self.drag_current) {
                    let sp = to_screen(s);
                    let ep = to_screen(e);
                    let col = Color32::from_rgba_unmultiplied(
                        self.stroke_color[0],
                        self.stroke_color[1],
                        self.stroke_color[2],
                        220,
                    );
                    let preview_stroke = Stroke::new((self.thickness * self.zoom).max(1.5), col);
                    match self.tool {
                        ToolKind::Arrow | ToolKind::Line => {
                            ui.painter().line_segment([sp, ep], preview_stroke);
                        }
                        ToolKind::Rect
                        | ToolKind::FilledRect
                        | ToolKind::Highlight
                        | ToolKind::Pixelate
                        | ToolKind::Blur
                        | ToolKind::Crop => {
                            let r = Rect::from_two_pos(sp, ep);
                            let st = if self.tool == ToolKind::Crop {
                                Stroke::new(2.0, Color32::from_rgb(0, 120, 215))
                            } else {
                                preview_stroke
                            };
                            ui.painter().rect_stroke(r, 0.0, st, egui::StrokeKind::Outside);
                        }
                        ToolKind::Ellipse => {
                            let r = Rect::from_two_pos(sp, ep);
                            ui.painter().rect_stroke(
                                r,
                                r.width() * 0.5,
                                preview_stroke,
                                egui::StrokeKind::Outside,
                            );
                        }
                        ToolKind::Freehand => {
                            let pts: Vec<Pos2> =
                                self.freehand_pts.iter().copied().map(to_screen).collect();
                            if pts.len() >= 2 {
                                ui.painter().add(egui::Shape::line(pts, preview_stroke));
                            }
                        }
                        _ => {}
                    }
                }

                if response.drag_stopped() {
                    if let (Some(s), Some(e)) = (self.drag_start.take(), self.drag_current.take()) {
                        if let Some(ref mut doc) = self.doc {
                            let dist = ((e[0] - s[0]).powi(2) + (e[1] - s[1]).powi(2)).sqrt();
                            if dist >= 3.0 {
                                match self.tool {
                                    ToolKind::Arrow => doc.push_annotation(Annotation::Arrow {
                                        start: s,
                                        end: e,
                                        color: self.stroke_color,
                                        thickness: self.thickness,
                                    }),
                                    ToolKind::Line => doc.push_annotation(Annotation::Line {
                                        start: s,
                                        end: e,
                                        color: self.stroke_color,
                                        thickness: self.thickness,
                                    }),
                                    ToolKind::Rect => doc.push_annotation(Annotation::Rect {
                                        min: s,
                                        max: e,
                                        color: self.stroke_color,
                                        thickness: self.thickness,
                                        filled: false,
                                    }),
                                    ToolKind::FilledRect => doc.push_annotation(Annotation::Rect {
                                        min: s,
                                        max: e,
                                        color: self.stroke_color,
                                        thickness: self.thickness,
                                        filled: true,
                                    }),
                                    ToolKind::Ellipse => doc.push_annotation(Annotation::Ellipse {
                                        min: s,
                                        max: e,
                                        color: self.stroke_color,
                                        thickness: self.thickness,
                                    }),
                                    ToolKind::Highlight => {
                                        doc.push_annotation(Annotation::Highlight {
                                            min: s,
                                            max: e,
                                            color: [255, 240, 60, 110],
                                        })
                                    }
                                    ToolKind::Pixelate => {
                                        doc.push_annotation(Annotation::Pixelate {
                                            min: s,
                                            max: e,
                                            block_size: self.pixelate_block,
                                        })
                                    }
                                    ToolKind::Blur => doc.push_annotation(Annotation::Blur {
                                        min: s,
                                        max: e,
                                        radius: self.blur_radius,
                                    }),
                                    ToolKind::Freehand => {
                                        let pts = std::mem::take(&mut self.freehand_pts);
                                        doc.push_annotation(Annotation::Freehand {
                                            points: pts,
                                            color: self.stroke_color,
                                            thickness: self.thickness,
                                        });
                                    }
                                    ToolKind::Crop => {
                                        let x0 = s[0].min(e[0]) as u32;
                                        let y0 = s[1].min(e[1]) as u32;
                                        let cw = (s[0].max(e[0]) - s[0].min(e[0])) as u32;
                                        let ch = (s[1].max(e[1]) - s[1].min(e[1])) as u32;
                                        if cw >= 8 && ch >= 8 {
                                            doc.crop(x0, y0, cw, ch);
                                            self.tool = ToolKind::Arrow;
                                            self.status_msg = format!("Cropped to {cw}x{ch}");
                                        }
                                    }
                                    _ => {}
                                }
                                self.dirty_texture = true;
                            }
                        }
                    }
                    self.freehand_pts.clear();
                }

                let _ = Vec2::ZERO;
            });
        });

        send_to_batch
    }
}
