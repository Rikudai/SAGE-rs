"""
Token-Efficient Perception & Grounding Helper for PC & 3D-Game Macros.

Capabilities:
1. Screen & ROI capture using mss / PIL if installed, with a 100% pure-Python
   Win32 ctypes GDI BitBlt + pure-Python PNG encoder fallback so it works out
   of the box on Windows with zero external packages.
2. TokenGate Keyframe Diffing: fast 16x16 grayscale signature + mean pixel
   delta between before/after frames (0 VLM tokens).
3. ROI Cropping & Downscaling (default max_width=1024) to cut visual token
   cost by 60-80%.
4. Set-of-Mark (SoM) Coordinate Grid Overlay (A1..H6) and cell-to-screen
   pixel coordinate conversion (supports optional quadrant suffix like D3:tl).
5. Zero-Token Minimap Waypoint / GPS Trail Color Tracking (e.g. RDR2 red GPS
   trail or yellow objective markers) returning local steering hints.
"""

from __future__ import annotations

import ctypes
import hashlib
import os
import re
import struct
import zlib
from dataclasses import dataclass
from typing import Any, Dict, List, Optional, Sequence, Tuple

try:
    import mss  # type: ignore
except Exception:
    mss = None

try:
    from PIL import Image, ImageDraw  # type: ignore
except Exception:
    Image = None
    ImageDraw = None

from input_driver import enable_dpi_awareness, get_screen_size

# ---------------------------------------------------------------------------
# Default ROIs and Color Profiles
# ---------------------------------------------------------------------------

DEFAULT_ROIS: Dict[str, List[float]] = {
    "full": [0.0, 0.0, 1.0, 1.0],
    "minimap": [0.015, 0.72, 0.19, 0.25],
    "map": [0.05, 0.08, 0.90, 0.84],
    "center": [0.25, 0.25, 0.50, 0.50],
    "top_hud": [0.0, 0.0, 1.0, 0.18],
    "hud": [0.0, 0.78, 1.0, 0.22],
}

DEFAULT_COLOR_PROFILES: Dict[str, Dict[str, Any]] = {
    "rdr2_red_gps": {
        "r_min": 165,
        "r_max": 255,
        "g_min": 0,
        "g_max": 78,
        "b_min": 0,
        "b_max": 78,
        "r_minus_g_min": 90,
        "min_pixels": 12,
    },
    "yellow_objective": {
        "r_min": 195,
        "r_max": 255,
        "g_min": 165,
        "g_max": 255,
        "b_min": 0,
        "b_max": 90,
        "r_minus_g_min": -60,
        "min_pixels": 10,
    },
    "blue_marker": {
        "r_min": 0,
        "r_max": 100,
        "g_min": 140,
        "g_max": 255,
        "b_min": 185,
        "b_max": 255,
        "r_minus_g_min": -255,
        "min_pixels": 10,
    },
}

# 5x7 compact bitmap font for pure-Python SoM grid labels (A-Z, 0-9)
_FONT_5X7: Dict[str, Tuple[int, ...]] = {
    "A": (0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11),
    "B": (0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E),
    "C": (0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E),
    "D": (0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C),
    "E": (0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F),
    "F": (0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10),
    "G": (0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F),
    "H": (0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11),
    "I": (0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E),
    "J": (0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C),
    "K": (0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11),
    "L": (0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F),
    "M": (0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11),
    "N": (0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11),
    "O": (0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E),
    "P": (0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10),
    "Q": (0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D),
    "R": (0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11),
    "S": (0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E),
    "T": (0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04),
    "U": (0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E),
    "V": (0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04),
    "W": (0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11),
    "X": (0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11),
    "Y": (0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04),
    "Z": (0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F),
    "0": (0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E),
    "1": (0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E),
    "2": (0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F),
    "3": (0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E),
    "4": (0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02),
    "5": (0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E),
    "6": (0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E),
    "7": (0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08),
    "8": (0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E),
    "9": (0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E),
}


@dataclass
class Frame:
    """Lightweight RGB image container independent of PIL/OpenCV."""

    width: int
    height: int
    rgb: bytearray
    backend: str = "gdi"


# ---------------------------------------------------------------------------
# Win32 GDI Fallback Screen Capture (zero external dependencies)
# ---------------------------------------------------------------------------

