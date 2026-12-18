pub mod checkpoint;
pub mod config;
pub mod engine;
pub mod memory;
pub mod transforms;

pub use checkpoint::CheckpointStore;
pub use config::{
    Anchor, BatchConfig, BorderConfig, CanvasConfig, ColorAdjustConfig, ColorDepth, CropConfig,
    RenameConfig, ResampleFilter, ResizeConfig, ResizeMode, RotateConfig, RotationAngle,
    WatermarkConfig,
};
pub use engine::{
    collect_input_files, format_output_filename, run_batch_streaming, BatchControl, BatchMetrics,
    BatchSnapshot, BatchTaskItem, FileErrorEntry,
};
pub use memory::{MemoryBudget, MemoryPermit};
pub use transforms::{apply_pipeline, apply_resize_simd, compute_target_dimensions, draw_bitmap_text};

#[cfg(test)]
mod tests {
    use super::*;
    use faststone_codecs::{OutputFormat};
    use image::{DynamicImage, RgbImage};

    #[test]
    fn streaming_batch_with_resize_watermark_and_resume() {
        let tmp = std::env::temp_dir().join(format!(
            "faststone_rs_pipeline_test_{}",
            std::process::id()
        ));
        let in_dir = tmp.join("in");
        let out_dir = tmp.join("out");
        let ckpt = tmp.join("resume.redb");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&in_dir).unwrap();

        // Create 8 synthetic PNG files
        for i in 0..8 {
            let mut img = RgbImage::new(640, 480);
            for (x, y, px) in img.enumerate_pixels_mut() {
                *px = image::Rgb([((x + i * 17) % 256) as u8, (y % 256) as u8, 120]);
            }
            DynamicImage::ImageRgb8(img)
                .save(in_dir.join(format!("photo_{i}.png")))
                .unwrap();
        }

        let mut cfg = BatchConfig::default();
        cfg.output_dir = out_dir.clone();
        cfg.encode.format = OutputFormat::WebP;
        cfg.encode.webp.quality = 78.0;
        cfg.resize.enabled = true;
        cfg.resize.mode = ResizeMode::LongSide(320);
        cfg.watermark.enabled = true;
        cfg.watermark.text = "TEST".to_string();
        cfg.checkpoint_db = Some(ckpt.clone());
        cfg.ram_budget_mb = 256;

        // First run processes all 8
        let budget = MemoryBudget::new(cfg.ram_budget_mb * 1024 * 1024);
        let metrics = BatchMetrics::new(budget);
        let ctrl = BatchControl::new();
        let snap1 = run_batch_streaming(vec![in_dir.clone()], cfg.clone(), ctrl, metrics).unwrap();
        assert_eq!(snap1.discovered, 8);
        assert_eq!(snap1.succeeded, 8);
        assert_eq!(snap1.failed, 0);
        assert!(snap1.bytes_out < snap1.bytes_in);

        // Second run with same checkpoint skips all 8
        let budget2 = MemoryBudget::new(cfg.ram_budget_mb * 1024 * 1024);
        let metrics2 = BatchMetrics::new(budget2);
        let ctrl2 = BatchControl::new();
        let snap2 = run_batch_streaming(vec![in_dir], cfg, ctrl2, metrics2).unwrap();
        assert_eq!(snap2.skipped, 8);
        assert_eq!(snap2.succeeded, 0);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
