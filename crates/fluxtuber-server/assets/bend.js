// Parts that bend along their length, like a tail, hair or a rope (`bend` on a rig part,
// docs/FORMAT.md). The picture is cut into segments from its pivot towards its far side; each
// joint is a damped spring that straightens it again, so the part lags and swings when the
// avatar moves, sags under gravity, and can wag on its own.
//
// The <img> of such a part stays in place, hidden, and keeps everything the overlay does to it
// (its picture, its transform, showing and hiding); a <canvas> beside it draws the bent picture
// with the same transform. Loaded before overlay.js; the maths are pure and run in node checks.
"use strict";

const ftBend = (() => {
  const DEFAULTS = { segments: 6, stiffness: 20, damping: 0.5, gravity: 0, max_deg: 45, curl_deg: 0 };
  // Longest physics step, in milliseconds, and the longest gap filled after a pause.
  const STEP_MS = 4;
  const MAX_GAP_MS = 50;
  // Below these the chain counts as still and asks for no more frames.
  const STILL_SPEED = 0.01;
  const STILL_PUSH = 0.01;
  // Largest canvas side, in device pixels.
  const MAX_SIDE = 4096;
  // The gap between frames a swinging part asks for, as overlay.js's SWAY_FRAME_MS.
  const FRAME_MS = 33;

  const settings = (bend) => ({ ...DEFAULTS, ...(bend || {}) });
  const wrap = (a) => Math.atan2(Math.sin(a), Math.cos(a));

  // Where the picture bends: from the pivot towards the farthest edge. `length` is how far that
  // is, `across` the picture's extent on either side of that line, and `box` the canvas around
  // the picture with room for the bent part to swing round the pivot.
  function layout(width, height, pivotX, pivotY, segments) {
    const ways = [
      { dx: 1, dy: 0, length: width - pivotX },
      { dx: -1, dy: 0, length: pivotX },
      { dx: 0, dy: 1, length: height - pivotY },
      { dx: 0, dy: -1, length: pivotY },
    ];
    const way = ways.reduce((a, b) => (b.length > a.length ? b : a));
    // Across: the direction a quarter turn clockwise from along.
    const ax = -way.dy, ay = way.dx;
    const corners = [[0, 0], [width, 0], [0, height], [width, height]];
    const across = corners.map(([x, y]) => (x - pivotX) * ax + (y - pivotY) * ay);
    const reach = Math.hypot(way.length, Math.max(...across.map(Math.abs)));
    const left = Math.min(0, pivotX - reach), top = Math.min(0, pivotY - reach);
    const right = Math.max(width, pivotX + reach), bottom = Math.max(height, pivotY + reach);
    return {
      width, height, pivotX, pivotY, segments,
      along: [way.dx, way.dy], acrossDir: [ax, ay],
      angle: Math.atan2(way.dy, way.dx),
      length: way.length,
      across: [Math.min(...across), Math.max(...across)],
      box: { x: left, y: top, w: right - left, h: bottom - top },
    };
  }

  // A straight chain at rest, in the part's own picture pixels.
  function rest(shape, bend) {
    const b = settings(bend);
    const seg = shape.length / shape.segments;
    const joints = [[shape.pivotX, shape.pivotY]];
    const angles = [];
    let angle = shape.angle;
    for (let i = 0; i < shape.segments; i++) {
      angle += (b.curl_deg * Math.PI) / 180;
      const [x, y] = joints[i];
      joints.push([x + seg * Math.cos(angle), y + seg * Math.sin(angle)]);
      angles.push(angle);
    }
    // Not still yet: a part with gravity or a curl first settles into its own shape.
    return { joints, angles, speeds: angles.map(() => 0), still: false };
  }

  // One physics step of `ms` milliseconds. `moved(x, y)`, when the part moved since the last
  // step, maps where a joint was into the part's picture pixels now: a move or turn of the part
  // leaves each joint where it was on the avatar for a moment, which turns its segment. `down` is the angle of "down" in those
  // pixels; `seconds` drives the wag.
  //
  // Each segment's angle is a damped spring towards the angle of the segment before it (plus
  // the curl), turning with that segment rather than against it, and sags by gravity; it never
  // bends more than `max_deg` from the one before.
  function step(chain, shape, bend, moved, down, seconds, ms) {
    const b = settings(bend);
    const dt = ms / 1000;
    const k = Math.pow((2 * Math.PI * Math.max(0.1, b.stiffness)) / 10, 2);
    const c = 2 * Math.min(1, Math.max(0, b.damping)) * Math.sqrt(k);
    const curl = (b.curl_deg * Math.PI) / 180;
    const most = (Math.max(1, b.max_deg) * Math.PI) / 180;
    const seg = shape.length / shape.segments;
    const wag = b.wag ? ((b.wag.deg || 0) * Math.PI) / 180 * Math.sin((2 * Math.PI * seconds * 1000) / Math.max(100, b.wag.period_ms || 1000)) : 0;
    let before = shape.angle + wag;
    let turning = 0;
    let still = !b.wag || !b.wag.deg;
    const joints = [[shape.pivotX, shape.pivotY]];
    const angles = [], speeds = [];
    for (let i = 0; i < shape.segments; i++) {
      const [px, py] = joints[i];
      // Where the part's move left this joint, seen from the joint before it now.
      let angle = chain.angles[i];
      if (moved) {
        const [ox, oy] = moved(chain.joints[i + 1][0], chain.joints[i + 1][1]);
        angle = Math.atan2(oy - py, ox - px);
      }
      const ideal = before + curl;
      const push = k * wrap(ideal - angle) + b.gravity * k * Math.sin(wrap(down - angle)) - c * chain.speeds[i];
      let speed = chain.speeds[i] + push * dt;
      angle += speed * dt;
      const off = wrap(angle - ideal);
      if (Math.abs(off) > most) {
        angle = ideal + Math.sign(off) * most;
        // Stopped at its limit, but free to swing back.
        if (Math.sign(speed - turning) === Math.sign(off)) speed = turning;
      }
      if (Math.abs(speed - turning) > STILL_SPEED || Math.abs(push) > STILL_PUSH * k) still = false;
      joints.push([px + seg * Math.cos(angle), py + seg * Math.sin(angle)]);
      angles.push(angle);
      speeds.push(speed);
      before = angle;
      turning = speed;
    }
    return { joints, angles, speeds, still };
  }

  // Holds the far end of the chain at `target` (in the part's picture pixels), like a rope tied
  // to another part (`end_at`): the root stays at the pivot and the joints in between keep their
  // length, sagging as the step left them. When the target is farther than the part is long, the
  // part stretches straight towards it.
  function pin(chain, shape, target) {
    const n = shape.segments;
    const seg = shape.length / n;
    const root = [shape.pivotX, shape.pivotY];
    const dx = target[0] - root[0], dy = target[1] - root[1];
    const dist = Math.hypot(dx, dy);
    let joints = chain.joints.map(([x, y]) => [x, y]);
    if (dist >= shape.length || dist < 1e-6) {
      const ux = dist ? dx / dist : Math.cos(shape.angle), uy = dist ? dy / dist : Math.sin(shape.angle);
      const each = Math.max(dist, shape.length) / n;
      joints = joints.map((_, i) => [root[0] + ux * each * i, root[1] + uy * each * i]);
    } else {
      // Back from the target, then forward from the root, a few times over.
      const toward = (from, to) => {
        const len = Math.hypot(to[0] - from[0], to[1] - from[1]) || 1;
        return [from[0] + ((to[0] - from[0]) * seg) / len, from[1] + ((to[1] - from[1]) * seg) / len];
      };
      for (let pass = 0; pass < 8; pass++) {
        joints[n] = [target[0], target[1]];
        for (let i = n - 1; i >= 0; i--) joints[i] = toward(joints[i + 1], joints[i]);
        joints[0] = root;
        for (let i = 1; i <= n; i++) joints[i] = toward(joints[i - 1], joints[i]);
      }
    }
    const angles = joints.slice(1).map(([x, y], i) => Math.atan2(y - joints[i][1], x - joints[i][0]));
    // The joints were moved by hand, so their swing slows down rather than fighting the rope.
    return { joints, angles, speeds: chain.speeds.map((s) => s * 0.5), still: chain.still };
  }

  // The triangles to draw, each as three source points in the picture and three target points
  // in the same pixels: the piece behind the pivot stays as drawn, and each segment is a strip
  // whose ends turn with the joints on either side.
  function pieces(shape, chain) {
    const [ux, uy] = shape.along, [vx, vy] = shape.acrossDir;
    const [lo, hi] = shape.across;
    const seg = shape.length / shape.segments;
    const at = (s, t) => [shape.pivotX + ux * s + vx * t, shape.pivotY + uy * s + vy * t];
    const out = [];
    for (let i = 0; i < shape.segments; i++) {
      // Each end of a strip is square to the average of the segments that meet there.
      const normal = (j) => {
        const a = j === 0 ? chain.angles[0] : j === shape.segments ? chain.angles[j - 1]
          : Math.atan2(Math.sin(chain.angles[j - 1]) + Math.sin(chain.angles[j]), Math.cos(chain.angles[j - 1]) + Math.cos(chain.angles[j]));
        return [-Math.sin(a), Math.cos(a)];
      };
      const [ax, ay] = chain.joints[i], [bx, by] = chain.joints[i + 1];
      const [nax, nay] = normal(i), [nbx, nby] = normal(i + 1);
      const src = [at(i * seg, lo), at((i + 1) * seg, lo), at((i + 1) * seg, hi), at(i * seg, hi)];
      const dst = [[ax + nax * lo, ay + nay * lo], [bx + nbx * lo, by + nby * lo], [bx + nbx * hi, by + nby * hi], [ax + nax * hi, ay + nay * hi]];
      out.push({ src: [src[0], src[1], src[2]], dst: [dst[0], dst[1], dst[2]] });
      out.push({ src: [src[0], src[2], src[3]], dst: [dst[0], dst[2], dst[3]] });
    }
    return out;
  }

  // The affine map that takes the three source points onto the three target points, as the
  // six numbers of a canvas transform.
  function affine([s0, s1, s2], [d0, d1, d2]) {
    const sx1 = s1[0] - s0[0], sy1 = s1[1] - s0[1], sx2 = s2[0] - s0[0], sy2 = s2[1] - s0[1];
    const det = sx1 * sy2 - sx2 * sy1;
    if (Math.abs(det) < 1e-9) return null;
    const dx1 = d1[0] - d0[0], dy1 = d1[1] - d0[1], dx2 = d2[0] - d0[0], dy2 = d2[1] - d0[1];
    const a = (dx1 * sy2 - dx2 * sy1) / det, b = (dy1 * sy2 - dy2 * sy1) / det;
    const c = (dx2 * sx1 - dx1 * sx2) / det, d = (dy2 * sx1 - dy1 * sx2) / det;
    return [a, b, c, d, d0[0] - a * s0[0] - c * s0[1], d0[1] - b * s0[0] - d * s0[1]];
  }

  // Puts a canvas beside the part's picture that draws it bent; the picture itself is hidden.
  function attach(img, part, changed) {
    if (!part.bend || (part.sheet && part.sheet.columns * part.sheet.rows > 1) || typeof document === "undefined") return;
    const canvas = document.createElement("canvas");
    canvas.className = "bend";
    canvas.style.cssText = "position:absolute;left:0;top:0";
    canvas.ftPart = part;
    img.after(canvas);
    img.style.visibility = "hidden";
    img.ftBend = { canvas, part, shape: null, chain: null, zoom: 0, last: null, from: null };
    img.addEventListener("load", () => {
      img.ftBend.shape = null;
      changed();
    });
  }

  // Shows the canvas as the picture is shown.
  function mirror(img, put) {
    const { canvas } = img.ftBend;
    for (const prop of ["display", "opacity", "transition", "filter", "mixBlendMode"]) put(canvas, prop, img.style[prop]);
  }

  // One frame for a bent part: `transform` is the picture's own CSS transform, `x`, `y`,
  // `angle` (degrees) and `scale` where its pivot is on the avatar's canvas, and `zoom` how big
  // a canvas pixel is on screen. `pins` maps part ids to where their pivots are on the canvas,
  // for a part whose far end is tied to another (`end_at`). Returns when it next needs a frame.
  function follow(img, transform, x, y, angle, scale, zoom, now, put, pins) {
    const bent = img.ftBend;
    const { canvas, part } = bent;
    mirror(img, put);
    if (!img.naturalWidth) return Infinity;
    const b = settings(part.bend);
    if (!bent.shape) {
      const segments = Math.min(16, Math.max(2, Math.round(b.segments)));
      bent.shape = layout(img.naturalWidth, img.naturalHeight, part.pivot_x || 0, part.pivot_y || 0, segments);
      bent.chain = rest(bent.shape, b);
      bent.zoom = 0;
      bent.last = null;
    }
    const shape = bent.shape;
    const rad = (angle * Math.PI) / 180;
    const here = { x, y, rad, scale: scale || 1 };
    // From where the joints were (in the avatar's canvas) into the part's pixels now.
    const toPart = (from) => (px, py) => {
      const wx = from.x + from.scale * ((px - shape.pivotX) * Math.cos(from.rad) - (py - shape.pivotY) * Math.sin(from.rad));
      const wy = from.y + from.scale * ((px - shape.pivotX) * Math.sin(from.rad) + (py - shape.pivotY) * Math.cos(from.rad));
      const dx = (wx - here.x) / here.scale, dy = (wy - here.y) / here.scale;
      return [shape.pivotX + dx * Math.cos(-here.rad) - dy * Math.sin(-here.rad), shape.pivotY + dx * Math.sin(-here.rad) + dy * Math.cos(-here.rad)];
    };
    const gap = bent.last === null ? 0 : Math.min(MAX_GAP_MS, now - bent.last);
    const steps = Math.ceil(gap / STEP_MS);
    for (let i = 0; i < steps; i++) {
      // In between, the part is taken to move evenly from where it was to where it is.
      const moved = i === 0 && bent.from ? toPart(bent.from) : null;
      bent.chain = step(bent.chain, shape, b, moved, Math.PI / 2 - rad, (now - gap + (i + 1) * (gap / steps)) / 1000, gap / steps);
    }
    // A far end tied to another part goes where that part's pivot is now.
    const tied = b.end_at && pins ? pins.get(b.end_at) : null;
    let pulled = false;
    if (tied) {
      const dx = (tied[0] - here.x) / here.scale, dy = (tied[1] - here.y) / here.scale;
      const target = [shape.pivotX + dx * Math.cos(-here.rad) - dy * Math.sin(-here.rad), shape.pivotY + dx * Math.sin(-here.rad) + dy * Math.cos(-here.rad)];
      bent.chain = pin(bent.chain, shape, target);
      pulled = !bent.tiedTo || Math.hypot(tied[0] - bent.tiedTo[0], tied[1] - bent.tiedTo[1]) > 0.1;
      bent.tiedTo = [tied[0], tied[1]];
    }
    bent.last = now;
    bent.from = here;
    draw(img, bent, zoom * (scale || 1));
    put(canvas, "transformOrigin", `${shape.pivotX - shape.box.x}px ${shape.pivotY - shape.box.y}px`);
    put(canvas, "transform", `translate(${shape.box.x}px, ${shape.box.y}px) ${transform}`);
    // A swinging tail looks as smooth at about 30 frames a second and costs half as much, like a
    // sway; while the avatar itself jumps or shakes, the overlay draws every frame anyway.
    return bent.chain.still && !pulled ? Infinity : now + FRAME_MS;
  }

  function draw(img, bent, zoom) {
    const { canvas, shape, chain } = bent;
    // The lit picture, when the avatar has a light (shade.js).
    const picture = typeof ftShade !== "undefined" ? ftShade.source(img) : img;
    const dpr = (typeof devicePixelRatio === "number" && devicePixelRatio) || 1;
    const want = Math.min(MAX_SIDE / Math.max(shape.box.w, shape.box.h), Math.max(0.05, zoom * dpr));
    if (Math.abs(want - bent.zoom) > bent.zoom * 0.25) {
      bent.zoom = want;
      canvas.width = Math.max(1, Math.round(shape.box.w * want));
      canvas.height = Math.max(1, Math.round(shape.box.h * want));
      canvas.style.width = `${shape.box.w}px`;
      canvas.style.height = `${shape.box.h}px`;
    }
    const ctx = canvas.getContext("2d");
    const z = canvas.width / shape.box.w;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    const base = (m) => ctx.setTransform(z * m[0], z * m[1], z * m[2], z * m[3], z * (m[4] - shape.box.x), z * (m[5] - shape.box.y));
    // The piece behind the pivot, as drawn.
    ctx.save();
    base([1, 0, 0, 1, 0, 0]);
    const [ux, uy] = shape.along;
    ctx.beginPath();
    behind(ctx, shape, ux, uy);
    ctx.clip();
    ctx.drawImage(picture, 0, 0);
    ctx.restore();
    for (const { src, dst } of pieces(shape, chain)) {
      const m = affine(src, dst);
      if (!m) continue;
      ctx.save();
      base([1, 0, 0, 1, 0, 0]);
      // A little wider than the triangle, so neighbours overlap and no seam shows.
      const [cx, cy] = [(dst[0][0] + dst[1][0] + dst[2][0]) / 3, (dst[0][1] + dst[1][1] + dst[2][1]) / 3];
      ctx.beginPath();
      dst.forEach(([px, py], i) => {
        const len = Math.hypot(px - cx, py - cy) || 1;
        const grow = 1 + 0.8 / (len * z);
        ctx[i ? "lineTo" : "moveTo"](cx + (px - cx) * grow, cy + (py - cy) * grow);
      });
      ctx.closePath();
      ctx.clip();
      base(m);
      ctx.drawImage(picture, 0, 0);
      ctx.restore();
    }
  }

  // The part of the picture on the near side of the pivot: it does not bend.
  function behind(ctx, shape, ux, uy) {
    const { width: w, height: h, pivotX: px, pivotY: py } = shape;
    if (ux > 0) ctx.rect(0, 0, px, h);
    else if (ux < 0) ctx.rect(px, 0, w - px, h);
    else if (uy > 0) ctx.rect(0, 0, w, py);
    else ctx.rect(0, py, w, h - py);
  }

  return { attach, follow, mirror, layout, rest, step, pin, pieces, affine, DEFAULTS };
})();

if (typeof module !== "undefined") module.exports = ftBend;
