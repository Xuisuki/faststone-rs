use fast_image_resize::images::Image;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use faststone_codecs::{apply_exif_orientation, DecodedImage};
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};

use crate::config::{
    Anchor, BatchConfig, BorderConfig, CanvasConfig, ColorAdjustConfig, ColorDepth, CropConfig,
    ResampleFilter, ResizeConfig, ResizeMode, RotateConfig, RotationAngle, WatermarkConfig,
};

/// Apply the full FastStone-compatible transformation stack on an image in RAM.
pub fn apply_pipeline(decoded: &DecodedImage, cfg: &BatchConfig) -> anyhow::Result<DynamicImage> {
    let mut img = decoded.image.clone();

    // 1. Rotate / Flip (including EXIF auto-orientation)
    img = apply_rotate(img, &cfg.rotate, decoded.metadata.orientation);

    // 2. Crop
    if cfg.crop.enabled {
        img = apply_crop(img, &cfg.crop);
    }

    // 3a. Adjustments before resize (optional, matches FastStone Advanced Options toggle)
    if cfg.adjust.enabled && cfg.adjust.apply_before_resize {
        img = apply_adjustments(img, &cfg.adjust);
    }

    // 4. SIMD Resize via fast_image_resize
    if cfg.resize.enabled {
        img = apply_resize_simd(&img, &cfg.resize)?;
    }

    // 3b. Adjustments after resize (default)
    if cfg.adjust.enabled && !cfg.adjust.apply_before_resize {
        img = apply_adjustments(img, &cfg.adjust);
    }

    // 5. Canvas expansion
    if cfg.canvas.enabled {
        img = apply_canvas(img, &cfg.canvas);
    }

    // 6. Watermark (text and/or image overlay)
    if cfg.watermark.enabled {
        img = apply_watermark(img, &cfg.watermark);
    }

    // 7. Border
    if cfg.border.enabled && cfg.border.thickness > 0 {
        img = apply_border(img, &cfg.border);
    }

    Ok(img)
}

fn apply_rotate(mut img: DynamicImage, cfg: &RotateConfig, exif_orientation: u32) -> DynamicImage {
    if cfg.auto_exif_rotate && exif_orientation > 1 {
        img = apply_exif_orientation(img, exif_orientation);
    }
    img = match cfg.angle {
        RotationAngle::None => img,
        RotationAngle::Cw90 => img.rotate90(),
        RotationAngle::Cw180 => img.rotate180(),
        RotationAngle::Cw270 => img.rotate270(),
    };
    if cfg.flip_h {
        img = img.fliph();
    }
    if cfg.flip_v {
        img = img.flipv();
    }
    img
}

fn apply_crop(img: DynamicImage, cfg: &CropConfig) -> DynamicImage {
    let (w, h) = img.dimensions();
    let x = cfg.trim_left.min(w.saturating_sub(1));
    let y = cfg.trim_top.min(h.saturating_sub(1));
    let new_w = w.saturating_sub(cfg.trim_left).saturating_sub(cfg.trim_right).max(1);
    let new_h = h.saturating_sub(cfg.trim_top).saturating_sub(cfg.trim_bottom).max(1);
    img.crop_imm(x, y, new_w.min(w - x), new_h.min(h - y))
}

pub fn compute_target_dimensions(src_w: u32, src_h: u32, cfg: &ResizeConfig) -> (u32, u32) {
    if src_w == 0 || src_h == 0 {
        return (1, 1);
    }
    let aspect = src_w as f64 / src_h as f64;
    let (mut dst_w, mut dst_h) = match cfg.mode {
        ResizeMode::Exact { width, height } => {
            if cfg.preserve_aspect {
                fit_box(src_w, src_h, width.max(1), height.max(1))
            } else {
                (width.max(1), height.max(1))
            }
        }
        ResizeMode::FitBox {
            max_width,
            max_height,
        } => fit_box(src_w, src_h, max_width.max(1), max_height.max(1)),
        ResizeMode::Percentage(pct) => {
            let factor = (pct as f64 / 100.0).clamp(0.01, 10.0);
            (
                ((src_w as f64 * factor).round() as u32).max(1),
                ((src_h as f64 * factor).round() as u32).max(1),
            )
        }
        ResizeMode::LongSide(side) => {
            let side = side.max(1);
            if src_w >= src_h {
                (side, ((side as f64 / aspect).round() as u32).max(1))
            } else {
                (((side as f64 * aspect).round() as u32).max(1), side)
            }
        }
        ResizeMode::ShortSide(side) => {
            let side = side.max(1);
            if src_w <= src_h {
                (side, ((side as f64 / aspect).round() as u32).max(1))
            } else {
                (((side as f64 * aspect).round() as u32).max(1), side)
            }
        }
    };

    if cfg.do_not_enlarge && (dst_w > src_w || dst_h > src_h) {
        dst_w = src_w;
        dst_h = src_h;
    }

    (dst_w.max(1), dst_h.max(1))
}

