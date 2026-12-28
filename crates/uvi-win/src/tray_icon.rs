//! EN: I8 — tray icons for V/E: only an orange Flare `#ff7247` letter on a transparent
//! EN: background, embedded as PNG-based .ico files (D27). No dark ink or tile.
//! VI: I8 — icon khay cho V/E: chỉ chữ màu cam Flare `#ff7247` trên nền trong suốt, nhúng
//! VI: dưới dạng file .ico nén PNG (D27). Không mực đậm hay tile.

use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, GetSystemMetrics, HICON, LR_DEFAULTCOLOR, SM_CXSMICON,
};

const V: &[u8] = include_bytes!("../assets/tray/v.ico");
const E: &[u8] = include_bytes!("../assets/tray/e.ico");

/// EN: Loads the embedded tray icon for V/E mode; caller owns the HICON.
/// VI: Nạp icon khay nhúng sẵn theo chế độ V/E; bên gọi sở hữu HICON.
pub fn load(vn: bool) -> Option<HICON> {
    let bytes = if vn { V } else { E };
    let desired = icon_pixels();
    let (width, height, image) = pick_entry(bytes, desired)?;
    let cx = i32::from(width);
    let cy = i32::from(height);
    // SAFETY: EN — `image` is a slice inside a static .ico; CreateIconFromResourceEx copies the bits.
    // SAFETY: VI — `image` là slice trong .ico tĩnh; CreateIconFromResourceEx sao chép dữ liệu ra.
    unsafe { CreateIconFromResourceEx(image, true, 0x0003_0000, cx, cy, LR_DEFAULTCOLOR) }.ok()
}

/// EN: Destroys an icon created by [`load`].
/// VI: Hủy icon do [`load`] tạo ra.
pub fn destroy(icon: HICON) {
    // SAFETY: EN — callers pass an HICON from `load` that has not been destroyed yet.
    // SAFETY: VI — bên gọi truyền HICON từ `load` chưa bị hủy lần nào.
    unsafe {
        let _ = DestroyIcon(icon);
    }
}

/// EN: Preferred tray icon edge in pixels (system small-icon metric, at least 16).
/// VI: Cạnh icon khay mong muốn theo pixel (metric small-icon của hệ thống, tối thiểu 16).
fn icon_pixels() -> u32 {
    // SAFETY: EN — `GetSystemMetrics` takes no pointers and returns an integer metric.
    // SAFETY: VI — `GetSystemMetrics` không nhận con trỏ và trả về số nguyên metric.
    let px = unsafe { GetSystemMetrics(SM_CXSMICON) };
    u32::try_from(px).unwrap_or(16).max(16)
}

