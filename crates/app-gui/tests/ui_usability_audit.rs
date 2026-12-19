use std::path::PathBuf;
use std::time::Instant;

use egui::{Pos2, Rect};
use faststone_capture::{stitch_vertical_frames, StitchOptions};
use faststone_editor::{Annotation, EditorDocument};
use faststone_ui::app_icon::{
    load_window_icon, FSCAPTURE_ICON_PNG, FSRESIZER_ICON_PNG, FSVIEWER_ICON_PNG,
};
use faststone_ui::batch_ui::{middle_truncate, BatchState};
use faststone_ui::i18n::{t, Lang};
use faststone_ui::theme::{palette, Skin};
use faststone_ui::viewer_ui::EdgePanelsState;
use image::{Rgba, RgbaImage};

#[test]
fn middle_truncate_handles_worst_case_utf8_cyrillic_emoji_and_preserves_suffix() {
    let long_cyrillic = "Свадьба_Александра_и_Екатерины_Москва_2026_Финал_Кадр_0042.jpeg";
    let t1 = middle_truncate(long_cyrillic, 28);
    assert!(t1.chars().count() <= 28);
    assert!(t1.contains('…'));
    assert!(t1.ends_with(".jpeg"), "Must preserve distinguishing suffix: {t1}");

    let emoji_name = "🌅🚀📸_very_long_filename_with_multi_byte_emojis_final_v12.webp";
    let t2 = middle_truncate(emoji_name, 26);
    assert!(t2.chars().count() <= 26);
    assert!(t2.ends_with("v12.webp"), "Suffix lost: {t2}");

    // Short & edge lengths must never panic
    assert_eq!(middle_truncate("a.jpg", 20), "a.jpg");
    assert_eq!(middle_truncate("", 10), "");
    assert_eq!(middle_truncate("abcd", 3), "abcd");
}

#[test]
fn fullscreen_edge_panels_obey_18px_hysteresis_latch() {
    let screen = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1920.0, 1080.0));
    let mut state = EdgePanelsState::default();

    // 1. Pointer in center of photo -> ALL panels stay closed
    state.update(screen, Some(Pos2::new(960.0, 540.0)));
    assert!(!state.any_open());

    // 2. Pointer near left (80px away from edge) -> MUST NOT trigger falsely!
    state.update(screen, Some(Pos2::new(80.0, 540.0)));
    assert!(!state.left, "Left panel triggered too far from screen edge!");

    // 3. Pointer touches outer 18px left edge -> Left panel opens!
    state.update(screen, Some(Pos2::new(8.0, 540.0)));
    assert!(state.left);
    assert!(!state.top && !state.right && !state.bottom);

    // 4. Pointer moves into open left panel (x = 120px) -> Stays latched open!
    state.update(screen, Some(Pos2::new(120.0, 540.0)));
    assert!(state.left, "Left panel closed prematurely while hovering inside it");

    // 5. Pointer moves back onto photo (x = 300px) -> Closes cleanly!
    state.update(screen, Some(Pos2::new(300.0, 540.0)));
    assert!(!state.left);

    // 6. Top filmstrip trigger & latch
    state.update(screen, Some(Pos2::new(500.0, 5.0)));
    assert!(state.top);
    state.update(screen, Some(Pos2::new(500.0, 70.0)));
    assert!(state.top);
    state.update(screen, Some(Pos2::new(500.0, 150.0)));
    assert!(!state.top);

    // 7. Right EXIF trigger & Bottom Nav trigger
    state.update(screen, Some(Pos2::new(1912.0, 500.0)));
    assert!(state.right);
    state.update(screen, Some(Pos2::new(960.0, 1075.0)));
    assert!(state.bottom);
    assert!(!state.right);
}

#[test]
fn all_three_app_logos_decode_with_transparent_corners_and_opaque_body() {
    for (name, bytes) in [
        ("fsresizer", FSRESIZER_ICON_PNG),
        ("fsviewer", FSVIEWER_ICON_PNG),
        ("fscapture", FSCAPTURE_ICON_PNG),
    ] {
        let icon = load_window_icon(bytes)
            .unwrap_or_else(|| panic!("Failed to load embedded window icon for {name}"));
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);

        // Top-left corner (0,0) should be transparent (alpha == 0)
        assert_eq!(icon.rgba[3], 0, "{name} icon corner (0,0) is not transparent!");
        // Center pixel (32,32) should be opaque (alpha == 255)
        let center_alpha = icon.rgba[(32 * 64 + 32) * 4 + 3];
        assert_eq!(center_alpha, 255, "{name} icon center is not opaque!");
    }
}

#[test]
fn skins_have_legible_text_to_surface_contrast_and_i18n_toggles() {
    assert_eq!(Lang::Ru.toggle(), Lang::En);
    assert_eq!(Lang::En.toggle(), Lang::Ru);
    assert_eq!(t(Lang::Ru, "Конвертировать", "Convert"), "Конвертировать");
    assert_eq!(t(Lang::En, "Конвертировать", "Convert"), "Convert");

    for skin in [Skin::ClassicLight, Skin::SilverBlue, Skin::Dark] {
        let p = palette(skin);
        let luma = |c: egui::Color32| {
            0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32
        };
        let diff_panel = (luma(p.text) - luma(p.panel_bg)).abs();
        let diff_surface = (luma(p.text) - luma(p.surface_bg)).abs();
        assert!(
            diff_panel >= 140.0,
            "{skin:?} text/panel contrast too low: {diff_panel}"
        );
        assert!(
            diff_surface >= 140.0,
            "{skin:?} text/surface contrast too low: {diff_surface}"
        );
    }
}

