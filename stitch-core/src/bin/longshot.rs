//! Local RGB frame stream used by the desktop app and agent. No window access.
use std::io::{self, Read, Write};
use std::path::PathBuf;
use stitch_core::{CropInsets, PushStatus, RgbImage, StitchSession};

fn main() -> io::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or(io::ErrorKind::InvalidInput)?;
    let mut session = StitchSession::new(CropInsets::default());
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let mut header = [0; 8];
        input.read_exact(&mut header)?;
        let width = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let height = u32::from_be_bytes(header[4..].try_into().unwrap()) as usize;
        if width == 0 && height == 0 {
            session.finish(&path, None)?;
            return Ok(());
        }
        if !(64..=16384).contains(&width)
            || !(64..=16384).contains(&height)
            || width * height > 40_000_000
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut data = vec![0; width * height * 3];
        input.read_exact(&mut data)?;
        let report = session.push_rgb(RgbImage::new(width, height, data));
        if report.status == PushStatus::InvalidFrame {
            return Err(io::ErrorKind::InvalidData.into());
        }
        writeln!(
            output,
            "{:?} {} {} {}",
            report.status, report.frame_count, report.total_width, report.total_height
        )?;
        output.flush()?;
    }
}
