use stitch_core::{CropInsets, Direction, PushStatus, RgbImage, StitchSession};

/// Generates a rich synthetic canvas with unique patterned bands so every position has distinct texture.
fn make_textured_canvas(width: usize, height: usize) -> RgbImage {
    let mut data = vec![0u8; width * height * 3];
    for y in 0..height {
        let band = y / 37;
        for x in 0..width {
            let idx = (y * width + x) * 3;
            let h = ((x.wrapping_mul(31) ^ y.wrapping_mul(17) ^ band.wrapping_mul(131)) & 0xFF) as u8;
            let wave = (((x / 19) + (y / 23) * 7) % 251) as u8;
            let accent = if (y % 41) < 5 && (x % 29) < 17 { 220 } else { 40 };
            data[idx] = h.wrapping_add(wave);
            data[idx + 1] = wave.wrapping_mul(3).wrapping_add(accent / 2);
            data[idx + 2] = (h ^ accent).wrapping_add((y % 197) as u8);
        }
    }
    RgbImage::new(width, height, data)
}

fn slice_window(canvas: &RgbImage, x0: usize, y0: usize, w: usize, h: usize) -> RgbImage {
    let mut data = Vec::with_capacity(w * h * 3);
    for y in y0..(y0 + h) {
        let start = (y * canvas.width + x0) * 3;
        data.extend_from_slice(&canvas.data[start..start + w * 3]);
    }
    RgbImage::new(w, h, data)
}

fn paint_bar_horizontal(img: &mut RgbImage, y0: usize, y1: usize, color: (u8, u8, u8)) {
    for y in y0..y1 {
        for x in 0..img.width {
            let idx = (y * img.width + x) * 3;
            img.data[idx] = color.0;
            img.data[idx + 1] = color.1;
            img.data[idx + 2] = color.2;
        }
    }
}

fn paint_bar_vertical(img: &mut RgbImage, x0: usize, x1: usize, color: (u8, u8, u8)) {
    for y in 0..img.height {
        for x in x0..x1 {
            let idx = (y * img.width + x) * 3;
            img.data[idx] = color.0;
            img.data[idx + 1] = color.1;
            img.data[idx + 2] = color.2;
        }
    }
}

#[test]
fn vertical_scroll_plain_exact() {
    let canvas = make_textured_canvas(360, 1800);
    let mut session = StitchSession::new(CropInsets::default());

    let offsets = [0usize, 180, 390, 620, 880, 1100];
    for (i, &off) in offsets.iter().enumerate() {
        let frame = slice_window(&canvas, 0, off, 360, 640);
        let rep = session.push_rgb(frame);
        if i == 0 {
            assert_eq!(rep.status, PushStatus::FirstFrame);
        } else {
            assert_eq!(rep.status, PushStatus::Appended, "frame {i} offset {off}");
            assert_eq!(rep.direction, Direction::Down);
        }
    }

    let tmp = std::env::temp_dir().join("test_vert_plain.png");
    let thumb = std::env::temp_dir().join("test_vert_plain_thumb.png");
    let res = session.finish(&tmp, Some(&thumb)).expect("finish ok");
    assert_eq!(res.width, 360);
    assert_eq!(res.height, 1100 + 640);
    assert_eq!(res.frame_count, offsets.len());
    assert!(tmp.exists() && thumb.exists());
    let _ = std::fs::remove_file(tmp);
    let _ = std::fs::remove_file(thumb);
}

#[test]
fn vertical_scroll_with_sticky_header_and_footer() {
    let canvas = make_textured_canvas(360, 1800);
    let mut session = StitchSession::new(CropInsets::default());

    let header_h = 80;
    let footer_h = 70;
    let viewport_h = 640;
    let content_h = viewport_h - header_h - footer_h;

    let make_frame = |scroll_y: usize| {
        let mut frame = RgbImage::new(360, viewport_h, vec![0u8; 360 * viewport_h * 3]);
        // Copy scrolling body into [header_h .. viewport_h - footer_h]
        for y in 0..content_h {
            let src = ((scroll_y + y) * 360) * 3;
            let dst = ((header_h + y) * 360) * 3;
            frame.data[dst..dst + 360 * 3].copy_from_slice(&canvas.data[src..src + 360 * 3]);
        }
        paint_bar_horizontal(&mut frame, 0, header_h, (24, 30, 42));
        paint_bar_horizontal(&mut frame, viewport_h - footer_h, viewport_h, (245, 245, 248));
        frame
    };

    let scrolls = [0usize, 150, 320, 500, 680];
    for (i, &sy) in scrolls.iter().enumerate() {
        let rep = session.push_rgb(make_frame(sy));
        if i == 0 {
            assert_eq!(rep.status, PushStatus::FirstFrame);
        } else {
            assert_eq!(rep.status, PushStatus::Appended, "step {i} scroll {sy}");
            assert_eq!(rep.direction, Direction::Down);
        }
    }

    let tmp = std::env::temp_dir().join("test_vert_sticky.png");
    let res = session.finish(&tmp, None).expect("finish ok");
    // Expected height: 1 header + (content_h + 680) + 1 footer = viewport_h + 680
    assert_eq!(res.height, viewport_h + 680);
    let _ = std::fs::remove_file(tmp);
}

