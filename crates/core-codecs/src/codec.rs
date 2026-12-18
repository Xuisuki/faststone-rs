use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, ImageFormat, ImageReader, RgbImage, RgbaImage};
use thiserror::Error;

use crate::metadata::{ExtractedMetadata, MetadataPolicy};
use crate::options::{ChromaSubsampling, EncodeSettings, JpegPreset, OutputFormat};

#[derive(Debug, Error)]
pub enum CodecError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Image decode/encode error: {0}")]
    Image(#[from] image::ImageError),
    #[error("MozJPEG encode error: {0}")]
    MozJpeg(String),
    #[error("WebP encode error: {0}")]
    WebP(String),
    #[error("PNG optimization error: {0}")]
    OxiPng(String),
    #[error("AVIF encode error: {0}")]
    Avif(String),
    #[error("JPEG XL decode error: {0}")]
    Jxl(String),
}

pub type Result<T> = std::result::Result<T, CodecError>;

#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub image: DynamicImage,
    pub metadata: ExtractedMetadata,
    pub source_format: String,
    pub source_bytes: usize,
}

pub const SUPPORTED_INPUT_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "jfif", "png", "webp", "gif", "bmp", "tif", "tiff", "tga", "ico", "ppm", "pgm",
    "pbm", "pnm", "qoi", "jxl",
];

pub fn is_supported_input_extension(ext: &str) -> bool {
    let lower = ext.to_ascii_lowercase();
    SUPPORTED_INPUT_EXTENSIONS.contains(&lower.as_str())
}

pub fn decode_file(path: &Path) -> Result<DecodedImage> {
    let bytes = std::fs::read(path)?;
    let ext = path.extension().and_then(|e| e.to_str());
    decode_bytes(&bytes, ext)
}

pub fn decode_bytes(bytes: &[u8], ext_hint: Option<&str>) -> Result<DecodedImage> {
    let metadata = ExtractedMetadata::from_bytes(bytes);

    let is_jxl = ext_hint
        .map(|e| e.eq_ignore_ascii_case("jxl"))
        .unwrap_or(false)
        || (bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0x0A)
        || (bytes.len() >= 12 && &bytes[0..12] == b"\x00\x00\x00\x0CJXL \x0D\x0A\x87\x0A");

    if is_jxl {
        let img = decode_jxl(bytes)?;
        return Ok(DecodedImage {
            image: img,
            metadata,
            source_format: "JXL".to_string(),
            source_bytes: bytes.len(),
        });
    }

    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(CodecError::Io)?;
    let fmt = reader
        .format()
        .map(|f| format!("{f:?}").to_uppercase())
        .unwrap_or_else(|| {
            ext_hint
                .unwrap_or("UNKNOWN")
                .to_ascii_uppercase()
        });
    let img = reader.decode()?;

    Ok(DecodedImage {
        image: img,
        metadata,
        source_format: fmt,
        source_bytes: bytes.len(),
    })
}

