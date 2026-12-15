use std::collections::HashMap;

use crate::frame::RgbImage;
use crate::matcher::StickyMargins;

const SCALE: i32 = 8;
const PATCH: [(i32, i32); 8] = [
    (-3, -3),
    (0, -3),
    (3, -3),
    (-3, 0),
    (3, 0),
    (-3, 3),
    (0, 3),
    (3, 3),
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Point {
    pub x: i32,
    pub y: i32,
}

pub(crate) struct Signature {
    width: i32,
    height: i32,
    luma: Vec<i16>,
    rows: Vec<u64>,
    unique: HashMap<u64, i32>,
}

impl Signature {
    pub fn new(image: &RgbImage) -> Self {
        let w = image.width as i32 / SCALE;
        let h = image.height as i32 / SCALE;
        let mut luma = Vec::with_capacity((w * h) as usize);
        for y in 0..h as usize {
            for x in 0..w as usize {
                let cx = x * SCALE as usize + 1;
                let cy = y * SCALE as usize + 1;
                let mut sum = 0;
                for oy in [0, 2, 4, 6] {
                    for ox in [0, 2, 4, 6] {
                        sum += image.luma(cx + ox, cy + oy);
                    }
                }
                luma.push((sum / 16) as i16);
            }
        }
        // Only unique strips can distinguish two otherwise identical bubbles.
        // Skip screen edges where scroll indicators can transiently appear.
        let mut unique = HashMap::with_capacity(image.height);
        let mut lines = Vec::with_capacity(image.height);
        let inset = image.width / 24;
        for y in 0..image.height {
            let mut key = 0_u64;
            for x in (inset..image.width - inset).step_by((image.width / 80).max(1)) {
                let (r, g, b) = image.pixel(x, y);
                let pixel = u32::from_be_bytes([0, r, g, b]);
                key = key.wrapping_mul(16777619) ^ u64::from(pixel);
            }
            lines.push(key);
        }
        let mut rows = Vec::with_capacity(lines.len());
        for (y, band) in lines.windows(7).enumerate() {
            let key = band[0] ^ band[2].rotate_left(19) ^ band[6].rotate_left(41);
            rows.push(key);
            unique
                .entry(key)
                .and_modify(|v| *v = -1)
                .or_insert(y as i32);
        }
        Self {
            rows,
            unique,
            width: w,
            height: h,
            luma,
        }
    }

    pub fn vertical_shift(&self, next: &Self) -> Option<i32> {
        let mut votes = HashMap::new();
        let mut total = 0;
        for (key, &y) in &self.unique {
            if y < 0 {
                continue;
            }
            if let Some(&ny) = next.unique.get(key) {
                if ny >= 0 && ny != y {
                    *votes.entry(y - ny).or_insert(0) += 1;
                    total += 1;
                }
            }
        }
        votes
            .into_iter()
            .find_map(|(dy, n)| (n >= 12 && n * 4 >= total * 3).then_some(dy))
    }

    // Matching only the repeated layout while the identifying rows disagree
    // is evidence of a gap. Leave non-rigid and untextured images to the matcher.
    pub fn layout_only(&self, next: &Self, dy: i32) -> bool {
        let mut repeated = 0;
        let mut distinct = 0;
        let mut agreed = 0;
        for (y, key) in self.rows.iter().enumerate() {
            let Some(other) = next.rows.get((y as i32 - dy) as usize) else {
                continue;
            };
            if self.unique[key] >= 0 {
                if next.rows[y] == *key {
                    continue;
                }
                distinct += 1;
                if key == other {
                    agreed += 1;
                }
            } else if key == other {
                repeated += 1;
            }
        }
        repeated >= 12 && distinct >= 12 && agreed * 2 < distinct
    }

    #[inline]
    fn at(&self, x: i32, y: i32) -> i16 {
        self.luma[(y * self.width + x) as usize]
    }

    fn patch(&self, x: i32, y: i32) -> [i16; 8] {
        let center = self.at(x, y);
        PATCH.map(|(ox, oy)| self.at(x + ox, y + oy) - center)
    }

    fn landmarks(&self) -> Vec<(i32, i32, [i16; 8])> {
        let mut anchors = Vec::new();
        let w = self.width - 6;
        let h = self.height - 6;
        for row in 0..5 {
            for col in 0..4 {
                let mut best = (0, 0, [0; 8], 10);
                for y in (3 + h * row / 5..3 + h * (row + 1) / 5).step_by(2) {
                    for x in (3 + w * col / 4..3 + w * (col + 1) / 4).step_by(2) {
                        let p = self.patch(x, y);
                        let gx = (p[3] - p[4]).abs();
                        let gy = (p[1] - p[6]).abs();
                        let score = gx.min(gy) + gx.max(gy) / 4;
                        if score > best.3 {
                            best = (x, y, p, score);
                        }
                    }
                }
                if best.3 > 10 {
                    anchors.push((best.0, best.1, best.2));
                }
            }
        }
        anchors
    }

    fn axis_candidates(&self, next: &Self) -> Vec<Point> {
        let step_x = (self.width / 30).max(1) as usize;
        let step_y = (self.height / 60).max(1) as usize;
        let mut detail = Vec::new();
        for y in (1..self.height - 1).step_by(step_y) {
            for x in (1..self.width - 1).step_by(step_x) {
                let value = self.at(x, y);
                let contrast =
                    (value - self.at(x + 1, y)).abs() + (value - self.at(x, y + 1)).abs();
                if contrast > 12 && (value - next.at(x, y)).abs() > 6 {
                    detail.push((x, y, value));
                }
            }
        }

        let mut candidates = Vec::new();
        for horizontal in [false, true] {
            let span = if horizontal { self.width } else { self.height };
            let max_shift = span * 7 / 8;
            let mut shifts = Vec::new();
            for shift in -max_shift..=max_shift {
                if shift == 0 {
                    continue;
                }
                let mut error = 0i32;
                let mut support = 0i32;
                for &(x, y, value) in &detail {
                    let (nx, ny) = if horizontal {
                        (x - shift, y)
                    } else {
                        (x, y - shift)
                    };
                    if nx <= 0 || nx >= self.width - 1 || ny <= 0 || ny >= self.height - 1 {
                        continue;
                    }
                    let diff = (value - next.at(nx, ny)).abs();
                    error += diff.min(130) as i32;
                    support += 1;
                }
                if support >= 10 {
                    let cost =
                        (error as f32 / support as f32) + 12.0 * shift.abs() as f32 / span as f32;
                    shifts.push((shift, cost));
                }
            }
            shifts.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
            let mut selected: Vec<i32> = Vec::new();
            for (shift, _) in shifts {
                if selected
                    .iter()
                    .any(|&previous| (previous - shift).abs() <= 2)
                {
                    continue;
                }
                selected.push(shift);
                candidates.push(if horizontal {
                    Point {
                        x: shift * SCALE,
                        y: 0,
                    }
                } else {
                    Point {
                        x: 0,
                        y: shift * SCALE,
                    }
                });
                if selected.len() >= 5 {
                    break;
                }
            }
        }
        candidates
    }

    fn candidates(&self, anchors: &[(i32, i32, [i16; 8])], axial: bool) -> Vec<Point> {
        let mut votes = HashMap::<(i32, i32), usize>::new();
        for &(ax, ay, ref a) in anchors {
            let mut best = [(i16::MAX, 0, 0); 4];
            let mut consider = |x, y| {
                let center = self.at(x, y);
                let mut error = 0;
                for (i, (ox, oy)) in PATCH.into_iter().enumerate() {
                    error += (a[i] - (self.at(x + ox, y + oy) - center)).abs();
                    if error >= best[3].0 {
                        return;
                    }
                }
                let i = best.partition_point(|p| p.0 <= error);
                best[i..].rotate_right(1);
                best[i] = (error, x, y);
            };
            if axial {
                for x in 3..self.width - 3 {
                    consider(x, ay);
                }
                for y in 3..self.height - 3 {
                    if y != ay {
                        consider(ax, y);
                    }
                }
            } else {
                for y in 3..self.height - 3 {
                    for x in 3..self.width - 3 {
                        consider(x, y);
                    }
                }
            }
            for (err, x, y) in best {
                if err > 320 {
                    continue;
                }
                let delta = (ax - x, ay - y);
                if delta == (0, 0) {
                    continue;
                }
                let weight = 1 + (320 - err) as usize / 80;
                *votes.entry(delta).or_default() += weight;
            }
        }
        let mut candidates: Vec<_> = votes.into_iter().collect();
        candidates.sort_unstable_by_key(|&((x, y), count)| {
            (std::cmp::Reverse(count), x.abs() + y.abs(), x, y)
        });
        candidates
            .into_iter()
            .take(7)
            .map(|((x, y), _)| Point {
                x: x * SCALE,
                y: y * SCALE,
            })
            .collect()
    }
}

/// Score pixels that changed at their original screen position so stationary
/// chrome and a flat background do not vote for a translation.
struct Samples<'a> {
    before: &'a RgbImage,
    after: &'a RgbImage,
    points: Vec<(i32, i32, (u8, u8, u8), i32)>,
}