#[test]
fn horizontal_scroll_with_sticky_left_sidebar() {
    let canvas = make_textured_canvas(1600, 360);
    let mut session = StitchSession::new(CropInsets::default());

    let sidebar_w = 72;
    let viewport_w = 500;
    let content_w = viewport_w - sidebar_w;

    let make_frame = |scroll_x: usize| {
        let mut frame = RgbImage::new(viewport_w, 360, vec![0u8; viewport_w * 360 * 3]);
        for y in 0..360 {
            let src = (y * canvas.width + scroll_x) * 3;
            let dst = (y * viewport_w + sidebar_w) * 3;
            frame.data[dst..dst + content_w * 3].copy_from_slice(&canvas.data[src..src + content_w * 3]);
        }
        paint_bar_vertical(&mut frame, 0, sidebar_w, (32, 36, 48));
        frame
    };

    for (i, &sx) in [0usize, 140, 300, 480].iter().enumerate() {
        let rep = session.push_rgb(make_frame(sx));
        if i == 0 {
            assert_eq!(rep.status, PushStatus::FirstFrame);
        } else {
            assert_eq!(rep.status, PushStatus::Appended, "horiz step {i}");
            assert_eq!(rep.direction, Direction::Right);
        }
    }

    let tmp = std::env::temp_dir().join("test_horiz_sticky.png");
    let thumb = std::env::temp_dir().join("test_horiz_sticky_thumb.png");
    let res = session.finish(&tmp, Some(&thumb)).expect("finish ok");
    assert_eq!(res.height, 360);
    assert_eq!(res.width, viewport_w + 480);
    assert!(thumb.exists());
    let _ = std::fs::remove_file(tmp);
    let _ = std::fs::remove_file(thumb);
}

#[test]
fn unchanged_scrollback_and_gap_recovery() {
    let canvas = make_textured_canvas(320, 2200);
    let mut session = StitchSession::new(CropInsets::default());

    assert_eq!(session.push_rgb(slice_window(&canvas, 0, 0, 320, 600)).status, PushStatus::FirstFrame);
    assert_eq!(session.push_rgb(slice_window(&canvas, 0, 0, 320, 600)).status, PushStatus::Unchanged);
    assert_eq!(session.push_rgb(slice_window(&canvas, 0, 200, 320, 600)).status, PushStatus::Appended);
    // Scroll back to 100 -> ignored
    assert_eq!(session.push_rgb(slice_window(&canvas, 0, 100, 320, 600)).status, PushStatus::ScrolledBack);
    // Scroll too fast (jump past viewport height -> no overlap)
    assert_eq!(session.push_rgb(slice_window(&canvas, 0, 1200, 320, 600)).status, PushStatus::GapDetected);
    // User pulls back to valid overlap at 450 -> seamlessly recovers!
    let rec = session.push_rgb(slice_window(&canvas, 0, 450, 320, 600));
    assert_eq!(rec.status, PushStatus::Appended);
    assert_eq!(rec.total_height, 600 + 450);
}

#[test]
fn rgba_row_stride_and_insets_crop() {
    let w = 200;
    let h = 400;
    let row_stride = w * 4 + 32; // extra padding bytes per row like Android ImageReader
    let mut rgba = vec![0u8; row_stride * h];
    for y in 0..h {
        for x in 0..w {
            let p = y * row_stride + x * 4;
            rgba[p] = (x % 251) as u8;
            rgba[p + 1] = (y % 251) as u8;
            rgba[p + 2] = ((x + y) % 251) as u8;
            rgba[p + 3] = 255;
        }
    }
    let mut session = StitchSession::new(CropInsets {
        top: 40,
        bottom: 50,
        left: 0,
        right: 0,
    });
    let rep = session.push_rgba(&rgba, w, h, row_stride);
    assert_eq!(rep.status, PushStatus::FirstFrame);
    assert_eq!(rep.total_width, 200);
    assert_eq!(rep.total_height, 310);
}