SRCCOPY = 0x00CC0020
CAPTUREBLT = 0x40000000
DIB_RGB_COLORS = 0


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", ctypes.c_uint32),
        ("biWidth", ctypes.c_int32),
        ("biHeight", ctypes.c_int32),
        ("biPlanes", ctypes.c_uint16),
        ("biBitCount", ctypes.c_uint16),
        ("biCompression", ctypes.c_uint32),
        ("biSizeImage", ctypes.c_uint32),
        ("biXPelsPerMeter", ctypes.c_int32),
        ("biYPelsPerMeter", ctypes.c_int32),
        ("biClrUsed", ctypes.c_uint32),
        ("biClrImportant", ctypes.c_uint32),
    ]


class BITMAPINFO(ctypes.Structure):
    _fields_ = [
        ("bmiHeader", BITMAPINFOHEADER),
        ("bmiColors", ctypes.c_uint32 * 3),
    ]


_user32 = ctypes.WinDLL("user32", use_last_error=True)
_gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)

_user32.GetDC.argtypes = (ctypes.c_void_p,)
_user32.GetDC.restype = ctypes.c_void_p
_user32.ReleaseDC.argtypes = (ctypes.c_void_p, ctypes.c_void_p)
_user32.ReleaseDC.restype = ctypes.c_int

_gdi32.CreateCompatibleDC.argtypes = (ctypes.c_void_p,)
_gdi32.CreateCompatibleDC.restype = ctypes.c_void_p
_gdi32.CreateCompatibleBitmap.argtypes = (ctypes.c_void_p, ctypes.c_int, ctypes.c_int)
_gdi32.CreateCompatibleBitmap.restype = ctypes.c_void_p
_gdi32.SelectObject.argtypes = (ctypes.c_void_p, ctypes.c_void_p)
_gdi32.SelectObject.restype = ctypes.c_void_p
_gdi32.BitBlt.argtypes = (
    ctypes.c_void_p,
    ctypes.c_int,
    ctypes.c_int,
    ctypes.c_int,
    ctypes.c_int,
    ctypes.c_void_p,
    ctypes.c_int,
    ctypes.c_int,
    ctypes.c_uint32,
)
_gdi32.BitBlt.restype = ctypes.c_int
_gdi32.GetDIBits.argtypes = (
    ctypes.c_void_p,
    ctypes.c_void_p,
    ctypes.c_uint,
    ctypes.c_uint,
    ctypes.c_void_p,
    ctypes.POINTER(BITMAPINFO),
    ctypes.c_uint,
)
_gdi32.GetDIBits.restype = ctypes.c_int
_gdi32.DeleteObject.argtypes = (ctypes.c_void_p,)
_gdi32.DeleteObject.restype = ctypes.c_int
_gdi32.DeleteDC.argtypes = (ctypes.c_void_p,)
_gdi32.DeleteDC.restype = ctypes.c_int


def _capture_gdi(x: int, y: int, w: int, h: int) -> Frame:
    hdc_screen = _user32.GetDC(None)
    if not hdc_screen:
        raise RuntimeError("Win32 GetDC(0) failed.")
    hdc_mem = None
    hbm = None
    old_obj = None
    try:
        hdc_mem = _gdi32.CreateCompatibleDC(hdc_screen)
        if not hdc_mem:
            raise RuntimeError("Win32 CreateCompatibleDC failed.")
        hbm = _gdi32.CreateCompatibleBitmap(hdc_screen, w, h)
        if not hbm:
            raise RuntimeError("Win32 CreateCompatibleBitmap failed.")
        old_obj = _gdi32.SelectObject(hdc_mem, hbm)
        ok = _gdi32.BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, x, y, SRCCOPY | CAPTUREBLT)
        if not ok:
            ok = _gdi32.BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, x, y, SRCCOPY)
        if not ok:
            raise RuntimeError("Win32 BitBlt screen capture failed.")

        bmi = BITMAPINFO()
        bmi.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
        bmi.bmiHeader.biWidth = w
        bmi.bmiHeader.biHeight = -h  # top-down scanlines
        bmi.bmiHeader.biPlanes = 1
        bmi.bmiHeader.biBitCount = 32
        bmi.bmiHeader.biCompression = 0  # BI_RGB

        buf = (ctypes.c_ubyte * (w * h * 4))()
        lines = _gdi32.GetDIBits(hdc_mem, hbm, 0, h, buf, ctypes.byref(bmi), DIB_RGB_COLORS)
        if lines == 0:
            raise RuntimeError("Win32 GetDIBits returned 0 scanlines.")

        raw = memoryview(buf).tobytes()
        rgb = bytearray(w * h * 3)
        rgb[0::3] = raw[2::4]  # R
        rgb[1::3] = raw[1::4]  # G
        rgb[2::3] = raw[0::4]  # B
        return Frame(width=w, height=h, rgb=rgb, backend="win32_gdi")
    finally:
        if old_obj and hdc_mem:
            _gdi32.SelectObject(hdc_mem, old_obj)
        if hbm:
            _gdi32.DeleteObject(hbm)
        if hdc_mem:
            _gdi32.DeleteDC(hdc_mem)
        _user32.ReleaseDC(None, hdc_screen)


