#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::path::PathBuf;

use egui::MenuBar;
use faststone_ui::batch_ui::BatchState;
use faststone_ui::i18n::{t, Lang};
use faststone_ui::os_integration::spawn_sibling;
use faststone_ui::theme::{apply_skin, install_system_fonts, Skin};
use faststone_ui::updater::AutoUpdater;

struct ResizerApp {
    skin: Skin,
    lang: Lang,
    batch: BatchState,
    updater: AutoUpdater,
}

impl ResizerApp {
    fn new(cc: &eframe::CreationContext<'_>, initial_paths: Vec<PathBuf>) -> Self {
        install_system_fonts(&cc.egui_ctx);
        let skin = Skin::ClassicLight;
        apply_skin(&cc.egui_ctx, skin);

        let mut batch = BatchState::default();
        if !initial_paths.is_empty() {
            batch.add_paths(initial_paths);
        }

        let mut updater = AutoUpdater::default();
        updater.check_now(true);

        Self {
            skin,
            lang: Lang::Ru,
            batch,
            updater,
        }
    }
}

impl eframe::App for ResizerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.batch.poll_background(ctx);
        self.updater.poll(ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.batch.add_paths(dropped);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::Panel::top("fsresizer_menubar")
            .exact_size(22.0)
            .show(ui, |ui| {
                MenuBar::new().ui(ui, |ui| {
                    ui.menu_button(t(self.lang, "Файл", "File"), |ui| {
                        if ui.button(t(self.lang, "Добавить файлы...", "Add Files...")).clicked() {
                            if let Some(files) = rfd::FileDialog::new().pick_files() {
                                self.batch.add_paths(files);
                            }
                            ui.close();
                        }
                        if ui.button(t(self.lang, "Добавить папку...", "Add Folder...")).clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.batch.add_paths(vec![dir]);
                            }
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(t(self.lang, "Выход", "Exit")).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                    ui.menu_button(t(self.lang, "Приложения FastStone", "Apps"), |ui| {
                        if ui.button(t(self.lang, "Открыть Image Viewer", "Launch Image Viewer")).clicked() {
                            let _ = spawn_sibling("fsviewer", &[]);
                            ui.close();
                        }
                        if ui.button(t(self.lang, "Открыть Capture (виджет)", "Launch Capture Widget")).clicked() {
                            let _ = spawn_sibling("fscapture", &[]);
                            ui.close();
                        }
                    });
                    ui.menu_button(t(self.lang, "Скин", "Skin"), |ui| {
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
                    ui.menu_button(t(self.lang, "Справка", "Help"), |ui| {
                        if ui.button(t(self.lang, "Проверить обновления...", "Check for Updates...")).clicked() {
                            self.updater.check_now(false);
                            ui.close();
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(self.lang.code()).clicked() {
                            self.lang = self.lang.toggle();
                        }
                    });
                });
            });

        self.batch.ui(ui, self.skin, self.lang);
        self.updater.ui_modal(&ctx, self.skin, self.lang);
    }
}

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .init();

    let initial_paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("FastStone Photo Resizer RS")
        .with_inner_size([920.0, 620.0])
        .with_min_inner_size([780.0, 520.0])
        .with_drag_and_drop(true);
    if let Some(icon) = faststone_ui::app_icon::load_window_icon(
        faststone_ui::app_icon::FSRESIZER_ICON_PNG,
    ) {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "FastStone Photo Resizer RS",
        native_options,
        Box::new(move |cc| Ok(Box::new(ResizerApp::new(cc, initial_paths)))),
    )
}
