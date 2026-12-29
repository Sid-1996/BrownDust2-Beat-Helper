"""Python + dxcam (DXGI Desktop Duplication) detector for the latency PoC.
Same scan priority and log format as the Rust/AHK detectors: stim,qpc_found,qpc_key
Usage: python detector_py.py [seconds=45] [out.csv]
"""
import sys, time, ctypes
from ctypes import wintypes

import numpy as np
import dxcam

# Layout — must match poc/src/common.rs (Brown_Dust2_Settings.ini @ 1920x1080)
LEFT  = (271, 579, 509, 748)
RIGHT = (1420, 622, 1685, 792)
RAPID = (1374, 1057, 1566, 1071)
COLORS = {
    "blue":  (0x11, 0x6A, 0xF6),
    "pink":  (0xE5, 0x31, 0x72),
    "green": (0x5A, 0xC6, 0x94),
    "black": (0x00, 0x00, 0x07),
}
VAR = 5
# stim index -> (region, color); scan order mirrors StartMainLoop
STIMS = [  # (index, region, color, key_vk)
    (6, RAPID, COLORS["black"], 0x5A),
    (2, LEFT,  COLORS["pink"],  0x5A),
    (3, RIGHT, COLORS["pink"],  0xBF),
    (0, LEFT,  COLORS["blue"],  0x5A),
    (1, RIGHT, COLORS["blue"],  0xBF),
    (4, LEFT,  COLORS["green"], 0x5A),
    (5, RIGHT, COLORS["green"], 0xBF),
]

user32 = ctypes.windll.user32
user32.SetProcessDPIAware()
kernel32 = ctypes.windll.kernel32
winmm = ctypes.windll.winmm
winmm.timeBeginPeriod(1)  # 1ms sleep granularity, like AHK v2 does internally

freq = ctypes.c_longlong(0)
kernel32.QueryPerformanceFrequency(ctypes.byref(freq))
freq = freq.value


def qpc():
    c = ctypes.c_longlong(0)
    kernel32.QueryPerformanceCounter(ctypes.byref(c))
    return c.value


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD),
                ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD),
                ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong))]


class INPUT(ctypes.Structure):
    class _I(ctypes.Union):
        _fields_ = [("ki", KEYBDINPUT)]
    _anonymous_ = ("i",)
    _fields_ = [("type", wintypes.DWORD), ("i", _I)]


def send_key(vk):
    down = INPUT(type=0, ki=KEYBDINPUT(wVk=vk, wScan=0, dwFlags=0, time=0, dwExtraInfo=None))
    up = INPUT(type=0, ki=KEYBDINPUT(wVk=vk, wScan=0, dwFlags=4, time=0, dwExtraInfo=None))  # KEYEVENTF_KEYUP
    arr = (INPUT * 2)(down, up)
    user32.SendInput(2, arr, ctypes.sizeof(INPUT))


def main():
    seconds = int(sys.argv[1]) if len(sys.argv) > 1 else 45
    out = sys.argv[2] if len(sys.argv) > 2 else "out/py.csv"

    bx = min(LEFT[0], RAPID[0]); by = min(LEFT[1], RIGHT[1], RAPID[1])
    br = max(LEFT[2], RIGHT[2], RAPID[2]); bb = max(LEFT[3], RIGHT[3], RAPID[3])
    region = (bx, by, br, bb)

    cam = dxcam.create(output_color="BGR")
    deadline = time.perf_counter_ns() + seconds * 1_000_000_000
    frames = 0

    with open(out, "w") as f:
        f.write(f"#qpc_freq,{freq}\n")
        while time.perf_counter_ns() < deadline:
            frame = cam.grab(region=region)
            if frame is None:
                time.sleep(0.0002)  # no new composed frame yet
                continue
            frames += 1
            qf = qpc()
            hit = None
            for stim, rect, color, vk in STIMS:
                x1, y1, x2, y2 = rect
                crop = frame[y1 - by:y2 - by, x1 - bx:x2 - bx].astype(np.int16)
                target = np.array([color[2], color[1], color[0]], dtype=np.int16)  # BGR
                diff = np.abs(crop - target)
                if (np.all(diff <= VAR, axis=2)).any():
                    hit = (stim, vk)
                    break
            if hit:
                stim, vk = hit
                send_key(vk)
                qs = qpc()
                f.write(f"{stim},{qf},{qs}\n")
                f.flush()
    print(f"python dxcam detector done ({frames} frames grabbed)")


if __name__ == "__main__":
    main()
