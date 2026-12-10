/// Insets to crop from raw screen frames (e.g., status bar and navigation bar).
#[derive(Debug, Clone, Copy, Default)]
pub struct CropInsets {
    pub top: usize,
    pub bottom: usize,
    pub left: usize,
    pub right: usize,
}

/// Owned tightly-packed RGB24 image buffer (3 bytes per pixel).
#[derive(Debug, Clone)]
pub struct RgbImage {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl RgbImage {
    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Self {
        debug_assert_eq!(data.len(), width * height * 3);
        Self {
            width,
            height,
            data,
        }
    }

    /// Extracts an RGB24 frame from a raw RGBA8888 buffer (such as Android ImageReader),
    /// respecting `row_stride` and cropping `insets`.
    pub fn from_rgba_cropped(
        rgba: &[u8],
        src_w: usize,
        src_h: usize,
        row_stride: usize,
        insets: CropInsets,
    ) -> Option<Self> {
        if src_w == 0 || src_h == 0 || row_stride < src_w * 4 {
            return None;
        }
        if rgba.len() < row_stride * (src_h - 1) + src_w * 4 {
            return None;
        }
        let left = insets.left.min(src_w);
        let right = insets.right.min(src_w.saturating_sub(left));
        let top = insets.top.min(src_h);
        let bottom = insets.bottom.min(src_h.saturating_sub(top));

        let dst_w = src_w.saturating_sub(left + right);
        let dst_h = src_h.saturating_sub(top + bottom);
        if dst_w < 32 || dst_h < 32 {
            return None;
        }

        let mut data = Vec::with_capacity(dst_w * dst_h * 3);
        for y in top..(top + dst_h) {
            let row_start = y * row_stride + left * 4;
            let row = &rgba[row_start..row_start + dst_w * 4];
            for px in row.chunks_exact(4) {
                data.push(px[0]);
                data.push(px[1]);
                data.push(px[2]);
            }
        }
        Some(Self {
            width: dst_w,
            height: dst_h,
            data,
        })
    }

    #[inline]
    pub fn pixel(&self, x: usize, y: usize) -> (u8, u8, u8) {
        let idx = (y * self.width + x) * 3;
        (self.data[idx], self.data[idx + 1], self.data[idx + 2])
    }

    #[inline]
    pub fn luma(&self, x: usize, y: usize) -> u16 {
        let (r, g, b) = self.pixel(x, y);
        // Fast integer approximation of Rec.601 luma (0..255)
        ((r as u16 * 77) + (g as u16 * 150) + (b as u16 * 29)) >> 8
    }

    /// Crops a vertical slice `[y_start..y_end)` across full width.
    pub fn crop_rows(&self, y_start: usize, y_end: usize) -> Self {
        let ys = y_start.min(self.height);
        let ye = y_end.min(self.height).max(ys);
        let h = ye - ys;
        let row_bytes = self.width * 3;
        let data = self.data[ys * row_bytes..ye * row_bytes].to_vec();
        Self {
            width: self.width,
            height: h,
            data,
        }
    }

    /// Crops a horizontal slice `[x_start..x_end)` across full height.
    pub fn crop_cols(&self, x_start: usize, x_end: usize) -> Self {
        let xs = x_start.min(self.width);
        let xe = x_end.min(self.width).max(xs);
        let w = xe - xs;
        let mut data = Vec::with_capacity(w * self.height * 3);
        let src_row_bytes = self.width * 3;
        let xs_bytes = xs * 3;
        let w_bytes = w * 3;
        for y in 0..self.height {
            let start = y * src_row_bytes + xs_bytes;
            data.extend_from_slice(&self.data[start..start + w_bytes]);
        }
        Self {
            width: w,
            height: self.height,
            data,
        }
    }
}
