use std::io;
use std::path::Path;

use crate::blender::{blend_horizontal, blend_vertical};
use crate::encoder::{write_horizontal_png, write_thumbnail_png, write_vertical_png};
use crate::frame::{CropInsets, RgbImage};
use crate::matcher::{match_frames, refine_keyframe_delta, Direction, MatchOutcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum PushStatus {
    FirstFrame = 1,
    Appended = 2,
    Unchanged = 3,
    ScrolledBack = 4,
    GapDetected = 5,
    InvalidFrame = -1,
}

#[derive(Debug, Clone, Copy)]
pub struct PushReport {
    pub status: PushStatus,
    pub direction: Direction,
    pub frame_count: usize,
    pub total_width: usize,
    pub total_height: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct FinishResult {
    pub width: usize,
    pub height: usize,
    pub frame_count: usize,
}

/// Two-stage panoramic stitching session supporting all 4 scroll directions:
/// Stage 1 (Capture): 30fps incremental tracking; stores sparse full keyframes (~55% stride)
///                    preserving generous ~45% overlap regions.
/// Stage 2 (Finish):  2D static-region masking + DP minimum-error seam + multi-band Laplacian
///                    pyramid blending so both regular apps and parallax/gradient screens stitch
///                    without hard seam lines.
pub struct StitchSession {
    insets: CropInsets,
    direction: Direction,
    last_frame: Option<RgbImage>,
    /// First full frame (untrimmed) for single-frame fallback and sticky-start extraction.
    first_frame: Option<RgbImage>,
    /// Keyframe dynamic-ROI images `(roi_image, delta_from_prev_keyframe)` in capture order.
    keyframes: Vec<(RgbImage, usize)>,
    /// Latest tracked frame not yet promoted to a keyframe.
    pending_frame: Option<RgbImage>,
    pending_delta: usize,
    sticky_start: usize,
    sticky_end: usize,
    frame_count: usize,
    total_width: usize,
    total_height: usize,
}

impl StitchSession {
    pub fn new(insets: CropInsets) -> Self {
        Self {
            insets,
            direction: Direction::Unknown,
            last_frame: None,
            first_frame: None,
            keyframes: Vec::new(),
            pending_frame: None,
            pending_delta: 0,
            sticky_start: 0,
            sticky_end: 0,
            frame_count: 0,
            total_width: 0,
            total_height: 0,
        }
    }

    pub fn push_rgba(
        &mut self,
        rgba: &[u8],
        src_w: usize,
        src_h: usize,
        row_stride: usize,
    ) -> PushReport {
        let Some(frame) = RgbImage::from_rgba_cropped(rgba, src_w, src_h, row_stride, self.insets)
        else {
            return self.report(PushStatus::InvalidFrame);
        };
        self.push_rgb(frame)
    }

    pub fn push_rgb(&mut self, frame: RgbImage) -> PushReport {
        let Some(prev) = self.last_frame.as_ref() else {
            self.total_width = frame.width;
            self.total_height = frame.height;
            self.first_frame = Some(frame.clone());
            self.last_frame = Some(frame);
            self.frame_count = 1;
            return self.report(PushStatus::FirstFrame);
        };

        match match_frames(prev, &frame, self.direction) {
            MatchOutcome::Unchanged => self.report(PushStatus::Unchanged),
            MatchOutcome::ScrolledBack => self.report(PushStatus::ScrolledBack),
            MatchOutcome::Gap => self.report(PushStatus::GapDetected),
            MatchOutcome::Forward {
                direction,
                delta,
                sticky,
                ..
            } => {
                if self.direction == Direction::Unknown {
                    self.direction = direction;
                    self.sticky_start = sticky.start;
                    self.sticky_end = sticky.end;
                    if let Some(first) = self.first_frame.as_ref() {
                        let roi0 = self.extract_roi(first);
                        self.keyframes.push((roi0, 0));
                    }
                }

                let roi_span = self.roi_span(&frame);
                // Keep ~45% overlap between consecutive keyframes for DP seam + multi-band blend.
                let keyframe_stride = ((roi_span as f32) * 0.55) as usize;

                if self.pending_delta > 0 && self.pending_delta + delta > ((roi_span as f32) * 0.85) as usize {
                    self.promote_pending();
                }

                self.pending_delta += delta;
                self.pending_frame = Some(frame.clone());

                if self.pending_delta >= keyframe_stride {
                    self.promote_pending();
                }

                self.last_frame = Some(frame);
                self.frame_count += 1;
                self.recompute_totals();
                self.report(PushStatus::Appended)
            }
        }
    }

    pub fn finish(&mut self, out_path: &Path, thumb_path: Option<&Path>) -> io::Result<FinishResult> {
        self.promote_pending();

        let Some(first) = self.first_frame.as_ref() else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "no frames captured"));
        };

        if self.keyframes.len() <= 1 {
            let strips = [first];
            let (w, h) = write_vertical_png(out_path, first.width, &strips)?;
            if let Some(tp) = thumb_path {
                let _ = write_thumbnail_png(tp, true, first.width, &strips);
            }
            return Ok(FinishResult {
                width: w,
                height: h,
                frame_count: self.frame_count,
            });
        }

        // Order keyframes from top->bottom (vertical) or left->right (horizontal)
        let ordered: Vec<(&RgbImage, usize)> = match self.direction {
            Direction::Up | Direction::Left => {
                // Reverse capture order; shift deltas so each entry holds delta from its left/top neighbor
                let n = self.keyframes.len();
                let mut v = Vec::with_capacity(n);
                v.push((&self.keyframes[n - 1].0, 0));
                for i in (0..(n - 1)).rev() {
                    let delta = self.keyframes[i + 1].1;
                    v.push((&self.keyframes[i].0, delta));
                }
                v
            }
            _ => self.keyframes.iter().map(|(img, d)| (img, *d)).collect(),
        };

        let is_horizontal = self.direction.is_horizontal();
        let body = if is_horizontal {
            blend_horizontal(&ordered)
        } else {
            blend_vertical(&ordered)
        }
        .ok_or_else(|| io::Error::new(io::ErrorKind::Other, "blend failed"))?;

        // Re-attach sticky header/footer (or left/right) from first & last frames along scroll axis
        let last = self.last_frame.as_ref().unwrap_or(first);
        let (start_src, end_src) = match self.direction {
            Direction::Up | Direction::Left => (last, first),
            _ => (first, last),
        };

        let mut parts: Vec<RgbImage> = Vec::with_capacity(3);
        if is_horizontal {
            // Note: body height may have been trimmed by 2D orthogonal static detection
            let out_h = body.height;
            let raw_refs: Vec<&RgbImage> = ordered.iter().map(|(f, _)| *f).collect();
            let (crop_top, _) = crate::blender::detect_orthogonal_vertical_static(&raw_refs);
            if self.sticky_start > 0 {
                parts.push(
                    start_src
                        .crop_cols(0, self.sticky_start)
                        .crop_rows(crop_top, crop_top + out_h),
                );
            }
            parts.push(body);
            if self.sticky_end > 0 {
                let x0 = end_src.width.saturating_sub(self.sticky_end);
                parts.push(
                    end_src
                        .crop_cols(x0, end_src.width)
                        .crop_rows(crop_top, crop_top + out_h),
                );
            }
            let refs: Vec<&RgbImage> = parts.iter().collect();
            let (w, h) = write_horizontal_png(out_path, out_h, &refs)?;
            if let Some(tp) = thumb_path {
                let _ = write_thumbnail_png(tp, false, out_h, &refs);
            }
            Ok(FinishResult {
                width: w,
                height: h,
                frame_count: self.frame_count,
            })
        } else {
            let out_w = body.width;
            if self.sticky_start > 0 {
                parts.push(start_src.crop_rows(0, self.sticky_start));
            }
            parts.push(body);
            if self.sticky_end > 0 {
                let y0 = end_src.height.saturating_sub(self.sticky_end);
                parts.push(end_src.crop_rows(y0, end_src.height));
            }
            let refs: Vec<&RgbImage> = parts.iter().collect();
            let (w, h) = write_vertical_png(out_path, out_w, &refs)?;
            if let Some(tp) = thumb_path {
                let _ = write_thumbnail_png(tp, true, out_w, &refs);
            }
            Ok(FinishResult {
                width: w,
                height: h,
                frame_count: self.frame_count,
            })
        }
    }

    fn extract_roi(&self, frame: &RgbImage) -> RgbImage {
        if self.direction.is_horizontal() {
            let x1 = frame.width.saturating_sub(self.sticky_end).max(self.sticky_start + 1);
            frame.crop_cols(self.sticky_start, x1)
        } else {
            let y1 = frame.height.saturating_sub(self.sticky_end).max(self.sticky_start + 1);
            frame.crop_rows(self.sticky_start, y1)
        }
    }

    fn roi_span(&self, frame: &RgbImage) -> usize {
        if self.direction.is_horizontal() {
            frame.width.saturating_sub(self.sticky_start + self.sticky_end).max(1)
        } else {
            frame.height.saturating_sub(self.sticky_start + self.sticky_end).max(1)
        }
    }

    fn promote_pending(&mut self) {
        let Some(frame) = self.pending_frame.take() else {
            self.pending_delta = 0;
            return;
        };
        let approx_delta = self.pending_delta;
        self.pending_delta = 0;
        if approx_delta == 0 {
            return;
        }
        let roi = self.extract_roi(&frame);
        let exact_delta = if let Some((prev_kf, _)) = self.keyframes.last() {
            refine_keyframe_delta(prev_kf, &roi, self.direction, approx_delta)
        } else {
            approx_delta
        };
        self.keyframes.push((roi, exact_delta));
    }

    fn recompute_totals(&mut self) {
        let Some(first) = self.first_frame.as_ref() else {
            return;
        };
        let sum_deltas: usize = self.keyframes.iter().skip(1).map(|(_, d)| *d).sum();
        if self.direction.is_horizontal() {
            self.total_width = first.width + sum_deltas + self.pending_delta;
            self.total_height = first.height;
        } else {
            self.total_width = first.width;
            self.total_height = first.height + sum_deltas + self.pending_delta;
        }
    }

    fn report(&self, status: PushStatus) -> PushReport {
        PushReport {
            status,
            direction: self.direction,
            frame_count: self.frame_count,
            total_width: self.total_width,
            total_height: self.total_height,
        }
    }
}
