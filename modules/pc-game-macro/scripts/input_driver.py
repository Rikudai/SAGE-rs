"""
DirectInput / Hardware Scan-Code Input Driver for Windows 10/11.

Pure-Python ctypes bindings to Win32 SendInput using hardware scan codes
(KEYEVENTF_SCANCODE) and raw relative mouse deltas (MOUSEEVENTF_MOVE) so
inputs work reliably inside DirectX/Vulkan 3D games (RDR2, Minecraft, etc.)
as well as standard Windows desktop UI.

Safety guarantees:
- Tracks every pressed key and mouse button and releases all of them on
  exit/error/kill-switch via release_all_keys().
- Polls an emergency kill-switch (Pause / F12 by default) via
  GetAsyncKeyState before every action and in short slices during holds.
"""

from __future__ import annotations

import ctypes
import ctypes.wintypes as wintypes
import math
import time
from typing import Iterable, Optional, Sequence, Tuple

# ---------------------------------------------------------------------------
# Win32 Constants & Structs (x86 / x64 safe)
# ---------------------------------------------------------------------------

INPUT_MOUSE = 0
INPUT_KEYBOARD = 1
INPUT_HARDWARE = 2

# Keyboard flags
KEYEVENTF_EXTENDEDKEY = 0x0001
KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_UNICODE = 0x0004
KEYEVENTF_SCANCODE = 0x0008

# Mouse flags
MOUSEEVENTF_MOVE = 0x0001
MOUSEEVENTF_LEFTDOWN = 0x0002
MOUSEEVENTF_LEFTUP = 0x0004
MOUSEEVENTF_RIGHTDOWN = 0x0008
MOUSEEVENTF_RIGHTUP = 0x0010
MOUSEEVENTF_MIDDLEDOWN = 0x0020
MOUSEEVENTF_MIDDLEUP = 0x0040
MOUSEEVENTF_XDOWN = 0x0080
MOUSEEVENTF_XUP = 0x0100
MOUSEEVENTF_WHEEL = 0x0800
MOUSEEVENTF_HWHEEL = 0x1000
MOUSEEVENTF_VIRTUALDESK = 0x4000
MOUSEEVENTF_ABSOLUTE = 0x8000

XBUTTON1 = 0x0001
XBUTTON2 = 0x0002

SM_CXSCREEN = 0
SM_CYSCREEN = 1
SM_XVIRTUALSCREEN = 76
SM_YVIRTUALSCREEN = 77
SM_CXVIRTUALSCREEN = 78
SM_CYVIRTUALSCREEN = 79

WHEEL_DELTA = 120

ULONG_PTR = ctypes.c_uint64 if ctypes.sizeof(ctypes.c_void_p) == 8 else ctypes.c_uint32


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", ctypes.c_long),
        ("dy", ctypes.c_long),
        ("mouseData", ctypes.c_ulong),
        ("dwFlags", ctypes.c_ulong),
        ("time", ctypes.c_ulong),
        ("dwExtraInfo", ULONG_PTR),
    ]


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", ctypes.c_ushort),
        ("wScan", ctypes.c_ushort),
        ("dwFlags", ctypes.c_ulong),
        ("time", ctypes.c_ulong),
        ("dwExtraInfo", ULONG_PTR),
    ]


class HARDWAREINPUT(ctypes.Structure):
    _fields_ = [
        ("uMsg", ctypes.c_ulong),
        ("wParamL", ctypes.c_ushort),
        ("wParamH", ctypes.c_ushort),
    ]


class _INPUT_UNION(ctypes.Union):
    _fields_ = [
        ("mi", MOUSEINPUT),
        ("ki", KEYBDINPUT),
        ("hi", HARDWAREINPUT),
    ]


class INPUT(ctypes.Structure):
    _fields_ = [
        ("type", ctypes.c_ulong),
        ("ii", _INPUT_UNION),
    ]