#[test]
fn horizontal_parallax_wallpaper_with_moving_icons() {
    // Simulates a phone home screen: smooth gradient wallpaper stays fixed,
    // while crisp foreground app icons scroll horizontally across frames.
    let vw = 420;
    let vh = 320;
    let make_home = |scroll_x: usize| {
        let mut data = vec![0u8; vw * vh * 3];
        // Static smooth wallpaper gradient
        for y in 0..vh {
            for x in 0..vw {
                let idx = (y * vw + x) * 3;
                data[idx] = (30 + (x * 40) / vw) as u8;
                data[idx + 1] = (24 + (y * 50) / vh) as u8;
                data[idx + 2] = (75 + ((x + y) * 60) / (vw + vh)) as u8;
            }
        }
        // Draw crisp distinct icons on a wide virtual grid shifted by scroll_x
        for col in 0..10usize {
            let world_x = col * 110 + 40;
            if world_x + 56 <= scroll_x || world_x >= scroll_x + vw {
                continue;
            }
            let sx = world_x.saturating_sub(scroll_x);
            let ex = (world_x + 56).saturating_sub(scroll_x).min(vw);
            for row in 0..3usize {
                let sy = row * 95 + 24;
                let ey = (sy + 56).min(vh);
                let r = ((col * 67 + row * 43 + 90) % 220 + 30) as u8;
                let g = ((col * 31 + row * 97 + 60) % 220 + 30) as u8;
                let b = ((col * 89 + row * 53 + 120) % 220 + 30) as u8;
                for y in sy..ey {
                    for x in sx..ex {
                        let idx = (y * vw + x) * 3;
                        data[idx] = r;
                        data[idx + 1] = g;
                        data[idx + 2] = b;
                    }
                }
            }
        }
        RgbImage::new(vw, vh, data)
    };

    let mut session = StitchSession::new(CropInsets::default());
    assert_eq!(session.push_rgb(make_home(0)).status, PushStatus::FirstFrame);
    let r1 = session.push_rgb(make_home(140));
    assert_eq!(r1.status, PushStatus::Appended);
    assert_eq!(r1.direction, Direction::Right);
    let r2 = session.push_rgb(make_home(280));
    assert_eq!(r2.status, PushStatus::Appended);
    assert!((r2.total_width as isize - (vw + 280) as isize).abs() <= 2);
}

#[test]
fn horizontal_scroll_left_and_vertical_scroll_up() {
    // Test scrolling Left (e.g., swiping right from last home page)
    let h_canvas = make_textured_canvas(1600, 360);
    let mut hs = StitchSession::new(CropInsets::default());
    assert_eq!(hs.push_rgb(slice_window(&h_canvas, 800, 0, 500, 360)).status, PushStatus::FirstFrame);
    let r1 = hs.push_rgb(slice_window(&h_canvas, 620, 0, 500, 360));
    assert_eq!(r1.status, PushStatus::Appended);
    assert_eq!(r1.direction, Direction::Left);
    let r2 = hs.push_rgb(slice_window(&h_canvas, 440, 0, 500, 360));
    assert_eq!(r2.status, PushStatus::Appended);
    assert_eq!(r2.total_width, 500 + 360);

    // Test scrolling Up (e.g., scrolling up through chat history)
    let v_canvas = make_textured_canvas(360, 1800);
    let mut vs = StitchSession::new(CropInsets::default());
    assert_eq!(vs.push_rgb(slice_window(&v_canvas, 0, 900, 360, 640)).status, PushStatus::FirstFrame);
    let v1 = vs.push_rgb(slice_window(&v_canvas, 0, 700, 360, 640));
    assert_eq!(v1.status, PushStatus::Appended);
    assert_eq!(v1.direction, Direction::Up);
    let v2 = vs.push_rgb(slice_window(&v_canvas, 0, 500, 360, 640));
    assert_eq!(v2.status, PushStatus::Appended);
    assert_eq!(v2.total_height, 640 + 400);
}

