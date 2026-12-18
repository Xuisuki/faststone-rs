use std::io::Cursor;

use img_parts::jpeg::Jpeg;
use img_parts::png::Png;
use img_parts::webp::WebP;
use img_parts::{Bytes, ImageEXIF, ImageICC};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MetadataPolicy {
    /// Remove EXIF, IPTC, comments, and ICC profiles (smallest possible files).
    StripAll,
    /// Strip EXIF/GPS/camera info but keep ICC color profile so Display P3 / AdobeRGB colors stay accurate.
    #[default]
    KeepIccOnly,
    /// Preserve both EXIF and ICC profiles where supported by the target format.
    KeepAll,
}

#[derive(Debug, Clone, Default)]
pub struct ExtractedMetadata {
    pub exif_raw: Option<Vec<u8>>,
    pub icc_raw: Option<Vec<u8>>,
    pub orientation: u32,
    pub exif_fields: Vec<(String, String)>,
}

impl ExtractedMetadata {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut meta = Self {
            orientation: 1,
            ..Default::default()
        };

        // Extract raw EXIF & ICC containers using img-parts (pure Rust)
        if let Ok(jpeg) = Jpeg::from_bytes(Bytes::copy_from_slice(bytes)) {
            meta.exif_raw = jpeg.exif().map(|b| b.to_vec());
            meta.icc_raw = jpeg.icc_profile().map(|b| b.to_vec());
        } else if let Ok(png) = Png::from_bytes(Bytes::copy_from_slice(bytes)) {
            meta.exif_raw = png.exif().map(|b| b.to_vec());
            meta.icc_raw = png.icc_profile().map(|b| b.to_vec());
        } else if let Ok(webp) = WebP::from_bytes(Bytes::copy_from_slice(bytes)) {
            meta.exif_raw = webp.exif().map(|b| b.to_vec());
            meta.icc_raw = webp.icc_profile().map(|b| b.to_vec());
        }

        // Parse human-readable EXIF fields and orientation using kamadak-exif
        let mut cursor = Cursor::new(bytes);
        if let Ok(exif) = exif::Reader::new().read_from_container(&mut cursor) {
            if let Some(field) = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY) {
                if let Some(val) = field.value.get_uint(0) {
                    meta.orientation = val;
                }
            }
            for field in exif.fields() {
                if field.ifd_num == exif::In::PRIMARY {
                    let key = field.tag.to_string();
                    let val = field.display_value().with_unit(&exif).to_string();
                    if !val.is_empty() && meta.exif_fields.len() < 48 {
                        meta.exif_fields.push((key, val));
                    }
                }
            }
        }

        meta
    }

    pub fn inject_into_webp(
        &self,
        webp_bytes: Vec<u8>,
        policy: MetadataPolicy,
    ) -> Vec<u8> {
        if policy == MetadataPolicy::StripAll {
            return webp_bytes;
        }
        let Ok(mut webp) = WebP::from_bytes(Bytes::from(webp_bytes.clone())) else {
            return webp_bytes;
        };
        let mut modified = false;
        if let Some(ref icc) = self.icc_raw {
            webp.set_icc_profile(Some(Bytes::copy_from_slice(icc)));
            modified = true;
        }
        if policy == MetadataPolicy::KeepAll {
            if let Some(ref exif) = self.exif_raw {
                webp.set_exif(Some(Bytes::copy_from_slice(exif)));
                modified = true;
            }
        }
        if !modified {
            return webp_bytes;
        }
        let mut out = Vec::with_capacity(webp_bytes.len() + 4096);
        if webp.encoder().write_to(&mut out).is_ok() {
            out
        } else {
            webp_bytes
        }
    }

    pub fn inject_into_png(
        &self,
        png_bytes: Vec<u8>,
        policy: MetadataPolicy,
    ) -> Vec<u8> {
        if policy == MetadataPolicy::StripAll {
            return png_bytes;
        }
        let Ok(mut png) = Png::from_bytes(Bytes::from(png_bytes.clone())) else {
            return png_bytes;
        };
        let mut modified = false;
        if let Some(ref icc) = self.icc_raw {
            png.set_icc_profile(Some(Bytes::copy_from_slice(icc)));
            modified = true;
        }
        if policy == MetadataPolicy::KeepAll {
            if let Some(ref exif) = self.exif_raw {
                png.set_exif(Some(Bytes::copy_from_slice(exif)));
                modified = true;
            }
        }
        if !modified {
            return png_bytes;
        }
        let mut out = Vec::with_capacity(png_bytes.len() + 4096);
        if png.encoder().write_to(&mut out).is_ok() {
            out
        } else {
            png_bytes
        }
    }
}
