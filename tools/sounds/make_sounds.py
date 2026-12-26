"""Makes FluxTuber's built-in effect sounds from nothing but numbers, so they are FluxTuber's own
and under its licence (Apache-2.0): no recording, no sample library. Run it again to get the
same files byte for byte.

Usage: python3 -I tools/sounds/make_sounds.py crates/fluxtuber-server/assets/sounds
"""

import math
import random
import struct
import sys
import wave
from pathlib import Path

RATE = 22050


def envelope(n, attack, decay):
    """A quick rise and a falling tail, in samples."""
    out = []
    for i in range(n):
        if i < attack:
            out.append(i / max(1, attack))
        else:
            out.append(math.exp(-(i - attack) / max(1.0, decay)))
    return out


def lowpass(signal, cutoffs):
    """A one-pole filter whose cutoff in Hz moves with the sample."""
    out, y = [], 0.0
    for x, hz in zip(signal, cutoffs):
        a = 1.0 - math.exp(-2.0 * math.pi * hz / RATE)
        y += a * (x - y)
        out.append(y)
    return out


def splat(rng):
    n = int(0.38 * RATE)
    noise = [rng.uniform(-1, 1) for _ in range(n)]
    cut = [3500 * math.exp(-i / (0.05 * RATE)) + 250 for i in range(n)]
    wet = lowpass(noise, cut)
    body = [0.6 * math.sin(2 * math.pi * (90 - 40 * i / n) * i / RATE) for i in range(n)]
    env = envelope(n, int(0.004 * RATE), 0.07 * RATE)
    return [(w * 2.2 + b) * e for w, b, e in zip(wet, body, env)]


def bonk(rng):
    n = int(0.3 * RATE)
    env = envelope(n, int(0.002 * RATE), 0.06 * RATE)
    click = [rng.uniform(-1, 1) * math.exp(-i / (0.003 * RATE)) for i in range(n)]
    tone = [
        math.sin(2 * math.pi * 640 * i / RATE) * 0.7
        + math.sin(2 * math.pi * 1210 * i / RATE) * 0.35 * math.exp(-i / (0.03 * RATE))
        for i in range(n)
    ]
    return [(t + c * 0.5) * e for t, c, e in zip(tone, click, env)]


def boing(rng):
    n = int(0.55 * RATE)
    env = envelope(n, int(0.005 * RATE), 0.2 * RATE)
    phase, out = 0.0, []
    for i in range(n):
        t = i / RATE
        hz = 170 + 160 * math.exp(-t / 0.12) + 22 * math.sin(2 * math.pi * 14 * t)
        phase += 2 * math.pi * hz / RATE
        out.append((math.sin(phase) + 0.25 * math.sin(2 * phase)) * env[i])
    return out


def pop(rng):
    n = int(0.14 * RATE)
    env = envelope(n, int(0.002 * RATE), 0.025 * RATE)
    phase, out = 0.0, []
    for i in range(n):
        hz = 380 + 1100 * (i / n) ** 0.5
        phase += 2 * math.pi * hz / RATE
        out.append(math.sin(phase) * env[i])
    return out


def twinkle(rng):
    n = int(0.7 * RATE)
    out = [0.0] * n
    for k, (hz, start) in enumerate([(1760, 0.0), (2217, 0.09), (2637, 0.18)]):
        s = int(start * RATE)
        for i in range(s, n):
            t = (i - s) / RATE
            out[i] += 0.45 * math.sin(2 * math.pi * hz * t) * math.exp(-t / 0.12) * min(1.0, t / 0.003)
    return out


def whoosh(rng):
    n = int(0.42 * RATE)
    noise = [rng.uniform(-1, 1) for _ in range(n)]
    swell = [math.sin(math.pi * i / n) ** 2 for i in range(n)]
    cut = [400 + 2200 * s for s in swell]
    low = lowpass(noise, cut)
    lower = lowpass(noise, [c * 0.4 for c in cut])
    return [(a - b) * 3.0 * s for a, b, s in zip(low, lower, swell)]


SOUNDS = {
    "splat": splat,
    "bonk": bonk,
    "boing": boing,
    "pop": pop,
    "twinkle": twinkle,
    "whoosh": whoosh,
}


def write(path, samples):
    peak = max(abs(s) for s in samples) or 1.0
    # A short fade at the end so nothing clicks, and some headroom.
    fade = int(0.01 * RATE)
    for i in range(fade):
        samples[-1 - i] *= i / fade
    frames = b"".join(struct.pack("<h", int(32767 * 0.7 * s / peak)) for s in samples)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(frames)


def main():
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for name, make in SOUNDS.items():
        write(out / f"{name}.wav", make(random.Random(name)))
        print(f"{name}.wav")


if __name__ == "__main__":
    main()
