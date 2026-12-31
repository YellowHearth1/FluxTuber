#!/usr/bin/env python3
"""Independent fixture writer for the PNGTuber Remix and RahiTuber importers.

Shares no code with the Rust importers. It writes, from the format notes in docs/RESEARCH.md:

* remix_basic.pngRemix: a small Remix avatar in Godot 4's binary Variant encoding;
* rahi_basic/layers.xml and its pictures: a small RahiTuber layer set;
* plus_basic.save: a small PNGTuber Plus save (JSON with base64 pictures);
* import_expected.json: where the centre of every visible picture lands when the avatar rests,
  worked out here with the other programs' own placement rules.

The Rust tests compare their result against import_expected.json, so a wrong transform in the
importer is caught by a second, separate implementation of the maths.

Standard library only. Run it with `python3 -I`:

    python3 -I tools/import/make_import_fixtures.py crates/fluxtuber-import/tests/fixtures
"""

import base64
import json
import math
import struct
import sys
import zlib
from pathlib import Path

# ----------------------------------------------------------------------------- pictures


def png(width, height, colour):
    """A solid-colour RGBA PNG with a transparent one-pixel border."""
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        for x in range(width):
            edge = x in (0, width - 1) or y in (0, height - 1)
            rows.extend((0, 0, 0, 0) if edge else colour)

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b"")


# ----------------------------------------------------------------------------- Godot Variant

FLAG_64 = 1 << 16


def pad4(data):
    return data + b"\0" * ((4 - len(data) % 4) % 4)


class F32(float):
    """A float stored as 32 bits."""


class Vec2(tuple):
    pass


class Colour(tuple):
    pass


class Typed(list):
    """An array typed with a built-in type, to exercise the typed-container header."""

    def __init__(self, items, type_id):
        super().__init__(items)
        self.type_id = type_id


def string_bytes(text):
    raw = text.encode("utf-8")
    return struct.pack("<I", len(raw)) + pad4(raw)


def var(value):
    if value is None:
        return struct.pack("<I", 0)
    if isinstance(value, bool):
        return struct.pack("<II", 1, int(value))
    if isinstance(value, int):
        if -(2**31) <= value < 2**31:
            return struct.pack("<Ii", 2, value)
        return struct.pack("<Iq", 2 | FLAG_64, value)
    if isinstance(value, F32):
        return struct.pack("<If", 3, value)
    if isinstance(value, float):
        return struct.pack("<Id", 3 | FLAG_64, value)
    if isinstance(value, str):
        return struct.pack("<I", 4) + string_bytes(value)
    if isinstance(value, Vec2):
        return struct.pack("<Iff", 5, *value)
    if isinstance(value, Colour):
        return struct.pack("<Iffff", 20, *value)
    if isinstance(value, bytes):
        return struct.pack("<II", 29, len(value)) + pad4(value)
    if isinstance(value, dict):
        out = struct.pack("<II", 27, len(value))
        for k, v in value.items():
            out += var(k) + var(v)
        return out
    if isinstance(value, Typed):
        out = struct.pack("<III", 28 | (1 << 16), value.type_id, len(value))
        return out + b"".join(var(v) for v in value)
    if isinstance(value, list):
        return struct.pack("<II", 28, len(value)) + b"".join(var(v) for v in value)
    raise TypeError(type(value))


# ----------------------------------------------------------------------------- Remix avatar

REMIX_PICTURES = {
    11: ("body", 40, 60, (90, 120, 200, 255)),
    12: ("head", 30, 30, (240, 200, 160, 255)),
    13: ("mouth open", 10, 6, (160, 40, 50, 255)),
    14: ("mouth closed", 10, 2, (60, 20, 20, 255)),
    15: ("eye closed", 8, 3, (20, 20, 20, 255)),
    16: ("unused", 4, 4, (0, 255, 0, 255)),
    17: ("hidden", 4, 4, (255, 0, 0, 255)),
}


def remix_state(**overrides):
    state = {
        "position": Vec2((0.0, 0.0)),
        "offset": Vec2((0.0, 0.0)),
        "rotation": 0.0,
        "scale": Vec2((1.0, 1.0)),
        "z_index": 0,
        "visible": True,
        "should_talk": False,
        "open_mouth": False,
        "should_blink": False,
        "open_eyes": True,
        "folder": False,
        "hframes": 1,
        "vframes": 1,
        "xAmp": 0.0,
        "xFrq": 0.0,
        "yAmp": 0.0,
        "yFrq": 0.0,
        "flip_sprite_h": False,
    }
    state.update(overrides)
    return state


