//! Professional panoramic image blending for scrolling screenshots:
//! 1. 2D orthogonal static-region detection (removes fixed docks/sidebars perpendicular to scroll).
//! 2. Dynamic-programming minimum-error seam finding (routes seams around text & icons).
//! 3. Multi-band Laplacian pyramid blending (smooths low-frequency background/wallpaper transitions
//!    while keeping high-frequency text and icon edges razor-sharp).

use crate::frame::RgbImage;

const PYRAMID_LEVELS: usize = 5;

/// Detects stationary bands perpendicular to a horizontal scroll (e.g., fixed bottom Dock / top bar).
/// Returns `(crop_top, crop_bottom)` to trim from all keyframes before horizontal blending.
pub fn detect_orthogonal_vertical_static(frames: &[&RgbImage]) -> (usize, usize) {
    if frames.len() < 2 {
        return (0, 0);
    }
    let w = frames[0].width;
    let h = frames[0].height;
    let first = frames[0];
    let last = frames[frames.len() - 1];
    let x0 = (w as f32 * 0.05) as usize;
    let x1 = (w as f32 * 0.95) as usize;
    let step_x = ((x1 - x0) / 48).max(1);

    let row_is_static = |y: usize| -> bool {
        let mut diff_sum = 0u32;
        let mut cnt = 0u32;
        let mut x = x0;
        while x < x1 {
            let (r1, g1, b1) = first.pixel(x, y);
            let (r2, g2, b2) = last.pixel(x, y);
            diff_sum += (r1 as i32 - r2 as i32).unsigned_abs()
                + (g1 as i32 - g2 as i32).unsigned_abs()
                + (b1 as i32 - b2 as i32).unsigned_abs();
            cnt += 1;
            x += step_x;
        }
        cnt > 0 && (diff_sum as f32 / (cnt as f32 * 3.0)) < 6.0
    };

    // Only trim bottom/top static bands when they have meaningful height (>= 24px)
    // and stay within reasonable UI bar bounds (<= 22% of screen height).
    let max_top = (h as f32 * 0.16) as usize;
    let max_bottom = (h as f32 * 0.22) as usize;

    let mut top = 0usize;
    while top < max_top && row_is_static(top) {
        top += 1;
    }
    let mut bottom = 0usize;
    while bottom < max_bottom && row_is_static(h - 1 - bottom) {
        bottom += 1;
    }

    // Require at least 24px so we don't accidentally nibble normal wallpaper edges.
    if top < 24 {
        top = 0;
    }
    if bottom < 24 {
        bottom = 0;
    }
    (top, bottom)
}

/// Blends a sequence of vertically ordered frames (top-to-bottom) where each entry is
/// `(frame, delta_from_previous)`. `frames[0].1` is ignored (0).
pub fn blend_vertical(frames: &[(&RgbImage, usize)]) -> Option<RgbImage> {
    if frames.is_empty() {
        return None;
    }
    let w = frames[0].0.width;
    let mut total_h = frames[0].0.height;
    for &(_, delta) in frames.iter().skip(1) {
        total_h += delta;
    }
    if w == 0 || total_h == 0 {
        return None;
    }

    let mut canvas = RgbImage::new(w, total_h, vec![0u8; w * total_h * 3]);
    copy_rect(&mut canvas, 0, 0, frames[0].0, 0, 0, w, frames[0].0.height);

    let mut cur_y = 0usize;
    for &(next_img, delta) in frames.iter().skip(1) {
        let prev_bottom = cur_y + next_img.height; // previous frame ended here if same height
        let next_top = cur_y + delta;
        let overlap_h = prev_bottom.saturating_sub(next_top).min(next_img.height);

        if overlap_h >= 24 {
            // Extract overlapping regions from current canvas and next frame
            let a_ov = extract_rect(&canvas, 0, next_top, w, overlap_h);
            let b_ov = extract_rect(next_img, 0, 0, w, overlap_h);
            let seam_y = find_horizontal_seam(&a_ov, &b_ov);
            let blended = multiband_blend_vertical(&a_ov, &b_ov, &seam_y);
            copy_rect(&mut canvas, 0, next_top, &blended, 0, 0, w, overlap_h);
            let rem_h = next_img.height - overlap_h;
            if rem_h > 0 {
                copy_rect(&mut canvas, 0, next_top + overlap_h, next_img, 0, overlap_h, w, rem_h);
            }
        } else {
            copy_rect(&mut canvas, 0, next_top, next_img, 0, 0, w, next_img.height);
        }
        cur_y = next_top;
    }

    Some(canvas)
}