fn fit_box(src_w: u32, src_h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let rw = max_w as f64 / src_w as f64;
    let rh = max_h as f64 / src_h as f64;
    let scale = rw.min(rh);
    (
        ((src_w as f64 * scale).round() as u32).max(1),
        ((src_h as f64 * scale).round() as u32).max(1),
    )
}

pub fn apply_resize_simd(img: &DynamicImage, cfg: &ResizeConfig) -> anyhow::Result<DynamicImage> {
    let (src_w, src_h) = img.dimensions();
    let (dst_w, dst_h) = compute_target_dimensions(src_w, src_h, cfg);
    if dst_w == src_w && dst_h == src_h {
        return Ok(img.clone());
    }

    let alg = match cfg.filter {
        ResampleFilter::Lanczos3 => ResizeAlg::Convolution(FilterType::Lanczos3),
        ResampleFilter::CatmullRom => ResizeAlg::Convolution(FilterType::CatmullRom),
        ResampleFilter::Mitchell => ResizeAlg::Convolution(FilterType::Mitchell),
        ResampleFilter::Hamming => ResizeAlg::Convolution(FilterType::Hamming),
        ResampleFilter::Bilinear => ResizeAlg::Convolution(FilterType::Bilinear),
        ResampleFilter::Box => ResizeAlg::Convolution(FilterType::Box),
        ResampleFilter::Nearest => ResizeAlg::Nearest,
    };

    let options = ResizeOptions::new().resize_alg(alg);
    let mut resizer = Resizer::new();

    if img.color().has_alpha() {
        let src_rgba = img.to_rgba8();
        let src_view = Image::from_vec_u8(src_w, src_h, src_rgba.into_raw(), PixelType::U8x4)?;
        let mut dst_view = Image::new(dst_w, dst_h, PixelType::U8x4);
        resizer.resize(&src_view, &mut dst_view, Some(&options))?;
        let out = RgbaImage::from_raw(dst_w, dst_h, dst_view.into_vec())
            .ok_or_else(|| anyhow::anyhow!("Failed to rebuild RGBA image after SIMD resize"))?;
        Ok(DynamicImage::ImageRgba8(out))
    } else {
        let src_rgb = img.to_rgb8();
        let src_view = Image::from_vec_u8(src_w, src_h, src_rgb.into_raw(), PixelType::U8x3)?;
        let mut dst_view = Image::new(dst_w, dst_h, PixelType::U8x3);
        resizer.resize(&src_view, &mut dst_view, Some(&options))?;
        let out = image::RgbImage::from_raw(dst_w, dst_h, dst_view.into_vec())
            .ok_or_else(|| anyhow::anyhow!("Failed to rebuild RGB image after SIMD resize"))?;
        Ok(DynamicImage::ImageRgb8(out))
    }
}

