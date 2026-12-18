use std::path::PathBuf;

use faststone_codecs::EncodeSettings;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ResampleFilter {
    #[default]
    Lanczos3,
    CatmullRom,
    Mitchell,
    Hamming,
    Bilinear,
    Box,
    Nearest,
}

impl ResampleFilter {
    pub const ALL: &'static [ResampleFilter] = &[
        ResampleFilter::Lanczos3,
        ResampleFilter::CatmullRom,
        ResampleFilter::Mitchell,
        ResampleFilter::Hamming,
        ResampleFilter::Bilinear,
        ResampleFilter::Box,
        ResampleFilter::Nearest,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Lanczos3 => "Lanczos3 (Sharpest)",
            Self::CatmullRom => "Catmull-Rom (Bicubic)",
            Self::Mitchell => "Mitchell (Balanced)",
            Self::Hamming => "Hamming",
            Self::Bilinear => "Bilinear (Fast)",
            Self::Box => "Box (Downscale)",
            Self::Nearest => "Nearest Neighbor",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ResizeMode {
    FitBox { max_width: u32, max_height: u32 },
    Exact { width: u32, height: u32 },
    Percentage(f32),
    LongSide(u32),
    ShortSide(u32),
}

impl Default for ResizeMode {
    fn default() -> Self {
        Self::FitBox {
            max_width: 1920,
            max_height: 1080,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResizeConfig {
    pub enabled: bool,
    pub mode: ResizeMode,
    pub preserve_aspect: bool,
    pub do_not_enlarge: bool,
    pub filter: ResampleFilter,
}

impl Default for ResizeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: ResizeMode::default(),
            preserve_aspect: true,
            do_not_enlarge: true,
            filter: ResampleFilter::Lanczos3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RotationAngle {
    #[default]
    None,
    Cw90,
    Cw180,
    Cw270,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RotateConfig {
    pub auto_exif_rotate: bool,
    pub angle: RotationAngle,
    pub flip_h: bool,
    pub flip_v: bool,
}

impl Default for RotateConfig {
    fn default() -> Self {
        Self {
            auto_exif_rotate: true,
            angle: RotationAngle::None,
            flip_h: false,
            flip_v: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CropConfig {
    pub enabled: bool,
    pub trim_left: u32,
    pub trim_top: u32,
    pub trim_right: u32,
    pub trim_bottom: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    #[default]
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Anchor {
    pub const ALL: &'static [Anchor] = &[
        Anchor::TopLeft,
        Anchor::TopCenter,
        Anchor::TopRight,
        Anchor::MiddleLeft,
        Anchor::Center,
        Anchor::MiddleRight,
        Anchor::BottomLeft,
        Anchor::BottomCenter,
        Anchor::BottomRight,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanvasConfig {
    pub enabled: bool,
    pub width: u32,
    pub height: u32,
    pub anchor: Anchor,
    pub bg_color: [u8; 4],
}

impl Default for CanvasConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            width: 1920,
            height: 1080,
            anchor: Anchor::Center,
            bg_color: [255, 255, 255, 255],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorDepth {
    #[default]
    Original,
    Grayscale8,
    Posterize256,
    Monochrome1,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorAdjustConfig {
    pub enabled: bool,
    pub apply_before_resize: bool,
    pub brightness: i32,
    pub contrast: f32,
    pub gamma: f32,
    pub sharpen_sigma: f32,
    pub invert: bool,
    pub color_depth: ColorDepth,
}

impl Default for ColorAdjustConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            apply_before_resize: false,
            brightness: 0,
            contrast: 0.0,
            gamma: 1.0,
            sharpen_sigma: 0.0,
            invert: false,
            color_depth: ColorDepth::Original,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatermarkConfig {
    pub enabled: bool,
    pub text: String,
    pub scale: u32,
    pub color: [u8; 4],
    pub opacity: f32,
    pub anchor: Anchor,
    pub margin_px: u32,
    pub shadow: bool,
    pub image_path: Option<PathBuf>,
    pub image_scale: f32,
}

impl Default for WatermarkConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            text: "FastStoneRS".to_string(),
            scale: 3,
            color: [255, 255, 255, 220],
            opacity: 0.75,
            anchor: Anchor::BottomRight,
            margin_px: 20,
            shadow: true,
            image_path: None,
            image_scale: 0.2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BorderConfig {
    pub enabled: bool,
    pub thickness: u32,
    pub color: [u8; 4],
}

impl Default for BorderConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            thickness: 4,
            color: [255, 255, 255, 255],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameConfig {
    pub enabled: bool,
    /// Supports `{name}`, `{num}`, `{num:04}`, `{w}`, `{h}`, `{date}`
    pub template: String,
    pub start_number: u64,
    pub search: String,
    pub replace: String,
}

impl Default for RenameConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            template: "{name}_{num:04}".to_string(),
            start_number: 1,
            search: String::new(),
            replace: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchConfig {
    pub encode: EncodeSettings,
    pub resize: ResizeConfig,
    pub rotate: RotateConfig,
    pub crop: CropConfig,
    pub canvas: CanvasConfig,
    pub adjust: ColorAdjustConfig,
    pub watermark: WatermarkConfig,
    pub border: BorderConfig,
    pub rename: RenameConfig,
    pub output_dir: PathBuf,
    pub preserve_folder_structure: bool,
    pub overwrite_existing: bool,
    pub skip_if_larger: bool,
    /// When true (Batch Rename tab), renames/copies files losslessly without pixel re-encoding.
    #[serde(default)]
    pub rename_only: bool,
    /// 0 means automatic (logical cores - 1, minimum 1) so desktop stays responsive.
    pub max_workers: usize,
    /// Maximum uncompressed raster RAM budget in MB across all active workers.
    pub ram_budget_mb: usize,
    /// Optional path to a redb checkpoint file for crash-safe resume across huge batches.
    pub checkpoint_db: Option<PathBuf>,
}

impl Default for BatchConfig {
    fn default() -> Self {
        Self {
            encode: EncodeSettings::default(),
            resize: ResizeConfig::default(),
            rotate: RotateConfig::default(),
            crop: CropConfig::default(),
            canvas: CanvasConfig::default(),
            adjust: ColorAdjustConfig::default(),
            watermark: WatermarkConfig::default(),
            border: BorderConfig::default(),
            rename: RenameConfig::default(),
            output_dir: PathBuf::from("./output"),
            preserve_folder_structure: true,
            overwrite_existing: true,
            skip_if_larger: false,
            rename_only: false,
            max_workers: 0,
            ram_budget_mb: 2048,
            checkpoint_db: None,
        }
    }
}

impl BatchConfig {
    pub fn effective_workers(&self) -> usize {
        if self.max_workers > 0 {
            return self.max_workers;
        }
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        cores.saturating_sub(1).max(1)
    }

    pub fn preset_fingerprint(&self) -> String {
        let serialized = serde_json::to_vec(self).unwrap_or_default();
        blake3::hash(&serialized).to_hex().to_string()
    }

    pub fn save_toml(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let text = toml::to_string_pretty(self)?;
        std::fs::write(path, text)?;
        Ok(())
    }

    pub fn load_toml(path: &std::path::Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        Ok(toml::from_str(&text)?)
    }
}