/// Blends a sequence of horizontally ordered frames (left-to-right) where each entry is
/// `(frame, delta_from_previous)`. `frames[0].1` is ignored (0).
pub fn blend_horizontal(frames: &[(&RgbImage, usize)]) -> Option<RgbImage> {
    if frames.is_empty() {
        return None;
    }
    let raw_refs: Vec<&RgbImage> = frames.iter().map(|(f, _)| *f).collect();
    let (crop_top, crop_bottom) = detect_orthogonal_vertical_static(&raw_refs);

    let src_h = frames[0].0.height;
    let dst_h = src_h.saturating_sub(crop_top + crop_bottom);
    if dst_h < 32 {
        return None;
    }

    let mut total_w = frames[0].0.width;
    for &(_, delta) in frames.iter().skip(1) {
        total_w += delta;
    }
    if total_w == 0 {
        return None;
    }

    let mut canvas = RgbImage::new(total_w, dst_h, vec![0u8; total_w * dst_h * 3]);
    copy_rect(&mut canvas, 0, 0, frames[0].0, 0, crop_top, frames[0].0.width, dst_h);

    let mut cur_x = 0usize;
    for &(next_img, delta) in frames.iter().skip(1) {
        let prev_right = cur_x + next_img.width;
        let next_left = cur_x + delta;
        let overlap_w = prev_right.saturating_sub(next_left).min(next_img.width);

        if overlap_w >= 24 {
            let a_ov = extract_rect(&canvas, next_left, 0, overlap_w, dst_h);
            let b_ov = extract_rect(next_img, 0, crop_top, overlap_w, dst_h);
            let seam_x = find_vertical_seam(&a_ov, &b_ov);
            let blended = multiband_blend_horizontal(&a_ov, &b_ov, &seam_x);
            copy_rect(&mut canvas, next_left, 0, &blended, 0, 0, overlap_w, dst_h);
            let rem_w = next_img.width - overlap_w;
            if rem_w > 0 {
                copy_rect(
                    &mut canvas,
                    next_left + overlap_w,
                    0,
                    next_img,
                    overlap_w,
                    crop_top,
                    rem_w,
                    dst_h,
                );
            }
        } else {
            copy_rect(&mut canvas, next_left, 0, next_img, 0, crop_top, next_img.width, dst_h);
        }
        cur_x = next_left;
    }

    Some(canvas)
}

/// DP minimum-error vertical seam (`seam_x[y]`) through a horizontal overlap region.
/// Operates at 2x downsampled resolution for speed, then upsamples smoothly.
fn find_vertical_seam(a: &RgbImage, b: &RgbImage) -> Vec<usize> {
    let w = a.width;
    let h = a.height;
    let sw = (w / 2).max(2);
    let sh = (h / 2).max(2);

    // Margin keeps seam away from the extreme overlap edges so multi-band blend has room.
    let margin = (sw / 6).min(16).max(1).min(sw / 2 - 1);

    let mut dp = vec![f32::INFINITY; sw * sh];
    let mut back = vec![0u16; sw * sh];

    let pixel_cost = |sx: usize, sy: usize| -> f32 {
        let x = (sx * 2).min(w - 1);
        let y = (sy * 2).min(h - 1);
        let (r1, g1, b1) = a.pixel(x, y);
        let (r2, g2, b2) = b.pixel(x, y);
        let color_diff = ((r1 as i32 - r2 as i32).abs()
            + (g1 as i32 - g2 as i32).abs()
            + (b1 as i32 - b2 as i32).abs()) as f32;
        // Penalize cutting across high-contrast icon/text edges
        let x_prev = x.saturating_sub(2);
        let ga = (a.luma(x, y) as i32 - a.luma(x_prev, y) as i32).abs() as f32;
        let gb = (b.luma(x, y) as i32 - b.luma(x_prev, y) as i32).abs() as f32;
        color_diff + (ga + gb) * 1.2
    };

    for sx in margin..(sw - margin) {
        dp[sx] = pixel_cost(sx, 0);
    }

    for sy in 1..sh {
        let prev_row = (sy - 1) * sw;
        let cur_row = sy * sw;
        for sx in margin..(sw - margin) {
            let mut best_prev = sx;
            let mut best_val = dp[prev_row + sx];
            if sx > margin && dp[prev_row + sx - 1] < best_val {
                best_val = dp[prev_row + sx - 1];
                best_prev = sx - 1;
            }
            if sx + 1 < sw - margin && dp[prev_row + sx + 1] < best_val {
                best_val = dp[prev_row + sx + 1];
                best_prev = sx + 1;
            }
            dp[cur_row + sx] = best_val + pixel_cost(sx, sy);
            back[cur_row + sx] = best_prev as u16;
        }
    }

    let last_row = (sh - 1) * sw;
    let mut cur_x = margin;
    let mut best_end = f32::INFINITY;
    for sx in margin..(sw - margin) {
        if dp[last_row + sx] < best_end {
            best_end = dp[last_row + sx];
            cur_x = sx;
        }
    }

    let mut small_seam = vec![0usize; sh];
    for sy in (0..sh).rev() {
        small_seam[sy] = cur_x;
        cur_x = back[sy * sw + cur_x] as usize;
    }

    let mut full = vec![0usize; h];
    for y in 0..h {
        let sy = (y / 2).min(sh - 1);
        full[y] = (small_seam[sy] * 2).min(w - 1);
    }
    full
}

