// Parts whose picture is redrawn on a canvas beside it rather than shown as it is: a picture
// that leans from side to side (`twist`, docs/FORMAT.md), each row turning round one point,
// the top row the most and the bottom row not at all.
//
// As for bending parts (bend.js), the <img> stays in place, hidden, and keeps everything the
// overlay does to it (its picture, its transform, showing and hiding); a <canvas> of the same
// size beside it draws the picture with the same transform. A part without a twist gets no
// canvas and costs nothing. Loaded before overlay.js; the maths are pure and run in node checks.
"use strict";

const ftShade = (() => {
  // Rows of about this many picture pixels turn as one band, up to this many bands, and no more
  // bands than it takes for neighbours to differ by half a degree at the widest swing.
  const BAND_PX = 4;
  const MAX_BANDS = 64;
  const BANDS_PER_DEG = 2;
  // A swinging picture looks as smooth at about 30 frames a second, as overlay.js's sways.
  const FRAME_MS = 33;

  // How far the top row is turned, in radians, `seconds` into the swing.
  function topAngle(twist, seconds) {
    const period = Math.max(1, twist.period_ms || 2000);
    return (((twist.deg || 0) * Math.PI) / 180) * Math.sin((2 * Math.PI * seconds * 1000) / period);
  }

  // The bands to draw for a `width` × `height` picture whose top row is turned by `angle`:
  // each band's rows (`y0` to `y1`) and the canvas transform that draws the picture there.
  // A band turns by `angle` times how far up the picture its middle is. The turn is in the
  // picture's own shares of width and height, as Remix's shader does it, so a tall picture
  // leans without growing wider.
  function bands(width, height, twist, angle) {
    const fine = Math.ceil(Math.abs(twist.deg || 0) * BANDS_PER_DEG) + 1;
    const n = Math.min(MAX_BANDS, fine, Math.max(1, Math.ceil(height / BAND_PX)));
    const ox = (twist.x ?? 0.5) * width, oy = (twist.y ?? 0.5) * height;
    const out = [];
    for (let i = 0; i < n; i++) {
      const y0 = (height * i) / n, y1 = (height * (i + 1)) / n;
      const a = angle * (1 - (y0 + y1) / 2 / height);
      const c = Math.cos(a), s = Math.sin(a);
      const b = (s * height) / width, k = (-s * width) / height;
      out.push({ y0, y1, m: [c, b, k, c, ox - (c * ox + k * oy), oy - (b * ox + c * oy)] });
    }
    return out;
  }

  // How far past the picture's edges a leaning picture can reach, in its pixels: the canvas has
  // that much room on every side, as pictures are cut to their painted pixels on import.
  function room(width, height, twist) {
    const turn = Math.min(Math.PI / 2, (Math.abs(twist.deg || 0) * Math.PI) / 180);
    return Math.ceil(Math.max(width, height) * Math.sin(turn)) + 1;
  }

  // Puts a canvas beside the part's picture that draws it leaning; the picture is hidden.
  function attach(img, part, changed) {
    if (!part.twist || part.bend || (part.sheet && part.sheet.columns * part.sheet.rows > 1) || typeof document === "undefined") return;
    const canvas = document.createElement("canvas");
    canvas.className = "shade";
    canvas.style.cssText = "position:absolute;left:0;top:0";
    canvas.ftPart = part;
    img.after(canvas);
    img.style.visibility = "hidden";
    img.ftShade = { canvas, part, size: null, pad: 0 };
    img.addEventListener("load", () => {
      img.ftShade.size = null;
      changed();
    });
  }

  // Shows the canvas as the picture is shown.
  function mirror(img, put) {
    const { canvas } = img.ftShade;
    for (const prop of ["display", "opacity", "transition", "filter", "mixBlendMode"]) put(canvas, prop, img.style[prop]);
  }

  // One frame: draws the picture leaning as it is `seconds` into the swing, with the picture's
  // own CSS `transform`. Returns when it next needs a frame.
  function follow(img, transform, seconds, now, put) {
    const shade = img.ftShade;
    mirror(img, put);
    if (!img.naturalWidth) return Infinity;
    const { canvas, part } = shade;
    const w = img.naturalWidth, h = img.naturalHeight;
    if (!shade.size || shade.size[0] !== w || shade.size[1] !== h) {
      shade.pad = room(w, h, part.twist);
      canvas.width = w + 2 * shade.pad;
      canvas.height = h + 2 * shade.pad;
      shade.size = [w, h];
    }
    const pad = shade.pad;
    const ctx = canvas.getContext("2d");
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    for (const { y0, y1, m } of bands(w, h, part.twist, topAngle(part.twist, seconds))) {
      ctx.save();
      // Each band's rows reach across the whole canvas, as the band leans sideways. The top and
      // bottom bands also take the room above and below, for what leans past those edges.
      const top = y0 === 0 ? -pad : y0 - 0.5, bottom = y1 === h ? h + pad : y1 + 0.5;
      ctx.beginPath();
      ctx.rect(0, top + pad, canvas.width, bottom - top);
      ctx.clip();
      ctx.setTransform(m[0], m[1], m[2], m[3], m[4] + pad, m[5] + pad);
      ctx.drawImage(img, 0, 0);
      ctx.restore();
    }
    // The canvas starts `pad` pixels up and left of the picture and turns round the same pivot.
    const [px, py] = (img.style.transformOrigin || "0px 0px").split(" ").map(parseFloat);
    put(canvas, "transformOrigin", `${px + pad}px ${py + pad}px`);
    put(canvas, "transform", `translate(${-pad}px, ${-pad}px) ${transform}`);
    return now + FRAME_MS;
  }

  // What shows a part's picture on screen: its bent or leaning canvas, or the picture itself.
  function shown(img) {
    return (img.ftBend && img.ftBend.canvas) || (img.ftShade && img.ftShade.canvas) || img;
  }

  return { attach, mirror, follow, shown, bands, topAngle, room };
})();

if (typeof module !== "undefined") module.exports = ftShade;
