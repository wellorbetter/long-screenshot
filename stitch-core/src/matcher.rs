use crate::frame::RgbImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Direction {
    Unknown = 0,
    Down = 1,  // content moves up, new strip appended to bottom
    Up = 2,    // content moves down, new strip prepended to top
    Right = 3, // content moves left, new strip appended to right
    Left = 4,  // content moves right, new strip prepended to left
}

impl Direction {
    pub fn is_vertical(self) -> bool {
        matches!(self, Direction::Down | Direction::Up)
    }

    pub fn is_horizontal(self) -> bool {
        matches!(self, Direction::Right | Direction::Left)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickyMargins {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MatchOutcome {
    /// Frame is virtually identical to the previous reference frame.
    Unchanged,
    /// Valid forward scroll detected along `direction` by `delta` pixels,
    /// with detected fixed margins `[start, end]` along the scroll axis.
    Forward {
        direction: Direction,
        delta: usize,
        sticky: StickyMargins,
        confidence: f32,
    },
    /// User scrolled backwards; caller should ignore this frame without advancing reference.
    ScrolledBack,
    /// Could not find a reliable overlap (user scrolled too fast or content changed completely).
    Gap,
}

const MIN_SHIFT: usize = 16;
const MIN_LOCK_SHIFT_RATIO: f32 = 0.035;
const MIN_LOCK_SHIFT_PX: usize = 36;
const MIN_OVERLAP: usize = 64;
const STATIC_ROW_DIFF_THRESHOLD: f32 = 2.5;
const PIXEL_TOLERANCE_L1: i32 = 36;
const EDGE_PIXEL_TOLERANCE_L1: i32 = 60;
const EDGE_GRADIENT_THRESHOLD: i32 = 16;
const MOTION_DIFF_THRESHOLD: i32 = 18;
const MIN_MATCH_RATIO: f32 = 0.85;
const MIN_EDGE_MATCH_RATIO: f32 = 0.72;
const MIN_EDGE_SAMPLES: u32 = 20;
const MAX_MAD: f32 = 16.0;
const TOP_K: usize = 8;

/// Matches `curr` against `prev`.
/// Supports all 4 scroll directions (Down, Up, Right, Left).
/// If `locked` is `Direction::Unknown`, all 4 directions are evaluated and the strongest wins.
pub fn match_frames(prev: &RgbImage, curr: &RgbImage, locked: Direction) -> MatchOutcome {
    if prev.width != curr.width || prev.height != curr.height {
        return MatchOutcome::Gap;
    }

    if is_nearly_identical(prev, curr) {
        return MatchOutcome::Unchanged;
    }

    match locked {
        Direction::Down => match_vertical_dir(prev, curr, Direction::Down, MIN_SHIFT),
        Direction::Up => match_vertical_dir(prev, curr, Direction::Up, MIN_SHIFT),
        Direction::Right => match_horizontal_dir(prev, curr, Direction::Right, MIN_SHIFT),
        Direction::Left => match_horizontal_dir(prev, curr, Direction::Left, MIN_SHIFT),
        Direction::Unknown => {
            let min_v = ((prev.height as f32 * MIN_LOCK_SHIFT_RATIO) as usize).max(MIN_LOCK_SHIFT_PX);
            let min_h = ((prev.width as f32 * MIN_LOCK_SHIFT_RATIO) as usize).max(MIN_LOCK_SHIFT_PX);

            let candidates = [
                match_vertical_dir(prev, curr, Direction::Down, min_v),
                match_vertical_dir(prev, curr, Direction::Up, min_v),
                match_horizontal_dir(prev, curr, Direction::Right, min_h),
                match_horizontal_dir(prev, curr, Direction::Left, min_h),
            ];

            let mut best: Option<MatchOutcome> = None;
            for c in candidates {
                if let MatchOutcome::Forward { confidence, delta, .. } = c {
                    let replace = match best {
                        None => true,
                        Some(MatchOutcome::Forward {
                            confidence: bc,
                            delta: bd,
                            ..
                        }) => confidence > bc + 0.02 || ((confidence - bc).abs() <= 0.02 && delta > bd),
                        _ => true,
                    };
                    if replace {
                        best = Some(c);
                    }
                }
            }
            best.unwrap_or(MatchOutcome::Gap)
        }
    }
}

fn is_nearly_identical(a: &RgbImage, b: &RgbImage) -> bool {
    let w = a.width;
    let h = a.height;
    let x0 = (w as f32 * 0.04) as usize;
    let x1 = (w as f32 * 0.96) as usize;
    let y0 = (h as f32 * 0.04) as usize;
    let y1 = (h as f32 * 0.96) as usize;
    let step_x = ((x1 - x0) / 32).max(1);
    let step_y = ((y1 - y0) / 32).max(1);

    let mut diff_sum: u64 = 0;
    let mut count: u64 = 0;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let (r1, g1, b1) = a.pixel(x, y);
            let (r2, g2, b2) = b.pixel(x, y);
            diff_sum += (r1 as i32 - r2 as i32).unsigned_abs() as u64
                + (g1 as i32 - g2 as i32).unsigned_abs() as u64
                + (b1 as i32 - b2 as i32).unsigned_abs() as u64;
            count += 1;
            x += step_x;
        }
        y += step_y;
    }
    count > 0 && (diff_sum as f32 / (count as f32 * 3.0)) < 1.8
}

pub(crate) fn detect_vertical_sticky(prev: &RgbImage, curr: &RgbImage) -> StickyMargins {
    let w = prev.width;
    let h = prev.height;
    let x0 = (w as f32 * 0.04) as usize;
    let x1 = (w as f32 * 0.96) as usize;
    let step_x = ((x1 - x0) / 48).max(1);

    let row_diff = |y: usize| -> f32 {
        let mut sum = 0u32;
        let mut cnt = 0u32;
        let mut x = x0;
        while x < x1 {
            let (r1, g1, b1) = prev.pixel(x, y);
            let (r2, g2, b2) = curr.pixel(x, y);
            sum += (r1 as i32 - r2 as i32).unsigned_abs()
                + (g1 as i32 - g2 as i32).unsigned_abs()
                + (b1 as i32 - b2 as i32).unsigned_abs();
            cnt += 1;
            x += step_x;
        }
        if cnt == 0 {
            0.0
        } else {
            sum as f32 / (cnt as f32 * 3.0)
        }
    };

    let max_top = (h as f32 * 0.45) as usize;
    let max_bottom = (h as f32 * 0.35) as usize;

    let mut top = 0usize;
    while top < max_top && row_diff(top) < STATIC_ROW_DIFF_THRESHOLD {
        top += 1;
    }

    let mut bottom = 0usize;
    while bottom < max_bottom && row_diff(h - 1 - bottom) < STATIC_ROW_DIFF_THRESHOLD {
        bottom += 1;
    }

    if top + bottom + MIN_OVERLAP + MIN_SHIFT >= h {
        return StickyMargins { start: 0, end: 0 };
    }
    StickyMargins {
        start: top,
        end: bottom,
    }
}

pub(crate) fn detect_horizontal_sticky(prev: &RgbImage, curr: &RgbImage) -> StickyMargins {
    let w = prev.width;
    let h = prev.height;
    let y0 = (h as f32 * 0.04) as usize;
    let y1 = (h as f32 * 0.96) as usize;
    let step_y = ((y1 - y0) / 48).max(1);

    let col_diff = |x: usize| -> f32 {
        let mut sum = 0u32;
        let mut cnt = 0u32;
        let mut y = y0;
        while y < y1 {
            let (r1, g1, b1) = prev.pixel(x, y);
            let (r2, g2, b2) = curr.pixel(x, y);
            sum += (r1 as i32 - r2 as i32).unsigned_abs()
                + (g1 as i32 - g2 as i32).unsigned_abs()
                + (b1 as i32 - b2 as i32).unsigned_abs();
            cnt += 1;
            y += step_y;
        }
        if cnt == 0 {
            0.0
        } else {
            sum as f32 / (cnt as f32 * 3.0)
        }
    };

    let max_left = (w as f32 * 0.40) as usize;
    let max_right = (w as f32 * 0.35) as usize;

    let mut left = 0usize;
    while left < max_left && col_diff(left) < STATIC_ROW_DIFF_THRESHOLD {
        left += 1;
    }

    let mut right = 0usize;
    while right < max_right && col_diff(w - 1 - right) < STATIC_ROW_DIFF_THRESHOLD {
        right += 1;
    }

    if left + right + MIN_OVERLAP + MIN_SHIFT >= w {
        return StickyMargins { start: 0, end: 0 };
    }
    StickyMargins {
        start: left,
        end: right,
    }
}

/// 1D signature per row/col: (mean_luma, mean_gradient).
fn compute_row_signatures(img: &RgbImage, y0: usize, y1: usize, x0: usize, x1: usize) -> Vec<(f32, f32)> {
    let step_x = ((x1 - x0) / 64).max(1);
    let mut sigs = Vec::with_capacity(y1 - y0);
    for y in y0..y1 {
        let mut luma_sum = 0u32;
        let mut grad_sum = 0u32;
        let mut cnt = 0u32;
        let mut prev_luma = img.luma(x0, y);
        let mut x = x0;
        while x < x1 {
            let l = img.luma(x, y);
            luma_sum += l as u32;
            grad_sum += (l as i32 - prev_luma as i32).unsigned_abs();
            prev_luma = l;
            cnt += 1;
            x += step_x;
        }
        let inv = 1.0 / cnt.max(1) as f32;
        sigs.push((luma_sum as f32 * inv, grad_sum as f32 * inv));
    }
    sigs
}

fn compute_col_signatures(img: &RgbImage, x0: usize, x1: usize, y0: usize, y1: usize) -> Vec<(f32, f32)> {
    let step_y = ((y1 - y0) / 64).max(1);
    let mut sigs = Vec::with_capacity(x1 - x0);
    for x in x0..x1 {
        let mut luma_sum = 0u32;
        let mut grad_sum = 0u32;
        let mut cnt = 0u32;
        let mut prev_luma = img.luma(x, y0);
        let mut y = y0;
        while y < y1 {
            let l = img.luma(x, y);
            luma_sum += l as u32;
            grad_sum += (l as i32 - prev_luma as i32).unsigned_abs();
            prev_luma = l;
            cnt += 1;
            y += step_y;
        }
        let inv = 1.0 / cnt.max(1) as f32;
        sigs.push((luma_sum as f32 * inv, grad_sum as f32 * inv));
    }
    sigs
}

fn top_k_1d_shifts(
    sig_a: &[(f32, f32)],
    sig_b: &[(f32, f32)],
    min_shift: usize,
    max_shift: usize,
) -> Vec<usize> {
    let n = sig_a.len();
    let mut scored: Vec<(usize, f32)> = Vec::new();
    let mut shift = min_shift;
    while shift <= max_shift {
        let overlap = n - shift;
        let sample_step = (overlap / 64).max(1);
        let mut err = 0.0f32;
        let mut cnt = 0u32;
        let mut i = 0usize;
        while i < overlap {
            let (m1, g1) = sig_a[shift + i];
            let (m2, g2) = sig_b[i];
            err += (m1 - m2).abs() * 0.6 + (g1 - g2).abs() * 3.0;
            cnt += 1;
            i += sample_step;
        }
        if cnt > 0 {
            scored.push((shift, err / cnt as f32));
        }
        shift += 2;
    }
    scored.sort_by(|a, b| a.1.total_cmp(&b.1));
    scored.into_iter().take(TOP_K).map(|(s, _)| s).collect()
}

fn verify_vertical_shift(
    prev: &RgbImage,
    curr: &RgbImage,
    roi_top: usize,
    roi_bottom: usize,
    x0: usize,
    x1: usize,
    dy: usize,
) -> (f32, f32) {
    let overlap = (roi_bottom - roi_top).saturating_sub(dy);
    if overlap < MIN_OVERLAP {
        return (0.0, 255.0);
    }
    let step_y = (overlap / 32).max(1);
    let step_x = ((x1 - x0) / 48).max(1);

    let mut matched = 0u32;
    let mut total = 0u32;
    let mut diff_sum = 0u64;
    let mut non_flat = 0u32;

    let mut i = 0usize;
    while i < overlap {
        let py = roi_top + dy + i;
        let cy = roi_top + i;
        let mut x = x0;
        let mut prev_l = prev.luma(x0, py) as i32;
        while x < x1 {
            let (r1, g1, b1) = prev.pixel(x, py);
            let (r2, g2, b2) = curr.pixel(x, cy);
            let d = (r1 as i32 - r2 as i32).abs()
                + (g1 as i32 - g2 as i32).abs()
                + (b1 as i32 - b2 as i32).abs();
            if d < PIXEL_TOLERANCE_L1 {
                matched += 1;
            }
            let l = ((r1 as i32 * 77) + (g1 as i32 * 150) + (b1 as i32 * 29)) >> 8;
            if (l - prev_l).abs() >= 10 {
                non_flat += 1;
            }
            prev_l = l;
            diff_sum += d as u64;
            total += 1;
            x += step_x;
        }
        i += step_y;
    }
    if total == 0 || non_flat < 8 {
        return (0.0, 255.0);
    }
    let ratio = matched as f32 / total as f32;
    let mad = diff_sum as f32 / (total as f32 * 3.0);
    (ratio, mad)
}

fn verify_horizontal_shift(
    prev: &RgbImage,
    curr: &RgbImage,
    roi_left: usize,
    roi_right: usize,
    y0: usize,
    y1: usize,
    dx: usize,
) -> (f32, f32) {
    let overlap = (roi_right - roi_left).saturating_sub(dx);
    if overlap < MIN_OVERLAP {
        return (0.0, 255.0);
    }
    let step_x = (overlap / 32).max(1);
    let step_y = ((y1 - y0) / 48).max(1);

    let mut matched = 0u32;
    let mut total = 0u32;
    let mut diff_sum = 0u64;
    let mut non_flat = 0u32;

    let mut i = 0usize;
    while i < overlap {
        let px = roi_left + dx + i;
        let cx = roi_left + i;
        let mut y = y0;
        let mut prev_l = prev.luma(px, y0) as i32;
        while y < y1 {
            let (r1, g1, b1) = prev.pixel(px, y);
            let (r2, g2, b2) = curr.pixel(cx, y);
            let d = (r1 as i32 - r2 as i32).abs()
                + (g1 as i32 - g2 as i32).abs()
                + (b1 as i32 - b2 as i32).abs();
            if d < PIXEL_TOLERANCE_L1 {
                matched += 1;
            }
            let l = ((r1 as i32 * 77) + (g1 as i32 * 150) + (b1 as i32 * 29)) >> 8;
            if (l - prev_l).abs() >= 10 {
                non_flat += 1;
            }
            prev_l = l;
            diff_sum += d as u64;
            total += 1;
            y += step_y;
        }
        i += step_x;
    }
    if total == 0 || non_flat < 8 {
        return (0.0, 255.0);
    }
    let ratio = matched as f32 / total as f32;
    let mad = diff_sum as f32 / (total as f32 * 3.0);
    (ratio, mad)
}

/// Motion-masked foreground verification:
/// Only scores pixels that BOTH have strong local edge gradient AND actually changed
/// between `prev` and `curr` at the same screen coordinate. This automatically ignores
/// stationary wallpapers, fixed dock bars, and screen watermarks.
fn verify_vertical_edges(
    prev: &RgbImage,
    curr: &RgbImage,
    roi_top: usize,
    roi_bottom: usize,
    x0: usize,
    x1: usize,
    dy: usize,
) -> (f32, u32) {
    let overlap = (roi_bottom - roi_top).saturating_sub(dy);
    if overlap < MIN_OVERLAP {
        return (0.0, 0);
    }
    let step_y = (overlap / 44).max(2);
    let step_x = ((x1 - x0) / 56).max(2);

    let mut matched = 0u32;
    let mut edge_total = 0u32;

    let mut i = 1usize;
    while i + 1 < overlap {
        let py = roi_top + dy + i;
        let cy = roi_top + i;
        let mut x = x0 + 2;
        while x + 2 < x1 {
            // Skip pixels that did not move at this screen coordinate (static wallpaper/watermark/dock)
            let (pr, pg, pb) = prev.pixel(x, py);
            let (sr, sg, sb) = curr.pixel(x, py);
            let static_diff = (pr as i32 - sr as i32).abs()
                + (pg as i32 - sg as i32).abs()
                + (pb as i32 - sb as i32).abs();
            if static_diff >= MOTION_DIFF_THRESHOLD {
                let l = prev.luma(x, py) as i32;
                let gx = (l - prev.luma(x - 2, py) as i32).abs();
                let gy = (l - prev.luma(x, py - 1) as i32).abs();
                if gx + gy >= EDGE_GRADIENT_THRESHOLD {
                    let (r2, g2, b2) = curr.pixel(x, cy);
                    let d = (pr as i32 - r2 as i32).abs()
                        + (pg as i32 - g2 as i32).abs()
                        + (pb as i32 - b2 as i32).abs();
                    if d < EDGE_PIXEL_TOLERANCE_L1 {
                        matched += 1;
                    }
                    edge_total += 1;
                }
            }
            x += step_x;
        }
        i += step_y;
    }
    if edge_total == 0 {
        (0.0, 0)
    } else {
        (matched as f32 / edge_total as f32, edge_total)
    }
}

fn verify_horizontal_edges(
    prev: &RgbImage,
    curr: &RgbImage,
    roi_left: usize,
    roi_right: usize,
    y0: usize,
    y1: usize,
    dx: usize,
) -> (f32, u32) {
    let overlap = (roi_right - roi_left).saturating_sub(dx);
    if overlap < MIN_OVERLAP {
        return (0.0, 0);
    }
    let step_x = (overlap / 44).max(2);
    let step_y = ((y1 - y0) / 56).max(2);

    let mut matched = 0u32;
    let mut edge_total = 0u32;

    let mut i = 1usize;
    while i + 1 < overlap {
        let px = roi_left + dx + i;
        let cx = roi_left + i;
        let mut y = y0 + 2;
        while y + 2 < y1 {
            // Skip stationary background/watermark/dock pixels
            let (pr, pg, pb) = prev.pixel(px, y);
            let (sr, sg, sb) = curr.pixel(px, y);
            let static_diff = (pr as i32 - sr as i32).abs()
                + (pg as i32 - sg as i32).abs()
                + (pb as i32 - sb as i32).abs();
            if static_diff >= MOTION_DIFF_THRESHOLD {
                let l = prev.luma(px, y) as i32;
                let gx = (l - prev.luma(px - 1, y) as i32).abs();
                let gy = (l - prev.luma(px, y - 2) as i32).abs();
                if gx + gy >= EDGE_GRADIENT_THRESHOLD {
                    let (r2, g2, b2) = curr.pixel(cx, y);
                    let d = (pr as i32 - r2 as i32).abs()
                        + (pg as i32 - g2 as i32).abs()
                        + (pb as i32 - b2 as i32).abs();
                    if d < EDGE_PIXEL_TOLERANCE_L1 {
                        matched += 1;
                    }
                    edge_total += 1;
                }
            }
            y += step_y;
        }
        i += step_x;
    }
    if edge_total == 0 {
        (0.0, 0)
    } else {
        (matched as f32 / edge_total as f32, edge_total)
    }
}

/// Coarse scan over motion-masked foreground pixels when 1D whole-frame signatures
/// are dominated by a static parallax wallpaper.
fn coarse_scan_horizontal_edges(
    a: &RgbImage,
    b: &RgbImage,
    roi_left: usize,
    roi_right: usize,
    y0: usize,
    y1: usize,
    min_shift: usize,
    max_shift: usize,
) -> Option<(usize, f32)> {
    let mut best: Option<(usize, f32)> = None;
    let step = ((max_shift - min_shift) / 48).max(8);
    let mut cand = min_shift;
    while cand <= max_shift {
        let (er, ec) = verify_horizontal_edges(a, b, roi_left, roi_right, y0, y1, cand);
        if ec >= MIN_EDGE_SAMPLES && er >= 0.55 {
            if best.map_or(true, |(_, ber)| er > ber) {
                best = Some((cand, er));
            }
        }
        cand += step;
    }
    let (center, _) = best?;
    let lo = center.saturating_sub(step).max(min_shift);
    let hi = (center + step).min(max_shift);
    let mut refined: Option<(usize, f32)> = None;
    for dx in (lo..=hi).step_by(2) {
        let (er, ec) = verify_horizontal_edges(a, b, roi_left, roi_right, y0, y1, dx);
        if ec >= MIN_EDGE_SAMPLES && er >= MIN_EDGE_MATCH_RATIO {
            if refined.map_or(true, |(_, ber)| er > ber) {
                refined = Some((dx, er));
            }
        }
    }
    refined
}

fn min_overlap_for(span: usize) -> usize {
    ((span as f32 * 0.22) as usize).max(MIN_OVERLAP)
}

fn find_best_vertical(
    a: &RgbImage,
    b: &RgbImage,
    roi_top: usize,
    roi_bottom: usize,
    x0: usize,
    x1: usize,
    min_shift: usize,
) -> Option<(usize, f32, f32)> {
    let roi_h = roi_bottom.saturating_sub(roi_top);
    let min_ov = min_overlap_for(roi_h);
    if roi_h <= min_shift + min_ov {
        return None;
    }
    let max_shift = roi_h - min_ov;
    let sig_a = compute_row_signatures(a, roi_top, roi_bottom, x0, x1);
    let sig_b = compute_row_signatures(b, roi_top, roi_bottom, x0, x1);
    let candidates = top_k_1d_shifts(&sig_a, &sig_b, min_shift, max_shift);

    let mut best: Option<(usize, f32, f32)> = None;
    let mut best_edge: Option<(usize, f32)> = None;
    for cand in candidates {
        let lo = cand.saturating_sub(2).max(min_shift);
        let hi = (cand + 2).min(max_shift);
        for dy in lo..=hi {
            let (ratio, mad) = verify_vertical_shift(a, b, roi_top, roi_bottom, x0, x1, dy);
            if ratio >= MIN_MATCH_RATIO && mad <= MAX_MAD {
                let replace = match best {
                    None => true,
                    Some((_, br, bm)) => mad < bm || ((mad - bm).abs() < 0.2 && ratio > br),
                };
                if replace {
                    best = Some((dy, ratio, mad));
                }
            } else if best.is_none() {
                let (er, ec) = verify_vertical_edges(a, b, roi_top, roi_bottom, x0, x1, dy);
                if ec >= MIN_EDGE_SAMPLES && er >= MIN_EDGE_MATCH_RATIO {
                    if best_edge.map_or(true, |(_, ber)| er > ber) {
                        best_edge = Some((dy, er));
                    }
                }
            }
        }
    }
    best.or_else(|| best_edge.map(|(dy, er)| (dy, er, 12.0)))
}

fn find_best_horizontal(
    a: &RgbImage,
    b: &RgbImage,
    roi_left: usize,
    roi_right: usize,
    y0: usize,
    y1: usize,
    min_shift: usize,
) -> Option<(usize, f32, f32)> {
    let roi_w = roi_right.saturating_sub(roi_left);
    let min_ov = min_overlap_for(roi_w);
    if roi_w <= min_shift + min_ov {
        return None;
    }
    let max_shift = roi_w - min_ov;
    let sig_a = compute_col_signatures(a, roi_left, roi_right, y0, y1);
    let sig_b = compute_col_signatures(b, roi_left, roi_right, y0, y1);
    let candidates = top_k_1d_shifts(&sig_a, &sig_b, min_shift, max_shift);

    let mut best: Option<(usize, f32, f32)> = None;
    let mut best_edge: Option<(usize, f32)> = None;
    for cand in candidates {
        let lo = cand.saturating_sub(2).max(min_shift);
        let hi = (cand + 2).min(max_shift);
        for dx in lo..=hi {
            let (ratio, mad) = verify_horizontal_shift(a, b, roi_left, roi_right, y0, y1, dx);
            if ratio >= MIN_MATCH_RATIO && mad <= MAX_MAD {
                let replace = match best {
                    None => true,
                    Some((_, br, bm)) => mad < bm || ((mad - bm).abs() < 0.2 && ratio > br),
                };
                if replace {
                    best = Some((dx, ratio, mad));
                }
            } else if best.is_none() {
                let (er, ec) = verify_horizontal_edges(a, b, roi_left, roi_right, y0, y1, dx);
                if ec >= MIN_EDGE_SAMPLES && er >= MIN_EDGE_MATCH_RATIO {
                    if best_edge.map_or(true, |(_, ber)| er > ber) {
                        best_edge = Some((dx, er));
                    }
                }
            }
        }
    }
    if best.is_some() {
        return best;
    }
    if let Some((dx, er)) = best_edge {
        return Some((dx, er, 12.0));
    }
    coarse_scan_horizontal_edges(a, b, roi_left, roi_right, y0, y1, min_shift, max_shift)
        .map(|(dx, er)| (dx, er, 12.0))
}

/// Direct narrow-window refinement between two keyframes around `approx_delta`,
/// eliminating accumulated frame-to-frame drift before panoramic blending.
pub fn refine_keyframe_delta(
    prev_kf: &RgbImage,
    curr_kf: &RgbImage,
    dir: Direction,
    approx_delta: usize,
) -> usize {
    if prev_kf.width != curr_kf.width || prev_kf.height != curr_kf.height {
        return approx_delta;
    }
    let window = 64usize;
    match dir {
        Direction::Down | Direction::Up => {
            let h = prev_kf.height;
            let min_ov = min_overlap_for(h);
            let max_shift = h.saturating_sub(min_ov);
            if approx_delta > max_shift {
                return approx_delta;
            }
            let (a, b) = if dir == Direction::Down {
                (prev_kf, curr_kf)
            } else {
                (curr_kf, prev_kf)
            };
            let x0 = (prev_kf.width as f32 * 0.04) as usize;
            let x1 = (prev_kf.width as f32 * 0.96) as usize;
            let lo = approx_delta.saturating_sub(window).max(MIN_SHIFT);
            let hi = (approx_delta + window).min(max_shift);
            let mut best: Option<(usize, f32, f32)> = None;
            for dy in lo..=hi {
                let (ratio, mad) = verify_vertical_shift(a, b, 0, h, x0, x1, dy);
                if ratio >= 0.80 && mad <= 18.0 {
                    let replace = match best {
                        None => true,
                        Some((_, br, bm)) => mad < bm || ((mad - bm).abs() < 0.2 && ratio > br),
                    };
                    if replace {
                        best = Some((dy, ratio, mad));
                    }
                }
            }
            best.map_or(approx_delta, |(d, _, _)| d)
        }
        Direction::Right | Direction::Left => {
            let w = prev_kf.width;
            let min_ov = min_overlap_for(w);
            let max_shift = w.saturating_sub(min_ov);
            if approx_delta > max_shift {
                return approx_delta;
            }
            let (a, b) = if dir == Direction::Right {
                (prev_kf, curr_kf)
            } else {
                (curr_kf, prev_kf)
            };
            let y0 = (prev_kf.height as f32 * 0.04) as usize;
            let y1 = (prev_kf.height as f32 * 0.96) as usize;
            let lo = approx_delta.saturating_sub(window).max(MIN_SHIFT);
            let hi = (approx_delta + window).min(max_shift);
            let mut best: Option<(usize, f32, f32)> = None;
            let mut best_edge: Option<(usize, f32)> = None;
            for dx in lo..=hi {
                let (ratio, mad) = verify_horizontal_shift(a, b, 0, w, y0, y1, dx);
                if ratio >= 0.80 && mad <= 18.0 {
                    let replace = match best {
                        None => true,
                        Some((_, br, bm)) => mad < bm || ((mad - bm).abs() < 0.2 && ratio > br),
                    };
                    if replace {
                        best = Some((dx, ratio, mad));
                    }
                } else if best.is_none() {
                    let (er, ec) = verify_horizontal_edges(a, b, 0, w, y0, y1, dx);
                    if ec >= MIN_EDGE_SAMPLES && er >= 0.68 {
                        if best_edge.map_or(true, |(_, ber)| er > ber) {
                            best_edge = Some((dx, er));
                        }
                    }
                }
            }
            best.map(|(d, _, _)| d)
                .or_else(|| best_edge.map(|(d, _)| d))
                .unwrap_or(approx_delta)
        }
        Direction::Unknown => approx_delta,
    }
}

fn match_vertical_dir(
    prev: &RgbImage,
    curr: &RgbImage,
    dir: Direction,
    min_shift: usize,
) -> MatchOutcome {
    let sticky = detect_vertical_sticky(prev, curr);
    let roi_top = sticky.start;
    let roi_bottom = prev.height - sticky.end;
    let x0 = (prev.width as f32 * 0.04) as usize;
    let x1 = (prev.width as f32 * 0.96) as usize;

    let (fwd_a, fwd_b) = if dir == Direction::Down {
        (prev, curr)
    } else {
        (curr, prev)
    };

    if let Some((dy, ratio, _)) =
        find_best_vertical(fwd_a, fwd_b, roi_top, roi_bottom, x0, x1, min_shift)
    {
        return MatchOutcome::Forward {
            direction: dir,
            delta: dy,
            sticky,
            confidence: ratio,
        };
    }

    // Check if the frame only moved slightly (< min_shift) — treat as Unchanged instead of false Gap.
    for small in [4usize, 8, 12] {
        if small < min_shift {
            let (r_fwd, m_fwd) = verify_vertical_shift(fwd_a, fwd_b, roi_top, roi_bottom, x0, x1, small);
            if r_fwd >= 0.82 && m_fwd <= 16.0 {
                return MatchOutcome::Unchanged;
            }
        }
    }

    if find_best_vertical(fwd_b, fwd_a, roi_top, roi_bottom, x0, x1, MIN_SHIFT).is_some() {
        return MatchOutcome::ScrolledBack;
    }

    MatchOutcome::Gap
}

fn match_horizontal_dir(
    prev: &RgbImage,
    curr: &RgbImage,
    dir: Direction,
    min_shift: usize,
) -> MatchOutcome {
    let mut sticky = detect_horizontal_sticky(prev, curr);
    // Guard against blank/gradient wallpaper edges being mistaken for a fixed sidebar:
    // require a real sidebar to be <= 22% width and have a crisp vertical separator edge.
    let max_bar = (prev.width as f32 * 0.22) as usize;
    if sticky.start > max_bar {
        sticky.start = 0;
    }
    if sticky.end > max_bar {
        sticky.end = 0;
    }
    let roi_left = sticky.start;
    let roi_right = prev.width - sticky.end;
    let y0 = (prev.height as f32 * 0.04) as usize;
    let y1 = (prev.height as f32 * 0.96) as usize;

    let (fwd_a, fwd_b) = if dir == Direction::Right {
        (prev, curr)
    } else {
        (curr, prev)
    };

    if let Some((dx, ratio, _)) =
        find_best_horizontal(fwd_a, fwd_b, roi_left, roi_right, y0, y1, min_shift)
    {
        return MatchOutcome::Forward {
            direction: dir,
            delta: dx,
            sticky,
            confidence: ratio,
        };
    }

    for small in [4usize, 8, 12] {
        if small < min_shift {
            let (r_fwd, m_fwd) = verify_horizontal_shift(fwd_a, fwd_b, roi_left, roi_right, y0, y1, small);
            if r_fwd >= 0.82 && m_fwd <= 16.0 {
                return MatchOutcome::Unchanged;
            }
        }
    }

    if find_best_horizontal(fwd_b, fwd_a, roi_left, roi_right, y0, y1, MIN_SHIFT).is_some() {
        return MatchOutcome::ScrolledBack;
    }

    MatchOutcome::Gap
}
