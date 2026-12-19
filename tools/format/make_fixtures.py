#!/usr/bin/env python3
"""Independent reference encoder for the .fluxtuber format.

This script does not share any code with the Rust reader. It writes the test fixtures in
crates/fluxtuber-format/tests/fixtures/ from the description in docs/FORMAT.md, so the Rust tests
check the Rust code against a second implementation and not against itself.

Only the Python standard library is used. Run it with `python3 -I`:

    python3 -I tools/format/make_fixtures.py crates/fluxtuber-format/tests/fixtures

The pictures are drawn pixel by pixel: a round yellow character ("Сирник") with eyes and a mouth.
They double as the example avatar the program offers to beginners.
"""

import json
import math
import struct
import sys
import zipfile
import zlib
from pathlib import Path

SIZE = 256  # canvas side in pixels; small so fixtures stay tiny
FIXED_TIME = (1980, 1, 1, 0, 0, 0)  # zip epoch; keeps output byte-stable

BODY = (255, 205, 60, 255)
OUTLINE = (120, 70, 20, 255)
EYE = (40, 30, 30, 255)
MOUTH = (160, 40, 50, 255)
CLEAR = (0, 0, 0, 0)


def png(width, height, pixel):
    """Encodes an RGBA PNG; `pixel(x, y)` returns an (r, g, b, a) tuple."""
    rows = bytearray()
    for y in range(height):
        rows.append(0)  # filter type: none
        for x in range(width):
            rows.extend(pixel(x, y))

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
        + chunk(b"IEND", b"")
    )


def in_ellipse(x, y, cx, cy, rx, ry):
    return ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1.0


def body_pixel(x, y):
    c = SIZE / 2
    if in_ellipse(x, y, c, c + 10, 100, 95):
        return BODY
    if in_ellipse(x, y, c, c + 10, 106, 101):
        return OUTLINE
    return CLEAR


def face(eyes_open, mouth_open):
    def pixel(x, y):
        c = SIZE / 2
        for ex in (c - 38, c + 38):
            if eyes_open and in_ellipse(x, y, ex, 110, 9, 14):
                return EYE
            if not eyes_open and abs(y - 112) <= 2 and abs(x - ex) <= 12:
                return EYE
        if mouth_open and in_ellipse(x, y, c, 170, 22, 18):
            return MOUTH
        if not mouth_open and abs(y - 168 - 6 * math.sin((x - c) / 14)) <= 2 and abs(x - c) <= 20:
            return MOUTH
        return body_pixel(x, y)

    return pixel


def eyes_layer(eyes_open):
    def pixel(x, y):
        c = SIZE / 2
        for ex in (c - 38, c + 38):
            if eyes_open and in_ellipse(x, y, ex, 110, 9, 14):
                return EYE
            if not eyes_open and abs(y - 112) <= 2 and abs(x - ex) <= 12:
                return EYE
        return CLEAR

    return pixel


def mouth_layer(mouth_open):
    def pixel(x, y):
        c = SIZE / 2
        if mouth_open and in_ellipse(x, y, c, 170, 22, 18):
            return MOUTH
        if not mouth_open and abs(y - 168 - 6 * math.sin((x - c) / 14)) <= 2 and abs(x - c) <= 20:
            return MOUTH
        return CLEAR

    return pixel


def write_archive(path, manifest, images):
    """Writes the manifest first, then pictures in name order (as docs/FORMAT.md recommends)."""
    with zipfile.ZipFile(path, "w") as zf:
        info = zipfile.ZipInfo("fluxtuber.json", FIXED_TIME)
        info.compress_type = zipfile.ZIP_DEFLATED
        zf.writestr(info, json.dumps(manifest, ensure_ascii=False, indent=2).encode("utf-8"))
        for name in sorted(images):
            info = zipfile.ZipInfo(name, FIXED_TIME)
            info.compress_type = zipfile.ZIP_STORED
            zf.writestr(info, images[name])


