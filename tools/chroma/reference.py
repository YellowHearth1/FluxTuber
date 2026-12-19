"""Second, independent implementation of FluxTuber's chroma key (docs/FORMAT.md, chroma_key).

Reads the JSON printed by run_chroma.js and checks every pixel against this implementation,
allowing one step of rounding. Also checks a few properties a person would expect.
Usage: python3 -I tools/chroma/reference.py out.json
"""

import json
import math
import sys

KR, KB = 0.2126, 0.0722  # BT.709
KG = 1 - KR - KB
NEUTRAL_HUE = 0.05  # below this the key is white, grey or black
NEUTRAL_STRETCH = 10
SHADOW = 0.6  # shades of the key down to this share of its chroma count as the key


def cb_cr(r, g, b):
    y = KR * r + KG * g + KB * b
    return (b - y) / (2 * (1 - KB)) + 0.5, (r - y) / (2 * (1 - KR)) + 0.5


def smoothstep(t):
    t = min(1.0, max(0.0, t))
    return t * t * (3 - 2 * t)


def key_pixel(pixel, key):
    r, g, b, a = pixel
    if a == 0:
        return list(pixel)
    colour = key["color"][1:]
    key_rgb = [int(colour[i : i + 2], 16) / 255 for i in (0, 2, 4)]
    k_cb, k_cr = cb_cr(*key_rgb)
    hue = math.hypot(k_cb - 0.5, k_cr - 0.5)
    rf, gf, bf = r / 255, g / 255, b / 255
    neutral = hue < NEUTRAL_HUE
    if neutral:
        far = math.dist((rf, gf, bf), key_rgb) / math.sqrt(3) * NEUTRAL_STRETCH
    else:
        p_cb, p_cr = cb_cr(rf, gf, bf)
        pixel = complex(p_cb - 0.5, p_cr - 0.5)
        k = complex(k_cb - 0.5, k_cr - 0.5)
        # Turn the plane so the key lies on the positive real axis, scaled to length 1.
        turned = pixel / k
        start = complex(max(turned.real, SHADOW), 0)
        far = abs(turned - start)
    beyond = far - key["similarity"]
    alpha = a * smoothstep(beyond / max(key["smoothness"], 1e-4))
    keep = 1.0 if neutral else min(1.0, max(0.0, beyond / max(key["spill"], 1e-4)))
    out = [r, g, b]
    if keep < 1:
        grey = KR * rf + KG * gf + KB * bf
        out = [(grey + (c - grey) * keep) * 255 for c in (rf, gf, bf)]
    return [*out, alpha]


def main():
    with open(sys.argv[1], encoding="utf-8") as f:
        results = json.load(f)
    for case in results:
        expected = key_pixel(case["input"], case["key"])
        for got, want in zip(case["output"], expected):
            if abs(got - want) > 1:
                sys.exit(f"mismatch for {case}: expected {[round(v) for v in expected]}")
    by_input = {
        tuple(c["input"]): c["output"]
        for c in results
        if c["key"]["color"] == "#00ff00" and c["key"]["similarity"] == 0.4
    }
    if by_input[(0, 255, 0, 255)][3] != 0 or by_input[(0, 128, 0, 255)][3] != 0:
        sys.exit("green screen, lit or shaded, must become transparent")
    for skin_or_red in [(255, 200, 160, 255), (230, 40, 40, 255), (255, 255, 255, 255)]:
        if by_input[skin_or_red] != list(skin_or_red):
            sys.exit(f"{skin_or_red} far from green must stay as it is")
    on_white = {
        tuple(c["input"]): c["output"] for c in results if c["key"]["color"] == "#fafaf5"
    }
    if on_white[(255, 255, 255, 255)][3] != 0 or on_white[(244, 244, 236, 255)][3] != 0:
        sys.exit("white paper must become transparent with a white key")
    for kept in [(255, 200, 160, 255), (0, 0, 0, 255), (128, 128, 128, 255), (255, 225, 205, 255)]:
        if on_white[kept][3] != 255:
            sys.exit(f"{kept} must stay visible on a white key")
    print(f"chroma key matches the reference on {len(results)} pixels")


main()
