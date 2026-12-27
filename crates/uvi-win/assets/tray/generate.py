"""Sinh hai icon khay V/E (Sage Field nền phẳng + mực đậm + cam Flare) từ hình học vector.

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

INK_STOPS = ((0.0, (49, 58, 51)), (0.55, (28, 33, 29)), (1.0, (18, 22, 19)))
ORANGE_STOPS = ((0.0, (255, 138, 93)), (0.45, (255, 114, 71)), (1.0, (208, 90, 52)))
SAGE_SOLID = (195, 216, 197)  # #c3d8c5 — Sage Field, nền phẳng (D29).


def lerp(a: tuple[int, int, int], b: tuple[int, int, int], t: float) -> tuple[int, int, int]:
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))  # type: ignore[return-value]


def gradient(stops, width: int = MASTER, height: int = MASTER) -> Image.Image:
    """Gradient dọc cho mực chữ và nét cam (nền tile dùng màu phẳng)."""
    column = Image.new("RGB", (1, height))
    pixels = column.load()
    for y in range(height):
        t = y / (height - 1)
        color = stops[-1][1]
        for i in range(len(stops) - 1):
            p0, c0 = stops[i]
            p1, c1 = stops[i + 1]
            if p0 <= t <= p1:
                color = lerp(c0, c1, (t - p0) / (p1 - p0))
                break
        pixels[0, y] = color
    return column.resize((width, height), Image.Resampling.BILINEAR)


def v_mask(cx: float, cy: float, height: float, orange_only: bool) -> Image.Image:
    """Chữ V dựng theo đúng dáng chữ V trong icon UVI; nửa phải màu cam."""
    mask = Image.new("L", (MASTER, MASTER), 0)
    draw = ImageDraw.Draw(mask)
    scale = height / 330.0
    dark = [(-138, -165), (-62, -165), (0, 8), (62, -165), (138, -165), (22, 165), (-20, 165)]
    right = [(0, 8), (62, -165), (138, -165), (22, 165)]
    points = right if orange_only else dark
    draw.polygon([(cx + x * scale, cy + y * scale) for x, y in points], fill=255)
    return mask


def e_mask(cx: float, cy: float, height: float, orange_only: bool) -> Image.Image:
    """Chữ E: thân trái màu cam, ba nhánh mực đậm; các nhánh chạm thân."""
    mask = Image.new("L", (MASTER, MASTER), 0)
    draw = ImageDraw.Draw(mask)
    scale = height / 330.0
    radius = 12 * scale

    def box(x0: float, y0: float, x1: float, y1: float):
        return [cx + x0 * scale, cy + y0 * scale, cx + x1 * scale, cy + y1 * scale]

    if orange_only:
        draw.rounded_rectangle(box(-110, -165, -28, 165), radius=radius, fill=255)
    else:
        draw.rounded_rectangle(box(-48, -165, 110, -83), radius=radius, fill=255)
        draw.rounded_rectangle(box(-48, 83, 110, 165), radius=radius, fill=255)
        draw.rounded_rectangle(box(-48, -41, 75, 41), radius=radius, fill=255)
    return mask


def render_master(letter: str) -> Image.Image:
    """Một khung 1024 px RGBA: tile Sage phẳng bo góc, chữ căn tâm hộp mực."""
    tile_mask = Image.new("L", (MASTER, MASTER), 0)
    ImageDraw.Draw(tile_mask).rounded_rectangle(
        [12, 12, MASTER - 12, MASTER - 12], radius=210, fill=255
    )
    out = Image.new("RGBA", (MASTER, MASTER), (0, 0, 0, 0))
    out.paste(Image.new("RGB", (MASTER, MASTER), SAGE_SOLID), (0, 0), tile_mask)

    # Viền mảnh như icon ứng dụng, đủ để tách tile Sage khỏi taskbar sáng.
    draw = ImageDraw.Draw(out)
    draw.rounded_rectangle(
        [15, 15, MASTER - 15, MASTER - 15],
        radius=207,
        outline=(244, 250, 241, 105),
        width=4,
    )
    draw.rounded_rectangle(
        [12, 12, MASTER - 12, MASTER - 12],
        radius=210,
        outline=(28, 33, 29, 55),
        width=4,
    )

    cx = cy = MASTER / 2
    height = 580.0 if letter == "V" else 574.0
    orange_mask = (
        v_mask(cx, cy, height, orange_only=True)
        if letter == "V"
        else e_mask(cx, cy, height, orange_only=True)
    )
    dark_mask = (
        v_mask(cx, cy, height, orange_only=False)
        if letter == "V"
        else e_mask(cx, cy, height, orange_only=False)
    )
    # Vẽ mực đậm trước rồi phủ nét cam lên để chỗ nối không có khe nền.
    ink = gradient(INK_STOPS)
    flare = gradient(ORANGE_STOPS)
    out.paste(ink, (0, 0), dark_mask)
    out.paste(flare, (0, 0), orange_mask)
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
