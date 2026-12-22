#!/usr/bin/env python3
"""Independent checker for .fluxtuber files written by the Rust code.

Reads the archive with Python's own zipfile and json, and checks the rules from docs/FORMAT.md
that a writer must follow. Prints "OK <name>" and exits 0, or prints the problem and exits 1.

    python3 -I tools/format/check_archive.py some.fluxtuber
"""

import json
import sys
import zipfile

SIGNATURES = (b"\x89PNG\r\n\x1a\n", b"GIF87a", b"GIF89a")


def fail(msg):
    print("FAIL", msg)
    sys.exit(1)


def main():
    with zipfile.ZipFile(sys.argv[1]) as zf:
        names = zf.namelist()
        if not names or names[0] != "fluxtuber.json":
            fail("fluxtuber.json must be the first entry")
        manifest = json.loads(zf.read("fluxtuber.json").decode("utf-8"))
        if manifest.get("format") != "fluxtuber-avatar":
            fail("wrong format id")
        if manifest.get("format_version") != 1:
            fail("wrong format_version")
        images = names[1:]
        if images != sorted(images):
            fail("pictures are not in name order")
        for name in images:
            if not name.startswith("images/") or ".." in name:
                fail("bad entry name " + name)
            data = zf.read(name)
            is_webp = data[0:4] == b"RIFF" and data[8:12] == b"WEBP"
            if not (data.startswith(SIGNATURES) or is_webp):
                fail("not a picture: " + name)
        avatar = manifest["avatar"]
        if avatar["kind"] == "frames":
            wanted = [avatar[k] for k in ("idle", "talk", "blink", "talk_blink", "muted", "deafened", "scream") if avatar.get(k)]
        else:
            wanted = [p["image"] for p in avatar["parts"] if p.get("image")]
        for name in wanted:
            if name not in images:
                fail("missing picture " + name)
        print("OK", manifest["name"])


if __name__ == "__main__":
    main()