/// DP minimum-error horizontal seam (`seam_y[x]`) through a vertical overlap region.
fn find_horizontal_seam(a: &RgbImage, b: &RgbImage) -> Vec<usize> {
    let w = a.width;
    let h = a.height;
    let sw = (w / 2).max(2);
    let sh = (h / 2).max(2);
    let margin = (sh / 6).min(16).max(1).min(sh / 2 - 1);

    let mut dp = vec![f32::INFINITY; sw * sh];
    let mut back = vec![0u16; sw * sh];

    let pixel_cost = |sx: usize, sy: usize| -> f32 {
        let x = (sx * 2).min(w - 1);
        let y = (sy * 2).min(h - 1);
        let (r1, g1, b1) = a.pixel(x, y);
        let (r2, g2, b2) = b.pixel(x, y);
        let color_diff = ((r1 as i32 - r2 as i32).abs()
            + (g1 as i32 - g2 as i32).abs()
            + (b1 as i32 - b2 as i32).abs()) as f32;
        let y_prev = y.saturating_sub(2);
        let ga = (a.luma(x, y) as i32 - a.luma(x, y_prev) as i32).abs() as f32;
        let gb = (b.luma(x, y) as i32 - b.luma(x, y_prev) as i32).abs() as f32;
        color_diff + (ga + gb) * 1.2
    };

    for sy in margin..(sh - margin) {
        dp[sy * sw] = pixel_cost(0, sy);
    }

    for sx in 1..sw {
        for sy in margin..(sh - margin) {
            let mut best_prev = sy;
            let mut best_val = dp[sy * sw + sx - 1];
            if sy > margin && dp[(sy - 1) * sw + sx - 1] < best_val {
                best_val = dp[(sy - 1) * sw + sx - 1];
                best_prev = sy - 1;
            }
            if sy + 1 < sh - margin && dp[(sy + 1) * sw + sx - 1] < best_val {
                best_val = dp[(sy + 1) * sw + sx - 1];
                best_prev = sy + 1;
            }
            dp[sy * sw + sx] = best_val + pixel_cost(sx, sy);
            back[sy * sw + sx] = best_prev as u16;
        }
    }

    let mut cur_y = margin;
    let mut best_end = f32::INFINITY;
    for sy in margin..(sh - margin) {
        let v = dp[sy * sw + sw - 1];
        if v < best_end {
            best_end = v;
            cur_y = sy;
        }
    }

    let mut small_seam = vec![0usize; sw];
    for sx in (0..sw).rev() {
        small_seam[sx] = cur_y;
        cur_y = back[cur_y * sw + sx] as usize;
    }

    let mut full = vec![0usize; w];
    for x in 0..w {
        let sx = (x / 2).min(sw - 1);
        full[x] = (small_seam[sx] * 2).min(h - 1);
    }
    full
}

/// Multi-band Laplacian pyramid blend for horizontal overlap (`x < seam_x[y]` favors `a`).
fn multiband_blend_horizontal(a: &RgbImage, b: &RgbImage, seam_x: &[usize]) -> RgbImage {
    let w = a.width;
    let h = a.height;
    let mut mask = vec![0.0f32; w * h];
    for y in 0..h {
        let sx = seam_x[y];
        let row = y * w;
        for x in 0..sx {
            mask[row + x] = 1.0;
        }
    }
    laplacian_pyramid_blend(a, b, &mask)
}

