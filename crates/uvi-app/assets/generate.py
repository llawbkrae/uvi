"""Sinh icon ứng dụng uvi (D30, phương án B) từ chữ thường Segoe UI Bold.

Chạy: python generate.py (cần Pillow và Segoe UI Bold sẵn có trên Windows).

Kết quả:
- assets/uvi.ico: resource cho Explorer/lối tắt (9 khung PNG RGBA 16–256 px).
- ../../uvi-settings/assets/uvi-icon-sage-64.png: bitmap 64 px cho Options::icon
  (taskbar/Alt+Tab) và titlebar CPUI vẽ 20×20.

Icon dùng màu phẳng Sage #c3d8c5, mực #1c211d, cam Flare #ff7247; không gradient,
không bóng mờ. Chữ `uvi` thường nhỏ hơn bản UVI in hoa D24–D29; chữ i (cả chấm)
màu cam. Build không cần Python: các asset đã sinh sẵn được nhúng vào binary.
"""
from __future__ import annotations

import io
import struct
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
SETTINGS_ASSET = HERE.parents[1] / "uvi-settings" / "assets" / "uvi-icon-sage-64.png"
FONT = Path("C:/Windows/Fonts/segoeuib.ttf")  # Segoe UI Bold.

MASTER = 1024
SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
TEXT_WIDTH = 471  # Hộp mực rộng 46% tile, đúng phương án B người dùng đã chọn.

SAGE = (195, 216, 197)  # #c3d8c5 — Sage Field.
INK = (28, 33, 29)  # #1c211d — mực đậm.
FLARE = (255, 114, 71)  # #ff7247 — cam Flare.


def tile_mask() -> Image.Image:
    mask = Image.new("L", (MASTER, MASTER), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        [32, 32, MASTER - 32, MASTER - 32], radius=218, fill=255
    )
    return mask


def shifted(mask: Image.Image, dx: int, dy: int) -> Image.Image:
    out = Image.new("L", mask.size, 0)
    out.paste(mask, (dx, dy))
    return out


def letter_masks() -> tuple[Image.Image, Image.Image]:
    """Trả mask mực và mask cam của chữ `uvi`, căn tâm theo hộp mực nhìn thấy."""
    if not FONT.is_file():
        raise FileNotFoundError(f"không tìm thấy font Segoe UI Bold: {FONT}")

    # Đo hộp mực thật (không phải advance/line box) để chữ rộng đúng 471 px ở 1024.
    probe = ImageFont.truetype(str(FONT), 400)
    p_uv = Image.new("L", (1400, 700), 0)
    ImageDraw.Draw(p_uv).text((0, 0), "uv", font=probe, fill=255)
    p_i = Image.new("L", (1400, 700), 0)
    p_i_x = probe.getlength("uvi") - probe.getlength("i")
    ImageDraw.Draw(p_i).text((p_i_x, 0), "i", font=probe, fill=255)
    probe_bbox = ImageChops.lighter(p_uv, p_i).getbbox()
    if probe_bbox is None:
        raise RuntimeError("không đo được hộp mực chữ uvi")
    size = round(400 * TEXT_WIDTH / (probe_bbox[2] - probe_bbox[0]))
    face = ImageFont.truetype(str(FONT), size)

    uv = Image.new("L", (1400, 700), 0)
    ImageDraw.Draw(uv).text((0, 0), "uv", font=face, fill=255)
    i_x = face.getlength("uvi") - face.getlength("i")
    orange = Image.new("L", (1400, 700), 0)
    ImageDraw.Draw(orange).text((i_x, 0), "i", font=face, fill=255)

    union = ImageChops.lighter(uv, orange)
    bbox = union.getbbox()
    if bbox is None:
        raise RuntimeError("không dựng được mask chữ uvi")
    left, top, right, bottom = bbox
    dx = round((MASTER - (right - left)) / 2) - left
    dy = round((MASTER - (bottom - top)) / 2) - top
    crop = (0, 0, MASTER, MASTER)
    return shifted(uv, dx, dy).crop(crop), shifted(orange, dx, dy).crop(crop)


def render_master() -> Image.Image:
    """Một khung 1024 px RGBA: tile Sage phẳng, `uv` mực đậm, `i` cam Flare."""
    mask = tile_mask()
    out = Image.new("RGBA", (MASTER, MASTER), (0, 0, 0, 0))
    out.paste(Image.new("RGB", (MASTER, MASTER), SAGE), (0, 0), mask)

    # Viền phẳng mảnh như icon khay D29 để tách tile khỏi cả nền sáng lẫn tối.
    draw = ImageDraw.Draw(out)
    draw.rounded_rectangle(
        [32, 32, MASTER - 32, MASTER - 32],
        radius=218,
        outline=(28, 33, 29, 55),
        width=4,
    )
    draw.rounded_rectangle(
        [36, 36, MASTER - 36, MASTER - 36],
        radius=214,
        outline=(244, 250, 241, 105),
        width=3,
    )

    ink_mask, orange_mask = letter_masks()
    out.paste(Image.new("RGB", (MASTER, MASTER), INK), (0, 0), ink_mask)
    out.paste(Image.new("RGB", (MASTER, MASTER), FLARE), (0, 0), orange_mask)
    return out


def frames(master: Image.Image):
    for size in SIZES:
        yield size, master.resize((size, size), Image.Resampling.LANCZOS)


def ico_bytes(master: Image.Image) -> bytes:
    """ICO chứa PNG RGBA 32-bit cho từng kích thước, xếp tăng dần."""
    images: list[tuple[int, bytes]] = []
    for size, image in frames(master):
        buf = io.BytesIO()
        image.save(buf, format="PNG", optimize=True)
        images.append((size, buf.getvalue()))
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries = bytearray()
    payload = bytearray()
    for size, png in images:
        entry_size = 0 if size == 256 else size
        entries += struct.pack(
            "<BBBBHHII", entry_size, entry_size, 0, 0, 1, 32, len(png), offset
        )
        payload += png
        offset += len(png)
    return header + bytes(entries) + bytes(payload)


def main() -> None:
    master = render_master()
    target = HERE / "uvi.ico"
    target.write_bytes(ico_bytes(master))
    print(
        f"{target.name}: {len(SIZES)} khung {SIZES[0]}–{SIZES[-1]} px, "
        f"{target.stat().st_size} byte"
    )

    settings_target = SETTINGS_ASSET.resolve()
    master.resize((64, 64), Image.Resampling.LANCZOS).save(
        settings_target, format="PNG", optimize=True
    )
    print(f"{settings_target.name}: 64 px, {settings_target.stat().st_size} byte")


if __name__ == "__main__":
    main()
