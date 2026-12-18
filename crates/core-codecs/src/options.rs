use serde::{Deserialize, Serialize};

use crate::metadata::MetadataPolicy;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum OutputFormat {
    #[default]
    Jpeg,
    WebP,
    Png,
    Avif,
    Tiff,
    Bmp,
    Gif,
}

impl OutputFormat {
    pub const ALL: &'static [OutputFormat] = &[
        OutputFormat::Jpeg,
        OutputFormat::WebP,
        OutputFormat::Png,
        OutputFormat::Avif,
        OutputFormat::Tiff,
        OutputFormat::Bmp,
        OutputFormat::Gif,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            OutputFormat::Jpeg => "jpg",
            OutputFormat::WebP => "webp",
            OutputFormat::Png => "png",
            OutputFormat::Avif => "avif",
            OutputFormat::Tiff => "tif",
            OutputFormat::Bmp => "bmp",
            OutputFormat::Gif => "gif",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            OutputFormat::Jpeg => "JPEG (MozJPEG Rust)",
            OutputFormat::WebP => "WebP (ZenWebP SIMD)",
            OutputFormat::Png => "PNG (OxiPNG)",
            OutputFormat::Avif => "AVIF (rav1e Rust)",
            OutputFormat::Tiff => "TIFF",
            OutputFormat::Bmp => "BMP",
            OutputFormat::Gif => "GIF",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JpegPreset {
    Fastest,
    #[default]
    Balanced,
    Smallest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChromaSubsampling {
    /// 4:4:4 (no color subsampling — best for text/UI/graphics)
    S444,
    /// 4:2:2 (horizontal subsampling)
    S422,
    /// 4:2:0 (standard photo compression — smallest size)
    #[default]
    S420,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JpegOptions {
    /// 1..=100
    pub quality: u8,
    pub preset: JpegPreset,
    pub subsampling: ChromaSubsampling,
    pub progressive: bool,
    pub optimize_huffman: bool,
    pub trellis: bool,
    pub overshoot_deringing: bool,
    pub grayscale: bool,
    pub dpi: Option<(u16, u16)>,
}

impl Default for JpegOptions {
    fn default() -> Self {
        Self {
            quality: 82,
            preset: JpegPreset::Balanced,
            subsampling: ChromaSubsampling::S420,
            progressive: true,
            optimize_huffman: true,
            trellis: true,
            overshoot_deringing: true,
            grayscale: false,
            dpi: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebPOptions {
    /// 0.0..=100.0
    pub quality: f32,
    pub lossless: bool,
    /// 0 (fastest) ..= 6 (best compression)
    pub method: u8,
    pub sharp_yuv: bool,
    pub target_size_bytes: Option<u32>,
}

impl Default for WebPOptions {
    fn default() -> Self {
        Self {
            quality: 80.0,
            lossless: false,
            method: 4,
            sharp_yuv: true,
            target_size_bytes: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PngOptions {
    /// OxiPNG optimization preset 0..=6
    pub optimization_level: u8,
    pub zopfli: bool,
}

impl Default for PngOptions {
    fn default() -> Self {
        Self {
            optimization_level: 3,
            zopfli: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvifOptions {
    /// 1.0..=100.0
    pub quality: f32,
    /// 1 (slowest/smallest) ..= 10 (fastest)
    pub speed: u8,
    pub alpha_quality: f32,
}

impl Default for AvifOptions {
    fn default() -> Self {
        Self {
            quality: 75.0,
            speed: 6,
            alpha_quality: 75.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncodeSettings {
    pub format: OutputFormat,
    pub metadata: MetadataPolicy,
    pub jpeg: JpegOptions,
    pub webp: WebPOptions,
    pub png: PngOptions,
    pub avif: AvifOptions,
}

impl Default for EncodeSettings {
    fn default() -> Self {
        Self {
            format: OutputFormat::Jpeg,
            metadata: MetadataPolicy::KeepIccOnly,
            jpeg: JpegOptions::default(),
            webp: WebPOptions::default(),
            png: PngOptions::default(),
            avif: AvifOptions::default(),
        }
    }
}
