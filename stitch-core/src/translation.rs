use crate::frame::RgbImage;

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
        Self {
            width: w,
            height: h,
            luma,
        }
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

    fn candidates(&self, anchors: &[(i32, i32, [i16; 8])], axial: bool) -> Vec<Point> {
        let mut votes = std::collections::HashMap::<(i32, i32), usize>::new();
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
    let mut best = (Point::default(), 0.0);
    let mut search = |seed: Point, radius: i32, axial: bool| {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let offset = Point {
                    x: seed.x + dx,
                    y: seed.y + dy,
                };
                if offset == Point::default() || (axial && offset.x != 0 && offset.y != 0) {
                    continue;
                }
                let Some(q) = samples.quality(offset, 2) else {
                    continue;
                };
                if q > best.1 + 0.002 {
                    best = (offset, q);
                }
            }
        }
        best.1
    };

    if search(previous, 3, false) >= 0.95 {
        return Registration::Moved(best.0);
    }
    let anchors = a.landmarks();
    for seed in b.candidates(&anchors, true) {
        if search(seed, SCALE, true) >= 0.95 {
            return Registration::Moved(best.0);
        }
    }
    for seed in b.candidates(&anchors, false) {
        if search(seed, SCALE, false) >= 0.95 {
            return Registration::Moved(best.0);
        }
    }
    if best.1 >= 0.78 {
        Registration::Moved(best.0)
    } else {
        Registration::Unmatched
    }
}