impl<'a> Samples<'a> {
    fn new(before: &'a RgbImage, after: &'a RgbImage) -> Self {
        let step_x = (before.width / 62).max(2);
        let step_y = (before.height / 86).max(2);
        let mut points = Vec::new();
        for y in (2..before.height - 2).step_by(step_y) {
            for x in (2 + (y % step_x)..before.width - 2).step_by(step_x) {
                let pixel = before.pixel(x, y);
                let stationary = difference(pixel, after.pixel(x, y));
                if stationary < 22 {
                    continue;
                }
                let texture = difference(pixel, before.pixel(x - 2, y))
                    + difference(pixel, before.pixel(x, y - 2))
                    + difference(pixel, before.pixel(x + 2, y))
                    + difference(pixel, before.pixel(x, y + 2));
                if texture >= 30 {
                    points.push((x as i32, y as i32, pixel, stationary.min(120)));
                }
            }
        }
        Self {
            before,
            after,
            points,
        }
    }

    fn quality(&self, offset: Point, step: usize) -> Option<f32> {
        let w = self.before.width as i32;
        let h = self.before.height as i32;
        if (w - offset.x.abs()) < w / 6 || (h - offset.y.abs()) < h / 6 {
            return None;
        }
        let mut good = 0;
        let mut samples = 0;
        for &(x, y, pixel, stationary) in self.points.iter().step_by(step) {
            let nx = x - offset.x;
            let ny = y - offset.y;
            if nx < 0 || nx >= w || ny < 0 || ny >= h {
                continue;
            }
            let d = difference(pixel, self.after.pixel(nx as usize, ny as usize));
            let weight = if stationary < 35 { 75 } else { 100 };
            good += weight * (100 - 2 * d.min(50)) / 100;
            // Fixed overlays where unrelated content entered the overlap should
            // contribute less than real moving foreground.
            samples += weight;
        }
        (samples >= 750).then(|| good as f32 / samples as f32)
    }
}