# (name, sprite_id, parent_id, image_id, flipped_h, state)
REMIX_SPRITES = [
    ("Whole", 1000.0, 0.0, 0, False, remix_state(folder=True, xAmp=F32(10.0), xFrq=2.0)),
    ("Body", 1001.0, 1000.0, 11, False, remix_state(
        position=Vec2((5.0, 20.0)), offset=Vec2((3.0, 10.0)), rotation=0.3,
        scale=Vec2((1.5, 1.5)), z_index=1)),
    ("Head", 1002.0, 1001.0, 12, False, remix_state(
        position=Vec2((0.0, -40.0)), offset=Vec2((2.0, -5.0)), rotation=F32(-0.2), z_index=1,
        clip=2)),
    ("MouthOpen", 1003.0, 1002.0, 13, False, remix_state(
        position=Vec2((0.0, 8.0)), should_talk=True, open_mouth=True)),
    ("MouthClosed", 1004.0, 1002.0, 14, False, remix_state(
        position=Vec2((0.0, 8.0)), should_talk=True, open_mouth=False)),
    # A copy keeps the id of the part it was copied from, as real Remix files do.
    ("MouthClosed", 1004.0, 1002.0, 14, False, remix_state(
        position=Vec2((6.0, 8.0)), should_talk=True, open_mouth=False)),
    ("EyeClosed", 1005.0, 1002.0, 15, True, remix_state(
        position=Vec2((-5.0, -3.0)), offset=Vec2((1.0, 0.0)), should_blink=True, open_eyes=False)),
    ("Hidden", 1006.0, 1001.0, 17, False, remix_state(visible=False)),
    ("UnderHidden", 1007.0, 1006.0, 17, False, remix_state()),
]


def remix_file():
    sprites = []
    for name, sid, pid, image, flipped, state in REMIX_SPRITES:
        states = [state, remix_state()] if name == "Body" else [state]
        sprites.append({
            "states": states, "sprite_name": name, "sprite_id": sid, "parent_id": pid,
            "sprite_type": "Sprite2D", "image_id": image, "flipped_h": flipped,
            "flipped_v": False, "rotated": 0,
        })
    images = []
    for image_id, (name, w, h, colour) in REMIX_PICTURES.items():
        images.append({
            "id": image_id, "runtime_texture": png(w, h, colour), "anim_texture": None,
            "img_animated": False, "is_apng": False, "image_name": name, "trimmed": False,
            "offset": Vec2((0.0, 0.0)),
        })
    settings = {
        "should_delta": True,
        "darken": True,
        "dim_color": Colour((0.4, 0.4, 0.4, 1.0)),
        "states": Typed([{
            "current_mo_anim": "Bouncy",
            "state_param_mo": {"bounce_energy": 200.0, "bounce_gravity": 1000.0},
        }], 27),
    }
    root = {
        "version": "1.0",
        "sprites_array": sprites,
        "settings_dict": settings,
        "input_array": [],
        "image_manager_data": images,
    }
    body = var(root)
    return struct.pack("<I", len(body)) + body


def remix_tail_file():
    """A body with a tail as Remix draws an appendage (`WiggleApp`): a 100 × 20 picture laid
    along 4 joints of 30, 24 wide, turned 30° by `appendage_angle`, wagging, its far end tied to
    the body (`anchor_id`)."""
    tail_state = remix_state(
        position=Vec2((10.0, 5.0)), offset=Vec2((2.0, 0.0)), rotation=0.0,
        wiggle_segm=4, segm_length=30.0, width=24.0, wiggle_curve=0.1, wiggle_stiff=15.0,
        wiggle_max_angle=0.5, wiggle_gravity=Vec2((0.0, 0.0)), damping=5, auto_wag=True,
        wag_speed=0.5, wag_freq=2.0, tile=2, appendage_angle=30.0, anchor_id=2001.0,
        wiggle_closed_loop=False)
    sprites = [
        {"states": [remix_state()], "sprite_name": "Body", "sprite_id": 2001.0, "parent_id": 0.0,
         "sprite_type": "Sprite2D", "image_id": 21, "flipped_h": False, "flipped_v": False,
         "rotated": 0},
        {"states": [tail_state], "sprite_name": "Tail", "sprite_id": 2002.0, "parent_id": 2001.0,
         "sprite_type": "WiggleApp", "image_id": 22, "flipped_h": False, "flipped_v": False,
         "rotated": 0},
    ]
    images = []
    for image_id, (name, w, h, colour) in {21: ("body", 40, 60, (90, 120, 200, 255)),
                                           22: ("tail", 100, 20, (200, 120, 60, 255))}.items():
        images.append({
            "id": image_id, "runtime_texture": png(w, h, colour), "anim_texture": None,
            "img_animated": False, "is_apng": False, "image_name": name, "trimmed": False,
            "offset": Vec2((0.0, 0.0)),
        })
    root = {
        "version": "1.0",
        "sprites_array": sprites,
        "settings_dict": {"should_delta": True},
        "input_array": [],
        "image_manager_data": images,
    }
    body = var(root)
    return struct.pack("<I", len(body)) + body


