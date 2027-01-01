// How a part moves on its own in the overlay: breathing, rocking, hopping with its squash, and mirroring
// about its own centre. Loaded before overlay.js; pure functions, also run in node checks.
"use strict";

const ftMotion = (() => {
  // The size factor of a breathing part at this moment: 1 plus or minus its amount.
  function breath(b, seconds) {
    if (!b || !b.amount) return 1;
    return 1 + b.amount * Math.sin((2 * Math.PI * seconds * 1000) / (b.period_ms || 3000));
  }

  // How far a rocking part is turned at this moment, in degrees: a sine of its `deg`.
  function rockAt(r, seconds) {
    if (!r || !r.deg) return 0;
    return r.deg * Math.sin((2 * Math.PI * seconds * 1000) / (r.period_ms || 2000));
  }

  // How far through its arc a hop is, 0 to 1 and back to 0, `ms` after speech started.
  function hopAt(hop, ms) {
    const t = ms / (hop.duration_ms || 250);
    return t >= 0 && t < 1 ? Math.sin(Math.PI * t) : 0;
  }

  // A hopping part's picture squashes at the top of its hop: a little wider, a little shorter,
  // about its pivot. Its children keep their shape.
  function squash(part, ms) {
    if (!part.hop || !part.hop.squash) return "";
    const s = part.hop.squash * hopAt(part.hop, ms);
    if (s === 0) return "";
    return ` scale(${1 + s / 2}, ${1 - s})`;
  }

  // Mirrors a picture around its own centre. The transform origin is the pivot, so the mirror line
  // is moved from the pivot to the centre, flipped and moved back.
  function mirror(part, img) {
    if (!part.flip_x && !part.flip_y) return "";
    const dx = img.naturalWidth / 2 - (part.pivot_x || 0);
    const dy = img.naturalHeight / 2 - (part.pivot_y || 0);
    const sx = part.flip_x ? -1 : 1;
    const sy = part.flip_y ? -1 : 1;
    return ` translate(${dx}px, ${dy}px) scale(${sx}, ${sy}) translate(${-dx}px, ${-dy}px)`;
  }

  // A trailing part (`drag`) moves towards where it should be, closing about two thirds of the
  // gap every `follow_ms`, whatever the frame rate. The format's drag.rs counts the same.
  function follow(at, target, dtMs, followMs) {
    const keep = Math.exp(-Math.max(dtMs, 0) / Math.max(followMs || 150, 1));
    return [target[0] + (at[0] - target[0]) * keep, target[1] + (at[1] - target[1]) * keep];
  }

  // One step of a springy trailing part (`drag.spring` above 0): pulled towards where it should
  // be and slowed down, so it swings past and back. The format's drag.rs `swing` counts the
  // same, in steps of at most 4 ms. Without a spring it is `follow`, with no speed.
  function swing(at, speed, target, dtMs, drag) {
    const spring = Math.min(Math.max((drag && drag.spring) || 0, 0), 0.95);
    const followMs = Math.max((drag && drag.follow_ms) || 150, 1);
    if (spring <= 0) return { at: follow(at, target, dtMs, followMs), speed: [0, 0] };
    const pull = 2 / followMs;
    const damping = 2 * (1 - spring) * pull;
    const dt = Math.min(Math.max(dtMs, 0), 1000);
    const steps = Math.max(Math.ceil(dt / 4), 1);
    const h = dt / steps;
    let [x, y] = at;
    let [vx, vy] = speed;
    for (let i = 0; i < steps; i++) {
      vx += (pull * pull * (target[0] - x) - damping * vx) * h;
      vy += (pull * pull * (target[1] - y) - damping * vy) * h;
      x += vx * h;
      y += vy * h;
    }
    return { at: [x, y], speed: [vx, vy] };
  }

  // How much longer a trailing picture is when it is `lagPx` behind: a share of its height.
  function stretchAt(drag, lagPx) {
    return Math.min(Math.max(((drag && drag.stretch) || 0) * Math.abs(lagPx) / 100, 0), 0.6);
  }

  // How far a trailing part turns while `lag` behind, across and down, in degrees.
  function turnAt(drag, lag) {
    const t = ((drag && drag.turn) || 0) * (lag[0] + lag[1]) / 100;
    const least = drag && typeof drag.turn_min === "number" ? drag.turn_min : -90;
    const most = drag && typeof drag.turn_max === "number" ? drag.turn_max : 90;
    return Math.min(Math.max(t, Math.max(least, -90)), Math.min(most, 90));
  }

  // A trailing part this close to where it belongs, in canvas pixels, and slower than this,
  // in pixels a millisecond, is put there.
  const SETTLED_PX = 0.2;
  const SETTLED_SPEED = 0.002;

  // How far behind a trailing part is drawn this frame, as [dx, dy] in canvas pixels, given
  // where it should be. Each part is followed once a frame, so its children use the same lag.
  function trail(trails, part, wx, wy, now) {
    let t = trails.get(part.id);
    if (!t) {
      t = { at: [wx, wy], speed: [0, 0], time: now, lag: [0, 0] };
      trails.set(part.id, t);
    } else if (t.time !== now) {
      const next = swing(t.at, t.speed, [wx, wy], now - t.time, part.drag);
      t.at = next.at;
      t.speed = next.speed;
      t.time = now;
      t.lag = [t.at[0] - wx, t.at[1] - wy];
      // Close enough and slow enough: the part settles where it belongs and the frames can stop.
      if (Math.abs(t.lag[0]) + Math.abs(t.lag[1]) < SETTLED_PX
        && Math.abs(t.speed[0]) + Math.abs(t.speed[1]) < SETTLED_SPEED) {
        t.at = [wx, wy];
        t.speed = [0, 0];
        t.lag = [0, 0];
      }
    }
    return t.lag;
  }

  // The picture of a trailing part grows longer and a little narrower about its pivot.
  function stretch(part, lag) {
    if (!part.drag || !part.drag.stretch) return "";
    const k = stretchAt(part.drag, Math.hypot(lag[0], lag[1]));
    return k === 0 ? "" : ` scale(${1 - k / 2}, ${1 + k})`;
  }

  return { breath, rockAt, hopAt, squash, mirror, follow, swing, stretchAt, turnAt, trail, stretch };
})();

if (typeof module !== "undefined") module.exports = ftMotion;
