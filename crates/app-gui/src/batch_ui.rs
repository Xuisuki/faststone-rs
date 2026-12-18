use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crossbeam_channel::{bounded, Receiver};
use egui::{Color32, RichText, ScrollArea, Vec2};
use faststone_codecs::{
    decode_file, encode_image, is_supported_input_extension, ChromaSubsampling, JpegPreset,
    MetadataPolicy, OutputFormat,
};
use faststone_pipeline::{
    apply_pipeline, collect_input_files, format_output_filename, run_batch_streaming, Anchor,
    BatchConfig, BatchControl, BatchMetrics, BatchSnapshot, ColorDepth, MemoryBudget,
    ResampleFilter, ResizeMode, RotationAngle,
};
use image::GenericImageView;

use crate::i18n::{t, Lang};
use crate::icons::{toolbar_icon_btn, IconKind};
use crate::theme::{palette, Skin};
use crate::widgets::{column_header, group_box, list_box, status_cell, win32_button, win32_tab_strip};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResizerMode {
    BatchConvert,
    BatchRename,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdvancedTab {
    Resize,
    Rotate,
    Crop,
    Canvas,
    ColorDepth,
    Adjustments,
    Watermark,
    Border,
    Engine,
}

#[derive(Debug, Clone)]
struct BrowserEntry {
    path: PathBuf,
    name: String,
    is_dir: bool,
    size_bytes: u64,
}

pub struct PreviewResult {
    pub original_bytes: usize,
    pub compressed_bytes: usize,
    pub orig_dims: (u32, u32),
    pub out_dims: (u32, u32),
    pub before_rgba: (usize, usize, Vec<u8>),
    pub after_rgba: (usize, usize, Vec<u8>),
    pub filename: String,
}

pub struct BatchState {
    mode: ResizerMode,

    // Left file browser (1-to-1 with FastStone Photo Resizer)
    browser_dir: PathBuf,
    browser_entries: Vec<BrowserEntry>,
    browser_selected: HashSet<PathBuf>,
    browser_ext_filter: String,
    mini_preview_path: Option<PathBuf>,
    mini_preview_tex: Option<egui::TextureHandle>,
    mini_preview_info: String,

    // Right Input List (virtualized for 500,000+ files)
    pub inputs: Vec<PathBuf>,
    pub selected_idx: Option<usize>,

    // FastStone settings & modal dialog states
    pub config: BatchConfig,
    pub use_advanced_options: bool,
    pub use_checkpoint: bool,
    show_format_settings: bool,
    show_advanced_dialog: bool,
    advanced_tab: AdvancedTab,
    show_preview_dialog: bool,
    show_progress_dialog: bool,

    // Running batch state
    pub running: bool,
    pub control: Option<Arc<BatchControl>>,
    pub metrics: Option<Arc<BatchMetrics>>,
    pub last_snapshot: Option<BatchSnapshot>,
    pub status_msg: String,

    // Live Before/After preview
    preview_rx: Option<Receiver<Result<PreviewResult, String>>>,
    preview_loading: bool,
    preview_info: Option<(usize, usize, (u32, u32), (u32, u32), String)>,
    before_tex: Option<egui::TextureHandle>,
    after_tex: Option<egui::TextureHandle>,
}

impl Default for BatchState {
    fn default() -> Self {
        let start_dir = dirs::picture_dir()
            .or_else(dirs::desktop_dir)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));

        let default_out = start_dir.join("FastStoneRS_Output");
        let mut cfg = BatchConfig::default();
        cfg.output_dir = default_out;

        let mut s = Self {
            mode: ResizerMode::BatchConvert,
            browser_dir: start_dir.clone(),
            browser_entries: Vec::new(),
            browser_selected: HashSet::new(),
            browser_ext_filter: "All Image Files".to_string(),
            mini_preview_path: None,
            mini_preview_tex: None,
            mini_preview_info: String::new(),
            inputs: Vec::new(),
            selected_idx: None,
            config: cfg,
            use_advanced_options: false,
            use_checkpoint: true,
            show_format_settings: false,
            show_advanced_dialog: false,
            advanced_tab: AdvancedTab::Resize,
            show_preview_dialog: false,
            show_progress_dialog: false,
            running: false,
            control: None,
            metrics: None,
            last_snapshot: None,
            status_msg: String::new(),
            preview_rx: None,
            preview_loading: false,
            preview_info: None,
            before_tex: None,
            after_tex: None,
        };
        s.refresh_browser();
        s
    }
}

