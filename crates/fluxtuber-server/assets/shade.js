// Parts whose picture is redrawn on a canvas beside it rather than shown as it is: a picture
// that leans from side to side (`twist`, docs/FORMAT.md), each row turning round one point,
// the top row the most and the bottom row not at all; and pictures lit by the avatar's light
// (`effects.light` or an expression's `light`), lit only where they face it when they have a
// normal map (`normal_map`).
//
// As for bending parts (bend.js), the <img> stays in place, hidden, and keeps everything the
// overlay does to it (its picture, its transform, showing and hiding); a <canvas> of the same
// size beside it draws the picture with the same transform. A lit picture is worked out once
// into a canvas of its own (`lit`), again only when the light changes or the part moves well
// away; a part that bends draws from it too. A part of an avatar without a light and without a
// twist gets no canvas and costs nothing. Loaded before overlay.js; the maths are pure and run
// in node checks.
"use strict";

const ftShade = (() => {
  // Rows of about this many picture pixels turn as one band, up to this many bands, and no more
  // bands than it takes for neighbours to differ by half a degree at the widest swing.
  const BAND_PX = 4;
  const MAX_BANDS = 64;
  const BANDS_PER_DEG = 2;
  // A swinging picture looks as smooth at about 30 frames a second, as overlay.js's sways.
  const FRAME_MS = 33;
  // A lit picture is worked out again when the part has moved this far from the light, in
  // canvas pixels, or turned this far, in degrees, but not more often than every this many
  // milliseconds; the light changes slowly over such distances.
  const RELIGHT_PX = 16;
  const RELIGHT_DEG = 5;
  const RELIGHT_MS = 250;
  // The share of a light's radius out to which it is full (LIGHT_CORE in fluxtuber-format).
  const LIGHT_CORE = 0.25;

  // How much of a light reaches `distance` canvas pixels from its middle, 0 to 1.
  function reach(light, distance) {
    const t = distance / Math.max(1, light.radius_px || 500);
    if (t <= LIGHT_CORE) return 1;
    if (t >= 1) return 0;
    return 1 - (t - LIGHT_CORE) / (1 - LIGHT_CORE);
  }

  // The red, green and blue of `#rrggbb`, 0 to 1 each; white otherwise.
  function rgb(color) {
    const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(color || "");
    return m ? [1, 2, 3].map((i) => parseInt(m[i], 16) / 255) : [1, 1, 1];
  }

  // Lights `pixels` (RGBA, `width` × `height`, as getImageData gives them) in place as Godot
  // lights a 2D picture. `at` is where the light's middle is in the picture's own pixels, and
  // `scale` how many canvas pixels one picture pixel is. With `normals` (a normal map's RGBA of
  // the same size) a pixel gets light only as far as its surface faces the light, which lies in
  // the picture's plane; without one every pixel gets it. The light's colour times its strength
  // times the pixel's own colour is then added, taken away or painted over, as much as reaches.
  function lightPixels(pixels, normals, width, height, light, at, scale) {
    const color = rgb(light.color);
    const energy = Number.isFinite(light.energy) ? light.energy : 1;
    const blend = light.blend || "add";
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const i = (y * width + x) * 4;
        if (pixels[i + 3] === 0) continue;
        const dx = at[0] - (x + 0.5), dy = at[1] - (y + 0.5);
        const far = Math.hypot(dx, dy);
        const r = reach(light, far * scale);
        if (r <= 0) continue;
        let face = 1;
        if (normals) {
          // Red is right and green is up, as in OpenGL; the picture's y grows downwards.
          const nx = normals[i] / 127.5 - 1, ny = -(normals[i + 1] / 127.5 - 1), nz = normals[i + 2] / 127.5 - 1;
          const len = Math.hypot(nx, ny, nz);
          face = len > 0 && far > 0 ? Math.max(0, (nx * dx + ny * dy) / (len * far)) : 0;
        }
        for (let c = 0; c < 3; c++) {
          const own = pixels[i + c] / 255;
          const lit = color[c] * energy * own * face;
          const v = blend === "subtract" ? own - lit * r : blend === "mix" ? own * (1 - r) + lit * r : own + lit * r;
          pixels[i + c] = Math.round(Math.min(1, Math.max(0, v)) * 255);
        }
      }
    }
    return pixels;
  }

  // The light shining on an avatar now: its expression's own, none if the expression turns it
  // off, or else the avatar's.
  function activeLight(view) {
    const manifest = view.manifest || {};
    const name = view.mood && view.mood.expression;
    const mood = name ? (manifest.expressions || []).find((e) => e.name === name) : null;
    if (mood && mood.light_off) return null;
    if (mood && mood.light) return mood.light;
    return (manifest.effects && manifest.effects.light) || null;
  }

  // Whether any light can shine on the avatar, so that its parts are drawn lit.
  function hasLight(manifest) {
    return !!((manifest.effects && manifest.effects.light) || (manifest.expressions || []).some((e) => e.light));
  }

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

  // Puts a canvas beside the part's picture that draws it leaning or lit; the picture is
  // hidden. A part that bends keeps its own canvas (bend.js) and only gets the lit picture to
  // draw from. `normalUrl` is where its normal map is, when it has one; `lit` says whether the
  // avatar has a light at all.
  function attach(img, part, changed, lit, normalUrl) {
    const sheetOfMany = part.sheet && part.sheet.columns * part.sheet.rows > 1;
    const twists = !!part.twist && !part.bend;
    if ((!twists && !lit) || sheetOfMany || typeof document === "undefined") return;
    let canvas = null;
    if (!part.bend) {
      canvas = document.createElement("canvas");
      canvas.className = "shade";
      canvas.style.cssText = "position:absolute;left:0;top:0";
      canvas.ftPart = part;
      img.after(canvas);
      img.style.visibility = "hidden";
    }
    const shade = { canvas, part, twists, size: null, pad: 0, lit: null, litKey: null, litAt: null, litTime: -Infinity, normal: null, ownUrl: null };
    img.ftShade = shade;
    if (lit && normalUrl) {
      const map = new Image();
      map.addEventListener("load", () => {
        shade.normal = map;
        shade.litKey = null;
        changed();
      });
      map.src = normalUrl;
    }
    img.addEventListener("load", () => {
      shade.size = null;
      shade.litKey = null;
      // The normal map belongs to the part's own picture, not to one an expression puts on.
      if (shade.ownUrl === null) shade.ownUrl = img.src;
      changed();
    });
  }

  // The picture lit as it is now, worked out again when the light, the picture or the part's
  // place changed enough; `null` with no light. `x`, `y`, `angle` and `scale` are where the
  // part's pivot is on the avatar's canvas, as bend.js takes them.
  function litPicture(img, light, x, y, angle, scale, now) {
    const shade = img.ftShade;
    if (!light) return null;
    const w = img.naturalWidth, h = img.naturalHeight;
    const pivotX = shade.part.pivot_x || 0, pivotY = shade.part.pivot_y || 0;
    const s = scale || 1, rad = (-angle * Math.PI) / 180;
    // The light's middle in the picture's own pixels.
    const dx = (light.x - x) / s, dy = (light.y - y) / s;
    const at = [pivotX + dx * Math.cos(rad) - dy * Math.sin(rad), pivotY + dx * Math.sin(rad) + dy * Math.cos(rad)];
    // A mirrored part shows its picture the other way round, so the light falls on the other
    // side of the picture's own pixels, and its normal map faces the other way with it.
    if (shade.part.flip_x) at[0] = w - at[0];
    if (shade.part.flip_y) at[1] = h - at[1];
    const key = `${img.src}|${w}x${h}|${shade.normal ? 1 : 0}|${JSON.stringify(light)}`;
    const moved = shade.litAt && (Math.hypot(at[0] - shade.litAt[0], at[1] - shade.litAt[1]) * s > RELIGHT_PX || Math.abs(angle - shade.litAt[2]) > RELIGHT_DEG);
    if (shade.lit && key === shade.litKey && !(moved && now - shade.litTime >= RELIGHT_MS)) return shade.lit;
    const out = shade.lit || document.createElement("canvas");
    out.width = w;
    out.height = h;
    const ctx = out.getContext("2d", { willReadFrequently: true });
    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(img, 0, 0);
    const picture = ctx.getImageData(0, 0, w, h);
    let normals = null;
    const map = shade.normal;
    if (map && map.naturalWidth === w && map.naturalHeight === h && (shade.ownUrl === null || img.src === shade.ownUrl)) {
      // The normal map's pixels are read once and kept: only the light and the part move.
      if (!shade.normalPixels || shade.normalPixels.map !== map) {
        const scratch = document.createElement("canvas");
        scratch.width = w;
        scratch.height = h;
        const sctx = scratch.getContext("2d", { willReadFrequently: true });
        sctx.drawImage(map, 0, 0);
        shade.normalPixels = { map, data: sctx.getImageData(0, 0, w, h).data };
      }
      normals = shade.normalPixels.data;
    }
    lightPixels(picture.data, normals, w, h, light, at, s);
    ctx.putImageData(picture, 0, 0);
    shade.lit = out;
    shade.litKey = key;
    shade.litAt = [at[0], at[1], angle];
    shade.litTime = now;
    return out;
  }

  // Shows the canvas as the picture is shown.
  function mirror(img, put) {
    const { canvas } = img.ftShade;
    if (!canvas) return;
    for (const prop of ["display", "opacity", "transition", "filter", "mixBlendMode"]) put(canvas, prop, img.style[prop]);
  }

  // One frame: draws the picture lit by `light` and leaning as it is `seconds` into the
  // swing, with the picture's own CSS `transform`; `x`, `y`, `angle` and `scale` are where the
  // part's pivot is on the avatar's canvas. Returns when it next needs a frame.
  function follow(img, transform, seconds, now, put, light, x, y, angle, scale) {
    const shade = img.ftShade;
    if (!img.naturalWidth) return Infinity;
    const source = litPicture(img, light, x, y, angle, scale, now) || img;
    shade.source = source;
    const { canvas, part } = shade;
    // A part that bends draws itself (bend.js), from `source`.
    if (!canvas) return Infinity;
    mirror(img, put);
    const w = img.naturalWidth, h = img.naturalHeight;
    if (!shade.twists) {
      if (!shade.size || shade.size[0] !== w || shade.size[1] !== h || shade.drawn !== source || shade.drawnKey !== shade.litKey) {
        canvas.width = w;
        canvas.height = h;
        shade.size = [w, h];
        canvas.getContext("2d").drawImage(source, 0, 0);
        shade.drawn = source;
        shade.drawnKey = shade.litKey;
      }
      put(canvas, "transformOrigin", img.style.transformOrigin);
      put(canvas, "transform", transform);
      return Infinity;
    }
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
      ctx.drawImage(source, 0, 0);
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

  // What a part's picture is drawn from: the lit picture, or the picture itself.
  function source(img) {
    return (img.ftShade && img.ftShade.source) || img;
  }

  return { attach, mirror, follow, shown, source, bands, topAngle, room, reach, lightPixels, activeLight, hasLight };
})();

if (typeof module !== "undefined") module.exports = ftShade;