user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.SendInput.argtypes = (ctypes.c_uint, ctypes.POINTER(INPUT), ctypes.c_int)
user32.SendInput.restype = ctypes.c_uint
user32.GetAsyncKeyState.argtypes = (ctypes.c_int,)
user32.GetAsyncKeyState.restype = ctypes.c_short
user32.GetSystemMetrics.argtypes = (ctypes.c_int,)
user32.GetSystemMetrics.restype = ctypes.c_int
user32.MapVirtualKeyW.argtypes = (ctypes.c_uint, ctypes.c_uint)
user32.MapVirtualKeyW.restype = ctypes.c_uint


def enable_dpi_awareness() -> None:
    """Ensure screen coordinates match physical pixels on high-DPI displays."""
    try:
        shcore = ctypes.WinDLL("shcore", use_last_error=True)
        # PROCESS_PER_MONITOR_DPI_AWARE = 2
        shcore.SetProcessDpiAwareness(2)
        return
    except Exception:
        pass
    try:
        user32.SetProcessDPIAware()
    except Exception:
        pass


# ---------------------------------------------------------------------------
# Virtual Keys for Emergency Kill-Switch
# ---------------------------------------------------------------------------

VK_MAP = {
    "pause": 0x13,
    "break": 0x13,
    "scrolllock": 0x91,
    "f11": 0x7A,
    "f12": 0x7B,
    "esc": 0x1B,
    "escape": 0x1B,
}

# ---------------------------------------------------------------------------
# PS/2 Set-1 / DirectInput Hardware Scan Codes
# ---------------------------------------------------------------------------

SCAN_CODES = {
    # Control & function keys
    "esc": 0x01,
    "escape": 0x01,
    "1": 0x02,
    "2": 0x03,
    "3": 0x04,
    "4": 0x05,
    "5": 0x06,
    "6": 0x07,
    "7": 0x08,
    "8": 0x09,
    "9": 0x0A,
    "0": 0x0B,
    "-": 0x0C,
    "minus": 0x0C,
    "=": 0x0D,
    "equals": 0x0D,
    "backspace": 0x0E,
    "tab": 0x0F,
    # Top letter row
    "q": 0x10,
    "w": 0x11,
    "e": 0x12,
    "r": 0x13,
    "t": 0x14,
    "y": 0x15,
    "u": 0x16,
    "i": 0x17,
    "o": 0x18,
    "p": 0x19,
    "[": 0x1A,
    "]": 0x1B,
    "enter": 0x1C,
    "return": 0x1C,
    "ctrl": 0x1D,
    "lctrl": 0x1D,
    "control": 0x1D,
    # Home letter row
    "a": 0x1E,
    "s": 0x1F,
    "d": 0x20,
    "f": 0x21,
    "g": 0x22,
    "h": 0x23,
    "j": 0x24,
    "k": 0x25,
    "l": 0x26,
    ";": 0x27,
    "'": 0x28,
    "`": 0x29,
    "grave": 0x29,
    "shift": 0x2A,
    "lshift": 0x2A,
    "\\": 0x2B,
    # Bottom letter row
    "z": 0x2C,
    "x": 0x2D,
    "c": 0x2E,
    "v": 0x2F,
    "b": 0x30,
    "n": 0x31,
    "m": 0x32,
    ",": 0x33,
    ".": 0x34,
    "/": 0x35,
    "rshift": 0x36,
    "numpad_mul": 0x37,
    "alt": 0x38,
    "lalt": 0x38,
    "space": 0x39,
    " ": 0x39,
    "capslock": 0x3A,
    # Function keys
    "f1": 0x3B,
    "f2": 0x3C,
    "f3": 0x3D,
    "f4": 0x3E,
    "f5": 0x3F,
    "f6": 0x40,
    "f7": 0x41,
    "f8": 0x42,
    "f9": 0x43,
    "f10": 0x44,
    "numlock": 0x45,
    "scrolllock": 0x46,
    "f11": 0x57,
    "f12": 0x58,
    # Numpad
    "numpad7": 0x47,
    "numpad8": 0x48,
    "numpad9": 0x49,
    "numpad_sub": 0x4A,
    "numpad4": 0x4B,
    "numpad5": 0x4C,
    "numpad6": 0x4D,
    "numpad_add": 0x4E,
    "numpad1": 0x4F,
    "numpad2": 0x50,
    "numpad3": 0x51,
    "numpad0": 0x52,
    "numpad_dot": 0x53,
    # Extended navigation & modifier keys (require KEYEVENTF_EXTENDEDKEY)
    "numpad_enter": 0x1C,
    "rctrl": 0x1D,
    "numpad_div": 0x35,
    "ralt": 0x38,
    "home": 0x47,
    "up": 0x48,
    "pageup": 0x49,
    "pgup": 0x49,
    "left": 0x4B,
    "right": 0x4D,
    "end": 0x4F,
    "down": 0x50,
    "pagedown": 0x51,
    "pgdn": 0x51,
    "insert": 0x52,
    "delete": 0x53,
    "del": 0x53,
    "win": 0x5B,
    "lwin": 0x5B,
    "rwin": 0x5C,
    "apps": 0x5D,
}