def remix_lips_file():
    """A body with a mouth for Remix's advanced lip sync: one strip of 14 frames of 10 × 10, the
    file still saying 6 frames, as older Remix versions wrote; Remix cuts it into 14 anyway."""
    mouth_state = remix_state(position=Vec2((0.0, 10.0)), hframes=6, advanced_lipsync=True)
    sprites = [
        {"states": [remix_state()], "sprite_name": "Body", "sprite_id": 3001.0, "parent_id": 0.0,
         "sprite_type": "Sprite2D", "image_id": 31, "flipped_h": False, "flipped_v": False,
         "rotated": 0},
        {"states": [mouth_state], "sprite_name": "Mouth", "sprite_id": 3002.0,
         "parent_id": 3001.0, "sprite_type": "Sprite2D", "image_id": 32, "flipped_h": False,
         "flipped_v": False, "rotated": 0},
    ]
    images = []
    for image_id, (name, w, h, colour) in {31: ("body", 40, 60, (90, 120, 200, 255)),
                                           32: ("mouth", 140, 10, (160, 40, 50, 255))}.items():
        images.append({
            "id": image_id, "runtime_texture": png(w, h, colour), "anim_texture": None,
            "img_animated": False, "is_apng": False, "image_name": name, "trimmed": False,
            "offset": Vec2((0.0, 0.0)),
        })
    root = {
        "version": "1.0",
        "sprites_array": sprites,
        "settings_dict": {"should_delta": True},
        "input_array": [],
        "image_manager_data": images,
    }
    body = var(root)
    return struct.pack("<I", len(body)) + body


def remix_old_file(as_text):
    """The same avatar as an older Remix saved it: each sprite keeps its own PNG in `img`, as
    bytes, or older still as base64 text; no image ids, no picture list, no version."""
    sprites = []
    for name, sid, pid, image, _flipped, state in REMIX_SPRITES:
        states = [state, remix_state()] if name == "Body" else [state]
        sprite = {
            "states": states, "sprite_name": name, "sprite_id": sid, "parent_id": pid,
            "sprite_type": "Sprite2D", "img_animated": False,
        }
        if image:
            _, w, h, colour = REMIX_PICTURES[image]
            picture = png(w, h, colour)
            sprite["img"] = base64.b64encode(picture).decode("ascii") if as_text else picture
        sprites.append(sprite)
    root = {"sprites_array": sprites, "settings_dict": {"should_delta": True}}
    body = var(root)
    return struct.pack("<I", len(body)) + body


def remix_expected():
    """Resting centre of each shown picture, by Remix's rules (see docs/RESEARCH.md)."""
    placed = {}
    centres = {}
    seen_ids = set()
    for name, sid, pid, image, flipped, st in REMIX_SPRITES:
        parent = placed.get(pid)
        if not st["visible"] or (pid and parent is None):
            continue
        if parent is None:
            ox, oy, angle, scale = st["position"][0], st["position"][1], 0.0, 1.0
        else:
            px, py, pangle, pscale, poffset = parent
            lx, ly = poffset[0] + st["position"][0], poffset[1] + st["position"][1]
            c, s = math.cos(pangle), math.sin(pangle)
            ox, oy = px + pscale * (lx * c - ly * s), py + pscale * (lx * s + ly * c)
            angle, scale = pangle, pscale
        angle += st["rotation"]
        scale *= st["scale"][0]
        if sid not in seen_ids:  # children hang from the first sprite with an id
            placed[sid] = (ox, oy, angle, scale, st["offset"])
            seen_ids.add(sid)
        if image and not st["folder"]:
            c, s = math.cos(angle), math.sin(angle)
            dx, dy = st["offset"]
            label = name if name not in centres else name + " 2"
            centres[label] = (ox + scale * (dx * c - dy * s), oy + scale * (dx * s + dy * c))
    return centres


# ----------------------------------------------------------------------------- RahiTuber avatar

