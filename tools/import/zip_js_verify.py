"""Checks a zip made by zip_js_check.js with Python's own reader (CRC, names, contents)."""

import sys
import zipfile

EXPECTED = {
    "layers.xml": b"<Config></Config>",
    "Голова.png": bytes((i * 7) & 0xFF for i in range(300)),
    "empty.png": b"",
}

with zipfile.ZipFile(sys.argv[1]) as archive:
    bad = archive.testzip()
    if bad is not None:
        sys.exit(f"CRC mismatch in {bad}")
    names = archive.namelist()
    if names != list(EXPECTED):
        sys.exit(f"unexpected names {names}")
    for name, data in EXPECTED.items():
        if archive.read(name) != data:
            sys.exit(f"wrong contents for {name}")
print("zip.js output is a valid zip")