# ---------------------------------------------------------------------------
# ROI Resolution & Screen Capture
# ---------------------------------------------------------------------------

def resolve_roi(
    roi: Any,
    config_rois: Optional[Dict[str, Sequence[float]]] = None,
) -> Tuple[str, List[float]]:
    """Resolve named ROI or normalized [x, y, w, h] into (name, [x, y, w, h])."""
    merged = dict(DEFAULT_ROIS)
    if config_rois:
        for k, v in config_rois.items():
            if isinstance(v, (list, tuple)) and len(v) == 4:
                merged[k] = [float(c) for c in v]

    if roi is None or roi == "":
        return "full", merged["full"]
    if isinstance(roi, str):
        key = roi.strip().lower()
        if key not in merged:
            raise ValueError(f"Unknown ROI preset '{roi}'. Valid: {sorted(merged.keys())}")
        return key, list(merged[key])
    if isinstance(roi, (list, tuple)) and len(roi) == 4:
        x, y, w, h = [float(c) for c in roi]
        x = max(0.0, min(0.99, x))
        y = max(0.0, min(0.99, y))
        w = max(0.01, min(1.0 - x, w))
        h = max(0.01, min(1.0 - y, h))
        return "custom", [x, y, w, h]
    raise ValueError("ROI must be a preset name or a 4-element [x, y, w, h] array.")


def capture_region(
    roi: Any = "full",
    config_rois: Optional[Dict[str, Sequence[float]]] = None,
    max_width: Optional[int] = 1024,
) -> Tuple[Frame, Dict[str, Any]]:
    """
    Capture the requested screen ROI and optionally downscale to max_width.
    Returns (Frame, metadata_dict).
    """
    enable_dpi_awareness()
    screen_w, screen_h = get_screen_size()
    roi_name, roi_box = resolve_roi(roi, config_rois)

    px = max(0, min(screen_w - 1, int(round(roi_box[0] * screen_w))))
    py = max(0, min(screen_h - 1, int(round(roi_box[1] * screen_h))))
    pw = max(2, min(screen_w - px, int(round(roi_box[2] * screen_w))))
    ph = max(2, min(screen_h - py, int(round(roi_box[3] * screen_h))))

    frame: Optional[Frame] = None
    if mss is not None:
        try:
            with mss.mss() as sct:
                mon = {"left": px, "top": py, "width": pw, "height": ph}
                shot = sct.grab(mon)
                frame = Frame(
                    width=shot.width,
                    height=shot.height,
                    rgb=bytearray(shot.rgb),
                    backend="mss",
                )
        except Exception:
            frame = None

    if frame is None:
        frame = _capture_gdi(px, py, pw, ph)

    if max_width and max_width > 0 and frame.width > max_width:
        scale = max_width / float(frame.width)
        new_w = int(max_width)
        new_h = max(2, int(round(frame.height * scale)))
        frame = resize_frame(frame, new_w, new_h)

    meta = {
        "screen_width": screen_w,
        "screen_height": screen_h,
        "roi": roi_name,
        "roi_box": roi_box,
        "capture_rect_px": [px, py, pw, ph],
        "width": frame.width,
        "height": frame.height,
        "capture_backend": frame.backend,
    }
    return frame, meta