#[inline]
fn difference(a: (u8, u8, u8), b: (u8, u8, u8)) -> i32 {
    a.0.abs_diff(b.0) as i32 + a.1.abs_diff(b.1) as i32 + a.2.abs_diff(b.2) as i32
}

pub(crate) enum Registration {
    Still,
    Moved(Point),
    Unmatched,
}

/// Refine an axial estimate from the foreground matcher before treating it as
/// non-rigid motion. The original estimator is also useful for dense patterns.
pub(crate) fn refine_translation(
    before: &RgbImage,
    after: &RgbImage,
    guess: Point,
    sticky: StickyMargins,
) -> Option<Point> {
    let content = |frame: &RgbImage| {
        if guess.x == 0 {
            frame.crop_rows(sticky.start, frame.height - sticky.end)
        } else {
            frame.crop_cols(sticky.start, frame.width - sticky.end)
        }
    };
    let a = content(before);
    let b = content(after);
    let samples = Samples::new(&a, &b);
    let reverse = Samples::new(&b, &a);
    let mut best = None;
    for d in -3..=3 {
        let offset = if guess.x == 0 {
            Point {
                x: 0,
                y: guess.y + d,
            }
        } else {
            Point {
                x: guess.x + d,
                y: 0,
            }
        };
        let inverse = Point {
            x: -offset.x,
            y: -offset.y,
        };
        if let (Some(a), Some(b)) = (samples.quality(offset, 1), reverse.quality(inverse, 1)) {
            let agreement = a.min(b);
            if agreement >= 0.8 && best.is_none_or(|(_, score)| agreement > score) {
                best = Some((offset, agreement));
            }
        }
    }
    best.map(|(offset, _)| offset)
}