#[test]
fn batch_state_handles_10000_virtual_queue_items_and_preset_roundtrip() {
    let mut state = BatchState::default();
    let t0 = Instant::now();
    for i in 0..10_000 {
        state
            .inputs
            .push(PathBuf::from(format!("/photos/batch_{i:06}.jpg")));
    }
    assert_eq!(state.inputs.len(), 10_000);
    assert!(t0.elapsed().as_millis() < 200);

    let preset_path = std::env::temp_dir().join(format!("fsrs_ui_preset_{}.toml", std::process::id()));
    state.config.encode.jpeg.quality = 77;
    state.config.ram_budget_mb = 1536;
    state.config.save_toml(&preset_path).unwrap();
    let loaded = faststone_pipeline::BatchConfig::load_toml(&preset_path).unwrap();
    assert_eq!(loaded.encode.jpeg.quality, 77);
    assert_eq!(loaded.ram_budget_mb, 1536);
    let _ = std::fs::remove_file(&preset_path);
}

#[test]
fn editor_and_stitcher_handle_degenerate_edge_cases_safely() {
    // Out-of-bounds crop & empty annotations never panic
    let mut doc = EditorDocument::new(RgbaImage::from_pixel(50, 40, Rgba([10, 20, 30, 255])));
    doc.push_annotation(Annotation::Blur {
        min: [10.0, 10.0],
        max: [10.0, 10.0], // zero-area drag
        radius: 5,
    });
    doc.push_annotation(Annotation::Pixelate {
        min: [-50.0, -50.0],
        max: [200.0, 200.0], // exceeds canvas bounds
        block_size: 8,
    });
    let flat = doc.flatten();
    assert_eq!(flat.dimensions(), (50, 40));

    doc.crop(999, 999, 500, 500);
    assert!(doc.base_image.width() >= 1 && doc.base_image.height() >= 1);

    // Stitcher rejects width mismatch gracefully instead of panicking
    let a = RgbaImage::from_pixel(100, 80, Rgba([255, 0, 0, 255]));
    let b = RgbaImage::from_pixel(120, 80, Rgba([0, 255, 0, 255]));
    assert!(stitch_vertical_frames(&[a, b], &StitchOptions::default()).is_err());
    assert!(stitch_vertical_frames(&[], &StitchOptions::default()).is_err());
}

#[test]
fn auto_updater_semver_sha256_and_asset_selection() {
    use faststone_ui::updater::{
        is_newer_version, parse_semver, parse_sha256sums, select_platform_asset, GhAsset,
    };

    assert_eq!(parse_semver("v0.1.1"), Some((0, 1, 1)));
    assert_eq!(parse_semver("1.2.3-beta.1"), Some((1, 2, 3)));
    assert!(is_newer_version("v0.1.2", "0.1.1"));
    assert!(is_newer_version("v1.0.0", "0.9.9"));
    assert!(!is_newer_version("v0.1.1", "0.1.1"));
    assert!(!is_newer_version("v0.1.0", "0.1.1"));

    let sums = parse_sha256sums(
        "240cf2ace58a49395244173764eb2c3bc324fce18c186faf6bea051a2960644b  FastStoneRS-Setup-x64-0.1.1.exe\n\
         3752f38089a4da458c9e323fcab282bf2b5e444ac1a767e3ec79e9bdb40ec6a5 *faststone-rs-macos-arm64.tar.gz\n",
    );
    assert_eq!(
        sums.get("FastStoneRS-Setup-x64-0.1.1.exe").map(String::as_str),
        Some("240cf2ace58a49395244173764eb2c3bc324fce18c186faf6bea051a2960644b")
    );
    assert_eq!(
        sums.get("faststone-rs-macos-arm64.tar.gz").map(String::as_str),
        Some("3752f38089a4da458c9e323fcab282bf2b5e444ac1a767e3ec79e9bdb40ec6a5")
    );

    let assets = vec![
        GhAsset {
            name: "FastStoneRS-Setup-x64-0.1.1.exe".into(),
            browser_download_url: "https://example.invalid/setup.exe".into(),
            size: 16_000_000,
        },
        GhAsset {
            name: "FastStoneRS-Portable-x64.zip".into(),
            browser_download_url: "https://example.invalid/portable.zip".into(),
            size: 40_000_000,
        },
        GhAsset {
            name: "faststone-rs-macos-arm64.tar.gz".into(),
            browser_download_url: "https://example.invalid/arm64.tar.gz".into(),
            size: 95_000_000,
        },
        GhAsset {
            name: "faststone-rs-macos-x64.tar.gz".into(),
            browser_download_url: "https://example.invalid/x64.tar.gz".into(),
            size: 100_000_000,
        },
    ];

    assert_eq!(
        select_platform_asset(&assets, "windows", "x86_64").unwrap().name,
        "FastStoneRS-Setup-x64-0.1.1.exe"
    );
    assert_eq!(
        select_platform_asset(&assets, "macos", "aarch64").unwrap().name,
        "faststone-rs-macos-arm64.tar.gz"
    );
    assert_eq!(
        select_platform_asset(&assets, "macos", "x86_64").unwrap().name,
        "faststone-rs-macos-x64.tar.gz"
    );
}
