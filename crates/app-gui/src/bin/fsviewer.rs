#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::path::PathBuf;

use egui::MenuBar;
use faststone_ui::capture_ui::CaptureEditorState;
use faststone_ui::i18n::{t, Lang};
use faststone_ui::os_integration::{register_windows_default_viewer, spawn_sibling};
use faststone_ui::theme::{apply_skin, install_system_fonts, Skin};
use faststone_ui::updater::AutoUpdater;
use faststone_ui::viewer_ui::{ViewerAction, ViewerMode, ViewerState};

struct ViewerApp {
    skin: Skin,
    lang: Lang,
    viewer: ViewerState,
    // Inline Draw Board popup when user clicks "Draw / Edit" inside Viewer
    show_draw_board: bool,
    draw_editor: CaptureEditorState,
    notice_msg: Option<String>,
    updater: AutoUpdater,
}

impl ViewerApp {
    fn new(cc: &eframe::CreationContext<'_>, initial_arg: Option<PathBuf>) -> Self {
        install_system_fonts(&cc.egui_ctx);
        let skin = Skin::ClassicLight;
        apply_skin(&cc.egui_ctx, skin);

        let mut viewer = ViewerState::new();
        if let Some(arg) = initial_arg {
            if arg.is_file() {
                viewer.open_file_directly(&cc.egui_ctx, arg, false);
            } else if arg.is_dir() {
                viewer.open_directory(arg);
            }
        }

        let mut updater = AutoUpdater::default();
        updater.check_now(true);

        Self {
            skin,
            lang: Lang::Ru,
            viewer,
            show_draw_board: false,
            draw_editor: CaptureEditorState::default(),
            notice_msg: None,
            updater,
        }
    }
}