#[test]
fn mixed_axes_save_one_canvas_without_duplicate_or_invented_pixels() {
    let source = make_textured_canvas(940, 1400);
    let (w, h) = (400, 560);
    let mut capture = StitchSession::new(CropInsets::default());
    let positions = [(140, 110), (140, 396), (440, 396), (290, 396), (290, 95), (200, 95)];
    for (i, (x, y)) in positions.into_iter().enumerate() {
        let report = capture.push_rgb(slice_window(&source, x, y, w, h));
        if i > 0 {
            assert_eq!(report.status, PushStatus::Appended, "position ({x}, {y})");
        }
    }

    let file = std::env::temp_dir().join("test_mixed_capture.png");
    let result = capture.finish(&file, None).unwrap();
    assert_eq!((result.width, result.height), (700, 861));
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    for y in 0..result.height {
        for x in 0..result.width {
            let (cx, cy) = (x + 140, y + 95);
            let visited = positions.iter().any(|&(px, py)| {
                (px..px + w).contains(&cx) && (py..py + h).contains(&cy)
            });
            let i = (y * result.width + x) * 4;
            if visited {
                let (r, g, b) = source.pixel(cx, cy);
                assert_eq!(data[i..i + 4], [r, g, b, 255], "at ({cx}, {cy})");
            } else {
                assert_eq!(data[i + 3], 0, "at ({cx}, {cy})");
            }
        }
    }
    let _ = std::fs::remove_file(file);
}

#[test]
fn same_axis_can_extend_beyond_both_ends_after_reversing() {
    let canvas = make_textured_canvas(370, 1500);
    let mut capture = StitchSession::new(CropInsets::default());
    for y in [340, 342, 524, 181, 93, 101, 170] {
        capture.push_rgb(slice_window(&canvas, 0, y, 370, 510));
    }
    let output = std::env::temp_dir().join("test_bidirectional_capture.png");
    let result = capture.finish(&output, None).unwrap();
    assert_eq!((result.width, result.height), (370, 510 + 524 - 93));
    let _ = std::fs::remove_file(output);
}

#[test]
fn fast_scroll_does_not_skip_to_a_similar_list_row() {
    let (w, h) = (420, 800);
    let mut data = vec![247u8; w * 1600 * 3];
    for row in 0..16 {
        for y in 8..87 {
            for x in 8..w - 8 {
                let offset = ((row * 100 + y) * w + x) * 3;
                let rgb = if (24..51).contains(&x) && (30..57).contains(&y) {
                    [30 + (row * 17 % 160) as u8, 85, 155]
                } else if (68..167).contains(&x) && (37..52).contains(&y)
                    && (x * 19 + y * 31 + row * 17) % 13 < 6
                {
                    [66, 69, 73]
                } else if (380..389).contains(&x) && (40..49).contains(&y) {
                    [190, 193, 198]
                } else {
                    [255, 255, 255]
                };
                data[offset..offset + 3].copy_from_slice(&rgb);
            }
        }
    }
    let canvas = RgbImage::new(w, 1600, data);
    let mut capture = StitchSession::new(CropInsets::default());
    for y in [0, 8, 19, 40, 123, 240, 402, 545, 631, 673, 687, 691, 689, 688] {
        let result = capture.push_rgb(slice_window(&canvas, 0, y, w, h));
        assert!(
            result.total_height <= h + y.max(691),
            "invalid jump at offset {y}: {result:?}"
        );
    }
    let output = std::env::temp_dir().join("test_repeated_list_capture.png");
    let result = capture.finish(&output, None).unwrap();
    assert_eq!((result.width, result.height), (w, h + 691));
    let _ = std::fs::remove_file(output);
}

fn render(session: &mut StitchSession, tag: &str) -> (Vec<u8>, String) {
    let file = std::env::temp_dir().join(format!("stitch-{}-{tag}.png", std::process::id()));
    session.finish(&file, None).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut pixels).unwrap();
    let info = reader.info().uncompressed_latin1_text.iter()
        .find(|chunk| chunk.keyword=="LongScreenshot")
        .map(|chunk|chunk.text.clone()).unwrap_or_default();
    (pixels,info)
}

#[test]
fn short_drag_preserves_every_row_and_one_footer() {
    let canvas = make_textured_canvas(320, 680);
    let mut session=StitchSession::new(CropInsets::default());
    for y in [0, 9, 22, 40] {
        let mut frame=slice_window(&canvas,0,y,320,640);
        paint_bar_horizontal(&mut frame,0,52,(47,52,50));
        paint_bar_horizontal(&mut frame,580,640,(208,211,210));
        assert_eq!(session.push_rgb(frame).total_height,640+y);
    }
    let mut expected=canvas;
    paint_bar_horizontal(&mut expected,0,52,(47,52,50));
    paint_bar_horizontal(&mut expected,620,680,(208,211,210));
    let (pixels,_)=render(&mut session,"short-y");
    assert_eq!(pixels.len(),expected.data.len());
    assert_eq!(pixels.iter().zip(&expected.data).position(|(a,b)|a!=b),None);
}

