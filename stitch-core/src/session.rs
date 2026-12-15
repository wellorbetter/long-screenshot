use std::io;
use std::path::Path;
use std::sync::Arc;

use crate::blender::{blend_horizontal, blend_vertical};
use crate::encoder::{horizontal_png, vertical_png, write_thumbnail_png};
use crate::frame::{CropInsets, RgbImage};
use crate::matcher::{
    detect_horizontal_sticky, detect_vertical_sticky, match_frames, Direction, MatchOutcome,
    StickyMargins,
};
use crate::translation::{refine_translation, register, Point, Registration, Signature};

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

#[derive(Clone)]
pub(crate) struct Placement {
    pub origin: Point,
    pub image: Arc<RgbImage>,
}

#[derive(Default)]
struct FixedEdges(Option<StickyMargins>);

impl FixedEdges {
    fn observe(&mut self, margins: StickyMargins) {
        self.0 = Some(match self.0 {
            Some(old) => StickyMargins {
                start: old.start.min(margins.start),
                end: old.end.min(margins.end),
            },
            None => margins,
        });
    }

    // For 2D output only remove sizeable fixed chrome. Very thin coincident
    // borders might belong to the draggable content.
    fn for_canvas(&self, span: usize) -> StickyMargins {
        let margins = self.margins();
        let minimum = (span / 40).max(20);
        StickyMargins {
            start: if margins.start >= minimum {
                margins.start
            } else {
                0
            },
            end: if margins.end >= minimum {
                margins.end
            } else {
                0
            },
        }
    }

    fn margins(&self) -> StickyMargins {
        self.0.unwrap_or(StickyMargins { start: 0, end: 0 })
    }
}

/// Tracks signed viewport coordinates. Keep intermediate keyframes to bridge
/// motion and retain the previous endpoint whenever the user changes direction.
pub struct StitchSession {
    insets: CropInsets,
    frames: Vec<Placement>,
    current: Option<(Placement, Signature)>,
    low: Point,
    high: Point,
    velocity: Point,
    direction: Direction,
    frame_count: usize,
    vertical_edges: FixedEdges,
    horizontal_edges: FixedEdges,
    has_parallax: bool,
    partial: bool,
}

