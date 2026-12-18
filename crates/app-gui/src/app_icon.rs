use std::sync::Arc;

pub const FSRESIZER_ICON_PNG: &[u8] = include_bytes!("../../../assets/icons/fsresizer_64.png");
pub const FSVIEWER_ICON_PNG: &[u8] = include_bytes!("../../../assets/icons/fsviewer_64.png");
pub const FSCAPTURE_ICON_PNG: &[u8] = include_bytes!("../../../assets/icons/fscapture_64.png");

pub fn load_window_icon(png_bytes: &[u8]) -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(png_bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}
