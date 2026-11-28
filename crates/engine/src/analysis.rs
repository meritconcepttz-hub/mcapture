//! The checks run on every shot as it arrives: histogram, clipping,
//! exposure, and where in the frame it is sharp.

use image::{GrayImage, RgbImage, imageops::FilterType};
use serde::{Deserialize, Serialize};

/// Width the frame is scaled to before measuring, so scores compare
/// between cameras and image sizes.
const WORK_WIDTH: u32 = 1200;
pub const COLS: usize = 12;
pub const ROWS: usize = 8;
/// Laplacian energy that reads as a score of about 63.
const SHARP_SCALE: f32 = 0.0016;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Analysis {
    /// 64 bins each, scaled so the tallest bin of the four is 1000.
    pub hist_r: Vec<u16>,
    pub hist_g: Vec<u16>,
    pub hist_b: Vec<u16>,
    pub hist_l: Vec<u16>,
    /// Percent of pixels with a channel at the top (blown) or luma at the bottom (blocked).
    pub highlights: f32,
    pub shadows: f32,
    /// Mean luma, 0..255.
    pub mean: f32,
    /// Exposure read from the histogram: "under", "ok", "over".
    pub exposure: String,
    /// Sharpness per tile, 0..100, row by row (COLS x ROWS).
    pub grid: Vec<u8>,
    pub cols: usize,
    pub rows: usize,
    /// Sharpness at the focus point, and the sharpest tile, 0..100.
    pub focus_score: u8,
    pub best_score: u8,
    /// Where the frame is sharpest, as a fraction of width and height.
    pub best_at: (f32, f32),
    /// "sharp", "check" or "soft".
    pub verdict: String,
    pub note: String,
}

pub fn analyse(img: &RgbImage, af: (f32, f32)) -> Analysis {
    let mut hist = [[0u32; 64]; 4];
    let (mut hi, mut lo, mut sum) = (0u64, 0u64, 0f64);
    let n = (img.width() as u64 * img.height() as u64).max(1);
    for p in img.pixels() {
        let [r, g, b] = p.0;
        let l = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) as u8;
        hist[0][(r >> 2) as usize] += 1;
        hist[1][(g >> 2) as usize] += 1;
        hist[2][(b >> 2) as usize] += 1;
        hist[3][(l >> 2) as usize] += 1;
        if r >= 254 || g >= 254 || b >= 254 {
            hi += 1;
        }
        if l <= 3 {
            lo += 1;
        }
        sum += l as f64;
    }
    let top = hist
        .iter()
        .flat_map(|h| h.iter())
        .copied()
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let scale = |h: &[u32; 64]| {
        h.iter()
            .map(|v| ((*v as f32 / top).sqrt() * 1000.0) as u16)
            .collect::<Vec<_>>()
    };
    let highlights = hi as f32 * 100.0 / n as f32;
    let shadows = lo as f32 * 100.0 / n as f32;
    let mean = (sum / n as f64) as f32;
    // High-key (white seamless) and low-key frames are deliberate: only
    // clipping, or a frame far off either way, counts as a problem.
    let exposure = if highlights > 2.0 || mean > 235.0 {
        "over"
    } else if shadows > 8.0 || mean < 30.0 {
        "under"
    } else {
        "ok"
    };

    let (grid, focus_score, best_score, best_at) = sharpness(img, af);
    let (verdict, note) = verdict(focus_score, best_score, best_at, af);

    Analysis {
        hist_r: scale(&hist[0]),
        hist_g: scale(&hist[1]),
        hist_b: scale(&hist[2]),
        hist_l: scale(&hist[3]),
        highlights,
        shadows,
        mean,
        exposure: exposure.into(),
        grid,
        cols: COLS,
        rows: ROWS,
        focus_score,
        best_score,
        best_at,
        verdict: verdict.into(),
        note,
    }
}

fn score(energy: f32) -> u8 {
    (100.0 * (1.0 - (-energy / SHARP_SCALE).exp()))
        .round()
        .clamp(0.0, 100.0) as u8
}

/// Variance of the Laplacian per tile, on a fixed-width grey copy.
fn sharpness(img: &RgbImage, af: (f32, f32)) -> (Vec<u8>, u8, u8, (f32, f32)) {
    let w = WORK_WIDTH.min(img.width());
    let h = (img.height() as u64 * w as u64 / img.width().max(1) as u64) as u32;
    let small = image::imageops::resize(img, w, h.max(1), FilterType::Triangle);
    let grey: GrayImage = image::DynamicImage::ImageRgb8(small).to_luma8();
    let (w, h) = (grey.width() as usize, grey.height() as usize);
    let px = grey.as_raw();
    let mut sums = vec![(0f64, 0f64, 0u32); COLS * ROWS];
    for y in 1..h.saturating_sub(1) {
        let ty = (y * ROWS / h).min(ROWS - 1);
        for x in 1..w.saturating_sub(1) {
            let c = px[y * w + x] as f32;
            let lap = (px[y * w + x - 1] as f32
                + px[y * w + x + 1] as f32
                + px[(y - 1) * w + x] as f32
                + px[(y + 1) * w + x] as f32
                - 4.0 * c)
                / 255.0;
            let t = &mut sums[ty * COLS + (x * COLS / w).min(COLS - 1)];
            t.0 += lap as f64;
            t.1 += (lap * lap) as f64;
            t.2 += 1;
        }
    }
    let energy: Vec<f32> = sums
        .iter()
        .map(|(s, s2, n)| {
            let n = (*n).max(1) as f64;
            ((s2 / n) - (s / n).powi(2)).max(0.0) as f32
        })
        .collect();
    let grid: Vec<u8> = energy.iter().map(|e| score(*e)).collect();
    let (best_i, best) = grid
        .iter()
        .enumerate()
        .max_by_key(|(_, v)| **v)
        .map(|(i, v)| (i, *v))
        .unwrap_or((0, 0));
    let best_at = (
        ((best_i % COLS) as f32 + 0.5) / COLS as f32,
        ((best_i / COLS) as f32 + 0.5) / ROWS as f32,
    );
    // At the focus point, take the best of the 3x3 tiles around it: the
    // subject rarely fills one tile exactly.
    let fx = ((af.0 * COLS as f32) as usize).min(COLS - 1);
    let fy = ((af.1 * ROWS as f32) as usize).min(ROWS - 1);
    let mut at = 0;
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let (x, y) = (fx as i32 + dx, fy as i32 + dy);
            if (0..COLS as i32).contains(&x) && (0..ROWS as i32).contains(&y) {
                at = at.max(grid[y as usize * COLS + x as usize]);
            }
        }
    }
    (grid, at, best, best_at)
}

fn verdict(at: u8, best: u8, best_at: (f32, f32), af: (f32, f32)) -> (&'static str, String) {
    let far = ((best_at.0 - af.0).powi(2) + (best_at.1 - af.1).powi(2)).sqrt() > 0.2;
    if at >= 60 {
        ("sharp", "Sharp at the focus point.".into())
    } else if best >= 60 && far && (at as f32) < best as f32 * 0.7 {
        (
            "check",
            "Sharpest away from the focus point: focus may have missed the subject.".into(),
        )
    } else if at >= 35 {
        (
            "check",
            "Slightly soft at the focus point. Zoom in to check.".into(),
        )
    } else {
        (
            "soft",
            "Soft at the focus point: missed focus or camera shake.".into(),
        )
    }
}