pub(crate) fn register(
    before: &RgbImage,
    after: &RgbImage,
    a: &Signature,
    b: &Signature,
    previous: Point,
) -> Registration {
    let samples = Samples::new(before, after);
    if samples.points.len() < 12 {
        return Registration::Still;
    }
    let reverse = Samples::new(after, before);
    let mut best = (Point::default(), 0.0f32, 0.0f32);
    let check = |offset: Point, best: &mut (Point, f32, f32)| {
        if offset == Point::default() {
            return;
        }
        let Some(forward) = samples.quality(offset, 2) else {
            return;
        };
        if forward < 0.75 {
            return;
        }
        let inverse = Point {
            x: -offset.x,
            y: -offset.y,
        };
        let Some(backward) = reverse.quality(inverse, 2) else {
            return;
        };
        let agreement = forward.min(backward);
        // Similar rows can align over a small overlap by accident. Prefer the
        // candidate with the wider overlap when there is similar evidence.
        let overlap_loss = offset.x.abs() as f32 / before.width as f32
            + offset.y.abs() as f32 / before.height as f32;
        let score = agreement - overlap_loss * 0.13;
        if score > best.2 + 0.002 {
            *best = (offset, agreement, score);
        }
    };

    for dy in -3..=3 {
        for dx in -3..=3 {
            check(
                Point {
                    x: previous.x + dx,
                    y: previous.y + dy,
                },
                &mut best,
            );
        }
    }
    if best.1 >= 0.95 {
        return Registration::Moved(best.0);
    }

    // Acceleration or a dropped frame can move beyond the narrow prediction.
    // Search a wider neighborhood on both axes before using global landmarks.
    let radius_x = previous.x.abs().clamp(20, 120);
    let radius_y = previous.y.abs().clamp(20, 120);
    for dx in previous.x - radius_x..=previous.x + radius_x {
        check(Point { x: dx, y: 0 }, &mut best);
    }
    for dy in previous.y - radius_y..=previous.y + radius_y {
        check(Point { x: 0, y: dy }, &mut best);
    }
    if best.1 >= 0.88 {
        return Registration::Moved(best.0);
    }

    for seed in a.axis_candidates(b) {
        for offset in -SCALE..=SCALE {
            check(
                if seed.x == 0 {
                    Point {
                        x: 0,
                        y: seed.y + offset,
                    }
                } else {
                    Point {
                        x: seed.x + offset,
                        y: 0,
                    }
                },
                &mut best,
            );
        }
    }
    if best.2 >= 0.87 {
        return Registration::Moved(best.0);
    }

    let anchors = a.landmarks();
    for axial in [true, false] {
        for seed in b.candidates(&anchors, axial) {
            for dy in -SCALE..=SCALE {
                for dx in -SCALE..=SCALE {
                    let offset = Point {
                        x: seed.x + dx,
                        y: seed.y + dy,
                    };
                    if !axial || offset.x == 0 || offset.y == 0 {
                        check(offset, &mut best);
                    }
                }
            }
        }
        if best.2 >= 0.87 {
            return Registration::Moved(best.0);
        }
    }

    if best.2 >= 0.76 {
        Registration::Moved(best.0)
    } else {
        Registration::Unmatched
    }
}
