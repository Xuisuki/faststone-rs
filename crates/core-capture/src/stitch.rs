use anyhow::{anyhow, Result};
use image::{Rgba, RgbaImage};

/// Pure-Rust vertical frame stitcher for Scrolling Capture (long webpages/documents).
/// Finds the exact vertical overlap between consecutive screenshots by matching horizontal
/// pixel strips inside the middle content region (ignoring fixed side scrollbars/margins).
#[derive(Debug, Clone)]
pub struct StitchOptions {
    /// Ignore static header pixels at top of subsequent frames (e.g. sticky browser toolbar)
    pub ignore_top_px: u32,
    /// Ignore static footer pixels at bottom of frames
    pub ignore_bottom_px: u32,
    /// Ignore horizontal margin on left/right (e.g. scrollbar)
    pub ignore_side_px: u32,
    /// Minimum overlap height required to consider a match valid
    pub min_overlap_px: u32,
    /// Maximum average per-channel difference (0..=255) to accept an overlap match
    pub max_mad_threshold: f32,
}

impl Default for StitchOptions {
    fn default() -> Self {
        Self {
            ignore_top_px: 0,
            ignore_bottom_px: 0,
            ignore_side_px: 20,
            min_overlap_px: 24,
            max_mad_threshold: 8.0,
        }
    }
}

pub fn stitch_vertical_frames(frames: &[RgbaImage], opts: &StitchOptions) -> Result<RgbaImage> {
    if frames.is_empty() {
        return Err(anyhow!("No frames provided for vertical stitching"));
    }
    if frames.len() == 1 {
        return Ok(frames[0].clone());
    }

    let width = frames[0].width();
    let mut stitched = frames[0].clone();

    for next in &frames[1..] {
        if next.width() != width {
            return Err(anyhow!(
                "Frame width mismatch: expected {width}, got {}",
                next.width()
            ));
        }
        stitched = append_overlapping_frame(&stitched, next, opts);
    }

    Ok(stitched)
}

fn append_overlapping_frame(
    acc: &RgbaImage,
    next: &RgbaImage,
    opts: &StitchOptions,
) -> RgbaImage {
    let w = acc.width();
    let acc_h = acc.height();
    let next_h = next.height();

    let x_start = opts.ignore_side_px.min(w / 4);
    let x_end = w.saturating_sub(opts.ignore_side_px).max(x_start + 1);
    let x_step = ((x_end - x_start) / 96).max(1);

    let next_start_y = opts.ignore_top_px.min(next_h.saturating_sub(1));
    let usable_next_h = next_h
        .saturating_sub(next_start_y)
        .saturating_sub(opts.ignore_bottom_px);
    if usable_next_h == 0 {
        return acc.clone();
    }

    let band_h = opts.min_overlap_px.min(usable_next_h).min(acc_h).max(1);
    let max_search = acc_h.min(usable_next_h);

    let mut best_overlap = 0u32;
    let mut best_mad = f32::MAX;

    // Slide the top band of `next` (starting at `next_start_y`) up from the bottom of `acc`
    for overlap in band_h..=max_search {
        let acc_y0 = acc_h - overlap;
        let sample_rows = band_h.min(32);
        let row_step = (band_h / sample_rows).max(1);

        let mut total_diff: u64 = 0;
        let mut samples: u64 = 0;

        let mut r = 0;
        while r < band_h {
            let ay = acc_y0 + r;
            let ny = next_start_y + r;
            let mut x = x_start;
            while x < x_end {
                let pa = acc.get_pixel(x, ay).0;
                let pn = next.get_pixel(x, ny).0;
                total_diff += (pa[0] as i32 - pn[0] as i32).unsigned_abs() as u64
                    + (pa[1] as i32 - pn[1] as i32).unsigned_abs() as u64
                    + (pa[2] as i32 - pn[2] as i32).unsigned_abs() as u64;
                samples += 3;
                x += x_step;
            }
            r += row_step;
        }

        if samples > 0 {
            let mad = total_diff as f32 / samples as f32;
            if mad < best_mad {
                best_mad = mad;
                best_overlap = overlap;
            }
        }
    }

    let append_start_in_next = if best_mad <= opts.max_mad_threshold {
        next_start_y + best_overlap
    } else {
        next_start_y
    };

    if append_start_in_next >= next_h {
        return acc.clone();
    }

    let extra_h = next_h - append_start_in_next;
    let mut out = RgbaImage::from_pixel(w, acc_h + extra_h, Rgba([0, 0, 0, 255]));
    image::imageops::overlay(&mut out, acc, 0, 0);

    for y in 0..extra_h {
        for x in 0..w {
            let px = *next.get_pixel(x, append_start_in_next + y);
            out.put_pixel(x, acc_h + y, px);
        }
    }
    out
}