EXTENDED_KEYS = {
    "numpad_enter",
    "rctrl",
    "numpad_div",
    "ralt",
    "home",
    "up",
    "pageup",
    "pgup",
    "left",
    "right",
    "end",
    "down",
    "pagedown",
    "pgdn",
    "insert",
    "delete",
    "del",
    "win",
    "lwin",
    "rwin",
    "apps",
}

MOUSE_BUTTON_FLAGS = {
    "left": (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
    "right": (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
    "middle": (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
    "x1": (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON1),
    "x2": (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON2),
}


class KillSwitchError(RuntimeError):
    """Raised when the user presses the emergency kill-switch key."""


def get_screen_size() -> Tuple[int, int]:
    """Return primary monitor (width, height) in physical pixels."""
    enable_dpi_awareness()
    w = int(user32.GetSystemMetrics(SM_CXSCREEN))
    h = int(user32.GetSystemMetrics(SM_CYSCREEN))
    return max(w, 1), max(h, 1)


def get_virtual_screen_rect() -> Tuple[int, int, int, int]:
    """Return virtual desktop (x, y, width, height) in physical pixels."""
    enable_dpi_awareness()
    vx = int(user32.GetSystemMetrics(SM_XVIRTUALSCREEN))
    vy = int(user32.GetSystemMetrics(SM_YVIRTUALSCREEN))
    vw = int(user32.GetSystemMetrics(SM_CXVIRTUALSCREEN))
    vh = int(user32.GetSystemMetrics(SM_CYVIRTUALSCREEN))
    if vw <= 0 or vh <= 0:
        w, h = get_screen_size()
        return 0, 0, w, h
    return vx, vy, vw, vh


class DirectInputDriver:
    """
    Safe DirectInput/SendInput driver with scan-code injection, smooth 3D
    relative mouse movement, kill-switch polling, and guaranteed key release.
    """

    def __init__(
        self,
        kill_switch_keys: Optional[Sequence[str]] = None,
        default_hold_ms: int = 55,
    ) -> None:
        enable_dpi_awareness()
        self.default_hold_ms = max(15, int(default_hold_ms))
        keys = kill_switch_keys if kill_switch_keys is not None else ("pause", "f12")
        self._kill_vks = [
            VK_MAP[k.lower()] for k in keys if isinstance(k, str) and k.lower() in VK_MAP
        ]
        if not self._kill_vks:
            self._kill_vks = [VK_MAP["pause"], VK_MAP["f12"]]
        self._held_keys: set[str] = set()
        self._held_buttons: set[str] = set()

    def __enter__(self) -> "DirectInputDriver":
        return self

    def __exit__(self, exc_type, exc_val, exc_tb) -> None:
        self.release_all_keys()

    # ------------------------------------------------------------------
    # Kill-switch & Checked Sleep
    # ------------------------------------------------------------------

    def is_kill_switch_pressed(self) -> Optional[int]:
        """Return the triggered VK code if any kill-switch key is currently down."""
        for vk in self._kill_vks:
            state = user32.GetAsyncKeyState(vk)
            if state & 0x8000:
                return vk
        return None

    def check_kill_switch(self) -> None:
        """Abort immediately and release all held keys if kill-switch is pressed."""
        vk = self.is_kill_switch_pressed()
        if vk is not None:
            self.release_all_keys()
            raise KillSwitchError(
                f"Emergency kill-switch triggered (VK=0x{vk:02X}). All inputs released."
            )

    def sleep_checked(self, duration_ms: float, slice_ms: float = 25.0) -> None:
        """Sleep for duration_ms while checking the kill-switch every slice_ms."""
        if duration_ms <= 0:
            self.check_kill_switch()
            return
        deadline = time.perf_counter() + (duration_ms / 1000.0)
        slice_sec = max(0.005, slice_ms / 1000.0)
        while True:
            self.check_kill_switch()
            remaining = deadline - time.perf_counter()
            if remaining <= 0:
                break
            time.sleep(min(remaining, slice_sec))

    # ------------------------------------------------------------------
    # Low-level SendInput helpers
    # ------------------------------------------------------------------

    @staticmethod
    def _send_inputs(inputs: Sequence[INPUT]) -> int:
        if not inputs:
            return 0
        arr_type = INPUT * len(inputs)
        arr = arr_type(*inputs)
        sent = user32.SendInput(len(inputs), arr, ctypes.sizeof(INPUT))
        return int(sent)

    @staticmethod
    def _resolve_scan_code(key: str) -> Tuple[str, int, bool]:
        norm = key.strip().lower()
        if norm not in SCAN_CODES:
            raise ValueError(f"Unsupported key for scan-code injection: '{key}'")
        return norm, SCAN_CODES[norm], (norm in EXTENDED_KEYS)

    def _send_scan_event(self, scan_code: int, extended: bool, key_up: bool) -> None:
        flags = KEYEVENTF_SCANCODE
        if extended:
            flags |= KEYEVENTF_EXTENDEDKEY
        if key_up:
            flags |= KEYEVENTF_KEYUP
        inp = INPUT(
            type=INPUT_KEYBOARD,
            ii=_INPUT_UNION(
                ki=KEYBDINPUT(
                    wVk=0,
                    wScan=scan_code,
                    dwFlags=flags,
                    time=0,
                    dwExtraInfo=0,
                )
            ),
        )
        self._send_inputs([inp])

    # ------------------------------------------------------------------
    # Keyboard Actions
    # ------------------------------------------------------------------

    def key_down(self, key: str) -> None:
        self.check_kill_switch()
        norm, scan, ext = self._resolve_scan_code(key)
        self._send_scan_event(scan, ext, key_up=False)
        self._held_keys.add(norm)

    def key_up(self, key: str) -> None:
        norm, scan, ext = self._resolve_scan_code(key)
        self._send_scan_event(scan, ext, key_up=True)
        self._held_keys.discard(norm)

    def key_tap(self, key: str, hold_ms: Optional[int] = None) -> None:
        hold = self.default_hold_ms if hold_ms is None else max(10, int(hold_ms))
        self.key_down(key)
        try:
            self.sleep_checked(hold)
        finally:
            self.key_up(key)

    def key_hold(self, key: str, duration_ms: int) -> None:
        dur = max(15, int(duration_ms))
        self.key_down(key)
        try:
            self.sleep_checked(dur)
        finally:
            self.key_up(key)

    def key_combo(self, keys: Iterable[str], hold_ms: Optional[int] = None) -> None:
        key_list = [k for k in keys if isinstance(k, str) and k.strip()]
        if not key_list:
            return
        hold = self.default_hold_ms if hold_ms is None else max(15, int(hold_ms))
        pressed: list[str] = []
        try:
            for k in key_list:
                self.key_down(k)
                pressed.append(k)
                self.sleep_checked(15)
            self.sleep_checked(hold)
        finally:
            for k in reversed(pressed):
                self.key_up(k)

    def type_text(self, text: str, interval_ms: int = 20) -> None:
        """Type arbitrary Unicode text using KEYEVENTF_UNICODE (handles accents)."""
        self.check_kill_switch()
        delay = max(0, int(interval_ms))
        for ch in text:
            self.check_kill_switch()
            if ch == "\n":
                self.key_tap("enter")
            elif ch == "\t":
                self.key_tap("tab")
            else:
                code = ord(ch)
                down = INPUT(
                    type=INPUT_KEYBOARD,
                    ii=_INPUT_UNION(
                        ki=KEYBDINPUT(
                            wVk=0,
                            wScan=code,
                            dwFlags=KEYEVENTF_UNICODE,
                            time=0,
                            dwExtraInfo=0,
                        )
                    ),
                )
                up = INPUT(
                    type=INPUT_KEYBOARD,
                    ii=_INPUT_UNION(
                        ki=KEYBDINPUT(
                            wVk=0,
                            wScan=code,
                            dwFlags=KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                            time=0,
                            dwExtraInfo=0,
                        )
                    ),
                )
                self._send_inputs([down, up])
            if delay > 0:
                self.sleep_checked(delay)

    # ------------------------------------------------------------------
    # Mouse Actions (Absolute 2D + Smooth Relative 3D Camera)
    # ------------------------------------------------------------------

    def mouse_move_abs(self, x: int, y: int) -> None:
        """Move cursor to absolute physical screen pixel (x, y)."""
        self.check_kill_switch()
        vx, vy, vw, vh = get_virtual_screen_rect()
        nx = int(round(((x - vx) * 65535.0) / max(vw - 1, 1)))
        ny = int(round(((y - vy) * 65535.0) / max(vh - 1, 1)))
        nx = max(0, min(65535, nx))
        ny = max(0, min(65535, ny))
        inp = INPUT(
            type=INPUT_MOUSE,
            ii=_INPUT_UNION(
                mi=MOUSEINPUT(
                    dx=nx,
                    dy=ny,
                    mouseData=0,
                    dwFlags=MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    time=0,
                    dwExtraInfo=0,
                )
            ),
        )
        self._send_inputs([inp])

    def mouse_move_rel(
        self,
        dx: int,
        dy: int,
        steps: int = 12,
        duration_ms: int = 160,
    ) -> None:
        """
        Smoothly inject raw relative mouse deltas (MOUSEEVENTF_MOVE without
        ABSOLUTE) for 3D first/third-person game camera panning.
        """
        self.check_kill_switch()
        total_dx = int(dx)
        total_dy = int(dy)
        if total_dx == 0 and total_dy == 0:
            return
        n_steps = max(1, int(steps))
        step_delay = max(0.0, float(duration_ms) / n_steps) if n_steps > 1 else 0.0

        sent_x = 0
        sent_y = 0
        for i in range(1, n_steps + 1):
            self.check_kill_switch()
            # Smooth ease-in-out curve for natural 3D camera motion
            t = i / n_steps
            eased = 0.5 - 0.5 * math.cos(math.pi * t)
            target_x = int(round(total_dx * eased))
            target_y = int(round(total_dy * eased))
            step_x = target_x - sent_x
            step_y = target_y - sent_y
            sent_x = target_x
            sent_y = target_y
            if step_x != 0 or step_y != 0:
                inp = INPUT(
                    type=INPUT_MOUSE,
                    ii=_INPUT_UNION(
                        mi=MOUSEINPUT(
                            dx=step_x,
                            dy=step_y,
                            mouseData=0,
                            dwFlags=MOUSEEVENTF_MOVE,
                            time=0,
                            dwExtraInfo=0,
                        )
                    ),
                )
                self._send_inputs([inp])
            if step_delay > 0 and i < n_steps:
                self.sleep_checked(step_delay)

    def mouse_down(self, button: str = "left") -> None:
        self.check_kill_switch()
        btn = button.strip().lower()
        if btn not in MOUSE_BUTTON_FLAGS:
            raise ValueError(f"Unsupported mouse button: '{button}'")
        down_flag, _, mouse_data = MOUSE_BUTTON_FLAGS[btn]
        inp = INPUT(
            type=INPUT_MOUSE,
            ii=_INPUT_UNION(
                mi=MOUSEINPUT(
                    dx=0,
                    dy=0,
                    mouseData=mouse_data,
                    dwFlags=down_flag,
                    time=0,
                    dwExtraInfo=0,
                )
            ),
        )
        self._send_inputs([inp])
        self._held_buttons.add(btn)

    def mouse_up(self, button: str = "left") -> None:
        btn = button.strip().lower()
        if btn not in MOUSE_BUTTON_FLAGS:
            raise ValueError(f"Unsupported mouse button: '{button}'")
        _, up_flag, mouse_data = MOUSE_BUTTON_FLAGS[btn]
        inp = INPUT(
            type=INPUT_MOUSE,
            ii=_INPUT_UNION(
                mi=MOUSEINPUT(
                    dx=0,
                    dy=0,
                    mouseData=mouse_data,
                    dwFlags=up_flag,
                    time=0,
                    dwExtraInfo=0,
                )
            ),
        )
        self._send_inputs([inp])
        self._held_buttons.discard(btn)

    def mouse_click(
        self,
        x: Optional[int] = None,
        y: Optional[int] = None,
        button: str = "left",
        clicks: int = 1,
        hold_ms: int = 45,
        interval_ms: int = 80,
    ) -> None:
        self.check_kill_switch()
        if x is not None and y is not None:
            self.mouse_move_abs(int(x), int(y))
            self.sleep_checked(30)
        count = max(1, int(clicks))
        for idx in range(count):
            self.mouse_down(button)
            try:
                self.sleep_checked(max(15, int(hold_ms)))
            finally:
                self.mouse_up(button)
            if idx + 1 < count:
                self.sleep_checked(max(20, int(interval_ms)))

    def mouse_hold(
        self,
        button: str = "left",
        duration_ms: int = 500,
        x: Optional[int] = None,
        y: Optional[int] = None,
    ) -> None:
        self.check_kill_switch()
        if x is not None and y is not None:
            self.mouse_move_abs(int(x), int(y))
            self.sleep_checked(25)
        self.mouse_down(button)
        try:
            self.sleep_checked(max(20, int(duration_ms)))
        finally:
            self.mouse_up(button)

    def mouse_scroll(self, delta: int, horizontal: bool = False) -> None:
        """Scroll mouse wheel. Positive delta scrolls up/right, negative down/left."""
        self.check_kill_switch()
        flag = MOUSEEVENTF_HWHEEL if horizontal else MOUSEEVENTF_WHEEL
        amount = int(delta) * WHEEL_DELTA
        # Convert signed int to unsigned 32-bit for mouseData
        mouse_data = amount & 0xFFFFFFFF
        inp = INPUT(
            type=INPUT_MOUSE,
            ii=_INPUT_UNION(
                mi=MOUSEINPUT(
                    dx=0,
                    dy=0,
                    mouseData=mouse_data,
                    dwFlags=flag,
                    time=0,
                    dwExtraInfo=0,
                )
            ),
        )
        self._send_inputs([inp])

    # ------------------------------------------------------------------
    # Emergency / Cleanup Release
    # ------------------------------------------------------------------

    def release_all_keys(self) -> None:
        """Release every currently held keyboard key and mouse button."""
        for key in list(self._held_keys):
            try:
                _, scan, ext = self._resolve_scan_code(key)
                self._send_scan_event(scan, ext, key_up=True)
            except Exception:
                pass
            finally:
                self._held_keys.discard(key)

        for btn in list(self._held_buttons):
            try:
                _, up_flag, mouse_data = MOUSE_BUTTON_FLAGS[btn]
                inp = INPUT(
                    type=INPUT_MOUSE,
                    ii=_INPUT_UNION(
                        mi=MOUSEINPUT(
                            dx=0,
                            dy=0,
                            mouseData=mouse_data,
                            dwFlags=up_flag,
                            time=0,
                            dwExtraInfo=0,
                        )
                    ),
                )
                self._send_inputs([inp])
            except Exception:
                pass
            finally:
                self._held_buttons.discard(btn)