impl StitchSession {
    pub fn new(insets: CropInsets) -> Self {
        Self {
            insets,
            frames: Vec::new(),
            current: None,
            low: Point::default(),
            high: Point::default(),
            velocity: Point::default(),
            direction: Direction::Unknown,
            frame_count: 0,
            vertical_edges: FixedEdges::default(),
            horizontal_edges: FixedEdges::default(),
            has_parallax: false,
            partial: false,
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
        let signature = Signature::new(&frame);
        let Some((previous, previous_signature)) = self.current.as_ref() else {
            let placement = Placement {
                origin: Point::default(),
                image: Arc::new(frame),
            };
            self.frames.push(placement.clone());
            self.current = Some((placement, signature));
            self.frame_count = 1;
            return self.report(PushStatus::FirstFrame);
        };
        let reference = &previous.image;
        if (reference.width, reference.height) != (frame.width, frame.height) {
            return self.report(PushStatus::InvalidFrame);
        }

        let vertical = previous_signature.vertical_shift(&signature);
        let motion = match vertical {
            Some(y) => Registration::Moved(Point { x: 0, y }),
            None => register(
                reference,
                &frame,
                previous_signature,
                &signature,
                self.velocity,
            ),
        };
        let mut delta = match motion {
            Registration::Still => return self.report(PushStatus::Unchanged),
            Registration::Moved(delta) => delta,
            Registration::Unmatched => match match_frames(reference, &frame, Direction::Unknown) {
                MatchOutcome::Forward {
                    direction,
                    delta,
                    confidence,
                    sticky,
                } if confidence >= 0.9 => {
                    let span = if direction.is_vertical() { frame.height } else { frame.width };
                    let d = delta as i32;
                    let guess = match direction {
                        Direction::Left => Point { x: -d, y: 0 },
                        Direction::Right => Point { x: d, y: 0 },
                        Direction::Up => Point { x: 0, y: -d },
                        Direction::Down => Point { x: 0, y: d },
                        Direction::Unknown => unreachable!(),
                    };
                    if let Some(exact) = refine_translation(reference, &frame, guess, sticky) {
                        exact
                    } else if self.has_parallax || (self.frame_count == 1 && delta <= span / 2) {
                        // A narrow strip of bubble edges can masquerade as a horizontal
                        // pan. Require majority overlap to infer parallax without refinement.
                        // A stationary wallpaper can obscure translation, but
                        // a single bad frame must not switch an active session.
                        self.has_parallax = true;
                        guess
                    } else {
                        return self.report(PushStatus::GapDetected);
                    }
                }
                MatchOutcome::Unchanged => return self.report(PushStatus::Unchanged),
                _ => return self.report(PushStatus::GapDetected),
            },
        };

        let last = self.frames.last().unwrap();
        let large_jump = delta.x.unsigned_abs() as usize > frame.width / 3
            || delta.y.unsigned_abs() as usize > frame.height / 3;
        if vertical.is_none() && large_jump && !self.has_parallax && last.origin != previous.origin {
            // Overscroll can stretch the previous frame so a repeated list
            // row looks like a match farther away. Confirm large jumps from
            // a retained viewport before committing any new image area.
            let from_last = Point {
                x: previous.origin.x - last.origin.x,
                y: previous.origin.y - last.origin.y,
            };
            let guess = Point {
                x: from_last.x + self.velocity.x,
                y: from_last.y + self.velocity.y,
            };
            let last_signature = Signature::new(&last.image);
            if let Registration::Moved(checked) =
                register(&last.image, &frame, &last_signature, &signature, guess)
            {
                delta = Point {
                    x: checked.x - from_last.x,
                    y: checked.y - from_last.y,
                };
            }
        }

        if delta.x == 0 && previous_signature.layout_only(&signature, delta.y) {
            return self.report(PushStatus::GapDetected);
        }

        let origin = Point {
            x: previous.origin.x + delta.x,
            y: previous.origin.y + delta.y,
        };
        let reversed = self.velocity.x * delta.x < 0 || self.velocity.y * delta.y < 0;
        let turned =
            (self.velocity.x == 0) != (delta.x == 0) || (self.velocity.y == 0) != (delta.y == 0);
        if delta.y != 0 && (origin.y - last.origin.y).abs() >= 64 {
            self.vertical_edges
                .observe(detect_vertical_sticky(&last.image, &frame));
        }
        if delta.x != 0 && (origin.x - last.origin.x).abs() >= 64 {
            self.horizontal_edges
                .observe(detect_horizontal_sticky(&last.image, &frame));
        }
        let far = (origin.x - last.origin.x).unsigned_abs() as usize >= frame.width * 2 / 5
            || (origin.y - last.origin.y).unsigned_abs() as usize >= frame.height * 2 / 5;
        let inside = origin.x >= self.low.x
            && origin.x <= self.high.x
            && origin.y >= self.low.y
            && origin.y <= self.high.y;
        let straight =
            self.low.x == self.high.x && delta.x == 0 || self.low.y == self.high.y && delta.y == 0;

        let big_step = delta.x.unsigned_abs() as usize >= frame.width / 3
            || delta.y.unsigned_abs() as usize >= frame.height / 3;
        if reversed || turned || big_step {
            let previous_inside = straight
                && (previous.origin.x > self.low.x && previous.origin.x < self.high.x
                    || previous.origin.y > self.low.y && previous.origin.y < self.high.y);
            if !previous_inside && last.origin != previous.origin {
                self.frames.push(previous.clone());
            }
        }

        let placed = Placement {
            origin,
            image: Arc::new(frame),
        };
        if far && !(straight && inside) && self.frames.last().unwrap().origin != origin {
            self.frames.push(placed.clone());
        }

        self.current = Some((placed, signature));
        self.velocity = delta;
        self.direction = if delta.x.abs() > delta.y.abs() {
            if delta.x > 0 {
                Direction::Right
            } else {
                Direction::Left
            }
        } else if delta.y > 0 {
            Direction::Down
        } else {
            Direction::Up
        };
        if straight && inside {
            return self.report(PushStatus::ScrolledBack);
        }
        self.low.x = self.low.x.min(origin.x);
        self.low.y = self.low.y.min(origin.y);
        self.high.x = self.high.x.max(origin.x);
        self.high.y = self.high.y.max(origin.y);
        self.frame_count += 1;
        self.report(PushStatus::Appended)
    }

    pub fn finish(
        &mut self,
        out_path: &Path,
        thumb_path: Option<&Path>,
    ) -> io::Result<FinishResult> {
        let Some((last, _)) = self.current.as_ref() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no frames captured",
            ));
        };
        if self.frames.last().unwrap().origin != last.origin {
            self.frames.push(last.clone());
        }

        let receipt = format!(
            r#"{{"version":1,"frames":{},"extent":[{},{},{},{}],"partial":{}}}"#,
            self.frame_count, self.low.x, self.low.y, self.high.x, self.high.y, self.partial
        );
        let (width, height) = if self.low.x != self.high.x && self.low.y != self.high.y {
            crate::encoder::write_canvas_png(
                out_path,
                thumb_path,
                &self.frames,
                (self.low, self.high),
                &receipt,
                self.horizontal_edges.for_canvas(last.image.width),
                self.vertical_edges.for_canvas(last.image.height),
            )?
        } else if self.low != self.high {
            self.finish_axis(out_path, thumb_path, &receipt)?
        } else {
            let strips = [self.frames[0].image.as_ref()];
            let width = strips[0].width;
            if let Some(path) = thumb_path {
                let _ = write_thumbnail_png(path, true, width, &strips);
            }
            vertical_png(out_path, width, &strips, Some(&receipt))?
        };
        Ok(FinishResult {
            width,
            height,
            frame_count: self.frame_count,
        })
    }

    fn finish_axis(
        &self,
        out_path: &Path,
        thumb_path: Option<&Path>,
        receipt: &str,
    ) -> io::Result<(usize, usize)> {
        let horizontal = self.low.x != self.high.x;
        let coordinate = |p: &Placement| if horizontal { p.origin.x } else { p.origin.y };
        let mut frames: Vec<_> = self.frames.iter().collect();
        frames.sort_by_key(|p| coordinate(p));
        frames.dedup_by_key(|p| coordinate(p));
        let first = &frames[0].image;
        let last = &frames.last().unwrap().image;
        let margins = if horizontal {
            self.horizontal_edges
                .0
                .unwrap_or_else(|| detect_horizontal_sticky(first, last))
        } else {
            // A short drag can finish before the first edge observation.
            self.vertical_edges
                .0
                .unwrap_or_else(|| detect_vertical_sticky(first, last))
        };
        let span = if horizontal {
            first.width
        } else {
            first.height
        };
        let crop = |image: &RgbImage, start, end| {
            if horizontal {
                image.crop_cols(start, end)
            } else {
                image.crop_rows(start, end)
            }
        };
        let end = span - margins.end;
        let mut strips = Vec::new();
        if self.has_parallax {
            let body: Vec<_> = frames
                .iter()
                .map(|frame| crop(&frame.image, margins.start, end))
                .collect();
            let ordered: Vec<_> = body
                .iter()
                .enumerate()
                .map(|(i, image)| {
                    let delta = if i == 0 {
                        0
                    } else {
                        (coordinate(frames[i]) - coordinate(frames[i - 1])) as usize
                    };
                    (image, delta)
                })
                .collect();
            let blended = if horizontal {
                blend_horizontal(&ordered)
            } else {
                blend_vertical(&ordered)
            };
            if let Some(body) = blended {
                if horizontal {
                    let refs: Vec<_> = ordered.iter().map(|(f, _)| *f).collect();
                    let (top, _) = crate::blender::detect_orthogonal_vertical_static(&refs);
                    if margins.start > 0 {
                        strips
                            .push(crop(first, 0, margins.start).crop_rows(top, top + body.height));
                    }
                    if margins.end > 0 {
                        strips.push(crop(last, end, span).crop_rows(top, top + body.height));
                    }
                } else {
                    if margins.start > 0 {
                        strips.push(crop(first, 0, margins.start));
                    }
                    if margins.end > 0 {
                        strips.push(crop(last, end, span));
                    }
                }
                strips.insert(usize::from(margins.start > 0), body);
            }
        }
        if strips.is_empty() {
            strips.push(crop(first, 0, end));
            for pair in frames.windows(2) {
                let delta = (coordinate(pair[1]) - coordinate(pair[0])) as usize;
                strips.push(crop(
                    &pair[1].image,
                    end.saturating_sub(delta).max(margins.start),
                    end,
                ));
            }
            if margins.end > 0 {
                strips.push(crop(last, end, span));
            }
        }
        let refs: Vec<_> = strips.iter().collect();
        let orthogonal = if horizontal {
            strips[0].height
        } else {
            strips[0].width
        };
        if let Some(path) = thumb_path {
            let _ = write_thumbnail_png(path, !horizontal, orthogonal, &refs);
        }
        if horizontal {
            horizontal_png(out_path, orthogonal, &refs, Some(receipt))
        } else {
            vertical_png(out_path, orthogonal, &refs, Some(receipt))
        }
    }

    fn report(&mut self, status: PushStatus) -> PushReport {
        self.partial = matches!(status, PushStatus::GapDetected | PushStatus::InvalidFrame);
        let first = self.frames.first();
        PushReport {
            status,
            direction: self.direction,
            frame_count: self.frame_count,
            total_width: first.map_or(0, |f| f.image.width + (self.high.x - self.low.x) as usize),
            total_height: first.map_or(0, |f| f.image.height + (self.high.y - self.low.y) as usize),
        }
    }
}
