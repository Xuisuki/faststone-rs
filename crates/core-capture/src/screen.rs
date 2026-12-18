use anyhow::{anyhow, Result};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use xcap::{Monitor, Window};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f32,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: u32,
    pub app_name: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub is_minimized: bool,
    pub is_focused: bool,
}

pub fn list_monitors() -> Result<Vec<MonitorInfo>> {
    let monitors = Monitor::all()?;
    let mut out = Vec::with_capacity(monitors.len());
    for m in monitors {
        out.push(MonitorInfo {
            id: m.id().unwrap_or(0),
            name: m
                .friendly_name()
                .or_else(|_| m.name())
                .unwrap_or_else(|_| "Display".to_string()),
            x: m.x().unwrap_or(0),
            y: m.y().unwrap_or(0),
            width: m.width().unwrap_or(0),
            height: m.height().unwrap_or(0),
            scale_factor: m.scale_factor().unwrap_or(1.0),
            is_primary: m.is_primary().unwrap_or(false),
        });
    }
    Ok(out)
}

pub fn list_windows() -> Result<Vec<WindowInfo>> {
    let windows = Window::all()?;
    let mut out = Vec::new();
    for w in windows {
        let is_min = w.is_minimized().unwrap_or(false);
        let width = w.width().unwrap_or(0);
        let height = w.height().unwrap_or(0);
        if is_min || width < 32 || height < 32 {
            continue;
        }
        let title = w.title().unwrap_or_default();
        let app_name = w.app_name().unwrap_or_default();
        if title.is_empty() && app_name.is_empty() {
            continue;
        }
        out.push(WindowInfo {
            id: w.id().unwrap_or(0),
            app_name,
            title,
            x: w.x().unwrap_or(0),
            y: w.y().unwrap_or(0),
            width,
            height,
            is_minimized: is_min,
            is_focused: w.is_focused().unwrap_or(false),
        });
    }
    Ok(out)
}

pub fn capture_primary_screen() -> Result<RgbaImage> {
    let monitors = Monitor::all()?;
    let primary = monitors
        .iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .or_else(|| monitors.first())
        .ok_or_else(|| anyhow!("No displays detected"))?;
    Ok(primary.capture_image()?)
}

pub fn capture_monitor(monitor_id: u32) -> Result<RgbaImage> {
    let monitors = Monitor::all()?;
    let target = monitors
        .into_iter()
        .find(|m| m.id().ok() == Some(monitor_id))
        .ok_or_else(|| anyhow!("Monitor {monitor_id} not found"))?;
    Ok(target.capture_image()?)
}

pub fn capture_region(
    monitor_id: Option<u32>,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<RgbaImage> {
    let monitors = Monitor::all()?;
    let target = match monitor_id {
        Some(id) => monitors.into_iter().find(|m| m.id().ok() == Some(id)),
        None => monitors
            .into_iter()
            .find(|m| m.is_primary().unwrap_or(false)),
    }
    .ok_or_else(|| anyhow!("Target monitor not found"))?;

    let mw = target.width().unwrap_or(1);
    let mh = target.height().unwrap_or(1);
    let cx = x.min(mw.saturating_sub(1));
    let cy = y.min(mh.saturating_sub(1));
    let cw = width.max(1).min(mw - cx);
    let ch = height.max(1).min(mh - cy);

    Ok(target.capture_region(cx, cy, cw, ch)?)
}

pub fn capture_window(window_id: u32) -> Result<RgbaImage> {
    let windows = Window::all()?;
    let target = windows
        .into_iter()
        .find(|w| w.id().ok() == Some(window_id))
        .ok_or_else(|| anyhow!("Window {window_id} not found"))?;
    Ok(target.capture_image()?)
}

pub fn capture_active_window() -> Result<RgbaImage> {
    let windows = Window::all()?;
    let target = windows
        .into_iter()
        .find(|w| {
            w.is_focused().unwrap_or(false)
                && !w.is_minimized().unwrap_or(false)
                && w.width().unwrap_or(0) >= 32
                && w.height().unwrap_or(0) >= 32
        })
        .ok_or_else(|| anyhow!("No focused window available for capture"))?;
    Ok(target.capture_image()?)
}

pub fn pick_pixel_color(img: &RgbaImage, x: u32, y: u32) -> Option<[u8; 4]> {
    if x < img.width() && y < img.height() {
        Some(img.get_pixel(x, y).0)
    } else {
        None
    }
}

pub fn format_hex_rgb(rgba: [u8; 4]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgba[0], rgba[1], rgba[2])
}