fn decode_jxl(bytes: &[u8]) -> Result<DynamicImage> {
    let jxl = jxl_oxide::JxlImage::builder()
        .read(Cursor::new(bytes))
        .map_err(|e| CodecError::Jxl(e.to_string()))?;
    let render = jxl
        .render_frame(0)
        .map_err(|e| CodecError::Jxl(e.to_string()))?;
    let fb = render.image_all_channels();
    let width = fb.width() as u32;
    let height = fb.height() as u32;
    let channels = fb.channels();
    let buf = fb.buf();

    let to_u8 = |v: f32| -> u8 { (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8 };

    match channels {
        1 => {
            let mut out = Vec::with_capacity((width * height * 3) as usize);
            for &v in buf {
                let b = to_u8(v);
                out.extend_from_slice(&[b, b, b]);
            }
            let img = RgbImage::from_raw(width, height, out)
                .ok_or_else(|| CodecError::Jxl("Invalid grayscale buffer size".into()))?;
            Ok(DynamicImage::ImageRgb8(img))
        }
        3 => {
            let out: Vec<u8> = buf.iter().copied().map(to_u8).collect();
            let img = RgbImage::from_raw(width, height, out)
                .ok_or_else(|| CodecError::Jxl("Invalid RGB buffer size".into()))?;
            Ok(DynamicImage::ImageRgb8(img))
        }
        _ => {
            let mut out = Vec::with_capacity((width * height * 4) as usize);
            for chunk in buf.chunks_exact(channels) {
                let r = to_u8(chunk[0]);
                let g = to_u8(*chunk.get(1).unwrap_or(&chunk[0]));
                let b = to_u8(*chunk.get(2).unwrap_or(&chunk[0]));
                let a = if channels >= 4 { to_u8(chunk[3]) } else { 255 };
                out.extend_from_slice(&[r, g, b, a]);
            }
            let img = RgbaImage::from_raw(width, height, out)
                .ok_or_else(|| CodecError::Jxl("Invalid RGBA buffer size".into()))?;
            Ok(DynamicImage::ImageRgba8(img))
        }
    }
}

pub fn apply_exif_orientation(img: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

pub fn encode_image(
    img: &DynamicImage,
    settings: &EncodeSettings,
    metadata: Option<&ExtractedMetadata>,
) -> Result<Vec<u8>> {
    match settings.format {
        OutputFormat::Jpeg => encode_jpeg(img, settings, metadata),
        OutputFormat::WebP => encode_webp(img, settings, metadata),
        OutputFormat::Png => encode_png(img, settings, metadata),
        OutputFormat::Avif => encode_avif(img, settings),
        OutputFormat::Tiff => encode_standard(img, ImageFormat::Tiff),
        OutputFormat::Bmp => encode_standard(img, ImageFormat::Bmp),
        OutputFormat::Gif => encode_standard(img, ImageFormat::Gif),
    }
}

fn encode_jpeg(
    img: &DynamicImage,
    settings: &EncodeSettings,
    metadata: Option<&ExtractedMetadata>,
) -> Result<Vec<u8>> {
    let opts = &settings.jpeg;
    let preset = match opts.preset {
        JpegPreset::Fastest => mozjpeg_rs::Preset::BaselineFastest,
        JpegPreset::Balanced => mozjpeg_rs::Preset::ProgressiveBalanced,
        JpegPreset::Smallest => mozjpeg_rs::Preset::ProgressiveSmallest,
    };
    let subsampling = match opts.subsampling {
        ChromaSubsampling::S444 => mozjpeg_rs::Subsampling::S444,
        ChromaSubsampling::S422 => mozjpeg_rs::Subsampling::S422,
        ChromaSubsampling::S420 => mozjpeg_rs::Subsampling::S420,
    };

    let mut enc = mozjpeg_rs::Encoder::new(preset)
        .quality(opts.quality.clamp(1, 100))
        .progressive(opts.progressive)
        .subsampling(subsampling)
        .optimize_huffman(opts.optimize_huffman)
        .overshoot_deringing(opts.overshoot_deringing);

    if opts.trellis {
        enc = enc.trellis(mozjpeg_rs::TrellisConfig::default());
    } else {
        enc = enc.trellis(mozjpeg_rs::TrellisConfig::disabled());
    }

    if let Some((x_dpi, y_dpi)) = opts.dpi {
        enc = enc.pixel_density(mozjpeg_rs::PixelDensity::dpi(x_dpi, y_dpi));
    }

    if let Some(meta) = metadata {
        match settings.metadata {
            MetadataPolicy::StripAll => {}
            MetadataPolicy::KeepIccOnly => {
                if let Some(ref icc) = meta.icc_raw {
                    enc = enc.icc_profile(icc.clone());
                }
            }
            MetadataPolicy::KeepAll => {
                if let Some(ref icc) = meta.icc_raw {
                    enc = enc.icc_profile(icc.clone());
                }
                if let Some(ref exif) = meta.exif_raw {
                    enc = enc.exif_data(exif.clone());
                }
            }
        }
    }

    if opts.grayscale {
        let gray = img.to_luma8();
        enc.encode_gray(gray.as_raw(), gray.width(), gray.height())
            .map_err(|e| CodecError::MozJpeg(e.to_string()))
    } else {
        let rgb = img.to_rgb8();
        enc.encode_rgb(rgb.as_raw(), rgb.width(), rgb.height())
            .map_err(|e| CodecError::MozJpeg(e.to_string()))
    }
}

fn encode_webp(
    img: &DynamicImage,
    settings: &EncodeSettings,
    metadata: Option<&ExtractedMetadata>,
) -> Result<Vec<u8>> {
    let opts = &settings.webp;
    let has_alpha = img.color().has_alpha();

    let encoded = if opts.lossless {
        let cfg = zenwebp::LosslessConfig::new()
            .with_quality(opts.quality.clamp(0.0, 100.0))
            .with_method(opts.method.min(6));
        if has_alpha {
            let rgba = img.to_rgba8();
            zenwebp::EncodeRequest::lossless(
                &cfg,
                rgba.as_raw(),
                zenwebp::PixelLayout::Rgba8,
                rgba.width(),
                rgba.height(),
            )
            .encode()
            .map_err(|e| CodecError::WebP(e.to_string()))?
        } else {
            let rgb = img.to_rgb8();
            zenwebp::EncodeRequest::lossless(
                &cfg,
                rgb.as_raw(),
                zenwebp::PixelLayout::Rgb8,
                rgb.width(),
                rgb.height(),
            )
            .encode()
            .map_err(|e| CodecError::WebP(e.to_string()))?
        }
    } else {
        let mut cfg = zenwebp::LossyConfig::new()
            .with_quality(opts.quality.clamp(0.0, 100.0))
            .with_method(opts.method.min(6));
        if let Some(target) = opts.target_size_bytes {
            if target > 0 {
                cfg = cfg.with_target_size(target);
            }
        }
        if has_alpha {
            let rgba = img.to_rgba8();
            zenwebp::EncodeRequest::lossy(
                &cfg,
                rgba.as_raw(),
                zenwebp::PixelLayout::Rgba8,
                rgba.width(),
                rgba.height(),
            )
            .encode()
            .map_err(|e| CodecError::WebP(e.to_string()))?
        } else {
            let rgb = img.to_rgb8();
            zenwebp::EncodeRequest::lossy(
                &cfg,
                rgb.as_raw(),
                zenwebp::PixelLayout::Rgb8,
                rgb.width(),
                rgb.height(),
            )
            .encode()
            .map_err(|e| CodecError::WebP(e.to_string()))?
        }
    };

    if let Some(meta) = metadata {
        Ok(meta.inject_into_webp(encoded, settings.metadata))
    } else {
        Ok(encoded)
    }
}

fn encode_png(
    img: &DynamicImage,
    settings: &EncodeSettings,
    metadata: Option<&ExtractedMetadata>,
) -> Result<Vec<u8>> {
    let mut raw = Vec::new();
    img.write_to(&mut Cursor::new(&mut raw), ImageFormat::Png)?;

    let mut ox_opts = oxipng::Options::from_preset(settings.png.optimization_level.min(6));
    ox_opts.strip = match settings.metadata {
        MetadataPolicy::StripAll => oxipng::StripChunks::All,
        MetadataPolicy::KeepIccOnly => oxipng::StripChunks::Safe,
        MetadataPolicy::KeepAll => oxipng::StripChunks::None,
    };
    if settings.png.zopfli {
        ox_opts.deflater = oxipng::Deflater::Zopfli(oxipng::ZopfliOptions::default());
    }

    let optimized = oxipng::optimize_from_memory(&raw, &ox_opts)
        .map_err(|e| CodecError::OxiPng(e.to_string()))?;

    if let Some(meta) = metadata {
        Ok(meta.inject_into_png(optimized, settings.metadata))
    } else {
        Ok(optimized)
    }
}

fn encode_avif(img: &DynamicImage, settings: &EncodeSettings) -> Result<Vec<u8>> {
    let opts = &settings.avif;
    let enc = ravif::Encoder::new()
        .with_quality(opts.quality.clamp(1.0, 100.0))
        .with_alpha_quality(opts.alpha_quality.clamp(1.0, 100.0))
        .with_speed(opts.speed.clamp(1, 10))
        .with_num_threads(Some(1)); // Parallelism is controlled at the outer pipeline level

    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let pixels: Vec<rgb::RGBA8> = rgba
            .as_raw()
            .chunks_exact(4)
            .map(|c| rgb::RGBA8::new(c[0], c[1], c[2], c[3]))
            .collect();
        let img_ref = ravif::Img::new(
            pixels.as_slice(),
            rgba.width() as usize,
            rgba.height() as usize,
        );
        let res = enc
            .encode_rgba(img_ref)
            .map_err(|e| CodecError::Avif(e.to_string()))?;
        Ok(res.avif_file)
    } else {
        let rgb = img.to_rgb8();
        let pixels: Vec<rgb::RGB8> = rgb
            .as_raw()
            .chunks_exact(3)
            .map(|c| rgb::RGB8::new(c[0], c[1], c[2]))
            .collect();
        let img_ref = ravif::Img::new(
            pixels.as_slice(),
            rgb.width() as usize,
            rgb.height() as usize,
        );
        let res = enc
            .encode_rgb(img_ref)
            .map_err(|e| CodecError::Avif(e.to_string()))?;
        Ok(res.avif_file)
    }
}

fn encode_standard(img: &DynamicImage, fmt: ImageFormat) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), fmt)?;
    Ok(out)
}
