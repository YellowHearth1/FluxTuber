// Makes a real animated GIF of one-colour frames for the browser checks, without any image
// library: the pixels are written with LZW codes that never grow past 3 bits, by sending a
// clear code every two pixels, so no compression is needed.
"use strict";

// frames: [{ rgb: [r, g, b], ms }]; at most 4 colours in all.
function animatedGif(width, height, frames) {
  const palette = [];
  for (const f of frames) if (!palette.some((c) => c.join() === f.rgb.join())) palette.push(f.rgb);
  while (palette.length < 4) palette.push([0, 0, 0]);
  const out = [];
  const u16 = (n) => out.push(n & 255, n >> 8);
  out.push(..."GIF89a".split("").map((c) => c.charCodeAt(0)));
  u16(width);
  u16(height);
  out.push(0x81, 0, 0); // global table of 4 colours
  for (const c of palette.slice(0, 4)) out.push(...c);
  out.push(0x21, 0xff, 11, ..."NETSCAPE2.0".split("").map((c) => c.charCodeAt(0)), 3, 1, 0, 0, 0);
  for (const f of frames) {
    const index = palette.findIndex((c) => c.join() === f.rgb.join());
    out.push(0x21, 0xf9, 4, 0x04);
    u16(Math.round(f.ms / 10));
    out.push(0, 0);
    out.push(0x2c);
    u16(0); u16(0); u16(width); u16(height);
    out.push(0);
    out.push(2); // LZW minimum code size
    const bytes = [];
    let acc = 0, bits = 0;
    const code = (c) => {
      acc |= c << bits;
      bits += 3;
      while (bits >= 8) { bytes.push(acc & 255); acc >>= 8; bits -= 8; }
    };
    for (let i = 0; i < width * height; i++) {
      if (i % 2 === 0) code(4);
      code(index);
    }
    code(5);
    if (bits > 0) bytes.push(acc & 255);
    for (let i = 0; i < bytes.length; i += 255) {
      const part = bytes.slice(i, i + 255);
      out.push(part.length, ...part);
    }
    out.push(0);
  }
  out.push(0x3b);
  return new Uint8Array(out);
}

module.exports = { animatedGif };
