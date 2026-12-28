"""Sinh hai icon khay V/E: chỉ chữ V/E màu cam Flare trên nền trong suốt.

Chạy: python generate.py (cần Pillow). Kết quả là v.ico và e.ico nằm cạnh script;
các file này được nhúng vào uvi.exe nên lúc build không cần Python.

Mỗi khung được vẽ ở 1024 px rồi thu nhỏ LANCZOS, nên chữ được căn theo hộp mực
nhìn thấy của từng khung, không theo line box / baseline của font.
"""
from __future__ import annotations

import io
import struct
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
MASTER = 1024
SIZES = (16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64)

ORANGE = (255, 114, 71)  # #ff7247 — cam Flare, màu chữ duy nhất.
V_WIDEN = 1.2
E_WIDEN = 1.35


def v_mask(cx: float, cy: float, height: float) -> Image.Image:
    """Chữ V dựng theo đúng dáng chữ V trong icon UVI, giãn ngang 1,2 lần."""
    mask = Image.new("L", (MASTER, MASTER), 0)
    draw = ImageDraw.Draw(mask)
    scale = height / 330.0
    points = [(-138, -165), (-62, -165), (0, 8), (62, -165), (138, -165), (22, 165), (-20, 165)]
    draw.polygon([(cx + x * V_WIDEN * scale, cy + y * scale) for x, y in points], fill=255)
    return mask


def e_mask(cx: float, cy: float, height: float) -> Image.Image:
    """Chữ E: thân trái, nhánh trên/dưới dài và nhánh giữa ngắn hơn; giãn ngang 1,35 lần."""
    mask = Image.new("L", (MASTER, MASTER), 0)
    draw = ImageDraw.Draw(mask)
    scale = height / 330.0
    radius = 12 * scale

    def box(x0: float, y0: float, x1: float, y1: float):
        return [
            cx + x0 * E_WIDEN * scale,
            cy + y0 * scale,
            cx + x1 * E_WIDEN * scale,
            cy + y1 * scale,
        ]

    draw.rounded_rectangle(box(-110, -165, -28, 165), radius=radius, fill=255)
    draw.rounded_rectangle(box(-48, -165, 110, -83), radius=radius, fill=255)
    draw.rounded_rectangle(box(-48, 83, 110, 165), radius=radius, fill=255)
    draw.rounded_rectangle(box(-48, -41, 75, 41), radius=radius, fill=255)
    return mask


def render_master(letter: str) -> Image.Image:
    """Một khung 1024 px RGBA: nền trong suốt, chữ cam căn tâm hộp mực."""
    cx = cy = MASTER / 2
    height = 800.0
    mask = v_mask(cx, cy, height) if letter == "V" else e_mask(cx, cy, height)
    out = Image.new("RGBA", (MASTER, MASTER), (0, 0, 0, 0))
    out.paste(Image.new("RGBA", (MASTER, MASTER), ORANGE + (255,)), (0, 0), mask)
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
        entries += struct.pack(
            "<BBBBHHII", size, size, 0, 0, 1, 32, len(png), offset
        )
        payload += png
        offset += len(png)
    return header + bytes(entries) + bytes(payload)


def main() -> None:
    for letter in ("V", "E"):
        master = render_master(letter)
        target = HERE / f"{letter.lower()}.ico"
        target.write_bytes(ico_bytes(master))
        print(f"{target.name}: {len(SIZES)} khung, {target.stat().st_size} byte")


if __name__ == "__main__":
    main()