def resize_frame(frame: Frame, new_w: int, new_h: int) -> Frame:
    """Resize Frame using PIL Lanczos if available, else fast pure-Python sampling."""
    if new_w == frame.width and new_h == frame.height:
        return frame
    if Image is not None:
        im = Image.frombytes("RGB", (frame.width, frame.height), bytes(frame.rgb))
        resample = getattr(Image, "Resampling", Image).LANCZOS
        im = im.resize((new_w, new_h), resample)
        return Frame(width=new_w, height=new_h, rgb=bytearray(im.tobytes()), backend=frame.backend)

    src = frame.rgb
    sw, sh = frame.width, frame.height
    out = bytearray(new_w * new_h * 3)
    x_map = [min(sw - 1, int(x * sw / new_w)) * 3 for x in range(new_w)]
    for y in range(new_h):
        sy = min(sh - 1, int(y * sh / new_h))
        src_row = sy * sw * 3
        dst_row = y * new_w * 3
        for x in range(new_w):
            si = src_row + x_map[x]
            di = dst_row + x * 3
            out[di] = src[si]
            out[di + 1] = src[si + 1]
            out[di + 2] = src[si + 2]
    return Frame(width=new_w, height=new_h, rgb=out, backend=frame.backend)


# ---------------------------------------------------------------------------
# Pure-Python Drawing & PNG Encoding
# ---------------------------------------------------------------------------

def _fill_rect(
    frame: Frame,
    x0: int,
    y0: int,
    x1: int,
    y1: int,
    color: Tuple[int, int, int],
) -> None:
    w, h = frame.width, frame.height
    rx0 = max(0, min(w, x0))
    rx1 = max(0, min(w, x1))
    ry0 = max(0, min(h, y0))
    ry1 = max(0, min(h, y1))
    if rx0 >= rx1 or ry0 >= ry1:
        return
    r, g, b = color
    row_bytes = bytes((r, g, b)) * (rx1 - rx0)
    rgb = frame.rgb
    stride = w * 3
    for y in range(ry0, ry1):
        start = y * stride + rx0 * 3
        rgb[start : start + len(row_bytes)] = row_bytes


def _draw_text_bitmap(
    frame: Frame,
    x: int,
    y: int,
    text: str,
    color: Tuple[int, int, int],
    scale: int = 2,
) -> None:
    cursor_x = x
    for ch in text.upper():
        glyph = _FONT_5X7.get(ch)
        if glyph is None:
            cursor_x += 6 * scale
            continue
        for row_idx, bits in enumerate(glyph):
            for col_idx in range(5):
                if bits & (1 << (4 - col_idx)):
                    px = cursor_x + col_idx * scale
                    py = y + row_idx * scale
                    _fill_rect(frame, px, py, px + scale, py + scale, color)
        cursor_x += 6 * scale


def draw_som_grid(frame: Frame, cols: int = 8, rows: int = 6) -> Frame:
    """
    Draw a high-contrast Set-of-Mark (SoM) coordinate grid (A1..H6) directly
    onto the Frame so a VLM can select cells without pixel hallucination.
    """
    cols = max(1, min(26, int(cols)))
    rows = max(1, min(26, int(rows)))
    w, h = frame.width, frame.height

    line_dark = (15, 15, 15)
    line_bright = (255, 230, 40)
    badge_bg = (18, 18, 22)
    badge_fg = (255, 240, 80)

    # Vertical grid lines
    for c in range(1, cols):
        gx = int(round(c * w / cols))
        _fill_rect(frame, gx - 1, 0, gx + 2, h, line_dark)
        _fill_rect(frame, gx, 0, gx + 1, h, line_bright)

    # Horizontal grid lines
    for r in range(1, rows):
        gy = int(round(r * h / rows))
        _fill_rect(frame, 0, gy - 1, w, gy + 2, line_dark)
        _fill_rect(frame, 0, gy, w, gy + 1, line_bright)

    # Outer border
    _fill_rect(frame, 0, 0, w, 2, line_bright)
    _fill_rect(frame, 0, h - 2, w, h, line_bright)
    _fill_rect(frame, 0, 0, 2, h, line_bright)
    _fill_rect(frame, w - 2, 0, w, h, line_bright)

    # Cell labels (A1..H6)
    cell_w = w / float(cols)
    cell_h = h / float(rows)
    scale = 2 if (cell_w >= 70 and cell_h >= 45) else 1

    for r in range(rows):
        for c in range(cols):
            label = f"{chr(ord('A') + c)}{r + 1}"
            text_w = len(label) * 6 * scale - scale
            text_h = 7 * scale
            pad = 3 * scale
            bx0 = int(round(c * cell_w)) + 4
            by0 = int(round(r * cell_h)) + 4
            bx1 = bx0 + text_w + pad * 2
            by1 = by0 + text_h + pad * 2
            _fill_rect(frame, bx0, by0, bx1, by1, badge_bg)
            _draw_text_bitmap(frame, bx0 + pad, by0 + pad, label, badge_fg, scale=scale)

    return frame


