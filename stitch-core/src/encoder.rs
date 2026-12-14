use std::fs::File;
use std::io::{self, BufWriter};
use std::path::Path;

use crate::frame::RgbImage;

/// Streams vertically stacked RGB24 strips directly into a PNG file without
/// allocating a full stitched image in memory.
pub fn write_vertical_png(path: &Path, width: usize, strips: &[&RgbImage]) -> io::Result<(usize, usize)> {
    vertical_png(path, width, strips, None)
}

pub(crate) fn vertical_png(path: &Path, width: usize, strips: &[&RgbImage], receipt: Option<&str>) -> io::Result<(usize, usize)> {
    let total_h: usize = strips.iter().map(|s| s.height).sum();
    if width == 0 || total_h == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty image"));
    }

    let file = File::create(path)?;
    let writer = BufWriter::with_capacity(64 * 1024, file);
    let mut encoder = png::Encoder::new(writer, width as u32, total_h as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    if let Some(info) = receipt {
        encoder.add_text_chunk("LongScreenshot".into(), info.into()).map_err(to_io_err)?;
    }

    let mut png_writer = encoder.write_header().map_err(to_io_err)?;
    let mut stream = png_writer.stream_writer().map_err(to_io_err)?;

    for strip in strips {
        io::Write::write_all(&mut stream, &strip.data)?;
    }
    stream.finish().map_err(to_io_err)?;
    Ok((width, total_h))
}

/// Streams horizontally concatenated RGB24 strips row-by-row into a PNG file.
pub fn write_horizontal_png(path: &Path, height: usize, strips: &[&RgbImage]) -> io::Result<(usize, usize)> {
    horizontal_png(path, height, strips, None)
}

pub(crate) fn horizontal_png(path: &Path, height: usize, strips: &[&RgbImage], receipt: Option<&str>) -> io::Result<(usize, usize)> {
    let total_w: usize = strips.iter().map(|s| s.width).sum();
    if total_w == 0 || height == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty image"));
    }

    let file = File::create(path)?;
    let writer = BufWriter::with_capacity(64 * 1024, file);
    let mut encoder = png::Encoder::new(writer, total_w as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    if let Some(info) = receipt {
        encoder.add_text_chunk("LongScreenshot".into(), info.into()).map_err(to_io_err)?;
    }

    let mut png_writer = encoder.write_header().map_err(to_io_err)?;
    let mut stream = png_writer.stream_writer().map_err(to_io_err)?;

    let mut row_buf = Vec::with_capacity(total_w * 3);
    for y in 0..height {
        row_buf.clear();
        for strip in strips {
            let row_bytes = strip.width * 3;
            let start = y * row_bytes;
            row_buf.extend_from_slice(&strip.data[start..start + row_bytes]);
        }
        io::Write::write_all(&mut stream, &row_buf)?;
    }
    stream.finish().map_err(to_io_err)?;
    Ok((total_w, height))
}

/// Writes a compact thumbnail PNG (max width 320px, max height 640px) for the completion popup.
pub fn write_thumbnail_png(
    path: &Path,
    vertical: bool,
    primary_dim: usize,
    strips: &[&RgbImage],
) -> io::Result<()> {
    let (total_w, total_h) = if vertical {
        (primary_dim, strips.iter().map(|s| s.height).sum())
    } else {
        (strips.iter().map(|s| s.width).sum(), primary_dim)
    };
    if total_w == 0 || total_h == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty image"));
    }

    let max_w = 320.0f32;
    let max_h = 640.0f32;
    let scale = (max_w / total_w as f32).min(max_h / total_h as f32).min(1.0);
    let tw = ((total_w as f32 * scale).round() as usize).max(1);
    let th = ((total_h as f32 * scale).round() as usize).max(1);

    let mut out = vec![0u8; tw * th * 3];
    if vertical {
        // Precompute cumulative strip Y offsets
        let mut offsets = Vec::with_capacity(strips.len());
        let mut acc = 0usize;
        for s in strips {
            offsets.push((acc, acc + s.height));
            acc += s.height;
        }
        let mut strip_idx = 0usize;
        for ty in 0..th {
            let sy = ((ty as f32 / scale) as usize).min(total_h - 1);
            while strip_idx + 1 < offsets.len() && sy >= offsets[strip_idx].1 {
                strip_idx += 1;
            }
            let local_y = sy - offsets[strip_idx].0;
            let s = strips[strip_idx];
            for tx in 0..tw {
                let sx = ((tx as f32 / scale) as usize).min(total_w - 1);
                let (r, g, b) = s.pixel(sx, local_y);
                let dst = (ty * tw + tx) * 3;
                out[dst] = r;
                out[dst + 1] = g;
                out[dst + 2] = b;
            }
        }
    } else {
        let mut offsets = Vec::with_capacity(strips.len());
        let mut acc = 0usize;
        for s in strips {
            offsets.push((acc, acc + s.width));
            acc += s.width;
        }
        for ty in 0..th {
            let sy = ((ty as f32 / scale) as usize).min(total_h - 1);
            let mut strip_idx = 0usize;
            for tx in 0..tw {
                let sx = ((tx as f32 / scale) as usize).min(total_w - 1);
                while strip_idx + 1 < offsets.len() && sx >= offsets[strip_idx].1 {
                    strip_idx += 1;
                }
                let local_x = sx - offsets[strip_idx].0;
                let (r, g, b) = strips[strip_idx].pixel(local_x, sy);
                let dst = (ty * tw + tx) * 3;
                out[dst] = r;
                out[dst + 1] = g;
                out[dst + 2] = b;
            }
        }
    }

    let file = File::create(path)?;
    let writer = BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, tw as u32, th as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut png_writer = encoder.write_header().map_err(to_io_err)?;
    png_writer.write_image_data(&out).map_err(to_io_err)?;
    Ok(())
}