#[test]
fn short_horizontal_drag_preserves_one_sidebar() {
    let mut canvas = make_textured_canvas(680,320);
    let mut session=StitchSession::new(CropInsets::default());
    for x in [0, 40] {
        let mut frame=slice_window(&canvas,x,0,640,320);
        paint_bar_vertical(&mut frame,580,640,(208,211,210));
        assert_eq!(session.push_rgb(frame).total_width,640+x);
    }
    paint_bar_vertical(&mut canvas,620,680,(208,211,210));
    let (pixels,_)=render(&mut session,"short-x");
    assert_eq!(pixels.len(),canvas.data.len());
    assert_eq!(pixels.iter().zip(&canvas.data).position(|(a,b)|a!=b),None);
}

#[test]
fn png_signals_partial_until_the_viewport_reconnects() {
    let canvas=make_textured_canvas(320,1600);
    let mut session=StitchSession::new(CropInsets::default());
    session.push_rgb(slice_window(&canvas,0,0,320,640));
    let gap=session.push_rgb(slice_window(&canvas,0,900,320,640));
    assert_eq!(gap.status,PushStatus::GapDetected);
    let (_,partial)=render(&mut session,"gap");
    assert!(partial.contains("\"partial\":true"));
    session.push_rgb(slice_window(&canvas,0,100,320,640));
    let (_,complete)=render(&mut session,"continued");
    assert!(complete.contains("\"partial\":false"));
    assert!(complete.contains("\"extent\":[0,0,0,100]"));
}

fn message_list() -> RgbImage {
    let (w, h) = (420, 4200);
    let mut canvas = RgbImage::new(w, h, vec![235; w * h * 3]);
    for row in 0..50 {
        let left = if row % 3 == 0 { 90 } else { 18 };
        for y in 4..80 {
            for x in 0..300 {
                let slot = ((row * 84 + y) * w + left + x) * 3;
                let color = if (22..57).contains(&y) && (12..274).contains(&x)
                    && ((x / 6 + y / 3) % 3 == 0 || (x < 58 && (x + row * y) % 11 < 4))
                {
                    [35, 58, 75]
                } else if row % 3 == 0 {
                    [149, 233, 141]
                } else {
                    [255; 3]
                };
                canvas.data[slot..slot + 3].copy_from_slice(&color);
            }
        }
    }
    canvas
}

#[test]
fn rapid_message_scroll_keeps_every_row() {
    let canvas = message_list();
    let mut capture = StitchSession::new(CropInsets::default());
    for y in [0, 117, 458, 831, 1237, 1636, 2098, 2471] {
        let r = capture.push_rgb(slice_window(&canvas, 0, y, 420, 720));
        assert_eq!(r.total_height, 720 + y, "offset {y}");
    }
    let (rgb, _) = render(&mut capture, "rapid_chat");
    assert_eq!(rgb.as_slice(), &canvas.data[..(2471 + 720) * 420 * 3]);
}

#[test]
fn unrelated_page_of_same_list_requires_reconnection() {
    let canvas = message_list();
    let mut capture = StitchSession::new(CropInsets::default());
    let mut push = |y| capture.push_rgb(slice_window(&canvas, 0, y, 420, 720));
    push(0);
    assert_eq!(push(2137).status, PushStatus::GapDetected);
    assert_eq!(push(12 * 84).status, PushStatus::GapDetected);
    assert_eq!(push(395).total_height, 1115);
}

#[test]
fn fast_horizontal_retrace_preserves_every_column_from_either_end() {
    let page = make_textured_canvas(1870, 320);
    for (name, offsets) in [
        ("toward_right", [0, 261, 500, 310, 605, 852, 1080, 1330]),
        ("toward_left", [1330, 1080, 852, 1040, 800, 516, 263, 0]),
    ] {
        let mut session = StitchSession::new(CropInsets::default());
        for x in offsets {
            let r = session.push_rgb(slice_window(&page, x, 0, 540, 320));
            assert_ne!(r.status, PushStatus::GapDetected, "{name} {x}");
        }
        let (rgb, _) = render(&mut session, name);
        assert_eq!(rgb.len(), page.data.len());
        assert!(rgb == page.data, "duplicated or skipped column in {name}");
    }
}