impl eframe::App for ViewerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.viewer.poll_background(ctx);
        self.updater.poll(ctx);
        if self.show_draw_board {
            self.draw_editor.poll_timers(ctx);
        }

        // F3 -> Compare (1-to-1 FastStone Image Viewer shortcut)
        if ctx.input(|i| i.key_pressed(egui::Key::F3)) {
            self.viewer.mode = ViewerMode::Compare;
        }
        // Ctrl+B -> Launch Photo Resizer with current selection/folder
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::B)) {
            let paths: Vec<PathBuf> = if !self.viewer.selected.is_empty() {
                self.viewer.selected.iter().cloned().collect()
            } else {
                self.viewer.files.clone()
            };
            let _ = spawn_sibling("fsresizer", &paths);
        }

        // Drag & drop opens dropped image or folder immediately
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if let Some(first) = dropped.first() {
            if first.is_file() {
                self.viewer.open_file_directly(ctx, first.clone(), false);
            } else if first.is_dir() {
                self.viewer.open_directory(first.clone());
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if !self.viewer.is_fullscreen() {
            egui::Panel::top("fsviewer_menubar")
                .exact_size(22.0)
                .show(ui, |ui| {
                    MenuBar::new().ui(ui, |ui| {
                        ui.menu_button(t(self.lang, "Файл", "File"), |ui| {
                            if ui.button(t(self.lang, "Открыть фото...", "Open Image...")).clicked() {
                                if let Some(file) = rfd::FileDialog::new().pick_file() {
                                    self.viewer.open_file_directly(&ctx, file, false);
                                }
                                ui.close();
                            }
                            if ui.button(t(self.lang, "Открыть папку...", "Open Folder...")).clicked() {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    self.viewer.open_directory(dir);
                                }
                                ui.close();
                            }
                            ui.separator();
                            if ui.button(t(self.lang, "Выход", "Exit")).clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });

                        ui.menu_button(t(self.lang, "Вид", "View"), |ui| {
                            if ui.button(t(self.lang, "Браузер папок", "Thumbnail Browser")).clicked() {
                                self.viewer.mode = ViewerMode::Browser;
                                ui.close();
                            }
                            if ui.button(t(self.lang, "Сравнить фото (F3)", "Compare Images (F3)")).clicked() {
                                self.viewer.mode = ViewerMode::Compare;
                                ui.close();
                            }
                        });

                        ui.menu_button(t(self.lang, "Сервис", "Tools"), |ui| {
                            if ui.button(t(self.lang, "Пакетное сжатие / Ресайз (Ctrl+B)...", "Batch Convert / Resize (Ctrl+B)...")).clicked() {
                                let paths: Vec<PathBuf> = if !self.viewer.selected.is_empty() {
                                    self.viewer.selected.iter().cloned().collect()
                                } else {
                                    self.viewer.files.clone()
                                };
                                let _ = spawn_sibling("fsresizer", &paths);
                                ui.close();
                            }
                            if ui.button(t(self.lang, "Запустить виджет скриншотов (Capture)", "Launch Capture Widget")).clicked() {
                                let _ = spawn_sibling("fscapture", &[]);
                                ui.close();
                            }
                        });

                        ui.menu_button(t(self.lang, "Настройки", "Settings"), |ui| {
                            if ui.button(t(self.lang, "Сделать просмотрщиком по умолчанию...", "Set as Default Image Viewer...")).clicked() {
                                match register_windows_default_viewer() {
                                    Ok(msg) => self.notice_msg = Some(msg),
                                    Err(e) => self.notice_msg = Some(format!("Error: {e}")),
                                }
                                ui.close();
                            }
                            if ui.button(t(self.lang, "Проверить обновления...", "Check for Updates...")).clicked() {
                                self.updater.check_now(false);
                                ui.close();
                            }
                            ui.separator();
                            for s in [Skin::ClassicLight, Skin::SilverBlue, Skin::Dark] {
                                let lbl = match self.lang {
                                    Lang::Ru => s.label_ru(),
                                    Lang::En => s.label_en(),
                                };
                                if ui.selectable_label(self.skin == s, lbl).clicked() {
                                    self.skin = s;
                                    apply_skin(&ctx, s);
                                    ui.close();
                                }
                            }
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(self.lang.code()).clicked() {
                                self.lang = self.lang.toggle();
                            }
                        });
                    });
                });
        }

        match self.viewer.ui(ui, self.skin, self.lang) {
            ViewerAction::None => {}
            ViewerAction::SendToBatch(paths) => {
                let _ = spawn_sibling("fsresizer", &paths);
            }
            ViewerAction::OpenInEditor(rgba, path) => {
                self.draw_editor
                    .load_image(rgba, format!("Editing {}", path.display()));
                self.show_draw_board = true;
            }
            ViewerAction::ExitApp => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        if self.show_draw_board {
            let mut open = self.show_draw_board;
            egui::Window::new(t(self.lang, "FastStone Draw — Редактор", "FastStone Draw Board"))
                .open(&mut open)
                .default_size([960.0, 660.0])
                .show(&ctx, |ui| {
                    if let Some(path) = self.draw_editor.ui(ui, self.skin, self.lang) {
                        let _ = spawn_sibling("fsresizer", &[path]);
                    }
                });
            self.show_draw_board = open;
        }

        if let Some(msg) = self.notice_msg.clone() {
            let mut open = true;
            egui::Window::new(t(self.lang, "Просмотрщик по умолчанию", "Default Image Viewer"))
                .open(&mut open)
                .resizable(false)
                .show(&ctx, |ui| {
                    ui.label(msg);
                    if ui.button("OK").clicked() {
                        self.notice_msg = None;
                    }
                });
            if !open {
                self.notice_msg = None;
            }
        }

        self.updater.ui_modal(&ctx, self.skin, self.lang);
    }
}

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .init();

    let initial_arg = std::env::args_os().nth(1).map(PathBuf::from);
    let title = match &initial_arg {
        Some(p) if p.is_file() => format!(
            "{} — FastStone Image Viewer RS",
            p.file_name().unwrap_or_default().to_string_lossy()
        ),
        _ => "FastStone Image Viewer RS".to_string(),
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([1240.0, 800.0])
        .with_min_inner_size([720.0, 480.0])
        .with_drag_and_drop(true);
    if let Some(icon) = faststone_ui::app_icon::load_window_icon(
        faststone_ui::app_icon::FSVIEWER_ICON_PNG,
    ) {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "FastStone Image Viewer RS",
        native_options,
        Box::new(move |cc| Ok(Box::new(ViewerApp::new(cc, initial_arg)))),
    )
}