def main():
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)

    frames = {
        "images/idle.png": png(SIZE, SIZE, face(True, False)),
        "images/talk.png": png(SIZE, SIZE, face(True, True)),
        "images/blink.png": png(SIZE, SIZE, face(False, False)),
        "images/talk_blink.png": png(SIZE, SIZE, face(False, True)),
    }
    write_archive(
        out / "frames_basic.fluxtuber",
        {
            "format": "fluxtuber-avatar",
            "format_version": 1,
            "name": "Сирник (кадри)",
            "author": "FluxTuber test fixture",
            "owner_fluxer_id": "1234567890123456789",
            "canvas": {"width": SIZE, "height": SIZE},
            "avatar": {
                "kind": "frames",
                "idle": "images/idle.png",
                "talk": "images/talk.png",
                "blink": "images/blink.png",
                "talk_blink": "images/talk_blink.png",
            },
            "effects": {
                "bounce_on_talk": {"height_px": 14, "duration_ms": 240},
                "brighten_on_talk": 1.1,
                "dim_when_silent": 0.65,
                "blink": {"interval_ms": 3500, "duration_ms": 140},
            },
        },
        frames,
    )

    rig_images = {
        "images/body.png": png(SIZE, SIZE, body_pixel),
        "images/eyes_open.png": png(SIZE, SIZE, eyes_layer(True)),
        "images/eyes_closed.png": png(SIZE, SIZE, eyes_layer(False)),
        "images/mouth_open.png": png(SIZE, SIZE, mouth_layer(True)),
        "images/mouth_closed.png": png(SIZE, SIZE, mouth_layer(False)),
    }
    half = SIZE / 2

    def part(pid, image, z, **extra):
        base = {
            "id": pid,
            "name": pid,
            "parent": "head",
            "image": image,
            "x": 0,
            "y": 0,
            "pivot_x": half,
            "pivot_y": half,
            "z": z,
        }
        base.update(extra)
        return base

    write_archive(
        out / "rig_basic.fluxtuber",
        {
            "format": "fluxtuber-avatar",
            "format_version": 1,
            "name": "Сирник (деталі)",
            "canvas": {"width": SIZE, "height": SIZE},
            "avatar": {
                "kind": "rig",
                "parts": [
                    {"id": "head", "name": "Голова", "x": half, "y": half, "z": 0,
                     "wobble": {"x_amp": 0, "x_freq": 0, "y_amp": 2, "y_freq": 0.5}},
                    part("body", "images/body.png", 1),
                    part("eyes_open", "images/eyes_open.png", 2, eyes="open"),
                    part("eyes_closed", "images/eyes_closed.png", 2, eyes="closed"),
                    part("mouth_open", "images/mouth_open.png", 3, mouth="open"),
                    part("mouth_closed", "images/mouth_closed.png", 3, mouth="closed"),
                ],
            },
        },
        rig_images,
    )

    # Optional voice pictures: own frames for a muted or deafened owner, and rig parts that
    # show only while the microphone or the sound is off.
    voice_images = {
        "images/idle.png": frames["images/idle.png"],
        "images/talk.png": frames["images/talk.png"],
        "images/muted.png": png(SIZE, SIZE, face(False, False)),
        "images/deafened.png": png(SIZE, SIZE, body_pixel),
    }
    write_archive(
        out / "frames_voice.fluxtuber",
        {
            "format": "fluxtuber-avatar",
            "format_version": 1,
            "name": "Сирник (без звуку)",
            "canvas": {"width": SIZE, "height": SIZE},
            "avatar": {
                "kind": "frames",
                "idle": "images/idle.png",
                "talk": "images/talk.png",
                "muted": "images/muted.png",
                "deafened": "images/deafened.png",
            },
        },
        voice_images,
    )
    write_archive(
        out / "rig_voice.fluxtuber",
        {
            "format": "fluxtuber-avatar",
            "format_version": 1,
            "name": "Сирник (мікрофон)",
            "canvas": {"width": SIZE, "height": SIZE},
            "avatar": {
                "kind": "rig",
                "parts": [
                    {"id": "head", "x": half, "y": half},
                    part("body", "images/body.png", 1),
                    part("mic_off", "images/eyes_closed.png", 2, mic="closed"),
                    part("sound_off", "images/mouth_closed.png", 3, sound="closed"),
                ],
            },
        },
        {k: rig_images[k] for k in ("images/body.png", "images/eyes_closed.png",
                                    "images/mouth_closed.png")},
    )


if __name__ == "__main__":
    main()