impl BatchState {
    fn refresh_browser(&mut self) {
        self.browser_entries.clear();
        self.browser_selected.clear();
        let Ok(rd) = std::fs::read_dir(&self.browser_dir) else {
            return;
        };
        let mut dirs_vec = Vec::new();
        let mut files_vec = Vec::new();
        for entry in rd.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                dirs_vec.push(BrowserEntry {
                    path,
                    name,
                    is_dir: true,
                    size_bytes: 0,
                });
            } else if path.is_file() {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !is_supported_input_extension(&ext) {
                    continue;
                }
                if self.browser_ext_filter != "All Image Files" {
                    let ok = match self.browser_ext_filter.as_str() {
                        "JPEG (*.jpg)" => ext == "jpg" || ext == "jpeg" || ext == "jfif",
                        "PNG (*.png)" => ext == "png",
                        "WebP (*.webp)" => ext == "webp",
                        "TIFF (*.tif)" => ext == "tif" || ext == "tiff",
                        _ => true,
                    };
                    if !ok {
                        continue;
                    }
                }
                let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                files_vec.push(BrowserEntry {
                    path,
                    name,
                    is_dir: false,
                    size_bytes,
                });
            }
        }
        dirs_vec.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        files_vec.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.browser_entries.extend(dirs_vec);
        self.browser_entries.extend(files_vec);
    }

    fn update_mini_preview(&mut self, ctx: &egui::Context, path: &Path) {
        if self.mini_preview_path.as_deref() == Some(path) {
            return;
        }
        self.mini_preview_path = Some(path.to_path_buf());
        match decode_file(path) {
            Ok(dec) => {
                let (w, h) = dec.image.dimensions();
                self.mini_preview_info = format!(
                    "{w}×{h} | {} | {:.1} KB",
                    dec.source_format,
                    dec.source_bytes as f64 / 1024.0
                );
                let rcfg = faststone_pipeline::ResizeConfig {
                    enabled: true,
                    mode: ResizeMode::FitBox {
                        max_width: 180,
                        max_height: 110,
                    },
                    preserve_aspect: true,
                    do_not_enlarge: true,
                    filter: ResampleFilter::Bilinear,
                };
                let small = faststone_pipeline::apply_resize_simd(&dec.image, &rcfg)
                    .unwrap_or(dec.image)
                    .to_rgba8();
                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                    [small.width() as usize, small.height() as usize],
                    small.as_raw(),
                );
                self.mini_preview_tex = Some(ctx.load_texture(
                    "resizer_mini_preview",
                    color_img,
                    egui::TextureOptions::LINEAR,
                ));
            }
            Err(_) => {
                self.mini_preview_tex = None;
                self.mini_preview_info.clear();
            }
        }
    }

    pub fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let items = collect_input_files(&paths);
        let existing: HashSet<PathBuf> = self.inputs.iter().cloned().collect();
        let mut added = 0usize;
        for item in items {
            if !existing.contains(&item.path) {
                self.inputs.push(item.path);
                added += 1;
            }
        }
        if added > 0 && self.selected_idx.is_none() {
            self.selected_idx = Some(0);
        }
    }

    pub fn poll_background(&mut self, ctx: &egui::Context) {
        if let Some(ref met) = self.metrics {
            let snap = met.snapshot();
            let done = snap.finished;
            self.last_snapshot = Some(snap);
            if done {
                self.running = false;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            }
        }

        if let Some(ref rx) = self.preview_rx {
            if let Ok(res) = rx.try_recv() {
                self.preview_loading = false;
                self.preview_rx = None;
                match res {
                    Ok(p) => {
                        let b_img = egui::ColorImage::from_rgba_unmultiplied(
                            [p.before_rgba.0, p.before_rgba.1],
                            &p.before_rgba.2,
                        );
                        let a_img = egui::ColorImage::from_rgba_unmultiplied(
                            [p.after_rgba.0, p.after_rgba.1],
                            &p.after_rgba.2,
                        );
                        self.before_tex = Some(ctx.load_texture(
                            "batch_preview_before",
                            b_img,
                            egui::TextureOptions::LINEAR,
                        ));
                        self.after_tex = Some(ctx.load_texture(
                            "batch_preview_after",
                            a_img,
                            egui::TextureOptions::LINEAR,
                        ));
                        self.preview_info = Some((
                            p.original_bytes,
                            p.compressed_bytes,
                            p.orig_dims,
                            p.out_dims,
                            p.filename,
                        ));
                    }
                    Err(e) => {
                        self.status_msg = format!("Preview error: {e}");
                    }
                }
            }
        }
    }

    fn active_options_summary(&self) -> String {
        if !self.use_advanced_options {
            return String::new();
        }
        let mut tags = Vec::new();
        if self.config.resize.enabled {
            let r = match self.config.resize.mode {
                ResizeMode::FitBox {
                    max_width,
                    max_height,
                } => format!("Resize {max_width}×{max_height}"),
                ResizeMode::Exact { width, height } => format!("Resize {width}×{height}"),
                ResizeMode::LongSide(s) => format!("Resize {s}px"),
                ResizeMode::ShortSide(s) => format!("Short {s}px"),
                ResizeMode::Percentage(p) => format!("Resize {p:.0}%"),
            };
            tags.push(r);
        }
        if self.config.crop.enabled {
            tags.push("Crop".into());
        }
        if self.config.canvas.enabled {
            tags.push("Canvas".into());
        }
        if self.config.adjust.enabled {
            tags.push("Adjust".into());
        }
        if self.config.watermark.enabled {
            tags.push("Watermark".into());
        }
        if self.config.border.enabled {
            tags.push("Border".into());
        }
        tags.join(" • ")
    }

    fn effective_config(&self) -> BatchConfig {
        let mut cfg = self.config.clone();
        if !self.use_advanced_options {
            cfg.resize.enabled = false;
            cfg.crop.enabled = false;
            cfg.canvas.enabled = false;
            cfg.adjust.enabled = false;
            cfg.watermark.enabled = false;
            cfg.border.enabled = false;
            cfg.rotate.angle = RotationAngle::None;
            cfg.rotate.flip_h = false;
            cfg.rotate.flip_v = false;
        }
        if self.mode == ResizerMode::BatchRename {
            cfg.rename.enabled = true;
            cfg.rename_only = true;
        } else {
            cfg.rename_only = false;
        }
        if self.use_checkpoint {
            cfg.checkpoint_db = Some(cfg.output_dir.join(".faststone_resume.redb"));
        } else {
            cfg.checkpoint_db = None;
        }
        cfg
    }

    fn trigger_preview(&mut self, path: PathBuf) {
        let cfg = self.effective_config();
        let (tx, rx) = bounded(1);
        self.preview_rx = Some(rx);
        self.preview_loading = true;
        self.show_preview_dialog = true;

        std::thread::spawn(move || {
            let res = (|| -> Result<PreviewResult, String> {
                let decoded = decode_file(&path).map_err(|e| e.to_string())?;
                let orig_dims = decoded.image.dimensions();
                let transformed = apply_pipeline(&decoded, &cfg).map_err(|e| e.to_string())?;
                let out_dims = transformed.dimensions();
                let encoded =
                    encode_image(&transformed, &cfg.encode, Some(&decoded.metadata))
                        .map_err(|e| e.to_string())?;
                let after_decoded = faststone_codecs::decode_bytes(
                    &encoded,
                    Some(cfg.encode.format.extension()),
                )
                .map(|d| d.image)
                .unwrap_or_else(|_| transformed.clone());

                let preview_resize = faststone_pipeline::ResizeConfig {
                    enabled: true,
                    mode: ResizeMode::FitBox {
                        max_width: 460,
                        max_height: 360,
                    },
                    preserve_aspect: true,
                    do_not_enlarge: true,
                    filter: ResampleFilter::Bilinear,
                };
                let b_small = faststone_pipeline::apply_resize_simd(&decoded.image, &preview_resize)
                    .unwrap_or_else(|_| decoded.image.clone())
                    .to_rgba8();
                let a_small = faststone_pipeline::apply_resize_simd(&after_decoded, &preview_resize)
                    .unwrap_or_else(|_| after_decoded.clone())
                    .to_rgba8();

                let filename = format_output_filename(
                    &path,
                    &cfg.rename,
                    0,
                    out_dims.0,
                    out_dims.1,
                    cfg.encode.format.extension(),
                );

                Ok(PreviewResult {
                    original_bytes: decoded.source_bytes,
                    compressed_bytes: encoded.len(),
                    orig_dims,
                    out_dims,
                    before_rgba: (
                        b_small.width() as usize,
                        b_small.height() as usize,
                        b_small.into_raw(),
                    ),
                    after_rgba: (
                        a_small.width() as usize,
                        a_small.height() as usize,
                        a_small.into_raw(),
                    ),
                    filename,
                })
            })();
            let _ = tx.send(res);
        });
    }

    fn start_batch(&mut self) {
        if self.inputs.is_empty() || self.running {
            return;
        }
        let cfg = self.effective_config();
        let budget = MemoryBudget::new(cfg.ram_budget_mb * 1024 * 1024);
        let metrics = BatchMetrics::new(budget);
        let control = BatchControl::new();

        self.control = Some(Arc::clone(&control));
        self.metrics = Some(Arc::clone(&metrics));
        self.running = true;
        self.show_progress_dialog = true;

        let inputs = self.inputs.clone();
        std::thread::spawn(move || {
            let _ = run_batch_streaming(inputs, cfg, control, metrics);
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, skin: Skin, lang: Lang) {
        let p = palette(skin);

        // Authentic Win32 Status Bar at bottom
        egui::Panel::bottom("resizer_status_bar")
            .exact_size(24.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    status_cell(
                        ui,
                        skin,
                        &format!(
                            "{}: {}",
                            t(lang, "Файлов в списке", "Input List"),
                            self.inputs.len()
                        ),
                    );
                    status_cell(
                        ui,
                        skin,
                        &format!(
                            "{} | {} CPU | RAM ≤ {} MB",
                            self.config.encode.format.label(),
                            self.config.effective_workers(),
                            self.config.ram_budget_mb
                        ),
                    );
                    if !self.status_msg.is_empty() {
                        status_cell(ui, skin, &self.status_msg);
                    }
                });
            });

        // Main compact FastStone Photo Resizer 1-to-1 window body
        egui::CentralPanel::default().show(ui, |ui| {
            // Top Win32 TabStrip (Batch Convert | Batch Rename) + Preset icons on the right
            ui.horizontal(|ui| {
                win32_tab_strip(
                    ui,
                    skin,
                    &mut self.mode,
                    &[
                        (
                            ResizerMode::BatchConvert,
                            t(lang, "Пакетное преобразование", "Batch Convert"),
                        ),
                        (
                            ResizerMode::BatchRename,
                            t(lang, "Пакетное переименование", "Batch Rename"),
                        ),
                    ],
                );
            });

            ui.add_space(4.0);

            let total_w = ui.available_width();
            let total_h = ui.available_height();
            let transfer_w = 104.0;
            let left_w = ((total_w - transfer_w - 14.0) * 0.43).max(260.0);
            let right_w = (total_w - left_w - transfer_w - 14.0).max(360.0);

            ui.horizontal_top(|ui| {
                // === LEFT PANE: Classic File Browser + Compact Bottom Preview ===
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, total_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        // Drive / Path bar (1-to-1 top of FastStone Photo Resizer left side)
                        ui.horizontal(|ui| {
                            if toolbar_icon_btn(
                                ui,
                                skin,
                                IconKind::FolderUp,
                                None,
                                t(lang, "Вверх", "Up"),
                                false,
                            )
                            .clicked()
                            {
                                if let Some(parent) = self.browser_dir.parent() {
                                    self.browser_dir = parent.to_path_buf();
                                    self.refresh_browser();
                                }
                            }
                            if toolbar_icon_btn(
                                ui,
                                skin,
                                IconKind::Folder,
                                None,
                                t(lang, "Выбрать папку...", "Browse..."),
                                false,
                            )
                            .clicked()
                            {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    self.browser_dir = dir;
                                    self.refresh_browser();
                                }
                            }
                            if toolbar_icon_btn(
                                ui,
                                skin,
                                IconKind::Refresh,
                                None,
                                t(lang, "Обновить", "Refresh"),
                                false,
                            )
                            .clicked()
                            {
                                self.refresh_browser();
                            }

                            let mut dir_str = self.browser_dir.to_string_lossy().to_string();
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut dir_str)
                                    .desired_width((left_w - 106.0).max(110.0)),
                            );
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                let pb = PathBuf::from(&dir_str);
                                if pb.is_dir() {
                                    self.browser_dir = pb;
                                    self.refresh_browser();
                                }
                            }
                        });

                        // Dense column header (`Name | Size`)
                        let name_col_w = (left_w - 92.0).max(140.0);
                        column_header(
                            ui,
                            skin,
                            &[
                                (t(lang, "Имя", "Name"), name_col_w),
                                (t(lang, "Размер", "Size"), 68.0),
                            ],
                        );

                        let list_h = (total_h - 190.0).max(160.0);
                        let mut nav_dir: Option<PathBuf> = None;
                        let mut double_add: Option<PathBuf> = None;
                        let mut preview_target: Option<PathBuf> = None;

                        list_box(ui, skin, |ui| {
                            ScrollArea::vertical()
                                .id_salt("resizer_left_browser")
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .show_rows(
                                    ui,
                                    19.0,
                                    self.browser_entries.len(),
                                    |ui, range| {
                                        for idx in range {
                                            let ent = &self.browser_entries[idx];
                                            let is_sel = self.browser_selected.contains(&ent.path);
                                            let size_str = if ent.is_dir {
                                                "<DIR>".to_string()
                                            } else if ent.size_bytes >= 1_048_576 {
                                                format!("{:.1} MB", ent.size_bytes as f64 / 1_048_576.0)
                                            } else {
                                                format!("{} KB", (ent.size_bytes / 1024).max(1))
                                            };
                                            let prefix = if ent.is_dir { "📁 " } else { "🖼 " };
                                            let display_name = format!(
                                                "{prefix}{}",
                                                middle_truncate(&ent.name, 28)
                                            );
                                            let row_resp = ui
                                                .horizontal(|ui| {
                                                    let name_resp = ui
                                                        .allocate_ui(
                                                            Vec2::new(name_col_w, 18.0),
                                                            |ui| {
                                                                ui.selectable_label(
                                                                    is_sel,
                                                                    RichText::new(display_name)
                                                                        .size(12.0),
                                                                )
                                                            },
                                                        )
                                                        .inner;
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(&size_str)
                                                                    .monospace()
                                                                    .size(11.0)
                                                                    .color(p.text_muted),
                                                            );
                                                        },
                                                    );
                                                    name_resp
                                                })
                                                .inner
                                                .on_hover_text(ent.path.to_string_lossy().as_ref());
                                            let resp = row_resp;
                                            if resp.double_clicked() {
                                                if ent.is_dir {
                                                    nav_dir = Some(ent.path.clone());
                                                } else {
                                                    double_add = Some(ent.path.clone());
                                                }
                                            } else if resp.clicked() {
                                                let ctrl = ui.input(|i| {
                                                    i.modifiers.ctrl || i.modifiers.command
                                                });
                                                if !ctrl {
                                                    self.browser_selected.clear();
                                                }
                                                if self.browser_selected.contains(&ent.path) && ctrl {
                                                    self.browser_selected.remove(&ent.path);
                                                } else {
                                                    self.browser_selected.insert(ent.path.clone());
                                                }
                                                if !ent.is_dir {
                                                    preview_target = Some(ent.path.clone());
                                                }
                                            }
                                        }
                                    },
                                );
                        });

                        if let Some(d) = nav_dir {
                            self.browser_dir = d;
                            self.refresh_browser();
                        }
                        if let Some(f) = double_add {
                            self.add_paths(vec![f]);
                        }
                        if let Some(pt) = preview_target {
                            self.update_mini_preview(ui.ctx(), &pt);
                        }

                        // Filter bar + compact preview (bottom-left of FSResizer)
                        ui.horizontal(|ui| {
                            ui.label(t(lang, "Фильтр:", "Filter:"));
                            egui::ComboBox::from_id_salt("resizer_ext_filter")
                                .width(135.0)
                                .selected_text(&self.browser_ext_filter)
                                .show_ui(ui, |ui| {
                                    for f in [
                                        "All Image Files",
                                        "JPEG (*.jpg)",
                                        "PNG (*.png)",
                                        "WebP (*.webp)",
                                        "TIFF (*.tif)",
                                    ] {
                                        if ui
                                            .selectable_value(
                                                &mut self.browser_ext_filter,
                                                f.to_string(),
                                                f,
                                            )
                                            .clicked()
                                        {
                                            self.refresh_browser();
                                        }
                                    }
                                });
                            if let Some(pic) = dirs::picture_dir() {
                                if ui.small_button(t(lang, "Фото", "Pics")).clicked() {
                                    self.browser_dir = pic;
                                    self.refresh_browser();
                                }
                            }
                            if let Some(desk) = dirs::desktop_dir() {
                                if ui.small_button(t(lang, "Стол", "Desk")).clicked() {
                                    self.browser_dir = desk;
                                    self.refresh_browser();
                                }
                            }
                        });

                        group_box(ui, skin, t(lang, "Предпросмотр", "Preview"), |ui| {
                            ui.set_min_height(98.0);
                            if let Some(ref tex) = self.mini_preview_tex {
                                ui.horizontal(|ui| {
                                    ui.add(egui::Image::new(tex).max_size(Vec2::new(132.0, 92.0)));
                                    ui.vertical(|ui| {
                                        if let Some(ref mp) = self.mini_preview_path {
                                            ui.label(
                                                RichText::new(
                                                    mp.file_name()
                                                        .unwrap_or_default()
                                                        .to_string_lossy()
                                                        .as_ref(),
                                                )
                                                .strong()
                                                .small(),
                                            );
                                        }
                                        ui.label(
                                            RichText::new(&self.mini_preview_info)
                                                .small()
                                                .color(p.text_muted),
                                        );
                                    });
                                });
                            } else {
                                ui.label(
                                    RichText::new(t(
                                        lang,
                                        "Выберите фото или перетащите папки сюда",
                                        "Select a photo or drag folders here",
                                    ))
                                    .small()
                                    .color(p.text_muted),
                                );
                            }
                        });
                    },
                );

                // === CENTER COLUMN: Iconic FastStone Transfer Buttons ===
                ui.allocate_ui_with_layout(
                    Vec2::new(transfer_w, total_h),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        ui.add_space(46.0);
                        let sz = Vec2::new(96.0, 25.0);

                        if win32_button(ui, skin, t(lang, "Добавить >", "Add >"), sz, false).clicked() {
                            let sel: Vec<PathBuf> =
                                self.browser_selected.iter().cloned().collect();
                            if !sel.is_empty() {
                                self.add_paths(sel);
                            }
                        }
                        if win32_button(ui, skin, t(lang, "Все >>", "Add All >>"), sz, false).clicked() {
                            let all: Vec<PathBuf> = self
                                .browser_entries
                                .iter()
                                .filter(|e| !e.is_dir)
                                .map(|e| e.path.clone())
                                .collect();
                            self.add_paths(all);
                        }
                        ui.add_space(8.0);
                        if win32_button(ui, skin, t(lang, "< Убрать", "< Remove"), sz, false).clicked() {
                            if let Some(idx) = self.selected_idx {
                                if idx < self.inputs.len() {
                                    self.inputs.remove(idx);
                                    self.selected_idx = if self.inputs.is_empty() {
                                        None
                                    } else {
                                        Some(idx.min(self.inputs.len() - 1))
                                    };
                                }
                            }
                        }
                        if win32_button(ui, skin, t(lang, "<< Все", "<< Remove All"), sz, false).clicked() {
                            self.inputs.clear();
                            self.selected_idx = None;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if win32_button(ui, skin, "▲", Vec2::new(45.0, 23.0), false).clicked() {
                                if let Some(idx) = self.selected_idx {
                                    if idx > 0 && idx < self.inputs.len() {
                                        self.inputs.swap(idx, idx - 1);
                                        self.selected_idx = Some(idx - 1);
                                    }
                                }
                            }
                            if win32_button(ui, skin, "▼", Vec2::new(45.0, 23.0), false).clicked() {
                                if let Some(idx) = self.selected_idx {
                                    if idx + 1 < self.inputs.len() {
                                        self.inputs.swap(idx, idx + 1);
                                        self.selected_idx = Some(idx + 1);
                                    }
                                }
                            }
                        });
                        ui.add_space(12.0);
                        if win32_button(ui, skin, t(lang, "+ Папка...", "+ Folder..."), sz, false).clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.add_paths(vec![dir]);
                            }
                        }
                    },
                );

                // === RIGHT PANE: Dense Input List + Authentic Compact FSResizer Controls ===
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, total_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        column_header(
                            ui,
                            skin,
                            &[
                                (
                                    &format!(
                                        "{} ({})",
                                        t(lang, "Список входных файлов", "Input List"),
                                        self.inputs.len()
                                    ),
                                    (right_w - 20.0).max(200.0),
                                ),
                            ],
                        );

                        let input_list_h = (total_h - 278.0).max(140.0);
                        list_box(ui, skin, |ui| {
                            ScrollArea::vertical()
                                .id_salt("resizer_input_queue")
                                .max_height(input_list_h)
                                .auto_shrink([false, false])
                                .show_rows(ui, 19.0, self.inputs.len(), |ui, range| {
                                    for idx in range {
                                        let path = &self.inputs[idx];
                                        let sel = self.selected_idx == Some(idx);
                                        let name = path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("");
                                        let label = if self.mode == ResizerMode::BatchRename {
                                            let orig_ext = path
                                                .extension()
                                                .and_then(|e| e.to_str())
                                                .unwrap_or("");
                                            let preview_name = format_output_filename(
                                                path,
                                                &self.config.rename,
                                                idx as u64,
                                                0,
                                                0,
                                                orig_ext,
                                            );
                                            format!(
                                                "{:>4}.  {}   →   {}",
                                                idx + 1,
                                                middle_truncate(name, 26),
                                                middle_truncate(&preview_name, 26)
                                            )
                                        } else {
                                            format!(
                                                "{:>4}.  {}",
                                                idx + 1,
                                                middle_truncate(name, 46)
                                            )
                                        };
                                        if ui
                                            .selectable_label(sel, RichText::new(label).size(12.0))
                                            .on_hover_text(path.to_string_lossy().as_ref())
                                            .clicked()
                                        {
                                            self.selected_idx = Some(idx);
                                        }
                                    }
                                });
                        });

                        ui.add_space(4.0);

                        // Single tightly packed FastStone Output & Options GroupBox (zero scroll needed!)
                        group_box(
                            ui,
                            skin,
                            t(lang, "Параметры преобразования", "Output Options"),
                            |ui| {
                                if self.mode == ResizerMode::BatchConvert {
                                    ui.horizontal(|ui| {
                                        ui.label(t(lang, "Формат вывода:", "Output Format:"));
                                        egui::ComboBox::from_id_salt("resizer_out_fmt")
                                            .width(205.0)
                                            .selected_text(self.config.encode.format.label())
                                            .show_ui(ui, |ui| {
                                                for &fmt in OutputFormat::ALL {
                                                    ui.selectable_value(
                                                        &mut self.config.encode.format,
                                                        fmt,
                                                        fmt.label(),
                                                    );
                                                }
                                            });
                                        if win32_button(
                                            ui,
                                            skin,
                                            t(lang, "Настройки...", "Settings"),
                                            Vec2::new(92.0, 22.0),
                                            false,
                                        )
                                        .clicked()
                                        {
                                            self.show_format_settings = true;
                                        }
                                    });
                                }

                                ui.horizontal(|ui| {
                                    ui.label(t(lang, "Папка вывода:", "Output Folder:"));
                                    let mut out_str =
                                        self.config.output_dir.to_string_lossy().to_string();
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut out_str)
                                                .desired_width((right_w - 196.0).max(140.0)),
                                        )
                                        .changed()
                                    {
                                        self.config.output_dir = PathBuf::from(out_str);
                                    }
                                    if win32_button(ui, skin, "...", Vec2::new(34.0, 22.0), false)
                                        .clicked()
                                    {
                                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                            self.config.output_dir = dir;
                                        }
                                    }
                                });

                                ui.horizontal_wrapped(|ui| {
                                    ui.checkbox(
                                        &mut self.config.preserve_folder_structure,
                                        t(lang, "Структура папок", "Keep folder structure"),
                                    );
                                    ui.checkbox(
                                        &mut self.config.overwrite_existing,
                                        t(lang, "Перезаписывать", "Overwrite"),
                                    );
                                    ui.checkbox(
                                        &mut self.config.skip_if_larger,
                                        t(lang, "Пропускать если больше", "Skip if larger"),
                                    );
                                });

                                if self.mode == ResizerMode::BatchConvert {
                                    ui.horizontal(|ui| {
                                        ui.checkbox(
                                            &mut self.use_advanced_options,
                                            t(lang, "Доп. опции", "Use Advanced Options"),
                                        );
                                        if win32_button(
                                            ui,
                                            skin,
                                            t(lang, "Изменить...", "Advanced Options..."),
                                            Vec2::new(134.0, 23.0),
                                            false,
                                        )
                                        .clicked()
                                        {
                                            self.use_advanced_options = true;
                                            self.show_advanced_dialog = true;
                                        }
                                        let summary = self.active_options_summary();
                                        if !summary.is_empty() {
                                            ui.label(RichText::new(summary).small().color(p.accent));
                                        }
                                    });
                                }

                                ui.horizontal(|ui| {
                                    if self.mode == ResizerMode::BatchConvert {
                                        ui.checkbox(
                                            &mut self.config.rename.enabled,
                                            t(lang, "Переименовать:", "Rename:"),
                                        );
                                    } else {
                                        self.config.rename.enabled = true;
                                        ui.label(t(lang, "Шаблон:", "Template:"));
                                    }
                                    ui.add_enabled(
                                        self.config.rename.enabled,
                                        egui::TextEdit::singleline(&mut self.config.rename.template)
                                            .desired_width(140.0),
                                    );
                                    ui.label("#");
                                    ui.add_enabled(
                                        self.config.rename.enabled,
                                        egui::DragValue::new(&mut self.config.rename.start_number),
                                    );
                                });
                            },
                        );

                        ui.add_space(6.0);

                        // Bottom action row: Presets + Preview on left, big Convert button on right
                        ui.horizontal(|ui| {
                            if win32_button(
                                ui,
                                skin,
                                t(lang, "Пресет...", "Preset..."),
                                Vec2::new(76.0, 28.0),
                                false,
                            )
                            .clicked()
                            {
                                if let Some(path) = rfd::FileDialog::new().pick_file() {
                                    if let Ok(loaded) = BatchConfig::load_toml(&path) {
                                        self.config = loaded;
                                        self.use_advanced_options = true;
                                        self.status_msg = format!("Loaded {}", path.display());
                                    }
                                }
                            }
                            if win32_button(
                                ui,
                                skin,
                                t(lang, "Сохранить", "Save"),
                                Vec2::new(78.0, 28.0),
                                false,
                            )
                            .clicked()
                            {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("faststone_preset.toml")
                                    .save_file()
                                {
                                    if self.config.save_toml(&path).is_ok() {
                                        self.status_msg = format!("Saved {}", path.display());
                                    }
                                }
                            }
                            if let Some(idx) = self.selected_idx {
                                if let Some(path) = self.inputs.get(idx).cloned() {
                                    if win32_button(
                                        ui,
                                        skin,
                                        t(lang, "До / После", "Preview"),
                                        Vec2::new(92.0, 28.0),
                                        false,
                                    )
                                    .clicked()
                                        && !self.preview_loading
                                    {
                                        self.trigger_preview(path);
                                    }
                                }
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let can_run = !self.inputs.is_empty() && !self.running;
                                ui.add_enabled_ui(can_run, |ui| {
                                    if win32_button(
                                        ui,
                                        skin,
                                        t(lang, "Конвертировать", "Convert"),
                                        Vec2::new(138.0, 30.0),
                                        true,
                                    )
                                    .clicked()
                                    {
                                        self.start_batch();
                                    }
                                });
                            });
                        });
                    },
                );
            });
        });

        // === MODAL 1: Format Settings ===
        if self.show_format_settings {
            let mut open = self.show_format_settings;
            egui::Window::new(t(lang, "Настройки формата", "Format Settings"))
                .open(&mut open)
                .resizable(false)
                .default_width(370.0)
                .show(ui.ctx(), |ui| {
                    self.ui_format_settings_dialog(ui, lang);
                    ui.separator();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if win32_button(ui, skin, "OK", Vec2::new(76.0, 24.0), true).clicked() {
                            self.show_format_settings = false;
                        }
                    });
                });
            self.show_format_settings = open && self.show_format_settings;
        }

        // === MODAL 2: Authentic FastStone Advanced Options ===
        if self.show_advanced_dialog {
            let mut open = self.show_advanced_dialog;
            egui::Window::new(t(lang, "Дополнительные опции (Advanced Options)", "Advanced Options"))
                .open(&mut open)
                .default_size([640.0, 420.0])
                .show(ui.ctx(), |ui| {
                    win32_tab_strip(
                        ui,
                        skin,
                        &mut self.advanced_tab,
                        &[
                            (AdvancedTab::Resize, t(lang, "Размер", "Resize")),
                            (AdvancedTab::Rotate, t(lang, "Поворот", "Rotate")),
                            (AdvancedTab::Crop, t(lang, "Обрезка", "Crop")),
                            (AdvancedTab::Canvas, t(lang, "Холст", "Canvas")),
                            (AdvancedTab::ColorDepth, t(lang, "Цвет", "Depth")),
                            (AdvancedTab::Adjustments, t(lang, "Коррекция", "Adjust")),
                            (AdvancedTab::Watermark, t(lang, "Вод. знак", "Watermark")),
                            (AdvancedTab::Border, t(lang, "Рамка", "Border")),
                            (AdvancedTab::Engine, t(lang, "CPU/RAM", "Engine")),
                        ],
                    );
                    ui.add_space(6.0);
                    ScrollArea::vertical().max_height(310.0).show(ui, |ui| {
                        self.ui_advanced_tab_content(ui, lang);
                    });
                    ui.separator();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if win32_button(ui, skin, "OK", Vec2::new(76.0, 24.0), true).clicked() {
                            self.show_advanced_dialog = false;
                        }
                    });
                });
            self.show_advanced_dialog = open && self.show_advanced_dialog;
        }

        // === MODAL 3: Before / After Preview ===
        if self.show_preview_dialog {
            let mut open = self.show_preview_dialog;
            egui::Window::new(t(lang, "Сравнение До / После", "Before / After Preview"))
                .open(&mut open)
                .default_size([860.0, 470.0])
                .show(ui.ctx(), |ui| {
                    if self.preview_loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(t(lang, "Сжатие предпросмотра...", "Encoding preview..."));
                        });
                    } else if let Some((orig_b, out_b, orig_d, out_d, ref fname)) =
                        self.preview_info
                    {
                        let pct = if orig_b > 0 {
                            (1.0 - out_b as f64 / orig_b as f64) * 100.0
                        } else {
                            0.0
                        };
                        ui.label(
                            RichText::new(format!(
                                "{fname}  |  {}×{} ({:.1} KB) → {}×{} ({:.1} KB)  |  {}: {:.1}%",
                                orig_d.0,
                                orig_d.1,
                                orig_b as f64 / 1024.0,
                                out_d.0,
                                out_d.1,
                                out_b as f64 / 1024.0,
                                t(lang, "Экономия", "Saved"),
                                pct
                            ))
                            .strong()
                            .color(p.accent),
                        );
                        ui.separator();
                        ui.columns(2, |cols| {
                            cols[0].label(RichText::new(t(lang, "Оригинал", "Original")).strong());
                            if let Some(ref tex) = self.before_tex {
                                cols[0].add(
                                    egui::Image::new(tex)
                                        .max_size(Vec2::new(cols[0].available_width(), 350.0)),
                                );
                            }
                            cols[1].label(RichText::new(t(lang, "После сжатия", "Compressed")).strong());
                            if let Some(ref tex) = self.after_tex {
                                cols[1].add(
                                    egui::Image::new(tex)
                                        .max_size(Vec2::new(cols[1].available_width(), 350.0)),
                                );
                            }
                        });
                    }
                });
            self.show_preview_dialog = open;
        }

        // === MODAL 4: Classic Progress Window ===
        if self.show_progress_dialog {
            let mut open = self.show_progress_dialog;
            egui::Window::new(t(lang, "Выполнение пакетной обработки", "Batch Conversion Progress"))
                .open(&mut open)
                .default_size([540.0, 290.0])
                .show(ui.ctx(), |ui| {
                    if let Some(ref snap) = self.last_snapshot {
                        let frac = if snap.discovered > 0 {
                            snap.processed as f32 / snap.discovered as f32
                        } else {
                            0.0
                        };
                        ui.add(egui::ProgressBar::new(frac).show_percentage().animate(!snap.finished));
                        let fps = snap.processed as f64 / snap.elapsed_secs;
                        let saved_pct = if snap.bytes_in > 0 {
                            (1.0 - snap.bytes_out as f64 / snap.bytes_in as f64) * 100.0
                        } else {
                            0.0
                        };
                        ui.add_space(4.0);
                        ui.label(format!(
                            "{}: {} / {}  (OK: {}, Skip: {}, Err: {})",
                            t(lang, "Обработано", "Processed"),
                            snap.processed,
                            snap.discovered,
                            snap.succeeded,
                            snap.skipped,
                            snap.failed
                        ));
                        ui.label(format!(
                            "{}: {:.1} img/s  |  {:.2} MB → {:.2} MB ({:.1}%)",
                            t(lang, "Скорость", "Speed"),
                            fps,
                            snap.bytes_in as f64 / 1_048_576.0,
                            snap.bytes_out as f64 / 1_048_576.0,
                            saved_pct
                        ));
                        ui.label(format!(
                            "RAM: {} / {} MB  |  Workers: {}",
                            snap.ram_used_bytes / 1_048_576,
                            snap.ram_max_bytes / 1_048_576,
                            snap.active_workers
                        ));

                        if !snap.recent_errors.is_empty() {
                            ui.separator();
                            ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                                for err in &snap.recent_errors {
                                    ui.label(
                                        RichText::new(format!("{}: {}", err.path.display(), err.error))
                                            .small()
                                            .color(Color32::from_rgb(190, 35, 35)),
                                    );
                                }
                            });
                        }

                        ui.separator();
                        ui.horizontal(|ui| {
                            if !snap.finished {
                                if let Some(ref ctrl) = self.control {
                                    if ctrl.is_paused() {
                                        if win32_button(ui, skin, t(lang, "Продолжить", "Resume"), Vec2::new(96.0, 24.0), false).clicked() {
                                            ctrl.resume();
                                        }
                                    } else if win32_button(ui, skin, t(lang, "Пауза", "Pause"), Vec2::new(82.0, 24.0), false).clicked() {
                                        ctrl.pause();
                                    }
                                    if win32_button(ui, skin, t(lang, "Стоп", "Stop"), Vec2::new(72.0, 24.0), false).clicked() {
                                        ctrl.cancel();
                                    }
                                }
                            } else if win32_button(ui, skin, t(lang, "Готово", "Done"), Vec2::new(84.0, 24.0), true).clicked() {
                                self.show_progress_dialog = false;
                            }
                        });
                    }
                });
            self.show_progress_dialog = open && self.show_progress_dialog;
        }
    }

    fn ui_format_settings_dialog(&mut self, ui: &mut egui::Ui, lang: Lang) {
        egui::ComboBox::from_label(t(lang, "Метаданные", "Metadata"))
            .selected_text(format!("{:?}", self.config.encode.metadata))
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut self.config.encode.metadata,
                    MetadataPolicy::KeepIccOnly,
                    t(lang, "Только ICC (удалить EXIF/GPS)", "Keep ICC Only"),
                );
                ui.selectable_value(
                    &mut self.config.encode.metadata,
                    MetadataPolicy::StripAll,
                    t(lang, "Удалить всё", "Strip All"),
                );
                ui.selectable_value(
                    &mut self.config.encode.metadata,
                    MetadataPolicy::KeepAll,
                    t(lang, "Сохранить EXIF + ICC", "Keep All"),
                );
            });

        ui.separator();
        match self.config.encode.format {
            OutputFormat::Jpeg => {
                let j = &mut self.config.encode.jpeg;
                ui.add(egui::Slider::new(&mut j.quality, 1..=100).text(t(lang, "Качество", "Quality")));
                egui::ComboBox::from_label("MozJPEG")
                    .selected_text(format!("{:?}", j.preset))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut j.preset, JpegPreset::Fastest, "Fastest");
                        ui.selectable_value(&mut j.preset, JpegPreset::Balanced, "Balanced");
                        ui.selectable_value(&mut j.preset, JpegPreset::Smallest, "Smallest");
                    });
                egui::ComboBox::from_label(t(lang, "Субдискретизация", "Subsampling"))
                    .selected_text(format!("{:?}", j.subsampling))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut j.subsampling, ChromaSubsampling::S420, "4:2:0 (High)");
                        ui.selectable_value(&mut j.subsampling, ChromaSubsampling::S422, "4:2:2 (Medium)");
                        ui.selectable_value(&mut j.subsampling, ChromaSubsampling::S444, "4:4:4 (None)");
                    });
                ui.checkbox(&mut j.progressive, "Progressive");
                ui.checkbox(&mut j.optimize_huffman, "Optimize Huffman Table");
                ui.checkbox(&mut j.trellis, "Trellis Quantization");
                ui.checkbox(&mut j.overshoot_deringing, "Overshoot Deringing");
                ui.checkbox(&mut j.grayscale, "Grayscale");
            }
            OutputFormat::WebP => {
                let w = &mut self.config.encode.webp;
                ui.checkbox(&mut w.lossless, "Lossless WebP");
                ui.add(egui::Slider::new(&mut w.quality, 1.0..=100.0).text(t(lang, "Качество", "Quality")));
                ui.add(egui::Slider::new(&mut w.method, 0..=6).text("Method (0-6)"));
                let mut target_kb = w.target_size_bytes.unwrap_or(0) / 1024;
                if ui
                    .add(egui::Slider::new(&mut target_kb, 0..=2048).text("Target KB"))
                    .changed()
                {
                    w.target_size_bytes = if target_kb > 0 { Some(target_kb * 1024) } else { None };
                }
            }
            OutputFormat::Png => {
                let p = &mut self.config.encode.png;
                ui.add(egui::Slider::new(&mut p.optimization_level, 0..=6).text("OxiPNG Level"));
                ui.checkbox(&mut p.zopfli, "Zopfli");
            }
            OutputFormat::Avif => {
                let a = &mut self.config.encode.avif;
                ui.add(egui::Slider::new(&mut a.quality, 1.0..=100.0).text(t(lang, "Качество", "Quality")));
                ui.add(egui::Slider::new(&mut a.speed, 1..=10).text("Speed"));
            }
            _ => {
                ui.label(t(lang, "Нет дополнительных опций.", "No additional options."));
            }
        }
    }

    fn ui_advanced_tab_content(&mut self, ui: &mut egui::Ui, lang: Lang) {
        match self.advanced_tab {
            AdvancedTab::Resize => {
                ui.checkbox(&mut self.config.resize.enabled, t(lang, "Изменить размер (SIMD)", "Resize (SIMD)"));
                ui.add_enabled_ui(self.config.resize.enabled, |ui| {
                    let mut mode_idx = match self.config.resize.mode {
                        ResizeMode::FitBox { .. } => 0,
                        ResizeMode::Exact { .. } => 1,
                        ResizeMode::LongSide(_) => 2,
                        ResizeMode::ShortSide(_) => 3,
                        ResizeMode::Percentage(_) => 4,
                    };
                    ui.horizontal_wrapped(|ui| {
                        if ui.radio_value(&mut mode_idx, 0, t(lang, "Вписать", "Fit Box")).clicked() {
                            self.config.resize.mode = ResizeMode::FitBox { max_width: 1920, max_height: 1080 };
                        }
                        if ui.radio_value(&mut mode_idx, 1, t(lang, "Точно", "Exact")).clicked() {
                            self.config.resize.mode = ResizeMode::Exact { width: 1920, height: 1080 };
                        }
                        if ui.radio_value(&mut mode_idx, 2, t(lang, "Длинная сторона", "Long Side")).clicked() {
                            self.config.resize.mode = ResizeMode::LongSide(1920);
                        }
                        if ui.radio_value(&mut mode_idx, 3, t(lang, "Короткая", "Short Side")).clicked() {
                            self.config.resize.mode = ResizeMode::ShortSide(1080);
                        }
                        if ui.radio_value(&mut mode_idx, 4, "%").clicked() {
                            self.config.resize.mode = ResizeMode::Percentage(50.0);
                        }
                    });
                    match &mut self.config.resize.mode {
                        ResizeMode::FitBox { max_width, max_height } => {
                            ui.horizontal(|ui| {
                                ui.label("W:");
                                ui.add(egui::DragValue::new(max_width).range(16..=32000));
                                ui.label("H:");
                                ui.add(egui::DragValue::new(max_height).range(16..=32000));
                            });
                        }
                        ResizeMode::Exact { width, height } => {
                            ui.horizontal(|ui| {
                                ui.label("W:");
                                ui.add(egui::DragValue::new(width).range(16..=32000));
                                ui.label("H:");
                                ui.add(egui::DragValue::new(height).range(16..=32000));
                            });
                            ui.checkbox(&mut self.config.resize.preserve_aspect, t(lang, "Сохранять пропорции", "Preserve Aspect"));
                        }
                        ResizeMode::LongSide(s) | ResizeMode::ShortSide(s) => {
                            ui.horizontal(|ui| {
                                ui.label("px:");
                                ui.add(egui::DragValue::new(s).range(16..=32000));
                            });
                        }
                        ResizeMode::Percentage(pct) => {
                            ui.add(egui::Slider::new(pct, 5.0..=200.0).text("%"));
                        }
                    }
                    ui.checkbox(&mut self.config.resize.do_not_enlarge, t(lang, "Не увеличивать", "Do not enlarge"));
                    egui::ComboBox::from_label(t(lang, "Фильтр", "Filter"))
                        .selected_text(self.config.resize.filter.label())
                        .show_ui(ui, |ui| {
                            for &f in ResampleFilter::ALL {
                                ui.selectable_value(&mut self.config.resize.filter, f, f.label());
                            }
                        });
                });
            }
            AdvancedTab::Rotate => {
                ui.checkbox(&mut self.config.rotate.auto_exif_rotate, t(lang, "Автоповорот EXIF", "Auto-Rotate EXIF"));
                egui::ComboBox::from_label(t(lang, "Поворот", "Angle"))
                    .selected_text(format!("{:?}", self.config.rotate.angle))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.config.rotate.angle, RotationAngle::None, "None");
                        ui.selectable_value(&mut self.config.rotate.angle, RotationAngle::Cw90, "90° CW");
                        ui.selectable_value(&mut self.config.rotate.angle, RotationAngle::Cw180, "180°");
                        ui.selectable_value(&mut self.config.rotate.angle, RotationAngle::Cw270, "90° CCW");
                    });
                ui.checkbox(&mut self.config.rotate.flip_h, t(lang, "Отразить по горизонтали", "Flip H"));
                ui.checkbox(&mut self.config.rotate.flip_v, t(lang, "Отразить по вертикали", "Flip V"));
            }
            AdvancedTab::Crop => {
                ui.checkbox(&mut self.config.crop.enabled, t(lang, "Обрезать края (px)", "Trim Edges"));
                ui.add_enabled_ui(self.config.crop.enabled, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("L:");
                        ui.add(egui::DragValue::new(&mut self.config.crop.trim_left));
                        ui.label("R:");
                        ui.add(egui::DragValue::new(&mut self.config.crop.trim_right));
                        ui.label("T:");
                        ui.add(egui::DragValue::new(&mut self.config.crop.trim_top));
                        ui.label("B:");
                        ui.add(egui::DragValue::new(&mut self.config.crop.trim_bottom));
                    });
                });
            }
            AdvancedTab::Canvas => {
                ui.checkbox(&mut self.config.canvas.enabled, t(lang, "Размер холста", "Canvas Size"));
                ui.add_enabled_ui(self.config.canvas.enabled, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("W:");
                        ui.add(egui::DragValue::new(&mut self.config.canvas.width).range(16..=32000));
                        ui.label("H:");
                        ui.add(egui::DragValue::new(&mut self.config.canvas.height).range(16..=32000));
                    });
                    egui::ComboBox::from_label("Anchor")
                        .selected_text(format!("{:?}", self.config.canvas.anchor))
                        .show_ui(ui, |ui| {
                            for &a in Anchor::ALL {
                                ui.selectable_value(&mut self.config.canvas.anchor, a, format!("{a:?}"));
                            }
                        });
                });
            }
            AdvancedTab::ColorDepth => {
                ui.checkbox(&mut self.config.adjust.enabled, t(lang, "Включить глубину цвета", "Enable Color Depth"));
                egui::ComboBox::from_label(t(lang, "Битность", "Depth"))
                    .selected_text(format!("{:?}", self.config.adjust.color_depth))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.config.adjust.color_depth, ColorDepth::Original, "24/32-bit");
                        ui.selectable_value(&mut self.config.adjust.color_depth, ColorDepth::Grayscale8, "8-bit Grayscale");
                        ui.selectable_value(&mut self.config.adjust.color_depth, ColorDepth::Posterize256, "256 Colors");
                        ui.selectable_value(&mut self.config.adjust.color_depth, ColorDepth::Monochrome1, "1-bit Mono");
                    });
            }
            AdvancedTab::Adjustments => {
                ui.checkbox(&mut self.config.adjust.enabled, t(lang, "Включить коррекцию", "Enable Adjustments"));
                ui.add_enabled_ui(self.config.adjust.enabled, |ui| {
                    ui.checkbox(&mut self.config.adjust.apply_before_resize, t(lang, "До Resize", "Before Resize"));
                    ui.add(egui::Slider::new(&mut self.config.adjust.brightness, -100..=100).text(t(lang, "Яркость", "Brightness")));
                    ui.add(egui::Slider::new(&mut self.config.adjust.contrast, -100.0..=100.0).text(t(lang, "Контраст", "Contrast")));
                    ui.add(egui::Slider::new(&mut self.config.adjust.gamma, 0.2..=3.0).text(t(lang, "Гамма", "Gamma")));
                    ui.add(egui::Slider::new(&mut self.config.adjust.sharpen_sigma, 0.0..=4.0).text(t(lang, "Резкость", "Sharpen")));
                    ui.checkbox(&mut self.config.adjust.invert, t(lang, "Негатив", "Invert"));
                });
            }
            AdvancedTab::Watermark => {
                ui.checkbox(&mut self.config.watermark.enabled, t(lang, "Водяной знак", "Watermark"));
                ui.add_enabled_ui(self.config.watermark.enabled, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(t(lang, "Текст:", "Text:"));
                        ui.text_edit_singleline(&mut self.config.watermark.text);
                    });
                    ui.add(egui::Slider::new(&mut self.config.watermark.scale, 1..=16).text("Scale"));
                    ui.add(egui::Slider::new(&mut self.config.watermark.opacity, 0.05..=1.0).text("Opacity"));
                    ui.add(egui::Slider::new(&mut self.config.watermark.margin_px, 0..=200).text("Margin"));
                    ui.horizontal(|ui| {
                        ui.color_edit_button_srgba_unmultiplied(&mut self.config.watermark.color);
                        ui.checkbox(&mut self.config.watermark.shadow, t(lang, "Тень", "Shadow"));
                    });
                    egui::ComboBox::from_label(t(lang, "Позиция", "Position"))
                        .selected_text(format!("{:?}", self.config.watermark.anchor))
                        .show_ui(ui, |ui| {
                            for &a in Anchor::ALL {
                                ui.selectable_value(&mut self.config.watermark.anchor, a, format!("{a:?}"));
                            }
                        });
                    ui.horizontal(|ui| {
                        if ui.button(t(lang, "Логотип...", "Logo Image...")).clicked() {
                            self.config.watermark.image_path = rfd::FileDialog::new().pick_file();
                        }
                        if self.config.watermark.image_path.is_some()
                            && ui.button(t(lang, "Убрать", "Clear")).clicked()
                        {
                            self.config.watermark.image_path = None;
                        }
                    });
                });
            }
            AdvancedTab::Border => {
                ui.checkbox(&mut self.config.border.enabled, t(lang, "Рамка", "Border"));
                ui.add_enabled_ui(self.config.border.enabled, |ui| {
                    ui.add(egui::Slider::new(&mut self.config.border.thickness, 1..=100).text("px"));
                    ui.color_edit_button_srgba_unmultiplied(&mut self.config.border.color);
                });
            }
            AdvancedTab::Engine => {
                let max_cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8);
                ui.add(egui::Slider::new(&mut self.config.max_workers, 0..=max_cores).text("CPU Workers (0=auto)"));
                ui.add(egui::Slider::new(&mut self.config.ram_budget_mb, 256..=16384).text("RAM Budget (MB)"));
                ui.checkbox(&mut self.use_checkpoint, t(lang, "Журнал продолжения redb", "Resume Journal (redb)"));
            }
        }
    }
}

pub fn middle_truncate(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 5 {
        return s.to_string();
    }
    let keep_end = (max_chars / 2).max(2);
    let keep_start = max_chars.saturating_sub(keep_end + 1);
    let head: String = chars[..keep_start].iter().collect();
    let tail: String = chars[chars.len() - keep_end..].iter().collect();
    format!("{head}…{tail}")
}
