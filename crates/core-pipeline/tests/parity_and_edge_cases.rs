use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use faststone_codecs::{
    apply_exif_orientation, decode_bytes, encode_image, EncodeSettings, MetadataPolicy,
    OutputFormat,
};
use faststone_pipeline::{
    apply_resize_simd, compute_target_dimensions, format_output_filename, run_batch_streaming,
    BatchConfig, BatchControl, BatchMetrics, MemoryBudget, RenameConfig, ResampleFilter,
    ResizeConfig, ResizeMode,
};
use image::{DynamicImage, GenericImageView, Rgb, RgbImage};

fn temp_case_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fsrs_parity_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_gradient_rgb(w: u32, h: u32) -> DynamicImage {
    let mut img = RgbImage::new(w, h);
    for (x, y, px) in img.enumerate_pixels_mut() {
        *px = Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8]);
    }
    DynamicImage::ImageRgb8(img)
}

#[test]
fn lossless_batch_rename_preserves_exact_bytes_and_extensions() {
    let root = temp_case_dir("lossless_rename");
    let in_dir = root.join("in");
    let out_dir = root.join("out");
    std::fs::create_dir_all(&in_dir).unwrap();

    let jpg_path = in_dir.join("IMG_Original_01.jpg");
    let img = make_gradient_rgb(320, 240);
    let orig_bytes = encode_image(&img, &EncodeSettings::default(), None).unwrap();
    std::fs::write(&jpg_path, &orig_bytes).unwrap();

    let mut cfg = BatchConfig::default();
    cfg.output_dir = out_dir.clone();
    cfg.rename_only = true;
    cfg.rename = RenameConfig {
        enabled: true,
        template: "Holiday_{num:04}_{w}x{h}".into(),
        start_number: 10,
        search: "Holiday".into(),
        replace: "Отпуск".into(),
    };
    // Even if output format is set to WebP, rename_only MUST preserve original .jpg bytes losslessly!
    cfg.encode.format = OutputFormat::WebP;

    let metrics = BatchMetrics::new(MemoryBudget::new(128 * 1024 * 1024));
    let snap = run_batch_streaming(vec![in_dir], cfg, BatchControl::new(), metrics).unwrap();
    assert_eq!(snap.succeeded, 1);
    assert_eq!(snap.failed, 0);

    let renamed_path = out_dir.join("Отпуск_0010_320x240.jpg");
    assert!(renamed_path.exists(), "Expected {}", renamed_path.display());
    assert_eq!(std::fs::read(&renamed_path).unwrap(), orig_bytes);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn unicode_cyrillic_emoji_nested_paths_and_corrupt_files_resilience() {
    let root = temp_case_dir("unicode_and_corrupt");
    let sub = root.join("in").join("Фотографии 2026 (Москва) 🌅");
    let out_dir = root.join("out");
    std::fs::create_dir_all(&sub).unwrap();

    // Valid image with long Cyrillic + Emoji + spaces filename
    let valid_name = "Свадьба_Иван_и_Мария_Кадр_№42_Финал_Высокое_Качество_📷.png";
    make_gradient_rgb(400, 300)
        .save(sub.join(valid_name))
        .unwrap();

    // Corrupt 0-byte JPEG and garbage PNG in the same folder
    std::fs::write(sub.join("broken_empty.jpg"), b"").unwrap();
    std::fs::write(sub.join("corrupt_garbage.png"), b"NOT_A_REAL_PNG_HEADER_12345").unwrap();

    let mut cfg = BatchConfig::default();
    cfg.output_dir = out_dir.clone();
    cfg.preserve_folder_structure = true;
    cfg.encode.format = OutputFormat::Jpeg;
    cfg.encode.jpeg.quality = 80;

    let metrics = BatchMetrics::new(MemoryBudget::new(256 * 1024 * 1024));
    let snap =
        run_batch_streaming(vec![root.join("in")], cfg, BatchControl::new(), metrics).unwrap();

    assert_eq!(snap.discovered, 3);
    assert_eq!(snap.succeeded, 1);
    assert_eq!(snap.failed, 2);
    assert_eq!(snap.recent_errors.len(), 2);

    let expected_out = out_dir
        .join("Фотографии 2026 (Москва) 🌅")
        .join("Свадьба_Иван_и_Мария_Кадр_№42_Финал_Высокое_Качество_📷.jpg");
    assert!(expected_out.exists(), "Nested Unicode output missing");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn extreme_dimensions_and_do_not_enlarge_never_panic() {
    let tiny = make_gradient_rgb(1, 1);
    let wide = make_gradient_rgb(1600, 8);
    let tall = make_gradient_rgb(8, 1600);

    let cfg_no_enlarge = ResizeConfig {
        enabled: true,
        mode: ResizeMode::FitBox {
            max_width: 1920,
            max_height: 1080,
        },
        preserve_aspect: true,
        do_not_enlarge: true,
        filter: ResampleFilter::Lanczos3,
    };

    assert_eq!(compute_target_dimensions(1, 1, &cfg_no_enlarge), (1, 1));
    let r_tiny = apply_resize_simd(&tiny, &cfg_no_enlarge).unwrap();
    assert_eq!(r_tiny.dimensions(), (1, 1));

    let cfg_down = ResizeConfig {
        enabled: true,
        mode: ResizeMode::LongSide(200),
        preserve_aspect: true,
        do_not_enlarge: true,
        filter: ResampleFilter::Lanczos3,
    };
    let r_wide = apply_resize_simd(&wide, &cfg_down).unwrap();
    assert_eq!(r_wide.width(), 200);
    assert!(r_wide.height() >= 1);

    let r_tall = apply_resize_simd(&tall, &cfg_down).unwrap();
    assert_eq!(r_tall.height(), 200);
    assert!(r_tall.width() >= 1);
}

#[test]
fn overwrite_false_and_skip_if_larger_semantics() {
    let root = temp_case_dir("overwrite_skip");
    let in_dir = root.join("in");
    let out_dir = root.join("out");
    std::fs::create_dir_all(&in_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();

    // Create a heavily compressed Q=20 JPEG so re-encoding at Q=98 would be larger
    let mut low_q = EncodeSettings::default();
    low_q.format = OutputFormat::Jpeg;
    low_q.jpeg.quality = 20;
    let small_jpg = encode_image(&make_gradient_rgb(320, 240), &low_q, None).unwrap();
    std::fs::write(in_dir.join("already_tiny.jpg"), &small_jpg).unwrap();

    let mut cfg = BatchConfig::default();
    cfg.output_dir = out_dir.clone();
    cfg.encode.format = OutputFormat::Jpeg;
    cfg.encode.jpeg.quality = 98;
    cfg.skip_if_larger = true;

    let metrics = BatchMetrics::new(MemoryBudget::new(128 * 1024 * 1024));
    let snap = run_batch_streaming(vec![in_dir.clone()], cfg.clone(), BatchControl::new(), metrics)
        .unwrap();
    assert_eq!(snap.succeeded, 1);
    assert_eq!(
        std::fs::read(out_dir.join("already_tiny.jpg")).unwrap(),
        small_jpg,
        "skip_if_larger must preserve the smaller original bytes"
    );

    // Run again with overwrite_existing = false -> must skip!
    cfg.overwrite_existing = false;
    let metrics2 = BatchMetrics::new(MemoryBudget::new(128 * 1024 * 1024));
    let snap2 = run_batch_streaming(vec![in_dir], cfg, BatchControl::new(), metrics2).unwrap();
    assert_eq!(snap2.skipped, 1);
    assert_eq!(snap2.succeeded, 0);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn memory_budget_enforces_hard_ceiling_under_concurrency() {
    let max = 128 * 1024 * 1024;
    let budget = MemoryBudget::new(max);
    let peak = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::new();

    for _ in 0..16 {
        let b = Arc::clone(&budget);
        let pk = Arc::clone(&peak);
        handles.push(std::thread::spawn(move || {
            for _ in 0..10 {
                let _permit = b.acquire(32 * 1024 * 1024);
                let cur = b.current_bytes();
                pk.fetch_max(cur, Ordering::SeqCst);
                assert!(cur <= max, "RAM budget exceeded: {cur} > {max}");
                std::thread::sleep(Duration::from_millis(2));
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(budget.current_bytes(), 0);
    assert!(peak.load(Ordering::SeqCst) <= max);
}

#[test]
fn exif_orientations_and_metadata_policies() {
    let img = make_gradient_rgb(120, 80);
    for orientation in 1..=8 {
        let rotated = apply_exif_orientation(img.clone(), orientation);
        if (5..=8).contains(&orientation) {
            assert_eq!(rotated.dimensions(), (80, 120));
        } else {
            assert_eq!(rotated.dimensions(), (120, 80));
        }
    }

    for policy in [
        MetadataPolicy::StripAll,
        MetadataPolicy::KeepIccOnly,
        MetadataPolicy::KeepAll,
    ] {
        let mut s = EncodeSettings::default();
        s.metadata = policy;
        let bytes = encode_image(&img, &s, None).unwrap();
        let dec = decode_bytes(&bytes, Some("jpg")).unwrap();
        assert_eq!(dec.image.dimensions(), (120, 80));
    }
}

#[test]
fn batch_cancel_terminates_cleanly_without_deadlock() {
    let root = temp_case_dir("cancel");
    let in_dir = root.join("in");
    std::fs::create_dir_all(&in_dir).unwrap();
    for i in 0..10 {
        make_gradient_rgb(100, 100)
            .save(in_dir.join(format!("p_{i}.png")))
            .unwrap();
    }

    let ctrl = BatchControl::new();
    ctrl.cancel();
    let mut cfg = BatchConfig::default();
    cfg.output_dir = root.join("out");

    let t0 = Instant::now();
    let metrics = BatchMetrics::new(MemoryBudget::new(128 * 1024 * 1024));
    let snap = run_batch_streaming(vec![in_dir], cfg, ctrl, metrics).unwrap();
    assert!(snap.finished);
    assert!(t0.elapsed() < Duration::from_secs(2));
    assert_eq!(snap.succeeded, 0);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rename_template_tokens_and_search_replace() {
    let r = RenameConfig {
        enabled: true,
        template: "{name}_{num:05}_{w}x{h}".into(),
        start_number: 7,
        search: "IMG".into(),
        replace: "SHOT".into(),
    };
    let out = format_output_filename(std::path::Path::new("IMG_001.png"), &r, 3, 1920, 1080, "webp");
    assert_eq!(out, "SHOT_001_00010_1920x1080.webp");
}
