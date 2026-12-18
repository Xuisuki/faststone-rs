use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::{Area, Color32, CornerRadius, Frame, Margin, Order, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Vec2};
use faststone_codecs::{apply_exif_orientation, decode_file, is_supported_input_extension, DecodedImage};
use image::GenericImageView;

use crate::i18n::{t, Lang};
use crate::icons::{toolbar_icon_btn, IconKind};
use crate::theme::{palette, Skin};
use crate::thumb_cache::ThumbnailCache;
use crate::widgets::{list_box, pane_header, status_cell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerMode {
    Browser,
    Fullscreen,
    Compare,
}

pub struct LoadedFullImage {
    pub path: PathBuf,
    pub texture: egui::TextureHandle,
    pub dims: (u32, u32),
    pub format: String,
    pub bytes: usize,
    pub exif_fields: Vec<(String, String)>,
    pub hist_r: [u32; 64],
    pub hist_g: [u32; 64],
    pub hist_b: [u32; 64],
}

pub enum ViewerAction {
    None,
    SendToBatch(Vec<PathBuf>),
    OpenInEditor(image::RgbaImage, PathBuf),
    ExitApp,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EdgePanelsState {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

impl EdgePanelsState {
    /// Authentic FastStone 4-edge hysteresis:
    /// A panel opens ONLY when cursor touches the outer 18px screen margin,
    /// stays latched open while the cursor remains inside that panel's area,
    /// and closes immediately once the cursor moves back onto the photo.
    pub fn update(&mut self, screen: Rect, pointer: Option<Pos2>) {
        let Some(p) = pointer else {
            *self = Self::default();
            return;
        };
        const EDGE: f32 = 18.0;
        let top_open_zone = Rect::from_min_max(screen.min, Pos2::new(screen.max.x, screen.min.y + 102.0));
        let bot_open_zone = Rect::from_min_max(Pos2::new(screen.min.x, screen.max.y - 62.0), screen.max);
        let left_open_zone = Rect::from_min_max(
            Pos2::new(screen.min.x, screen.min.y + 102.0),
            Pos2::new(screen.min.x + 190.0, screen.max.y - 62.0),
        );
        let right_open_zone = Rect::from_min_max(
            Pos2::new(screen.max.x - 270.0, screen.min.y + 102.0),
            Pos2::new(screen.max.x, screen.max.y - 62.0),
        );

        self.top = if self.top {
            top_open_zone.contains(p)
        } else {
            p.y <= screen.min.y + EDGE
        };
        self.bottom = if self.bottom {
            bot_open_zone.contains(p)
        } else {
            p.y >= screen.max.y - EDGE
        };
        self.left = if self.left {
            left_open_zone.contains(p)
        } else {
            p.x <= screen.min.x + EDGE && p.y > screen.min.y + 96.0 && p.y < screen.max.y - 58.0
        };
        self.right = if self.right {
            right_open_zone.contains(p)
        } else {
            p.x >= screen.max.x - EDGE && p.y > screen.min.y + 96.0 && p.y < screen.max.y - 58.0
        };
    }

    pub fn any_open(&self) -> bool {
        self.top || self.bottom || self.left || self.right
    }
}

pub struct ViewerState {
    pub current_dir: PathBuf,
    pub subdirs: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
    pub filter_query: String,
    pub selected: HashSet<PathBuf>,
    pub active_idx: Option<usize>,

    pub mode: ViewerMode,
    os_fullscreen_active: bool,
    pub opened_directly: bool,
    pub edge_panels: EdgePanelsState,
    pub thumb_size: f32,
    pub thumbs: ThumbnailCache,

    // Bottom-left Live Preview (classic FastStone 2-tier left column)
    side_preview_path: Option<PathBuf>,
    side_preview_tex: Option<egui::TextureHandle>,
    side_preview_info: String,

    // Fullscreen & Compare images
    pub zoom: f32,
    pub fit_to_window: bool,
    primary_img: Option<LoadedFullImage>,
    compare_img: Option<LoadedFullImage>,
    pub status_msg: String,
}

impl ViewerState {
    pub fn new() -> Self {
        let start_dir = dirs::picture_dir()
            .or_else(dirs::desktop_dir)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));

        let mut s = Self {
            current_dir: start_dir.clone(),
            subdirs: Vec::new(),
            files: Vec::new(),
            filter_query: String::new(),
            selected: HashSet::new(),
            active_idx: None,
            mode: ViewerMode::Browser,
            os_fullscreen_active: false,
            opened_directly: false,
            edge_panels: EdgePanelsState::default(),
            thumb_size: 148.0,
            thumbs: ThumbnailCache::new(220),
            side_preview_path: None,
            side_preview_tex: None,
            side_preview_info: String::new(),
            zoom: 1.0,
            fit_to_window: true,
            primary_img: None,
            compare_img: None,
            status_msg: String::new(),
        };
        s.open_directory(start_dir);
        s
    }

    pub fn is_fullscreen(&self) -> bool {
        self.mode == ViewerMode::Fullscreen
    }

    /// Launch directly on a specific image file (Windows/macOS Default Photo Viewer behavior).
    pub fn open_file_directly(&mut self, ctx: &egui::Context, path: PathBuf, fullscreen: bool) {
        if let Some(parent) = path.parent() {
            self.open_directory(parent.to_path_buf());
        }
        if let Some(pos) = self.files.iter().position(|p| p == &path) {
            self.active_idx = Some(pos);
        }
        self.opened_directly = true;
        self.load_full(ctx, &path, false);
        self.update_side_preview(ctx, &path);
        if fullscreen {
            self.set_fullscreen(ctx, true);
        } else {
            self.mode = ViewerMode::Fullscreen;
        }
    }

    pub fn open_directory(&mut self, dir: PathBuf) {
        self.current_dir = dir.clone();
        self.subdirs.clear();
        self.files.clear();
        self.selected.clear();
        self.active_idx = None;
        self.side_preview_path = None;
        self.side_preview_tex = None;
        self.side_preview_info.clear();

        if let Ok(read_dir) = std::fs::read_dir(&dir) {
            for entry in read_dir.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        if !name.starts_with('.') {
                            self.subdirs.push(path);
                        }
                    }
                } else if path.is_file() {
                    let ok = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(is_supported_input_extension)
                        .unwrap_or(false);
                    if ok {
                        self.files.push(path);
                    }
                }
            }
        }
        self.subdirs.sort();
        self.files.sort();
        self.status_msg = format!(
            "{} files, {} folders",
            self.files.len(),
            self.subdirs.len()
        );
    }

    pub fn poll_background(&mut self, ctx: &egui::Context) {
        if self.thumbs.poll_upload(ctx, 12) {
            ctx.request_repaint();
        }
    }

    fn set_fullscreen(&mut self, ctx: &egui::Context, enable: bool) {
        if enable {
            self.mode = ViewerMode::Fullscreen;
            if !self.os_fullscreen_active {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                self.os_fullscreen_active = true;
            }
        } else {
            self.mode = ViewerMode::Browser;
            if self.os_fullscreen_active {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                self.os_fullscreen_active = false;
            }
        }
    }

    fn update_side_preview(&mut self, ctx: &egui::Context, path: &Path) {
        if self.side_preview_path.as_deref() == Some(path) {
            return;
        }
        self.side_preview_path = Some(path.to_path_buf());
        if let Ok(dec) = decode_file(path) {
            let oriented = apply_exif_orientation(dec.image, dec.metadata.orientation);
            let (w, h) = oriented.dimensions();
            self.side_preview_info = format!(
                "{}x{} | {} | {:.1} KB",
                w,
                h,
                dec.source_format,
                dec.source_bytes as f64 / 1024.0
            );
            let rcfg = faststone_pipeline::ResizeConfig {
                enabled: true,
                mode: faststone_pipeline::ResizeMode::FitBox {
                    max_width: 280,
                    max_height: 220,
                },
                preserve_aspect: true,
                do_not_enlarge: true,
                filter: faststone_pipeline::ResampleFilter::Bilinear,
            };
            let small = faststone_pipeline::apply_resize_simd(&oriented, &rcfg)
                .unwrap_or(oriented)
                .to_rgba8();
            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                [small.width() as usize, small.height() as usize],
                small.as_raw(),
            );
            self.side_preview_tex = Some(ctx.load_texture(
                "viewer_side_preview",
                color_img,
                egui::TextureOptions::LINEAR,
            ));
        }
    }

    fn load_full(&mut self, ctx: &egui::Context, path: &Path, slot_compare: bool) {
        match decode_file(path) {
            Ok(decoded) => {
                let loaded = build_loaded(ctx, path, decoded, slot_compare);
                if slot_compare {
                    self.compare_img = Some(loaded);
                } else {
                    self.primary_img = Some(loaded);
                }
            }
            Err(e) => {
                self.status_msg = format!("Decode error: {e}");
            }
        }
    }

    fn step_image(&mut self, ctx: &egui::Context, delta: isize) {
        if self.files.is_empty() {
            return;
        }
        let len = self.files.len() as isize;
        let cur = self.active_idx.unwrap_or(0) as isize;
        let next = ((cur + delta).rem_euclid(len)) as usize;
        self.active_idx = Some(next);
        let p = self.files[next].clone();
        self.load_full(ctx, &p, false);
        self.update_side_preview(ctx, &p);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, skin: Skin, lang: Lang) -> ViewerAction {
        if self.mode == ViewerMode::Fullscreen {
            return self.ui_fullscreen(ui, skin, lang);
        }

        let mut action = ViewerAction::None;

        // Keyboard Enter opens fullscreen on active item
        if self.mode == ViewerMode::Browser && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some(idx) = self.active_idx {
                if let Some(p) = self.files.get(idx).cloned() {
                    self.load_full(ui.ctx(), &p, false);
                    self.set_fullscreen(ui.ctx(), true);
                    return ViewerAction::None;
                }
            }
        }

        // Classic FastStone Icon Toolbar right below Menu Bar
        egui::Panel::top("viewer_icon_toolbar")
            .exact_size(34.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::Folder,
                        None,
                        t(lang, "Открыть папку", "Open Folder"),
                        false,
                    )
                    .clicked()
                    {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.open_directory(dir);
                        }
                    }
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::FolderUp,
                        None,
                        t(lang, "Вверх", "Parent Folder"),
                        false,
                    )
                    .clicked()
                    {
                        if let Some(p) = self.current_dir.parent() {
                            self.open_directory(p.to_path_buf());
                        }
                    }
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::Refresh,
                        None,
                        t(lang, "Обновить папку и сбросить кэш", "Reload Folder"),
                        false,
                    )
                    .clicked()
                    {
                        self.thumbs.clear_memory();
                        let d = self.current_dir.clone();
                        self.open_directory(d);
                    }

                    ui.separator();

                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::ViewerGrid,
                        Some(t(lang, "Браузер", "Browser")),
                        t(lang, "Сетка миниатюр", "Thumbnail Browser"),
                        self.mode == ViewerMode::Browser,
                    )
                    .clicked()
                    {
                        self.mode = ViewerMode::Browser;
                    }
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::Fullscreen,
                        Some(t(lang, "Полный экран", "Full Screen")),
                        t(lang, "Полноэкранный просмотр с 4 панелями и лупой (Enter)", "Fullscreen with 4 edge panels & 1:1 magnifier"),
                        false,
                    )
                    .clicked()
                    {
                        let target = self
                            .active_idx
                            .and_then(|i| self.files.get(i).cloned())
                            .or_else(|| self.files.first().cloned());
                        if let Some(p) = target {
                            self.load_full(ui.ctx(), &p, false);
                            self.set_fullscreen(ui.ctx(), true);
                        }
                    }
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::Compare,
                        Some(t(lang, "Сравнить (2)", "Compare (2)")),
                        t(lang, "Сравнение 2 фотографий рядом", "Side-by-side image comparison"),
                        self.mode == ViewerMode::Compare,
                    )
                    .clicked()
                    {
                        self.mode = ViewerMode::Compare;
                    }

                    ui.separator();

                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::DrawPencil,
                        Some(t(lang, "Редактор", "Draw / Edit")),
                        t(lang, "Открыть выбранное фото в редакторе", "Open selected image in Editor"),
                        false,
                    )
                    .clicked()
                    {
                        let target = self
                            .active_idx
                            .and_then(|i| self.files.get(i).cloned())
                            .or_else(|| self.primary_img.as_ref().map(|x| x.path.clone()));
                        if let Some(p) = target {
                            if let Ok(dec) = decode_file(&p) {
                                let oriented =
                                    apply_exif_orientation(dec.image, dec.metadata.orientation);
                                action = ViewerAction::OpenInEditor(oriented.to_rgba8(), p);
                            }
                        }
                    }

                    let sel_count = self.selected.len();
                    let batch_lbl = if sel_count > 0 {
                        format!("{} ({sel_count})", t(lang, "Сжать выбранные", "Batch Selected"))
                    } else {
                        format!("{} ({})", t(lang, "Сжать папку", "Batch Folder"), self.files.len())
                    };
                    if toolbar_icon_btn(
                        ui,
                        skin,
                        IconKind::BatchResizer,
                        Some(&batch_lbl),
                        t(lang, "Отправить в пакетное сжатие (F3)", "Send to Batch Compressor (F3)"),
                        false,
                    )
                    .clicked()
                    {
                        let list = if sel_count > 0 {
                            self.selected.iter().cloned().collect()
                        } else {
                            self.files.clone()
                        };
                        if !list.is_empty() {
                            action = ViewerAction::SendToBatch(list);
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(egui::Slider::new(&mut self.thumb_size, 90.0..=260.0).show_value(false));
                        ui.label(t(lang, "Миниатюры:", "Thumb:"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.filter_query)
                                .hint_text(t(lang, "Фильтр...", "Filter..."))
                                .desired_width(120.0),
                        );
                    });
                });
            });

        // Bottom classic Status Bar
        egui::Panel::bottom("viewer_status_bar")
            .exact_size(24.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let idx_str = self
                        .active_idx
                        .map(|i| format!("{} / {}", i + 1, self.files.len()))
                        .unwrap_or_else(|| format!("0 / {}", self.files.len()));
                    status_cell(ui, skin, &idx_str);
                    if !self.side_preview_info.is_empty() {
                        status_cell(ui, skin, &self.side_preview_info);
                    }
                    status_cell(ui, skin, &self.current_dir.to_string_lossy());
                });
            });

        // Iconic FastStone 2-Tier Left Sidebar: [ Top: Folder Tree ] / [ Bottom: Live Preview ]
        egui::Panel::left("viewer_left_two_tier")
            .resizable(true)
            .default_size(265.0)
            .min_size(200.0)
            .show(ui, |ui| {
                let total_h = ui.available_height();
                let tree_h = (total_h * 0.54).max(160.0);

                pane_header(ui, skin, t(lang, "Дерево папок", "Folder Tree"));
                ui.horizontal_wrapped(|ui| {
                    if let Some(p) = dirs::picture_dir() {
                        if ui.small_button(t(lang, "Изображения", "Pictures")).clicked() {
                            self.open_directory(p);
                        }
                    }
                    if let Some(p) = dirs::desktop_dir() {
                        if ui.small_button(t(lang, "Раб. стол", "Desktop")).clicked() {
                            self.open_directory(p);
                        }
                    }
                    if let Some(p) = dirs::download_dir() {
                        if ui.small_button(t(lang, "Загрузки", "Downloads")).clicked() {
                            self.open_directory(p);
                        }
                    }
                });

                list_box(ui, skin, |ui| {
                    ScrollArea::vertical()
                        .id_salt("viewer_folder_tree_scroll")
                        .max_height(tree_h - 48.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if let Some(parent) = self.current_dir.parent().map(Path::to_path_buf) {
                                if ui.selectable_label(false, "📁 ..").clicked() {
                                    self.open_directory(parent);
                                }
                            }
                            let subs = self.subdirs.clone();
                            for sub in subs {
                                let name = sub
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("folder");
                                if ui.selectable_label(false, format!("📁 {name}")).clicked() {
                                    self.open_directory(sub);
                                }
                            }
                        });
                });

                ui.add_space(4.0);
                pane_header(ui, skin, t(lang, "Предпросмотр", "Preview"));
                list_box(ui, skin, |ui| {
                    let prev_h = ui.available_height().max(120.0);
                    ui.set_min_height(prev_h);
                    ui.vertical_centered(|ui| {
                        if let Some(ref tex) = self.side_preview_tex {
                            ui.add(
                                egui::Image::new(tex)
                                    .max_size(Vec2::new(ui.available_width() - 8.0, prev_h - 26.0)),
                            );
                            ui.label(RichText::new(&self.side_preview_info).small());
                        } else {
                            ui.add_space(prev_h * 0.35);
                            ui.label(
                                RichText::new(t(
                                    lang,
                                    "Выберите фото\n(2× клик — полный экран)",
                                    "Select an image\n(Double-click for Fullscreen)",
                                ))
                                .small(),
                            );
                        }
                    });
                });
            });

        // Main center area: Gallery Grid or Compare (2)
        egui::CentralPanel::default().show(ui, |ui| match self.mode {
            ViewerMode::Browser => self.ui_gallery_grid(ui, skin, lang),
            ViewerMode::Compare => self.ui_compare(ui, lang),
            ViewerMode::Fullscreen => {}
        });

        action
    }

    fn filtered_files(&self) -> Vec<(usize, PathBuf)> {
        let q = self.filter_query.to_ascii_lowercase();
        self.files
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                q.is_empty()
                    || p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
            })
            .map(|(i, p)| (i, p.clone()))
            .collect()
    }

    fn ui_gallery_grid(&mut self, ui: &mut egui::Ui, skin: Skin, lang: Lang) {
        let p = palette(skin);
        let items = self.filtered_files();
        if items.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(t(
                    lang,
                    "В этой папке нет поддерживаемых изображений.",
                    "No supported images in this folder.",
                ));
            });
            return;
        }

        let cell_w = self.thumb_size + 18.0;
        let cell_h = self.thumb_size + 36.0;
        let cols = ((ui.available_width() / cell_w).floor() as usize).max(1);
        let total_rows = items.len().div_ceil(cols);

        let mut open_full: Option<(usize, PathBuf)> = None;
        let mut click_preview: Option<(usize, PathBuf)> = None;
        let mut load_compare: Option<PathBuf> = None;

        list_box(ui, skin, |ui| {
            ScrollArea::vertical()
                .id_salt("viewer_virtual_grid")
                .auto_shrink([false, false])
                .show_rows(ui, cell_h, total_rows, |ui, row_range| {
                    for row in row_range {
                        ui.horizontal(|ui| {
                            for c in 0..cols {
                                let idx_in_filtered = row * cols + c;
                                let Some((orig_idx, path)) = items.get(idx_in_filtered) else {
                                    break;
                                };

                                self.thumbs.request(path);
                                let is_selected =
                                    self.selected.contains(path) || self.active_idx == Some(*orig_idx);

                                let frame = Frame::NONE
                                    .fill(if is_selected { p.selection_bg } else { p.panel_bg })
                                    .stroke(Stroke::new(
                                        1.0,
                                        if is_selected { p.selection_border } else { p.border },
                                    ))
                                    .corner_radius(CornerRadius::same(2))
                                    .inner_margin(Margin::same(5));

                                frame.show(ui, |ui| {
                                    ui.set_min_size(Vec2::new(self.thumb_size, self.thumb_size + 22.0));
                                    ui.set_max_size(Vec2::new(self.thumb_size, self.thumb_size + 22.0));
                                    ui.vertical_centered(|ui| {
                                        let resp = if let Some(tex) = self.thumbs.textures.get(path) {
                                            ui.add(
                                                egui::Image::new(tex)
                                                    .max_size(Vec2::splat(self.thumb_size - 8.0))
                                                    .sense(Sense::click()),
                                            )
                                        } else {
                                            ui.allocate_response(
                                                Vec2::splat(self.thumb_size - 8.0),
                                                Sense::click(),
                                            )
                                        };

                                        if resp.double_clicked() {
                                            open_full = Some((*orig_idx, path.clone()));
                                        } else if resp.clicked() {
                                            let multi = ui.input(|i| {
                                                i.modifiers.ctrl || i.modifiers.command
                                            });
                                            if !multi {
                                                self.selected.clear();
                                            }
                                            if self.selected.contains(path) && multi {
                                                self.selected.remove(path);
                                            } else {
                                                self.selected.insert(path.clone());
                                            }
                                            click_preview = Some((*orig_idx, path.clone()));
                                        }

                                        resp.context_menu(|ui| {
                                            if ui.button(t(lang, "Открыть на весь экран", "Open Full Screen")).clicked() {
                                                open_full = Some((*orig_idx, path.clone()));
                                                ui.close();
                                            }
                                            if ui.button(t(lang, "Сравнить (справа)", "Set as Compare Right")).clicked() {
                                                load_compare = Some(path.clone());
                                                ui.close();
                                            }
                                        });

                                        let name = path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("");
                                        let short = if name.chars().count() > 19 {
                                            format!("{}...", name.chars().take(16).collect::<String>())
                                        } else {
                                            name.to_string()
                                        };
                                        ui.label(RichText::new(short).small());
                                    });
                                });
                            }
                        });
                    }
                });
        });

        if let Some((idx, path)) = click_preview {
            self.active_idx = Some(idx);
            self.update_side_preview(ui.ctx(), &path);
        }
        if let Some((idx, path)) = open_full {
            self.active_idx = Some(idx);
            self.load_full(ui.ctx(), &path, false);
            self.set_fullscreen(ui.ctx(), true);
        }
        if let Some(path) = load_compare {
            self.load_full(ui.ctx(), &path, true);
            self.mode = ViewerMode::Compare;
        }
    }

    /// Signature FastStone Fullscreen Viewer:
    /// - Pure black canvas
    /// - Click-and-Hold Left Mouse Button = Instant 1:1 (100%) Magnifier at cursor
    /// - 4 Edge-Triggered Overlay Panels (Top filmstrip, Left actions, Right EXIF/Histogram, Bottom controls)
    fn ui_fullscreen(&mut self, ui: &mut egui::Ui, skin: Skin, lang: Lang) -> ViewerAction {
        let mut action = ViewerAction::None;
        let ctx = ui.ctx().clone();

        // Keyboard & Mouse Wheel shortcuts in Fullscreen (1-to-1 FastStone Image Viewer!)
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.opened_directly {
                self.set_fullscreen(&ctx, false);
                return ViewerAction::ExitApp;
            }
            self.set_fullscreen(&ctx, false);
            return ViewerAction::None;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.opened_directly = false;
            self.set_fullscreen(&ctx, false);
            return ViewerAction::None;
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::Space)) {
            self.step_image(&ctx, 1);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            self.step_image(&ctx, -1);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Home)) && !self.files.is_empty() {
            self.active_idx = Some(0);
            let p = self.files[0].clone();
            self.load_full(&ctx, &p, false);
        }
        if ui.input(|i| i.key_pressed(egui::Key::End)) && !self.files.is_empty() {
            let last = self.files.len() - 1;
            self.active_idx = Some(last);
            let p = self.files[last].clone();
            self.load_full(&ctx, &p, false);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
            self.fit_to_window = false;
            self.zoom = (self.zoom * 1.25).clamp(0.1, 8.0);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Minus)) {
            self.fit_to_window = false;
            self.zoom = (self.zoom / 1.25).clamp(0.1, 8.0);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Num0)) {
            self.fit_to_window = true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Num1)) {
            self.fit_to_window = false;
            self.zoom = 1.0;
        }

        // Mouse wheel: scroll = Next/Prev photo; Ctrl/Cmd + scroll = Zoom
        let (wheel_y, ctrl_held) = ui.input(|i| {
            (
                i.smooth_scroll_delta.y,
                i.modifiers.ctrl || i.modifiers.command,
            )
        });
        if wheel_y.abs() > 2.0 {
            if ctrl_held {
                self.fit_to_window = false;
                let factor = if wheel_y > 0.0 { 1.12 } else { 0.89 };
                self.zoom = (self.zoom * factor).clamp(0.1, 8.0);
            } else if wheel_y < -12.0 {
                self.step_image(&ctx, 1);
            } else if wheel_y > 12.0 {
                self.step_image(&ctx, -1);
            }
        }

        let screen = ui.max_rect();
        let pointer = ui.input(|i| i.pointer.hover_pos());

        // Authentic 18px outer-edge trigger + hysteresis latch
        self.edge_panels.update(screen, pointer);
        let show_top = self.edge_panels.top;
        let show_bottom = self.edge_panels.bottom;
        let show_left = self.edge_panels.left;
        let show_right = self.edge_panels.right;

        // Pure black canvas + Click-and-Hold 1:1 Magnifier
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::BLACK))
            .show(ui, |ui| {
                let rect = ui.available_rect_before_wrap();
                let resp = ui.allocate_rect(rect, Sense::click_and_drag());

                if resp.double_clicked() {
                    self.set_fullscreen(&ctx, false);
                    return;
                }

                let Some(ref img) = self.primary_img else {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        t(lang, "Нет открытого изображения (Esc — выход)", "No image loaded (Esc to exit)"),
                        egui::FontId::proportional(16.0),
                        Color32::LIGHT_GRAY,
                    );
                    return;
                };

                let tex_sz = img.texture.resolution_vec2();
                let fit_scale = (rect.width() / tex_sz.x).min(rect.height() / tex_sz.y).min(1.0);
                let active_scale = if self.fit_to_window { fit_scale } else { self.zoom };
                let draw_sz = tex_sz * active_scale;
                let img_rect = Rect::from_center_size(rect.center(), draw_sz);

                // Click-and-Hold LMB 1:1 Magnifier (FastStone's signature!)
                let lmb_held = resp.is_pointer_button_down_on()
                    && ui.input(|i| i.pointer.primary_down())
                    && !show_top
                    && !show_bottom
                    && !show_left
                    && !show_right;

                if lmb_held {
                    if let Some(p_pos) = ui.input(|i| i.pointer.interact_pos()) {
                        let norm_x = ((p_pos.x - img_rect.min.x) / img_rect.width()).clamp(0.0, 1.0);
                        let norm_y = ((p_pos.y - img_rect.min.y) / img_rect.height()).clamp(0.0, 1.0);
                        // Center pixel (norm_x * tex_sz.x, norm_y * tex_sz.y) at p_pos at 100% (1:1) scale
                        let full_origin = Pos2::new(
                            p_pos.x - norm_x * tex_sz.x,
                            p_pos.y - norm_y * tex_sz.y,
                        );
                        let full_rect = Rect::from_min_size(full_origin, tex_sz);
                        ui.painter().image(
                            img.texture.id(),
                            full_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        // Small 100% badge
                        ui.painter().text(
                            Pos2::new(rect.min.x + 14.0, rect.min.y + 14.0),
                            egui::Align2::LEFT_TOP,
                            "100% (1:1 Magnifier)",
                            egui::FontId::proportional(13.0),
                            Color32::from_rgb(255, 220, 90),
                        );
                    }
                } else {
                    ui.painter().image(
                        img.texture.id(),
                        img_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                // Subtle edge hint at very bottom-center when idle
                if !show_bottom && !lmb_held {
                    ui.painter().text(
                        Pos2::new(rect.center().x, rect.max.y - 12.0),
                        egui::Align2::CENTER_BOTTOM,
                        t(
                            lang,
                            "Зажмите ЛКМ = лупа 1:1  |  Края экрана = 4 панели FastStone  |  ←/→ = фото  |  Esc = выход",
                            "Hold LMB = 1:1 Magnifier  |  Screen Edges = 4 FastStone Panels  |  ←/→ = Nav  |  Esc = Exit",
                        ),
                        egui::FontId::proportional(11.0),
                        Color32::from_rgba_unmultiplied(180, 180, 180, 120),
                    );
                }
            });

        let overlay_frame = Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 28, 34, 232))
            .stroke(Stroke::new(1.0, Color32::from_rgb(75, 85, 100)))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(Margin::same(8));

        // 1) TOP EDGE PANEL: Filmstrip of thumbnails
        if show_top {
            let mut jump_to: Option<(usize, PathBuf)> = None;
            Area::new(egui::Id::unique("fs_edge_top"))
                .order(Order::Foreground)
                .fixed_pos(Pos2::new(screen.min.x + 8.0, screen.min.y + 6.0))
                .show(&ctx, |ui| {
                    overlay_frame.show(ui, |ui| {
                        ui.set_max_width(screen.width() - 16.0);
                        ScrollArea::horizontal().max_height(78.0).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (idx, path) in self.files.iter().take(120).enumerate() {
                                    self.thumbs.request(path);
                                    let is_cur = self.active_idx == Some(idx);
                                    let resp = if let Some(tex) = self.thumbs.textures.get(path) {
                                        ui.add(
                                            egui::Image::new(tex)
                                                .max_size(Vec2::new(72.0, 64.0))
                                                .sense(Sense::click()),
                                        )
                                    } else {
                                        ui.allocate_response(Vec2::new(64.0, 64.0), Sense::click())
                                    };
                                    if is_cur {
                                        ui.painter().rect_stroke(
                                            resp.rect,
                                            2.0,
                                            Stroke::new(2.0, Color32::from_rgb(80, 180, 255)),
                                            StrokeKind::Outside,
                                        );
                                    }
                                    if resp.clicked() {
                                        jump_to = Some((idx, path.clone()));
                                    }
                                }
                            });
                        });
                    });
                });
            if let Some((idx, path)) = jump_to {
                self.active_idx = Some(idx);
                self.load_full(&ctx, &path, false);
            }
        }

        // 2) LEFT EDGE PANEL: Quick Actions (File / Edit / Batch / Exit)
        if show_left {
            Area::new(egui::Id::unique("fs_edge_left"))
                .order(Order::Foreground)
                .fixed_pos(Pos2::new(screen.min.x + 8.0, screen.center().y - 120.0))
                .show(&ctx, |ui| {
                    overlay_frame.show(ui, |ui| {
                        ui.set_width(168.0);
                        ui.label(RichText::new("FastStone Tools").strong().color(Color32::WHITE));
                        ui.separator();
                        if ui.button(t(lang, "Открыть в редакторе", "Open in Draw Editor")).clicked() {
                            if let Some(ref img) = self.primary_img {
                                if let Ok(dec) = decode_file(&img.path) {
                                    let oriented = apply_exif_orientation(dec.image, dec.metadata.orientation);
                                    action = ViewerAction::OpenInEditor(oriented.to_rgba8(), img.path.clone());
                                    self.set_fullscreen(&ctx, false);
                                }
                            }
                        }
                        if ui.button(t(lang, "Отправить в сжатие", "Send to Batch")).clicked() {
                            if let Some(ref img) = self.primary_img {
                                action = ViewerAction::SendToBatch(vec![img.path.clone()]);
                                self.set_fullscreen(&ctx, false);
                            }
                        }
                        if ui.button(t(lang, "Выйти из Fullscreen (Esc)", "Exit Fullscreen (Esc)")).clicked() {
                            self.set_fullscreen(&ctx, false);
                        }
                    });
                });
        }

        // 3) RIGHT EDGE PANEL: EXIF + Live RGB Histogram
        if show_right {
            if let Some(ref img) = self.primary_img {
                Area::new(egui::Id::unique("fs_edge_right"))
                    .order(Order::Foreground)
                    .fixed_pos(Pos2::new(screen.max.x - 266.0, screen.min.y + 104.0))
                    .show(&ctx, |ui| {
                        overlay_frame.show(ui, |ui| {
                            ui.set_width(244.0);
                            ui.label(RichText::new("EXIF & Histogram").strong().color(Color32::WHITE));
                            ui.label(
                                RichText::new(format!(
                                    "{}\n{} x {} | {} | {:.1} KB",
                                    img.path.file_name().unwrap_or_default().to_string_lossy(),
                                    img.dims.0,
                                    img.dims.1,
                                    img.format,
                                    img.bytes as f64 / 1024.0
                                ))
                                .small()
                                .color(Color32::LIGHT_GRAY),
                            );
                            draw_histogram(ui, &img.hist_r, &img.hist_g, &img.hist_b);
                            ui.separator();
                            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                                for (k, v) in &img.exif_fields {
                                    ui.label(
                                        RichText::new(format!("{k}: {v}"))
                                            .small()
                                            .color(Color32::LIGHT_GRAY),
                                    );
                                }
                            });
                        });
                    });
            }
        }

        // 4) BOTTOM EDGE PANEL: Navigation & Zoom Bar
        if show_bottom {
            Area::new(egui::Id::unique("fs_edge_bottom"))
                .order(Order::Foreground)
                .fixed_pos(Pos2::new(screen.center().x - 260.0, screen.max.y - 48.0))
                .show(&ctx, |ui| {
                    overlay_frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("◀ Prev").clicked() {
                                self.step_image(&ctx, -1);
                            }
                            if ui.button("Next ▶").clicked() {
                                self.step_image(&ctx, 1);
                            }
                            ui.separator();
                            if ui.button("Fit").clicked() {
                                self.fit_to_window = true;
                            }
                            if ui.button("100%").clicked() {
                                self.fit_to_window = false;
                                self.zoom = 1.0;
                            }
                            if ui.add(egui::Slider::new(&mut self.zoom, 0.1..=5.0)).changed() {
                                self.fit_to_window = false;
                            }
                            ui.separator();
                            if ui.button("Exit (Esc)").clicked() {
                                self.set_fullscreen(&ctx, false);
                            }
                        });
                    });
                });
        }

        let _ = skin;
        action
    }

    fn ui_compare(&mut self, ui: &mut egui::Ui, lang: Lang) {
        ui.columns(2, |cols| {
            cols[0].heading(t(lang, "Слева (Основное)", "Left (Primary)"));
            if let Some(ref img) = self.primary_img {
                cols[0].label(format!(
                    "{} | {}x{} ({:.1} KB)",
                    img.path.file_name().unwrap_or_default().to_string_lossy(),
                    img.dims.0,
                    img.dims.1,
                    img.bytes as f64 / 1024.0
                ));
                let avail = cols[0].available_size();
                cols[0].add(egui::Image::new(&img.texture).max_size(avail));
            } else {
                cols[0].label(t(
                    lang,
                    "Откройте фото двойным кликом в браузере.",
                    "Double-click an image in Browser first.",
                ));
            }

            cols[1].heading(t(lang, "Справа (Сравнение)", "Right (Compare)"));
            if let Some(ref img) = self.compare_img {
                cols[1].label(format!(
                    "{} | {}x{} ({:.1} KB)",
                    img.path.file_name().unwrap_or_default().to_string_lossy(),
                    img.dims.0,
                    img.dims.1,
                    img.bytes as f64 / 1024.0
                ));
                let avail = cols[1].available_size();
                cols[1].add(egui::Image::new(&img.texture).max_size(avail));
            } else {
                cols[1].label(t(
                    lang,
                    "ПКМ на фото в галерее -> «Сравнить (справа)».",
                    "Right-click an image in Browser -> 'Set as Compare Right'.",
                ));
            }
        });
    }
}

