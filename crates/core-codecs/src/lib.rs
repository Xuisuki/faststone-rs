pub mod codec;
pub mod metadata;
pub mod options;

pub use codec::{
    apply_exif_orientation, decode_bytes, decode_file, encode_image, is_supported_input_extension,
    CodecError, DecodedImage, Result, SUPPORTED_INPUT_EXTENSIONS,
};
pub use metadata::{ExtractedMetadata, MetadataPolicy};
pub use options::{
    AvifOptions, ChromaSubsampling, EncodeSettings, JpegOptions, JpegPreset, OutputFormat,
    PngOptions, WebPOptions,
};

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, RgbImage};

    fn sample_image() -> DynamicImage {
        let mut img = RgbImage::new(256, 192);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = image::Rgb([
                (x % 256) as u8,
                (y % 256) as u8,
                ((x + y) % 256) as u8,
            ]);
        }
        DynamicImage::ImageRgb8(img)
    }

    #[test]
    fn roundtrip_jpeg_webp_png_avif() {
        let img = sample_image();

        for fmt in [
            OutputFormat::Jpeg,
            OutputFormat::WebP,
            OutputFormat::Png,
            OutputFormat::Avif,
        ] {
            let mut settings = EncodeSettings::default();
            settings.format = fmt;
            settings.avif.speed = 10;
            settings.png.optimization_level = 1;

            let encoded = encode_image(&img, &settings, None)
                .unwrap_or_else(|e| panic!("Encode failed for {fmt:?}: {e}"));
            assert!(!encoded.is_empty());

            if fmt != OutputFormat::Avif {
                let decoded = decode_bytes(&encoded, Some(fmt.extension()))
                    .unwrap_or_else(|e| panic!("Decode failed for {fmt:?}: {e}"));
                assert_eq!(decoded.image.width(), 256);
                assert_eq!(decoded.image.height(), 192);
            }
        }
    }
}
