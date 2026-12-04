use std::fs::File;
use std::io::{self, BufWriter};
use std::path::Path;

use crate::frame::RgbImage;

/// Streams vertically stacked RGB24 strips directly into a PNG file without
/// allocating a full stitched image in memory.
pub fn write_vertical_png(path: &Path, width: usize, strips: &[&RgbImage]) -> io::Result<(usize, usize)> {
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
