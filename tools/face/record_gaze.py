#!/usr/bin/env python3
"""Records OpenSeeFace packets while you look in five directions, for FluxTuber's gaze.

FluxTuber does not follow the eyes yet: how OpenSeeFace's pupil points turn when the eyes turn
has to be read from a real face first. Start OpenSeeFace so it sends to another port than
FluxTuber's camera page, for example

    python facetracker.py -c 0 --ip 127.0.0.1 --port 11574

then run this script (python3 -I tools/face/record_gaze.py) and follow what it asks. Keep the
head still and turn only the eyes. It writes gaze-samples.jsonl in the current folder: the
packets as they came, base64, with the direction asked for. The packets hold the face's
landmarks and points, no picture. At the end it prints, for each direction, the mean of
pupil minus eyeball centre for both eyes (3D points 66 minus 68 and 67 minus 69).
"""

import base64
import json
import socket
import struct
import sys

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 11574
PER_DIRECTION = 30
FACE_BYTES = 1785
POINTS_3D_AT = 8 + 4 + 8 + 8 + 1 + 4 + 16 + 12 + 12 + 68 * 4 + 68 * 2 * 4
DIRECTIONS = [
    ("straight", "Дивіться прямо в камеру"),
    ("left", "Подивіться ліворуч (лише очима)"),
    ("right", "Подивіться праворуч (лише очима)"),
    ("up", "Подивіться вгору (лише очима)"),
    ("down", "Подивіться вниз (лише очима)"),
]


def point(packet, index):
    at = POINTS_3D_AT + index * 12
    return struct.unpack_from("<3f", packet, at)


def gaze(packet):
    """Pupil minus eyeball centre, right eye then left."""
    out = []
    for pupil, centre in ((66, 68), (67, 69)):
        p, c = point(packet, pupil), point(packet, centre)
        out.append(tuple(round(a - b, 4) for a, b in zip(p, c)))
    return out


def main():
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.bind(("127.0.0.1", PORT))
    sock.settimeout(5)
    means = {}
    with open("gaze-samples.jsonl", "w", encoding="utf-8") as out:
        for name, ask in DIRECTIONS:
            input(f"{ask}, потім натисніть Enter… ")
            got = []
            while len(got) < PER_DIRECTION:
                try:
                    packet = sock.recv(65536)
                except socket.timeout:
                    print("Пакетів немає: чи працює OpenSeeFace на порту", PORT, "?")
                    continue
                if len(packet) < FACE_BYTES:
                    continue
                packet = packet[:FACE_BYTES]
                got.append(gaze(packet))
                out.write(json.dumps({
                    "direction": name,
                    "packet": base64.b64encode(packet).decode("ascii"),
                }) + "\n")
            means[name] = [
                tuple(round(sum(g[eye][k] for g in got) / len(got), 4) for k in range(3))
                for eye in range(2)
            ]
            print("  записано", len(got))
    print("Середнє (права зіниця мінус центр, ліва зіниця мінус центр):")
    for name, value in means.items():
        print(f"  {name:8} {value[0]}  {value[1]}")
    print("Файл: gaze-samples.jsonl")


if __name__ == "__main__":
    main()