fn apply_adjustments(mut img: DynamicImage, cfg: &ColorAdjustConfig) -> DynamicImage {
    if cfg.brightness != 0 {
        img = img.brighten(cfg.brightness);
    }
    if cfg.contrast.abs() > 0.01 {
        img = img.adjust_contrast(cfg.contrast);
    }
    if (cfg.gamma - 1.0).abs() > 0.01 {
        let inv_gamma = 1.0 / cfg.gamma.clamp(0.1, 5.0);
        let mut lut = [0u8; 256];
        for (i, slot) in lut.iter_mut().enumerate() {
            let norm = i as f32 / 255.0;
            *slot = (norm.powf(inv_gamma) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        let mut rgba = img.to_rgba8();
        for px in rgba.pixels_mut() {
            px[0] = lut[px[0] as usize];
            px[1] = lut[px[1] as usize];
            px[2] = lut[px[2] as usize];
        }
        img = DynamicImage::ImageRgba8(rgba);
    }
    if cfg.sharpen_sigma > 0.05 {
        img = img.unsharpen(cfg.sharpen_sigma.clamp(0.1, 5.0), 1);
    }
    if cfg.invert {
        img.invert();
    }

    match cfg.color_depth {
        ColorDepth::Original => img,
        ColorDepth::Grayscale8 => DynamicImage::ImageLuma8(img.to_luma8()),
        ColorDepth::Posterize256 => {
            // Fast 3-3-2 uniform quantization (256 colors)
            let mut rgba = img.to_rgba8();
            for px in rgba.pixels_mut() {
                px[0] = (px[0] & 0xE0) | (px[0] >> 3 & 0x1F);
                px[1] = (px[1] & 0xE0) | (px[1] >> 3 & 0x1F);
                px[2] = (px[2] & 0xC0) | (px[2] >> 2 & 0x3F);
            }
            DynamicImage::ImageRgba8(rgba)
        }
        ColorDepth::Monochrome1 => {
            let mut gray = img.to_luma8();
            for px in gray.pixels_mut() {
                px[0] = if px[0] >= 128 { 255 } else { 0 };
            }
            DynamicImage::ImageLuma8(gray)
        }
    }
}

fn anchor_offset(
    outer_w: u32,
    outer_h: u32,
    inner_w: u32,
    inner_h: u32,
    anchor: Anchor,
    margin: u32,
) -> (i64, i64) {
    let w_diff = outer_w as i64 - inner_w as i64;
    let h_diff = outer_h as i64 - inner_h as i64;
    let m = margin as i64;

    let x = match anchor {
        Anchor::TopLeft | Anchor::MiddleLeft | Anchor::BottomLeft => m,
        Anchor::TopCenter | Anchor::Center | Anchor::BottomCenter => w_diff / 2,
        Anchor::TopRight | Anchor::MiddleRight | Anchor::BottomRight => (w_diff - m).max(0),
    };
    let y = match anchor {
        Anchor::TopLeft | Anchor::TopCenter | Anchor::TopRight => m,
        Anchor::MiddleLeft | Anchor::Center | Anchor::MiddleRight => h_diff / 2,
        Anchor::BottomLeft | Anchor::BottomCenter | Anchor::BottomRight => (h_diff - m).max(0),
    };
    (x, y)
}

fn apply_canvas(img: DynamicImage, cfg: &CanvasConfig) -> DynamicImage {
    let w = cfg.width.max(1);
    let h = cfg.height.max(1);
    let mut canvas = RgbaImage::from_pixel(w, h, Rgba(cfg.bg_color));
    let src = img.to_rgba8();
    let (ox, oy) = anchor_offset(w, h, src.width(), src.height(), cfg.anchor, 0);
    image::imageops::overlay(&mut canvas, &src, ox, oy);
    DynamicImage::ImageRgba8(canvas)
}

fn apply_border(img: DynamicImage, cfg: &BorderConfig) -> DynamicImage {
    let src = img.to_rgba8();
    let t = cfg.thickness;
    let new_w = src.width() + t * 2;
    let new_h = src.height() + t * 2;
    let mut out = RgbaImage::from_pixel(new_w, new_h, Rgba(cfg.color));
    image::imageops::overlay(&mut out, &src, t as i64, t as i64);
    DynamicImage::ImageRgba8(out)
}

fn apply_watermark(img: DynamicImage, cfg: &WatermarkConfig) -> DynamicImage {
    let mut canvas = img.to_rgba8();
    let (w, h) = canvas.dimensions();

    // Optional image watermark
    if let Some(ref wm_path) = cfg.image_path {
        if let Ok(decoded_wm) = faststone_codecs::decode_file(wm_path) {
            let target_w = ((w as f32 * cfg.image_scale.clamp(0.05, 1.0)).round() as u32).max(16);
            let r_cfg = ResizeConfig {
                enabled: true,
                mode: ResizeMode::LongSide(target_w),
                preserve_aspect: true,
                do_not_enlarge: false,
                filter: ResampleFilter::Lanczos3,
            };
            if let Ok(resized) = apply_resize_simd(&decoded_wm.image, &r_cfg) {
                let wm_rgba = resized.to_rgba8();
                let (ox, oy) = anchor_offset(
                    w,
                    h,
                    wm_rgba.width(),
                    wm_rgba.height(),
                    cfg.anchor,
                    cfg.margin_px,
                );
                alpha_blend_overlay(&mut canvas, &wm_rgba, ox, oy, cfg.opacity.clamp(0.0, 1.0));
            }
        }
    }

    // Built-in crisp bitmap text watermark (zero external font dependencies across Windows/macOS)
    if !cfg.text.trim().is_empty() {
        let scale = cfg.scale.clamp(1, 24);
        let glyph_w = 6 * scale;
        let glyph_h = 8 * scale;
        let text_w = (cfg.text.chars().count() as u32) * glyph_w;
        let (ox, oy) = anchor_offset(w, h, text_w, glyph_h, cfg.anchor, cfg.margin_px);

        if cfg.shadow {
            draw_bitmap_text(
                &mut canvas,
                ox + (scale as i64).max(1),
                oy + (scale as i64).max(1),
                &cfg.text,
                scale,
                [0, 0, 0, ((cfg.color[3] as f32) * cfg.opacity * 0.75) as u8],
            );
        }
        let mut fg = cfg.color;
        fg[3] = ((fg[3] as f32) * cfg.opacity.clamp(0.0, 1.0)) as u8;
        draw_bitmap_text(&mut canvas, ox, oy, &cfg.text, scale, fg);
    }

    DynamicImage::ImageRgba8(canvas)
}

fn alpha_blend_overlay(dst: &mut RgbaImage, src: &RgbaImage, ox: i64, oy: i64, opacity: f32) {
    let (dw, dh) = dst.dimensions();
    for (sx, sy, spx) in src.enumerate_pixels() {
        let dx = ox + sx as i64;
        let dy = oy + sy as i64;
        if dx < 0 || dy < 0 || dx >= dw as i64 || dy >= dh as i64 {
            continue;
        }
        let sa = (spx[3] as f32 / 255.0) * opacity;
        if sa <= 0.001 {
            continue;
        }
        let dpx = dst.get_pixel_mut(dx as u32, dy as u32);
        let inv = 1.0 - sa;
        dpx[0] = (spx[0] as f32 * sa + dpx[0] as f32 * inv).round() as u8;
        dpx[1] = (spx[1] as f32 * sa + dpx[1] as f32 * inv).round() as u8;
        dpx[2] = (spx[2] as f32 * sa + dpx[2] as f32 * inv).round() as u8;
    }
}

/// Minimal embedded 5x7 ASCII font renderer so text watermarks work identically on Windows & macOS
/// without depending on OS font file paths.
pub fn draw_bitmap_text(
    img: &mut RgbaImage,
    x: i64,
    y: i64,
    text: &str,
    scale: u32,
    color: [u8; 4],
) {
    let sa = color[3] as f32 / 255.0;
    if sa <= 0.001 {
        return;
    }
    let inv = 1.0 - sa;
    let (w, h) = img.dimensions();

    for (idx, ch) in text.chars().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx = x + (idx as i64) * 6 * (scale as i64);
        for (row, &bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = gx + (col as i64) * (scale as i64) + sx as i64;
                            let py = y + (row as i64) * (scale as i64) + sy as i64;
                            if px >= 0 && py >= 0 && px < w as i64 && py < h as i64 {
                                let dst = img.get_pixel_mut(px as u32, py as u32);
                                dst[0] = (color[0] as f32 * sa + dst[0] as f32 * inv) as u8;
                                dst[1] = (color[1] as f32 * sa + dst[1] as f32 * inv) as u8;
                                dst[2] = (color[2] as f32 * sa + dst[2] as f32 * inv) as u8;
                            }
                        }
                    }
                }
            }
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        '©' => [0x0E, 0x11, 0x17, 0x14, 0x17, 0x11, 0x0E],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        ' ' => [0x00; 7],
        _ => [0x1F, 0x11, 0x15, 0x15, 0x15, 0x11, 0x1F],
    }
}