fn build_loaded(
    ctx: &egui::Context,
    path: &Path,
    decoded: DecodedImage,
    slot_compare: bool,
) -> LoadedFullImage {
    let oriented = apply_exif_orientation(decoded.image, decoded.metadata.orientation);
    let dims = oriented.dimensions();
    let rgba = oriented.to_rgba8();

    let mut hist_r = [0u32; 64];
    let mut hist_g = [0u32; 64];
    let mut hist_b = [0u32; 64];
    for px in rgba.pixels().step_by(4) {
        hist_r[(px[0] >> 2) as usize] += 1;
        hist_g[(px[1] >> 2) as usize] += 1;
        hist_b[(px[2] >> 2) as usize] += 1;
    }

    let color_img = egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    );
    let key = if slot_compare {
        "viewer_compare_img"
    } else {
        "viewer_primary_img"
    };
    let texture = ctx.load_texture(key, color_img, egui::TextureOptions::LINEAR);

    LoadedFullImage {
        path: path.to_path_buf(),
        texture,
        dims,
        format: decoded.source_format,
        bytes: decoded.source_bytes,
        exif_fields: decoded.metadata.exif_fields,
        hist_r,
        hist_g,
        hist_b,
    }
}

fn draw_histogram(ui: &mut egui::Ui, r: &[u32; 64], g: &[u32; 64], b: &[u32; 64]) {
    let desired = Vec2::new(ui.available_width().min(240.0), 68.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, Color32::from_rgb(16, 18, 22));

    let max_val = r
        .iter()
        .chain(g.iter())
        .chain(b.iter())
        .copied()
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let bar_w = rect.width() / 64.0;

    for i in 0..64 {
        let x = rect.min.x + i as f32 * bar_w;
        for (arr, col) in [
            (r, Color32::from_rgba_unmultiplied(240, 70, 70, 125)),
            (g, Color32::from_rgba_unmultiplied(70, 220, 110, 125)),
            (b, Color32::from_rgba_unmultiplied(70, 140, 250, 125)),
        ] {
            let h = (arr[i] as f32 / max_val) * rect.height();
            let bar = Rect::from_min_max(
                Pos2::new(x, rect.max.y - h),
                Pos2::new(x + bar_w, rect.max.y),
            );
            painter.rect_filled(bar, 0.0, col);
        }
    }
}
