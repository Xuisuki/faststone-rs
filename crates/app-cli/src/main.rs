use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand, ValueEnum};
use faststone_capture::{
    capture_active_window, capture_primary_screen, capture_region, capture_window,
    copy_image_to_clipboard, list_monitors, list_windows, stitch_vertical_frames, StitchOptions,
};
use faststone_codecs::{decode_file, encode_image, EncodeSettings, MetadataPolicy, OutputFormat};
use faststone_pipeline::{
    run_batch_streaming, BatchConfig, BatchControl, BatchMetrics, MemoryBudget, ResampleFilter,
    ResizeMode,
};
use image::{DynamicImage, RgbImage};
use indicatif::{ProgressBar, ProgressStyle};

#[derive(Parser)]
#[command(
    name = "faststone-cli",
    version,
    about = "FastStoneRS — Pure-Rust high-throughput batch image compressor, resizer & capture CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum FormatArg {
    Jpeg,
    Webp,
    Png,
    Avif,
    Tiff,
    Bmp,
    Gif,
}

impl From<FormatArg> for OutputFormat {
    fn from(value: FormatArg) -> Self {
        match value {
            FormatArg::Jpeg => OutputFormat::Jpeg,
            FormatArg::Webp => OutputFormat::WebP,
            FormatArg::Png => OutputFormat::Png,
            FormatArg::Avif => OutputFormat::Avif,
            FormatArg::Tiff => OutputFormat::Tiff,
            FormatArg::Bmp => OutputFormat::Bmp,
            FormatArg::Gif => OutputFormat::Gif,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum FilterArg {
    Lanczos3,
    CatmullRom,
    Mitchell,
    Hamming,
    Bilinear,
    Box,
    Nearest,
}

impl From<FilterArg> for ResampleFilter {
    fn from(value: FilterArg) -> Self {
        match value {
            FilterArg::Lanczos3 => ResampleFilter::Lanczos3,
            FilterArg::CatmullRom => ResampleFilter::CatmullRom,
            FilterArg::Mitchell => ResampleFilter::Mitchell,
            FilterArg::Hamming => ResampleFilter::Hamming,
            FilterArg::Bilinear => ResampleFilter::Bilinear,
            FilterArg::Box => ResampleFilter::Box,
            FilterArg::Nearest => ResampleFilter::Nearest,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Batch compress, resize, watermark, and rename images at massive scale
    Compress {
        /// Input files and/or directories (walked recursively)
        #[arg(required = true)]
        inputs: Vec<PathBuf>,

        /// Output directory
        #[arg(short, long, default_value = "./output")]
        output: PathBuf,

        /// Output format
        #[arg(short, long, value_enum, default_value_t = FormatArg::Jpeg)]
        format: FormatArg,

        /// Compression quality (1..=100 for JPEG/WebP/AVIF)
        #[arg(short, long, default_value_t = 82)]
        quality: u8,

        /// Resize long side to N pixels (preserves aspect ratio)
        #[arg(long)]
        resize_long: Option<u32>,

        /// Resize to fit WxH bounding box (e.g. 1920x1080)
        #[arg(long)]
        resize_box: Option<String>,

        /// Resize by percentage (e.g. 50)
        #[arg(long)]
        resize_pct: Option<f32>,

        /// SIMD resampling filter
        #[arg(long, value_enum, default_value_t = FilterArg::Lanczos3)]
        filter: FilterArg,

        /// Optional text watermark
        #[arg(long)]
        watermark: Option<String>,

        /// Optional rename template (e.g. "{name}_{num:04}")
        #[arg(long)]
        rename: Option<String>,

        /// Strip all metadata (including ICC), keep-icc (default), or keep-all
        #[arg(long, default_value = "keep-icc")]
        metadata: String,

        /// Worker thread count (0 = automatic cores - 1)
        #[arg(short, long, default_value_t = 0)]
        workers: usize,

        /// Hard RAM budget in MB across all concurrent workers
        #[arg(long, default_value_t = 2048)]
        ram_mb: usize,

        /// Crash-safe redb checkpoint file for resuming interrupted batches
        #[arg(long)]
        checkpoint: Option<PathBuf>,

        /// Load full preset from TOML file
        #[arg(long)]
        preset: Option<PathBuf>,

        /// Save resolved configuration to a TOML preset file
        #[arg(long)]
        save_preset: Option<PathBuf>,

        /// Copy original file if re-encoded output is larger (same format)
        #[arg(long)]
        skip_if_larger: bool,

        /// Emit JSON summary report to stdout
        #[arg(long)]
        json: bool,
    },

    /// Capture screenshots from display, window, or region
    Capture {
        #[command(subcommand)]
        mode: CaptureMode,
    },

    /// Stitch vertically overlapping screenshots into one tall scrolling capture
    Stitch {
        /// Ordered input frame paths
        #[arg(required = true)]
        frames: Vec<PathBuf>,
        /// Output file path (.png, .jpg, .webp)
        #[arg(short, long)]
        output: PathBuf,
    },

    /// Run a synthetic multi-threaded throughput & compression benchmark
    Bench {
        /// Number of synthetic images to generate and compress
        #[arg(short, long, default_value_t = 40)]
        count: usize,
        /// Image width
        #[arg(long, default_value_t = 1920)]
        width: u32,
        /// Image height
        #[arg(long, default_value_t = 1080)]
        height: u32,
        /// Output format
        #[arg(short, long, value_enum, default_value_t = FormatArg::Webp)]
        format: FormatArg,
        /// Target quality
        #[arg(short, long, default_value_t = 82)]
        quality: u8,
        /// Worker count (0 = auto)
        #[arg(short, long, default_value_t = 0)]
        workers: usize,
    },
}

#[derive(Subcommand)]
enum CaptureMode {
    ListMonitors,
    ListWindows,
    Fullscreen {
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long)]
        clipboard: bool,
    },
    ActiveWindow {
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long)]
        clipboard: bool,
    },
    Window {
        id: u32,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long)]
        clipboard: bool,
    },
    Region {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long)]
        clipboard: bool,
    },
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Compress {
            inputs,
            output,
            format,
            quality,
            resize_long,
            resize_box,
            resize_pct,
            filter,
            watermark,
            rename,
            metadata,
            workers,
            ram_mb,
            checkpoint,
            preset,
            save_preset,
            skip_if_larger,
            json,
        } => {
            let mut cfg = if let Some(ref preset_path) = preset {
                BatchConfig::load_toml(preset_path)?
            } else {
                BatchConfig::default()
            };

            cfg.output_dir = output;
            cfg.encode.format = format.into();
            cfg.encode.jpeg.quality = quality.clamp(1, 100);
            cfg.encode.webp.quality = quality.clamp(1, 100) as f32;
            cfg.encode.avif.quality = quality.clamp(1, 100) as f32;
            cfg.encode.metadata = match metadata.as_str() {
                "strip-all" => MetadataPolicy::StripAll,
                "keep-all" => MetadataPolicy::KeepAll,
                _ => MetadataPolicy::KeepIccOnly,
            };

            cfg.resize.filter = filter.into();
            if let Some(side) = resize_long {
                cfg.resize.enabled = true;
                cfg.resize.mode = ResizeMode::LongSide(side);
            } else if let Some(ref b) = resize_box {
                let parts: Vec<&str> = b.split(['x', 'X']).collect();
                if parts.len() != 2 {
                    return Err(anyhow!("Invalid --resize-box format, expected WxH"));
                }
                let w: u32 = parts[0].parse()?;
                let h: u32 = parts[1].parse()?;
                cfg.resize.enabled = true;
                cfg.resize.mode = ResizeMode::FitBox {
                    max_width: w,
                    max_height: h,
                };
            } else if let Some(pct) = resize_pct {
                cfg.resize.enabled = true;
                cfg.resize.mode = ResizeMode::Percentage(pct);
            }

            if let Some(wm) = watermark {
                cfg.watermark.enabled = true;
                cfg.watermark.text = wm;
            }
            if let Some(tpl) = rename {
                cfg.rename.enabled = true;
                cfg.rename.template = tpl;
            }

            cfg.max_workers = workers;
            cfg.ram_budget_mb = ram_mb;
            cfg.checkpoint_db = checkpoint;
            cfg.skip_if_larger = skip_if_larger;

            if let Some(ref save_path) = save_preset {
                cfg.save_toml(save_path)?;
            }

            let budget = MemoryBudget::new(cfg.ram_budget_mb * 1024 * 1024);
            let metrics = BatchMetrics::new(budget);
            let control = BatchControl::new();

            let pb = if !json {
                let pb = ProgressBar::new_spinner();
                pb.set_style(
                    ProgressStyle::with_template(
                        "{spinner:.green} [{elapsed_precise}] {pos}/{len} files | {msg}",
                    )
                    .unwrap(),
                );
                Some(pb)
            } else {
                None
            };

            let met_poll = Arc::clone(&metrics);
            let pb_clone = pb.clone();
            let poller = std::thread::spawn(move || {
                while !met_poll.finished.load(std::sync::atomic::Ordering::Relaxed) {
                    if let Some(ref bar) = pb_clone {
                        let s = met_poll.snapshot();
                        bar.set_length(s.discovered);
                        bar.set_position(s.processed);
                        let saved_pct = if s.bytes_in > 0 {
                            (1.0 - (s.bytes_out as f64 / s.bytes_in as f64)) * 100.0
                        } else {
                            0.0
                        };
                        let fps = s.processed as f64 / s.elapsed_secs;
                        bar.set_message(format!(
                            "{fps:.1} img/s | saved {saved_pct:.1}% | RAM {} MB",
                            s.ram_used_bytes / (1024 * 1024)
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(120));
                }
            });

            let snap = run_batch_streaming(inputs, cfg, control, metrics)?;
            let _ = poller.join();
            if let Some(bar) = pb {
                bar.finish_and_clear();
            }

            let saved_bytes = snap.bytes_in.saturating_sub(snap.bytes_out);
            let saved_pct = if snap.bytes_in > 0 {
                (saved_bytes as f64 / snap.bytes_in as f64) * 100.0
            } else {
                0.0
            };

            if json {
                let report = serde_json::json!({
                    "discovered": snap.discovered,
                    "processed": snap.processed,
                    "succeeded": snap.succeeded,
                    "skipped": snap.skipped,
                    "failed": snap.failed,
                    "bytes_in": snap.bytes_in,
                    "bytes_out": snap.bytes_out,
                    "saved_bytes": saved_bytes,
                    "saved_percent": saved_pct,
                    "elapsed_secs": snap.elapsed_secs,
                    "images_per_sec": snap.processed as f64 / snap.elapsed_secs,
                });
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Done in {:.2}s | {} ok, {} skipped, {} failed | {:.2} MB -> {:.2} MB (saved {:.1}%) | {:.1} img/s",
                    snap.elapsed_secs,
                    snap.succeeded,
                    snap.skipped,
                    snap.failed,
                    snap.bytes_in as f64 / (1024.0 * 1024.0),
                    snap.bytes_out as f64 / (1024.0 * 1024.0),
                    saved_pct,
                    snap.processed as f64 / snap.elapsed_secs,
                );
                for err in &snap.recent_errors {
                    eprintln!("  ERROR {}: {}", err.path.display(), err.error);
                }
            }
        }

        Commands::Capture { mode } => match mode {
            CaptureMode::ListMonitors => {
                for m in list_monitors()? {
                    println!(
                        "id={} name={:?} {}x{} @({},{}) scale={} primary={}",
                        m.id, m.name, m.width, m.height, m.x, m.y, m.scale_factor, m.is_primary
                    );
                }
            }
            CaptureMode::ListWindows => {
                for w in list_windows()? {
                    println!(
                        "id={} app={:?} title={:?} {}x{} focused={}",
                        w.id, w.app_name, w.title, w.width, w.height, w.is_focused
                    );
                }
            }
            CaptureMode::Fullscreen { output, clipboard } => {
                let img = capture_primary_screen()?;
                deliver_capture(DynamicImage::ImageRgba8(img), output, clipboard)?;
            }
            CaptureMode::ActiveWindow { output, clipboard } => {
                let img = capture_active_window()?;
                deliver_capture(DynamicImage::ImageRgba8(img), output, clipboard)?;
            }
            CaptureMode::Window {
                id,
                output,
                clipboard,
            } => {
                let img = capture_window(id)?;
                deliver_capture(DynamicImage::ImageRgba8(img), output, clipboard)?;
            }
            CaptureMode::Region {
                x,
                y,
                width,
                height,
                output,
                clipboard,
            } => {
                let img = capture_region(None, x, y, width, height)?;
                deliver_capture(DynamicImage::ImageRgba8(img), output, clipboard)?;
            }
        },

        Commands::Stitch { frames, output } => {
            let mut decoded = Vec::with_capacity(frames.len());
            for path in &frames {
                decoded.push(decode_file(path)?.image.to_rgba8());
            }
            let stitched = stitch_vertical_frames(&decoded, &StitchOptions::default())?;
            save_by_ext(&DynamicImage::ImageRgba8(stitched), &output)?;
            println!("Stitched {} frames -> {}", frames.len(), output.display());
        }

        Commands::Bench {
            count,
            width,
            height,
            format,
            quality,
            workers,
        } => {
            let tmp = std::env::temp_dir().join(format!("fsrs_bench_{}", std::process::id()));
            let in_dir = tmp.join("in");
            let out_dir = tmp.join("out");
            let _ = std::fs::remove_dir_all(&tmp);
            std::fs::create_dir_all(&in_dir)?;

            println!("Generating {count} synthetic {width}x{height} source images...");
            let mut base = RgbImage::new(width, height);
            for (x, y, px) in base.enumerate_pixels_mut() {
                let r = ((x.wrapping_mul(3) ^ y) & 0xFF) as u8;
                let g = ((y.wrapping_mul(5) + x / 2) & 0xFF) as u8;
                let b = (((x + y) / 2) & 0xFF) as u8;
                *px = image::Rgb([r, g, b]);
            }
            let src_png = encode_image(
                &DynamicImage::ImageRgb8(base),
                &EncodeSettings {
                    format: OutputFormat::Png,
                    png: faststone_codecs::PngOptions {
                        optimization_level: 0,
                        zopfli: false,
                    },
                    ..Default::default()
                },
                None,
            )?;
            for i in 0..count {
                std::fs::write(in_dir.join(format!("img_{i:04}.png")), &src_png)?;
            }

            let mut cfg = BatchConfig::default();
            cfg.output_dir = out_dir;
            cfg.encode.format = format.into();
            cfg.encode.jpeg.quality = quality;
            cfg.encode.webp.quality = quality as f32;
            cfg.encode.avif.quality = quality as f32;
            cfg.resize.enabled = true;
            cfg.resize.mode = ResizeMode::LongSide(1280);
            cfg.max_workers = workers;

            let t0 = Instant::now();
            let budget = MemoryBudget::new(cfg.ram_budget_mb * 1024 * 1024);
            let metrics = BatchMetrics::new(budget);
            let snap = run_batch_streaming(vec![in_dir], cfg, BatchControl::new(), metrics)?;
            let dt = t0.elapsed().as_secs_f64();

            let saved_pct = if snap.bytes_in > 0 {
                (1.0 - snap.bytes_out as f64 / snap.bytes_in as f64) * 100.0
            } else {
                0.0
            };
            println!(
                "Benchmark complete: {} images in {:.2}s ({:.1} img/s, {:.1} MB/s in) | {:.2} MB -> {:.2} MB (saved {:.1}%)",
                snap.succeeded,
                dt,
                snap.succeeded as f64 / dt,
                (snap.bytes_in as f64 / (1024.0 * 1024.0)) / dt,
                snap.bytes_in as f64 / (1024.0 * 1024.0),
                snap.bytes_out as f64 / (1024.0 * 1024.0),
                saved_pct
            );
            let _ = std::fs::remove_dir_all(&tmp);
        }
    }

    Ok(())
}