def save_frame_png(frame: Frame, path: str) -> str:
    """Save Frame to a PNG file using PIL if available or pure-Python PNG."""
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    if Image is not None:
        im = Image.frombytes("RGB", (frame.width, frame.height), bytes(frame.rgb))
        im.save(path, format="PNG", optimize=True)
        return path

    def _chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack("!I", len(data)) + tag + data + struct.pack("!I", crc)

    w, h = frame.width, frame.height
    stride = w * 3
    raw_rows = bytearray()
    rgb = frame.rgb
    for y in range(h):
        raw_rows.append(0)  # PNG filter type 0 (None)
        start = y * stride
        raw_rows.extend(rgb[start : start + stride])

    ihdr = struct.pack("!IIBBBBB", w, h, 8, 2, 0, 0, 0)  # 8-bit RGB
    idat = zlib.compress(bytes(raw_rows), level=6)
    png_bytes = (
        b"\x89PNG\r\n\x1a\n"
        + _chunk(b"IHDR", ihdr)
        + _chunk(b"IDAT", idat)
        + _chunk(b"IEND", b"")
    )
    with open(path, "wb") as f:
        f.write(png_bytes)
    return path


# ---------------------------------------------------------------------------
# Grid Cell -> Physical Screen Pixel Coordinates
# ---------------------------------------------------------------------------

_CELL_RE = re.compile(r"^\s*([A-Za-z])\s*(\d{1,2})(?::(tl|tr|bl|br|c|t|b|l|r))?\s*$")

_SUB_OFFSETS: Dict[str, Tuple[float, float]] = {
    "c": (0.50, 0.50),
    "tl": (0.25, 0.25),
    "tr": (0.75, 0.25),
    "bl": (0.25, 0.75),
    "br": (0.75, 0.75),
    "t": (0.50, 0.25),
    "b": (0.50, 0.75),
    "l": (0.25, 0.50),
    "r": (0.75, 0.50),
}


def grid_cell_to_xy(
    cell: str,
    screen_w: int,
    screen_h: int,
    roi_box: Sequence[float] = (0.0, 0.0, 1.0, 1.0),
    grid_cols: int = 8,
    grid_rows: int = 6,
) -> Tuple[int, int]:
    """
    Convert a Set-of-Mark cell label (e.g. 'D3' or 'D3:tr') into absolute
    physical screen (x, y) pixel coordinates accounting for the ROI box.
    """
    m = _CELL_RE.match(str(cell))
    if not m:
        raise ValueError(
            f"Invalid grid cell '{cell}'. Expected format like 'D3' or 'D3:tl'."
        )
    col_ch = m.group(1).upper()
    row_num = int(m.group(2))
    sub = (m.group(3) or "c").lower()

    col_idx = ord(col_ch) - ord("A")
    row_idx = row_num - 1
    if not (0 <= col_idx < grid_cols):
        raise ValueError(
            f"Grid column '{col_ch}' out of range for grid_cols={grid_cols}."
        )
    if not (0 <= row_idx < grid_rows):
        raise ValueError(
            f"Grid row '{row_num}' out of range for grid_rows={grid_rows}."
        )

    ox, oy = _SUB_OFFSETS[sub]
    rx, ry, rw, rh = [float(v) for v in roi_box]

    norm_x = rx + rw * ((col_idx + ox) / float(grid_cols))
    norm_y = ry + rh * ((row_idx + oy) / float(grid_rows))

    px = max(0, min(screen_w - 1, int(round(norm_x * screen_w))))
    py = max(0, min(screen_h - 1, int(round(norm_y * screen_h))))
    return px, py


# ---------------------------------------------------------------------------
# TokenGate Keyframe Diffing (0 VLM tokens)
# ---------------------------------------------------------------------------

def compute_frame_signature(frame: Frame, grid_size: int = 16) -> Dict[str, Any]:
    """
    Compute a compact 16x16 grayscale signature and short SHA-256 hash for
    instant zero-token TokenGate before/after change detection.
    """
    w, h = frame.width, frame.height
    rgb = frame.rgb
    stride = w * 3
    cells: List[int] = []

    for gy in range(grid_size):
        sy = min(h - 1, int((gy + 0.5) * h / grid_size))
        row_off = sy * stride
        for gx in range(grid_size):
            sx = min(w - 1, int((gx + 0.5) * w / grid_size))
            idx = row_off + sx * 3
            lum = (rgb[idx] * 77 + rgb[idx + 1] * 150 + rgb[idx + 2] * 29) >> 8
            cells.append(lum)

    digest = hashlib.sha256(bytes(cells)).hexdigest()[:16]
    return {
        "hash": digest,
        "grid": cells,
        "width": w,
        "height": h,
    }