/// Multi-band Laplacian pyramid blend for vertical overlap (`y < seam_y[x]` favors `a`).
fn multiband_blend_vertical(a: &RgbImage, b: &RgbImage, seam_y: &[usize]) -> RgbImage {
    let w = a.width;
    let h = a.height;
    let mut mask = vec![0.0f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            if y < seam_y[x] {
                mask[row + x] = 1.0;
            }
        }
    }
    laplacian_pyramid_blend(a, b, &mask)
}

struct FloatRgb {
    w: usize,
    h: usize,
    data: Vec<f32>, // 3 floats per pixel
}

struct FloatGray {
    w: usize,
    h: usize,
    data: Vec<f32>,
}

fn laplacian_pyramid_blend(a: &RgbImage, b: &RgbImage, mask: &[f32]) -> RgbImage {
    let w = a.width;
    let h = a.height;

    let mut ga = vec![rgb_to_float(a)];
    let mut gb = vec![rgb_to_float(b)];
    let mut gm = vec![FloatGray {
        w,
        h,
        data: mask.to_vec(),
    }];

    for _ in 1..PYRAMID_LEVELS {
        let last = ga.last().unwrap();
        if last.w < 4 || last.h < 4 {
            break;
        }
        ga.push(downsample_rgb(last));
        gb.push(downsample_rgb(gb.last().unwrap()));
        gm.push(downsample_gray(gm.last().unwrap()));
    }

    let levels = ga.len();
    let mut blended_lap: Vec<FloatRgb> = Vec::with_capacity(levels);

    for lvl in 0..(levels - 1) {
        let up_a = upsample_rgb(&ga[lvl + 1], ga[lvl].w, ga[lvl].h);
        let up_b = upsample_rgb(&gb[lvl + 1], gb[lvl].w, gb[lvl].h);
        let m = &gm[lvl];
        let mut out = vec![0.0f32; ga[lvl].data.len()];
        for i in 0..(m.w * m.h) {
            let alpha = m.data[i];
            let inv = 1.0 - alpha;
            let p = i * 3;
            for c in 0..3 {
                let la = ga[lvl].data[p + c] - up_a.data[p + c];
                let lb = gb[lvl].data[p + c] - up_b.data[p + c];
                out[p + c] = la * alpha + lb * inv;
            }
        }
        blended_lap.push(FloatRgb {
            w: ga[lvl].w,
            h: ga[lvl].h,
            data: out,
        });
    }

    // Coarsest residual level: smooth low-frequency blend
    let top = levels - 1;
    let m_top = &gm[top];
    let mut cur = FloatRgb {
        w: ga[top].w,
        h: ga[top].h,
        data: vec![0.0f32; ga[top].data.len()],
    };
    for i in 0..(m_top.w * m_top.h) {
        let alpha = m_top.data[i];
        let inv = 1.0 - alpha;
        let p = i * 3;
        for c in 0..3 {
            cur.data[p + c] = ga[top].data[p + c] * alpha + gb[top].data[p + c] * inv;
        }
    }

    // Reconstruct from coarsest to finest
    for lvl in (0..top).rev() {
        let mut up = upsample_rgb(&cur, blended_lap[lvl].w, blended_lap[lvl].h);
        let lap = &blended_lap[lvl];
        for i in 0..up.data.len() {
            up.data[i] += lap.data[i];
        }
        cur = up;
    }

    let mut out = Vec::with_capacity(w * h * 3);
    for v in cur.data {
        out.push(v.round().clamp(0.0, 255.0) as u8);
    }
    RgbImage::new(w, h, out)
}

fn rgb_to_float(img: &RgbImage) -> FloatRgb {
    FloatRgb {
        w: img.width,
        h: img.height,
        data: img.data.iter().map(|&v| v as f32).collect(),
    }
}