fn deliver_capture(img: DynamicImage, output: Option<PathBuf>, clipboard: bool) -> Result<()> {
    if clipboard {
        copy_image_to_clipboard(&img)?;
        println!("Copied {}x{} capture to clipboard", img.width(), img.height());
    }
    if let Some(path) = output {
        save_by_ext(&img, &path)?;
        println!("Saved {}x{} capture -> {}", img.width(), img.height(), path.display());
    } else if !clipboard {
        let default_path = PathBuf::from(format!(
            "capture_{}.png",
            chrono::Local::now().format("%Y%m%d_%H%M%S")
        ));
        save_by_ext(&img, &default_path)?;
        println!("Saved capture -> {}", default_path.display());
    }
    Ok(())
}

fn save_by_ext(img: &DynamicImage, path: &PathBuf) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    let fmt = match ext.as_str() {
        "jpg" | "jpeg" => OutputFormat::Jpeg,
        "webp" => OutputFormat::WebP,
        "avif" => OutputFormat::Avif,
        "tif" | "tiff" => OutputFormat::Tiff,
        "bmp" => OutputFormat::Bmp,
        "gif" => OutputFormat::Gif,
        _ => OutputFormat::Png,
    };
    let settings = EncodeSettings {
        format: fmt,
        ..Default::default()
    };
    let bytes = encode_image(img, &settings, None)?;
    std::fs::write(path, bytes)?;
    Ok(())
}
