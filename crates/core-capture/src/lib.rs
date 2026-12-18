pub mod clipboard;
pub mod hotkeys;
pub mod screen;
pub mod stitch;

pub use clipboard::{copy_image_to_clipboard, paste_image_from_clipboard};
pub use hotkeys::{HotkeyAction, HotkeyBridge};
pub use screen::{
    capture_active_window, capture_monitor, capture_primary_screen, capture_region, capture_window,
    format_hex_rgb, list_monitors, list_windows, pick_pixel_color, MonitorInfo, WindowInfo,
};
pub use stitch::{stitch_vertical_frames, StitchOptions};

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn scrolling_stitch_reconstructs_exact_tall_document() {
        // Build a synthetic 200x500 tall page with unique horizontal color gradients & stripes
        let mut full = RgbaImage::new(200, 500);
        for y in 0..500u32 {
            for x in 0..200u32 {
                let r = ((y * 7 + x) % 251) as u8;
                let g = ((y * 13 + x * 3) % 241) as u8;
                let b = ((y * 3 + x * 5) % 233) as u8;
                full.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }

        // Slice into 3 overlapping 200x240 viewport captures (step = 130px, overlap = 110px)
        let f1 = image::imageops::crop_imm(&full, 0, 0, 200, 240).to_image();
        let f2 = image::imageops::crop_imm(&full, 0, 130, 200, 240).to_image();
        let f3 = image::imageops::crop_imm(&full, 0, 260, 200, 240).to_image();

        let stitched = stitch_vertical_frames(&[f1, f2, f3], &StitchOptions::default()).unwrap();
        assert_eq!(stitched.width(), 200);
        assert_eq!(stitched.height(), 500);
        assert_eq!(stitched.as_raw(), full.as_raw());
    }
}