/// Fast 2x box-filtered downsample for RGB float image.
fn downsample_rgb(src: &FloatRgb) -> FloatRgb {
    let dw = (src.w / 2).max(1);
    let dh = (src.h / 2).max(1);
    let mut data = vec![0.0f32; dw * dh * 3];
    for y in 0..dh {
        let sy0 = y * 2;
        let sy1 = (sy0 + 1).min(src.h - 1);
        for x in 0..dw {
            let sx0 = x * 2;
            let sx1 = (sx0 + 1).min(src.w - 1);
            let p00 = (sy0 * src.w + sx0) * 3;
            let p10 = (sy0 * src.w + sx1) * 3;
            let p01 = (sy1 * src.w + sx0) * 3;
            let p11 = (sy1 * src.w + sx1) * 3;
            let dst = (y * dw + x) * 3;
            for c in 0..3 {
                data[dst + c] = 0.25 * (src.data[p00 + c] + src.data[p10 + c] + src.data[p01 + c] + src.data[p11 + c]);
            }
        }
    }
    FloatRgb { w: dw, h: dh, data }
}

/// Smooth Gaussian-like 2x downsample for single-channel mask.
fn downsample_gray(src: &FloatGray) -> FloatGray {
    let dw = (src.w / 2).max(1);
    let dh = (src.h / 2).max(1);
    let mut data = vec![0.0f32; dw * dh];
    for y in 0..dh {
        let sy = (y * 2) as isize;
        for x in 0..dw {
            let sx = (x * 2) as isize;
            let mut sum = 0.0f32;
            let mut wsum = 0.0f32;
            for dy in -1isize..=1 {
                let yy = (sy + dy).clamp(0, src.h as isize - 1) as usize;
                let wy = if dy == 0 { 2.0 } else { 1.0 };
                for dx in -1isize..=1 {
                    let xx = (sx + dx).clamp(0, src.w as isize - 1) as usize;
                    let wx = if dx == 0 { 2.0 } else { 1.0 };
                    let wt = wx * wy;
                    sum += src.data[yy * src.w + xx] * wt;
                    wsum += wt;
                }
            }
            data[y * dw + x] = sum / wsum;
        }
    }
    FloatGray { w: dw, h: dh, data }
}

/// Bilinear upsample back to `(dst_w, dst_h)`.
fn upsample_rgb(src: &FloatRgb, dst_w: usize, dst_h: usize) -> FloatRgb {
    let mut data = vec![0.0f32; dst_w * dst_h * 3];
    let scale_x = (src.w as f32) / (dst_w as f32);
    let scale_y = (src.h as f32) / (dst_h as f32);

    for y in 0..dst_h {
        let fy = ((y as f32 + 0.5) * scale_y - 0.5).clamp(0.0, (src.h - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(src.h - 1);
        let ty = fy - y0 as f32;

        for x in 0..dst_w {
            let fx = ((x as f32 + 0.5) * scale_x - 0.5).clamp(0.0, (src.w - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(src.w - 1);
            let tx = fx - x0 as f32;

            let p00 = (y0 * src.w + x0) * 3;
            let p10 = (y0 * src.w + x1) * 3;
            let p01 = (y1 * src.w + x0) * 3;
            let p11 = (y1 * src.w + x1) * 3;
            let dst = (y * dst_w + x) * 3;

            let w00 = (1.0 - tx) * (1.0 - ty);
            let w10 = tx * (1.0 - ty);
            let w01 = (1.0 - tx) * ty;
            let w11 = tx * ty;
            for c in 0..3 {
                data[dst + c] = src.data[p00 + c] * w00
                    + src.data[p10 + c] * w10
                    + src.data[p01 + c] * w01
                    + src.data[p11 + c] * w11;
            }
        }
    }
    FloatRgb {
        w: dst_w,
        h: dst_h,
        data,
    }
}

fn extract_rect(src: &RgbImage, x0: usize, y0: usize, w: usize, h: usize) -> RgbImage {
    let mut data = Vec::with_capacity(w * h * 3);
    let src_stride = src.width * 3;
    let x_bytes = x0 * 3;
    let row_bytes = w * 3;
    for y in y0..(y0 + h) {
        let start = y * src_stride + x_bytes;
        data.extend_from_slice(&src.data[start..start + row_bytes]);
    }
    RgbImage::new(w, h, data)
}

fn copy_rect(
    dst: &mut RgbImage,
    dx: usize,
    dy: usize,
    src: &RgbImage,
    sx: usize,
    sy: usize,
    w: usize,
    h: usize,
) {
    let dst_stride = dst.width * 3;
    let src_stride = src.width * 3;
    let row_bytes = w * 3;
    for y in 0..h {
        let d_start = (dy + y) * dst_stride + dx * 3;
        let s_start = (sy + y) * src_stride + sx * 3;
        dst.data[d_start..d_start + row_bytes]
            .copy_from_slice(&src.data[s_start..s_start + row_bytes]);
    }
}