fn to_io_err(e: png::EncodingError) -> io::Error {
    io::Error::new(io::ErrorKind::Other, e.to_string())
}

/// Rasterize visited rectangles one row at a time. Transparent pixels mark
/// corners that never came into view, such as when the user makes an L turn.
pub(crate) fn write_canvas_png(
    path: &Path,
    thumb_path: Option<&Path>,
    frames: &[crate::session::Placement],
    bounds: (crate::translation::Point, crate::translation::Point),
    receipt: &str,
    horizontal: crate::matcher::StickyMargins,
    vertical: crate::matcher::StickyMargins,
) -> io::Result<(usize, usize)> {
    let (low, high) = bounds;
    let first = &frames[0].image;
    let view_w = first.width - horizontal.start - horizontal.end;
    let view_h = first.height - vertical.start - vertical.end;
    let width = (high.x - low.x) as usize + view_w;
    let height = (high.y - low.y) as usize + view_h;
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(path)?),
        width as u32,
        height as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.add_text_chunk("LongScreenshot".into(), receipt.into()).map_err(to_io_err)?;
    let mut writer = encoder.write_header().map_err(to_io_err)?;
    let mut stream = writer.stream_writer().map_err(to_io_err)?;

    let scale = (320.0 / width as f32).min(640.0 / height as f32).min(1.0);
    let thumb_w = ((width as f32 * scale).round() as usize).clamp(1, width);
    let thumb_h = ((height as f32 * scale).round() as usize).clamp(1, height);
    let mut thumb = Vec::with_capacity(thumb_w * thumb_h * 4);
    let mut next_thumb_row = 0;
    let mut row = vec![0; width * 4];
    for y in 0..height {
        row.fill(0);
        for frame in frames.iter().rev() {
            let x0 = (frame.origin.x - low.x) as usize;
            let y0 = (frame.origin.y - low.y) as usize;
            if y < y0 || y - y0 >= view_h {
                continue;
            }
            let start = ((y - y0 + vertical.start) * first.width + horizontal.start) * 3;
            let src = &frame.image.data[start..start + view_w * 3];
            for (dst, rgb) in row[x0 * 4..(x0 + view_w) * 4]
                .chunks_exact_mut(4)
                .zip(src.chunks_exact(3))
            {
                dst[..3].copy_from_slice(rgb);
                dst[3] = 255;
            }
        }
        io::Write::write_all(&mut stream, &row)?;
        if thumb_path.is_some()
            && next_thumb_row < thumb_h
            && y == next_thumb_row * height / thumb_h
        {
            for x in 0..thumb_w {
                let start = (x * width / thumb_w) * 4;
                thumb.extend_from_slice(&row[start..start + 4]);
            }
            next_thumb_row += 1;
        }
    }
    stream.finish().map_err(to_io_err)?;

    if let Some(path) = thumb_path {
        if let Ok(file) = File::create(path) {
            let mut encoder =
                png::Encoder::new(BufWriter::new(file), thumb_w as u32, thumb_h as u32);
            encoder.set_color(png::ColorType::Rgba);
            if let Ok(mut writer) = encoder.write_header() {
                let _ = writer.write_image_data(&thumb);
            }
        }
    }
    Ok((width, height))
}