RAHI_PICTURES = {
    "Hat.PNG": (24, 12, (200, 30, 30, 255)),
    "head_idle.png": (50, 40, (240, 200, 160, 255)),
    "head_talk.png": (50, 46, (240, 180, 140, 255)),
    "head_blink.png": (50, 40, (220, 190, 150, 255)),
    "head_scream.png": (50, 50, (250, 120, 120, 255)),
    "arm.png": (12, 30, (90, 120, 200, 255)),
}

RAHI_XML = """<?xml version="1.0" encoding="UTF-8"?>
<Config XMLRelative="false">
    <layers>
        <layer id="hat" name="Hat" visible="true" posX="-10" posY="-80" rot="15" scaleX="1" scaleY="1" pivotX="0.5" pivotY="1">
            <IdleSprite path="C:\\Users\\Someone\\Pictures\\Hat.PNG"/>
        </layer>
        <layer id="head" name="Head" visible="true" posX="0" posY="0" rot="0" scaleX="1" scaleY="1" pivotX="0.25" pivotY="0.5" talking="true" useBlink="true" talkBlink="false" blinkTime="3" blinkDur="0.1" bounceType="1" bounceHeight="30" bounceTime="0.25">
            <IdleSprite path="/home/someone/head_idle.png"/>
            <TalkSprite path="/home/someone/head_talk.png" idleOffsetX="0" idleOffsetY="4"/>
            <BlinkSprite path="head_blink.png"/>
            <ScreamSprite path="head_scream.png" idleOffsetX="0" idleOffsetY="5"/>
            <OpenSprite path="head_open.png"/>
        </layer>
        <layer id="group" name="Group" isFolder="true" visible="true" posX="50" posY="10" rot="0" scaleX="2" scaleY="2"/>
        <layer id="arm" name="Arm" inFolder="group" motionParent="head" visible="true" posX="5" posY="5" rot="0" scaleX="1" scaleY="1" pivotX="0" pivotY="0">
            <IdleSprite path="arm.png"/>
        </layer>
        <layer id="ghost" name="Ghost" visible="false" posX="0" posY="0">
            <IdleSprite path="missing.png"/>
        </layer>
    </layers>
</Config>
"""

# (part name, layer pos, rot, scale, pivot fraction, picture, idle picture, offset from idle)
RAHI_SHOWN = [
    ("Hat", (-10, -80), 15, 1, (0.5, 1.0), "Hat.PNG", "Hat.PNG", (0, 0)),
    ("Head", (0, 0), 0, 1, (0.25, 0.5), "head_idle.png", "head_idle.png", (0, 0)),
    ("Head (talk)", (0, 0), 0, 1, (0.25, 0.5), "head_talk.png", "head_idle.png", (0, 4)),
    ("Head (blink)", (0, 0), 0, 1, (0.25, 0.5), "head_blink.png", "head_idle.png", (0, 0)),
    ("Head (scream)", (0, 0), 0, 1, (0.25, 0.5), "head_scream.png", "head_idle.png", (0, 5)),
    ("Arm", (55, 15), 0, 2, (0.0, 0.0), "arm.png", "arm.png", (0, 0)),
]


def rahi_expected():
    """RahiTuber draws a picture with its origin on the layer position: the origin is the pivot
    point of the idle picture, measured from this picture's centre moved by its idle offset."""
    centres = {}
    for name, pos, rot, scale, pivot, pic, idle, offset in RAHI_SHOWN:
        w, h = RAHI_PICTURES[pic][:2]
        iw, ih = RAHI_PICTURES[idle][:2]
        origin = (w / 2 + offset[0] + (pivot[0] - 0.5) * iw, h / 2 + offset[1] + (pivot[1] - 0.5) * ih)
        dx, dy = (w / 2 - origin[0]) * scale, (h / 2 - origin[1]) * scale
        a = math.radians(rot)
        centres[name] = (pos[0] + dx * math.cos(a) - dy * math.sin(a), pos[1] + dx * math.sin(a) + dy * math.cos(a))
    return centres


# ----------------------------------------------------------------------------- PNGTuber Plus save