/// EN: Picks the ICO entry whose width is closest to `desired`, preferring the larger on a tie;
/// EN: returns (w, h, image bytes). Downsampling is sharper than upscaling at fractional DPI.
/// VI: Chọn entry ICO có chiều rộng gần `desired` nhất, hoà thì lấy bản lớn hơn; trả (w, h, byte
/// VI: ảnh). Thu nhỏ nét hơn phóng to khi DPI lẻ.
fn pick_entry(bytes: &[u8], desired: u32) -> Option<(u16, u16, &[u8])> {
    if bytes.len() < 6 || u16::from_le_bytes([bytes[0], bytes[1]]) != 0 {
        return None;
    }
    if u16::from_le_bytes([bytes[2], bytes[3]]) != 1 {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    let mut best: Option<(u32, u16, u16, &[u8])> = None;
    for index in 0..count {
        let offset = 6 + index * 16;
        if offset + 16 > bytes.len() {
            break;
        }
        let entry = &bytes[offset..offset + 16];
        let width = if entry[0] == 0 {
            256u16
        } else {
            u16::from(entry[0])
        };
        let height = if entry[1] == 0 {
            256u16
        } else {
            u16::from(entry[1])
        };
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let start = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let Some(end) = start.checked_add(size) else {
            continue;
        };
        if end > bytes.len() {
            continue;
        }
        let distance = u32::from(width).abs_diff(desired);
        let better = match best {
            None => true,
            Some((best_distance, best_width, _, _)) => {
                distance < best_distance || (distance == best_distance && width > best_width)
            }
        };
        if better {
            best = Some((distance, width, height, &bytes[start..end]));
        }
    }
    best.map(|(_, width, height, image)| (width, height, image))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EN: Every embedded icon carries every 4 px frame from 16 to 64 and selects exact sizes.
    /// VI: Mỗi icon nhúng có mọi khung 4 px từ 16 đến 64 và chọn đúng kích thước yêu cầu.
    #[test]
    fn i8_embedded_icons_pick_exact_size_frames() {
        for bytes in [V, E] {
            for size in (16u16..=64).step_by(4) {
                let (width, height, image) = pick_entry(bytes, u32::from(size)).expect("entry");
                assert_eq!((width, height), (size, size));
                assert_ne!(image.len(), 0);
            }
            assert!(pick_entry(bytes, 200).is_some());
            assert!(pick_entry(&[0, 0, 1, 0], 16).is_none());
        }
    }

    /// EN: At an equidistant fractional DPI, the larger frame wins, so Windows downsamples
    /// EN: instead of upscaling a blurry icon (e.g. metric 18 picks 20, not 16).
    /// VI: Ở DPI lẻ cách đều hai khung, bản lớn hơn thắng để Windows thu nhỏ thay vì phóng mờ
    /// VI: (ví dụ metric 18 chọn 20, không chọn 16).
    #[test]
    fn i8_tie_between_nearest_frames_prefers_larger() {
        for bytes in [V, E] {
            let (width, height, _) = pick_entry(bytes, 18).expect("entry");
            assert_eq!((width, height), (20, 20));
        }
    }

    /// EN: Decodes an embedded PNG frame to RGBA8 so the visual contract is checked in tests.
    /// VI: Giải mã một khung PNG nhúng thành RGBA8 để test kiểm tra đúng hợp đồng thị giác.
    fn decode_png(image: &[u8]) -> (u16, u16, Vec<u8>) {
        let decoder = png::Decoder::new(std::io::Cursor::new(image));
        let mut reader = decoder.read_info().expect("doc duoc header PNG");
        let mut pixels = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut pixels).expect("doc duoc khung PNG");
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(info.bit_depth, png::BitDepth::Eight);
        pixels.truncate(info.line_size * info.height as usize);
        (
            u16::try_from(info.width).expect("width vua u16"),
            u16::try_from(info.height).expect("height vua u16"),
            pixels,
        )
    }

    /// EN: Every frame shows only the orange Flare glyph on a transparent background: corners
    /// EN: are fully transparent, the outer border is invisible (alpha < 16), and every visible
    /// EN: pixel is orange (no dark ink, no sage tile).
    /// VI: Mỗi khung chỉ hiện chữ cam Flare trên nền trong suốt: bốn góc trong suốt hoàn toàn,
    /// VI: viền ngoài vô hình (alpha < 16), mọi pixel nhìn thấy đều màu cam (không mực đậm,
    /// VI: không tile Sage).
    #[test]
    fn i8_orange_glyph_only_on_transparent_background() {
        for (letter, bytes) in [("V", V), ("E", E)] {
            for size in (16u16..=64).step_by(4) {
                let (_, _, image) = pick_entry(bytes, u32::from(size)).expect("entry");
                let (width, height, pixels) = decode_png(image);
                assert_eq!((width, height), (size, size));
                let (mut orange, mut transparent) = (0usize, 0usize);
                for (index, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
                    let index = u16::try_from(index).expect("chi so pixel vua u16");
                    let (pos_x, pos_y) = (index % width, index / width);
                    let alpha = pixel[3];
                    if alpha == 0 {
                        transparent += 1;
                        continue;
                    }
                    let on_border =
                        pos_x == 0 || pos_y == 0 || pos_x == width - 1 || pos_y == height - 1;
                    let corner =
                        (pos_x == 0 || pos_x == width - 1) && (pos_y == 0 || pos_y == height - 1);
                    if corner {
                        assert_eq!(alpha, 0, "{letter} {size}px: goc phai trong suot");
                    }
                    if on_border {
                        assert!(
                            alpha < 16,
                            "{letter} {size}px: vien ngoai phai vo hinh, gap {alpha} tai ({pos_x},{pos_y})"
                        );
                        continue;
                    }
                    if alpha < 128 {
                        continue;
                    }
                    let (red, green, blue) = (pixel[0], pixel[1], pixel[2]);
                    let is_orange = red >= 240
                        && red.saturating_sub(green) > 55
                        && green > blue
                        && (100..=140).contains(&green)
                        && (60..=95).contains(&blue);
                    assert!(
                        is_orange,
                        "{letter} {size}px: pixel nhin thay phai la cam Flare, gap {pixel:?} tai ({pos_x},{pos_y})"
                    );
                    orange += 1;
                }
                assert!(orange > 0, "{letter} {size}px thieu chu cam");
                assert!(transparent > 0, "{letter} {size}px thieu nen trong suot");
            }
        }
    }

    /// EN: The visible orange glyph box is centered horizontally and vertically (within half a
    /// EN: pixel of the pixel-center grid).
    /// VI: Hộp chữ cam nhìn thấy được căn giữa ngang/dọc (sai tối đa nửa pixel trên lưới tâm
    /// VI: pixel).
    #[test]
    fn i8_orange_glyph_keeps_centered_in_frame() {
        for (letter, bytes) in [("V", V), ("E", E)] {
            for size in (16u16..=64).step_by(4) {
                let (_, _, image) = pick_entry(bytes, u32::from(size)).expect("entry");
                let (width, height, pixels) = decode_png(image);
                assert_eq!((width, height), (size, size));
                let (mut orange, mut min_x, mut max_x) = (0usize, u16::MAX, 0u16);
                let (mut min_y, mut max_y) = (u16::MAX, 0u16);
                for (index, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
                    if pixel[3] < 128 {
                        continue;
                    }
                    let is_orange = pixel[0] >= 240
                        && pixel[0].saturating_sub(pixel[1]) > 55
                        && pixel[1] > pixel[2];
                    if is_orange {
                        orange += 1;
                        let pixel_index = u16::try_from(index).expect("chi so pixel vua u16");
                        let pos_x = pixel_index % width;
                        let pos_y = pixel_index / width;
                        min_x = min_x.min(pos_x);
                        max_x = max_x.max(pos_x);
                        min_y = min_y.min(pos_y);
                        max_y = max_y.max(pos_y);
                    }
                }
                assert!(orange > 0, "{letter} {size}px thieu chu cam");
                let center_twice = i32::from(size) - 1;
                assert!(
                    (i32::from(min_x) + i32::from(max_x) - center_twice).abs() <= 1,
                    "{letter} {size}px lech ngang: x={min_x}..={max_x}"
                );
                assert!(
                    (i32::from(min_y) + i32::from(max_y) - center_twice).abs() <= 1,
                    "{letter} {size}px lech doc: y={min_y}..={max_y}"
                );
            }
        }
    }

    /// EN: Win32 accepts the embedded PNG-based ICO entries for both V/E modes.
    /// VI: Win32 chấp nhận các entry ICO nén PNG nhúng cho cả hai chế độ V/E.
    #[test]
    fn i8_load_icon_works_for_both_modes() {
        for vn in [true, false] {
            let icon = load(vn).expect("tao duoc HICON");
            destroy(icon);
        }
    }
}
