use std::borrow::Cow;

use anyhow::{anyhow, Result};
use arboard::{Clipboard, ImageData};
use image::{DynamicImage, RgbaImage};

pub fn copy_image_to_clipboard(img: &DynamicImage) -> Result<()> {
    let rgba = img.to_rgba8();
    let mut cb = Clipboard::new().map_err(|e| anyhow!("Clipboard init failed: {e}"))?;
    let data = ImageData {
        width: rgba.width() as usize,
        height: rgba.height() as usize,
        bytes: Cow::Borrowed(rgba.as_raw()),
    };
    cb.set_image(data)
        .map_err(|e| anyhow!("Clipboard set_image failed: {e}"))?;
    Ok(())
}

pub fn paste_image_from_clipboard() -> Result<DynamicImage> {
    let mut cb = Clipboard::new().map_err(|e| anyhow!("Clipboard init failed: {e}"))?;
    let data = cb
        .get_image()
        .map_err(|e| anyhow!("No image in clipboard: {e}"))?;
    let img = RgbaImage::from_raw(
        data.width as u32,
        data.height as u32,
        data.bytes.into_owned(),
    )
    .ok_or_else(|| anyhow!("Invalid clipboard RGBA buffer"))?;
    Ok(DynamicImage::ImageRgba8(img))
}