def diff_frames(
    sig_before: Dict[str, Any],
    sig_after: Dict[str, Any],
    threshold: float = 0.015,
) -> Dict[str, Any]:
    """Compare two TokenGate signatures and return normalized diff metrics."""
    a = sig_before.get("grid", [])
    b = sig_after.get("grid", [])
    n = min(len(a), len(b))
    if n == 0:
        return {
            "screen_changed": False,
            "diff_score": 0.0,
            "max_delta": 0.0,
            "changed_cells": 0,
            "threshold": float(threshold),
        }

    total = 0.0
    max_d = 0.0
    changed = 0
    for i in range(n):
        d = abs(a[i] - b[i]) / 255.0
        total += d
        if d > max_d:
            max_d = d
        if d >= 0.04:
            changed += 1

    score = total / float(n)
    return {
        "screen_changed": score >= float(threshold),
        "diff_score": round(score, 5),
        "max_delta": round(max_d, 5),
        "changed_cells": changed,
        "threshold": float(threshold),
    }


# ---------------------------------------------------------------------------
# Zero-Token Minimap Waypoint / GPS Trail Color Tracker
# ---------------------------------------------------------------------------

def analyze_minimap_waypoint(
    frame: Frame,
    color_profile: str = "rdr2_red_gps",
    config_profiles: Optional[Dict[str, Dict[str, Any]]] = None,
) -> Dict[str, Any]:
    """
    Lightweight pixel-color heuristic for minimap GPS/waypoint tracking
    (e.g. RDR2 crimson GPS route or yellow mission beacon) with 0 LLM tokens.

    Returns steering hint ('left', 'right', 'straight', 'arrived'),
    turn_strength (0..1), pixel_count, and normalized centroid [cx, cy].
    """
    profiles = dict(DEFAULT_COLOR_PROFILES)
    if config_profiles:
        profiles.update(config_profiles)

    prof = profiles.get(color_profile)
    if not prof:
        raise ValueError(
            f"Unknown color_profile '{color_profile}'. Valid: {sorted(profiles.keys())}"
        )

    r_min = int(prof.get("r_min", 165))
    r_max = int(prof.get("r_max", 255))
    g_min = int(prof.get("g_min", 0))
    g_max = int(prof.get("g_max", 78))
    b_min = int(prof.get("b_min", 0))
    b_max = int(prof.get("b_max", 78))
    r_minus_g_min = int(prof.get("r_minus_g_min", 90))
    min_pixels = int(prof.get("min_pixels", 12))

    w, h = frame.width, frame.height
    rgb = frame.rgb
    stride_px = 2 if (w * h) > 65000 else 1

    count = 0
    sum_x = 0.0
    sum_y = 0.0
    sampled = 0

    for y in range(0, h, stride_px):
        row_off = y * w * 3
        for x in range(0, w, stride_px):
            sampled += 1
            idx = row_off + x * 3
            r = rgb[idx]
            g = rgb[idx + 1]
            b = rgb[idx + 2]
            if (
                r_min <= r <= r_max
                and g_min <= g <= g_max
                and b_min <= b <= b_max
                and (r - g) >= r_minus_g_min
            ):
                count += 1
                sum_x += x
                sum_y += y

    has_route = count >= min_pixels
    if not has_route:
        return {
            "color_profile": color_profile,
            "has_route": False,
            "steering": "arrived",
            "turn_strength": 0.0,
            "pixel_count": count,
            "coverage": round(count / float(max(sampled, 1)), 5),
            "centroid_norm": [0.5, 0.5],
        }

    cx = (sum_x / count) / float(max(w - 1, 1))
    cy = (sum_y / count) / float(max(h - 1, 1))
    dx = cx - 0.5

    if dx < -0.09:
        steering = "left"
    elif dx > 0.09:
        steering = "right"
    else:
        steering = "straight"

    turn_strength = round(min(1.0, abs(dx) * 2.4), 3)
    return {
        "color_profile": color_profile,
        "has_route": True,
        "steering": steering,
        "turn_strength": turn_strength,
        "pixel_count": count,
        "coverage": round(count / float(max(sampled, 1)), 5),
        "centroid_norm": [round(cx, 4), round(cy, 4)],
    }