# (name, id, parent id, pos, offset, picture size and colour, extra fields). Placement: the
# origin sits at `pos` from the parent's origin and the picture is centred at `offset` from it.
PLUS_SPRITES = [
    ("body", 101, None, (0, 0), (0, 0), (40, 60, (200, 160, 60, 255)), {"zindex": 1}),
    ("hat", 102, None, (-5, -30), (5, 22), (24, 16, (60, 60, 200, 255)),
     {"zindex": 5, "xAmp": 2, "xFrq": 0.05, "rotDrag": 4}),
    ("flower", 103, 102, (10, -6), (0, -4), (8, 8, (220, 60, 160, 255)), {"zindex": 1}),
    ("mouth_open", 104, None, (0, 10), (0, 0), (10, 6, (120, 20, 20, 255)), {"zindex": 3, "showTalk": 2}),
    ("mouth_closed", 105, None, (0, 10), (0, 0), (10, 2, (90, 20, 20, 255)), {"zindex": 3, "showTalk": 1}),
    ("eyes_closed", 106, None, (0, -10), (0, 0), (20, 4, (20, 20, 20, 255)), {"zindex": 4, "showBlink": 2}),
    ("glasses", 107, None, (0, -10), (0, 1), (22, 8, (30, 200, 200, 255)),
     {"zindex": 6, "costumeLayers": "[0, 1, 0, 0, 0, 0, 0, 0, 0, 0]"}),
    ("scarf", 110, None, (0, 25), (0, 0), (30, 6, (200, 30, 30, 255)),
     {"zindex": 2, "costumeLayers": "[1, 1, 0, 0, 0, 0, 0, 0, 0, 0]", "ignoreBounce": True}),
    ("ghost", 108, None, (30, 30), (0, 0), (6, 6, (255, 255, 255, 255)),
     {"costumeLayers": "[0, 0, 0, 0, 0, 0, 0, 0, 0, 0]"}),
    ("sheet", 109, None, (0, 20), (0, 0), (16, 8, (10, 200, 10, 255)), {"frames": 2, "animSpeed": 60}),
]


def plus_file():
    """The save as PNGTuber Plus writes it: one JSON object, a sprite per numbered key."""
    out = {}
    for index, (name, sid, parent, pos, offset, (w, h, colour), extra) in enumerate(PLUS_SPRITES):
        sprite = {
            "animSpeed": 0, "clipped": False, "costumeLayers": "[1, 1, 1, 1, 1, 1, 1, 1, 1, 1]",
            "drag": 0, "frames": 1, "identification": sid, "ignoreBounce": False,
            "imageData": base64.b64encode(png(w, h, colour)).decode("ascii"),
            "offset": "Vector2(%g, %g)" % offset, "parentId": parent,
            "path": "user://avatar/%s.png" % name, "pos": "Vector2(%g, %g)" % pos,
            "rLimitMax": 180, "rLimitMin": -180, "rotDrag": 0, "showBlink": 0, "showTalk": 0,
            "stretchAmount": 0, "type": "sprite", "xAmp": 0, "xFrq": 0, "yAmp": 0, "yFrq": 0,
            "zindex": 0,
        }
        sprite.update(extra)
        out[str(index)] = sprite
    return (json.dumps(out, indent="\t", sort_keys=True) + "\n").encode("utf-8")


def plus_expected():
    """Resting centre of each picture that is ever shown, by PNGTuber Plus's placement rule."""
    origins = {}
    centres = {}
    for name, sid, parent, pos, offset, _picture, extra in PLUS_SPRITES:
        if extra.get("costumeLayers") == "[0, 0, 0, 0, 0, 0, 0, 0, 0, 0]":
            continue
        base = origins.get(parent, (0.0, 0.0))
        origin = (base[0] + pos[0], base[1] + pos[1])
        origins[sid] = origin
        # A sprite sheet's frame is centred the same way as a whole picture.
        centres[name] = (origin[0] + offset[0], origin[1] + offset[1])
    return centres


# ----------------------------------------------------------------------------- main


def main():
    out = Path(sys.argv[1])
    (out / "rahi_basic").mkdir(parents=True, exist_ok=True)
    (out / "remix_basic.pngRemix").write_bytes(remix_file())
    (out / "remix_tail.pngRemix").write_bytes(remix_tail_file())
    (out / "remix_lips.pngRemix").write_bytes(remix_lips_file())
    (out / "remix_old.pngRemix").write_bytes(remix_old_file(as_text=False))
    (out / "remix_older.pngRemix").write_bytes(remix_old_file(as_text=True))
    (out / "rahi_basic" / "layers.xml").write_text(RAHI_XML, encoding="utf-8")
    (out / "plus_basic.save").write_bytes(plus_file())
    for name, (w, h, colour) in RAHI_PICTURES.items():
        (out / "rahi_basic" / name).write_bytes(png(w, h, colour))
    expected = {
        "remix": {k: [round(v[0], 4), round(v[1], 4)] for k, v in remix_expected().items()},
        "rahituber": {k: [round(v[0], 4), round(v[1], 4)] for k, v in rahi_expected().items()},
        "pngtuber_plus": {k: [round(v[0], 4), round(v[1], 4)] for k, v in plus_expected().items()},
    }
    (out / "import_expected.json").write_text(json.dumps(expected, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    main()
