//! EN: D30 — the executable icon is the approved flat, lowercase `uvi` mark.
//! VI: D30 — icon của tệp thực thi là mark `uvi` thường, màu phẳng đã chốt.

use std::io::Cursor;

const APP_ICO: &[u8] = include_bytes!("../assets/uvi.ico");
const SIZES: [u16; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const SAGE: [u8; 4] = [195, 216, 197, 255];
const FLARE: [u8; 4] = [255, 114, 71, 255];

struct Frame {
    width: u16,
    height: u16,
    rgba: Vec<u8>,
}

/// EN: Decodes every PNG-compressed frame in the embedded ICO.
/// VI: Giải mã từng khung nén PNG trong ICO nhúng sẵn.
fn frames() -> Vec<Frame> {
    assert_eq!(&APP_ICO[..4], &[0, 0, 1, 0], "ICO header reservation/type");
    let count = usize::from(u16::from_le_bytes([APP_ICO[4], APP_ICO[5]]));
    assert_eq!(count, SIZES.len(), "ICO phải có đủ 9 khung D30");
    let mut out = Vec::with_capacity(count);
    for (index, expected) in SIZES.iter().copied().enumerate() {
        let at = 6 + index * 16;
        let entry = &APP_ICO[at..at + 16];
        let width = if entry[0] == 0 {
            256
        } else {
            u16::from(entry[0])
        };
        let height = if entry[1] == 0 {
            256
        } else {
            u16::from(entry[1])
        };
        let bytes_len = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]);
        let start = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]);
        let start = usize::try_from(start).expect("offset vua usize");
        let bytes_len = usize::try_from(bytes_len).expect("kich thuoc khung vua usize");
        assert!(entry[0] == 0 || width == expected);
        assert_eq!(width, height, "icon phải vuông");
        let payload = &APP_ICO[start..start + bytes_len];
        assert_eq!(
            &payload[..8],
            b"\x89PNG\r\n\x1a\n",
            "khung {width} phải là PNG RGBA"
        );

        let decoder = png::Decoder::new(Cursor::new(payload));
        let mut reader = decoder.read_info().expect("doc duoc header PNG");
        assert_eq!(reader.info().color_type, png::ColorType::Rgba);
        assert_eq!(reader.info().bit_depth, png::BitDepth::Eight);
        let mut rgba = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut rgba).expect("doc duoc khung PNG");
        assert_eq!(
            (info.width, info.height),
            (u32::from(width), u32::from(height))
        );
        rgba.truncate(info.line_size * usize::from(height));
        out.push(Frame {
            width,
            height,
            rgba,
        });
    }
    out
}

fn is_orange(pixel: [u8; 4]) -> bool {
    pixel[3] >= 128 && pixel[0] >= 180 && pixel[0].saturating_sub(pixel[1]) > 45 && pixel[2] < 150
}

fn is_dark_ink(pixel: [u8; 4]) -> bool {
    pixel[3] >= 128 && pixel[0] < 110 && pixel[1] < 115 && pixel[2] < 110
}

fn orange_runs(frame: &Frame) -> Vec<(usize, usize)> {
    let width = usize::from(frame.width);
    let height = usize::from(frame.height);
    let mut runs = Vec::new();
    let mut start = None;
    for y in 0..height {
        let row = &frame.rgba[y * width * 4..(y + 1) * width * 4];
        let has_orange = row.as_chunks::<4>().0.iter().any(|pixel| is_orange(*pixel));
        match (has_orange, start) {
            (true, None) => start = Some(y),
            (false, Some(from)) => {
                runs.push((from, y - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        runs.push((from, height - 1));
    }
    runs
}

/// EN: D30 ICO has all 9 expected PNG frames, flat Sage/ink/Flare fills and no gradient background.
/// VI: ICO D30 có đủ 9 khung PNG, các màu Sage/mực/Flare phẳng và nền không gradient.
#[test]
fn d30_app_ico_has_nine_flat_colored_png_frames() {
    let frames = frames();
    assert_eq!(
        frames.iter().map(|frame| frame.width).collect::<Vec<_>>(),
        SIZES
    );

    for frame in &frames {
        let (mut sage, mut dark, mut orange) = (0usize, 0usize, 0usize);
        for pixel in frame.rgba.as_chunks::<4>().0 {
            if pixel[3] < 128 {
                continue;
            }
            if pixel[1] > pixel[0].saturating_add(5) && pixel[1] > 150 {
                sage += 1;
            }
            if is_dark_ink(*pixel) {
                dark += 1;
            }
            if is_orange(*pixel) {
                orange += 1;
            }
        }
        assert!(sage > 0, "{}px thiếu nền Sage", frame.width);
        assert!(dark > 0, "{}px thiếu mực đậm", frame.width);
        assert!(orange > 0, "{}px thiếu cam Flare", frame.width);
    }

    let big = frames.last().expect("khung 256");
    assert_eq!((big.width, big.height), (256, 256));
    for (x, y) in [
        (48_u16, 120_u16),
        (48, 200),
        (208, 120),
        (208, 200),
        (128, 32),
        (128, 224),
    ] {
        let offset = (usize::from(y) * 256 + usize::from(x)) * 4;
        assert_eq!(
            &big.rgba[offset..offset + 4],
            &SAGE,
            "nền tại ({x},{y}) phải là Sage phẳng #c3d8c5"
        );
    }
    let flat_flare = big
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| **px == FLARE)
        .count();
    let flat_ink = big
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| **px == [28, 33, 29, 255])
        .count();
    assert!(
        flat_flare > 300 && flat_ink > 1000,
        "phải có vùng chữ cam/mực tô phẳng, không gradient (flare={flat_flare}, ink={flat_ink})"
    );
}

/// EN: D30 is lowercase (the i has a separate dot) and smaller than the old UVI caps (151×83 at 256).
/// VI: D30 là chữ thường (i có chấm tách khỏi thân) và nhỏ hơn UVI in hoa cũ (151×83 ở 256).
#[test]
fn d30_app_icon_is_smaller_lowercase_with_separate_orange_i_dot() {
    let frames = frames();
    let big = frames.last().expect("khung 256");
    let width = usize::from(big.width);
    let height = usize::from(big.height);
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (usize::MAX, 0usize, usize::MAX, 0usize);
    for y in 0..height {
        let row = &big.rgba[y * width * 4..(y + 1) * width * 4];
        for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
            if is_dark_ink(*pixel) || is_orange(*pixel) {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    let (glyph_w, glyph_h) = (max_x - min_x + 1, max_y - min_y + 1);
    assert!(
        (110..=125).contains(&glyph_w) && (62..=72).contains(&glyph_h),
        "hộp mực chữ thường B phải cỡ 118×67 ở 256, đo được {glyph_w}×{glyph_h}"
    );
    assert!(
        glyph_w <= 151 && glyph_h <= 83,
        "chữ phải nhỏ hơn UVI in hoa cũ"
    );

    let runs = orange_runs(big);
    assert_eq!(
        runs.len(),
        2,
        "chữ i thường phải có chấm cam tách khỏi thân; các hàng cam={runs:?}"
    );
    assert!(
        runs[1].0 > runs[0].1 + 2,
        "phải có khe nền giữa chấm và thân i: {runs:?}"
    );
}
