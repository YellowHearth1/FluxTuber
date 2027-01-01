// What a face tracker says about each person (face.rs on the server): eyes shut, mouth open,
// and how far the head leans and tilts. A face that has not been seen for a second no longer
// counts, so the avatar goes back to blinking by itself and stands straight. Parts with a
// `look` follow the head, the eyes or the mouse pointer, as the streamer chose; the pointer is
// only sent when it moves, so its last place stays.
"use strict";

const ftFace = (() => {
  const FRESH_MS = 1000;
  // A full lean moves the avatar by this share of its size.
  const LEAN = 0.04;
  const faces = new Map();
  const pointers = new Map();

  function heard(ev, now) {
    faces.set(ev.fluxer_user_id, {
      eyesShut: typeof ev.eyes_shut === "boolean" ? ev.eyes_shut : null,
      mouthOpen: typeof ev.mouth_open === "boolean" ? ev.mouth_open : null,
      x: Number(ev.x) || 0,
      y: Number(ev.y) || 0,
      tilt: Number(ev.tilt) || 0,
      // Where the eyes look, when parts follow the eyes and not the head.
      look: Number.isFinite(ev.look_x) && Number.isFinite(ev.look_y) ? { x: ev.look_x, y: ev.look_y } : null,
      at: now,
    });
  }

  function pointed(ev) {
    pointers.set(ev.fluxer_user_id, { x: Number(ev.x) || 0, y: Number(ev.y) || 0 });
  }

  // Where parts with a `look` turn: -1 to 1 each way, or null when nothing says.
  function lookOf(id, now) {
    const face = of(id, now);
    if (face) return face.look || { x: face.x, y: face.y };
    return pointers.get(id) || null;
  }

  // One part's move and turn for where the avatar looks.
  // A `round` look keeps the point inside a circle; `tilt_deg` turns the part as the point goes
  // down (and the other way as it goes up), on top of `turn_deg` for the sides; `grow_x` and
  // `grow_y` make it bigger to the right and at the bottom, smaller the other way, or with
  // `grow_even` bigger by how far the point is from the middle, whichever way.
  function partLook(look, at) {
    if (!look || !at) return null;
    let { x, y } = at;
    if (look.round) {
      const far = Math.hypot(x, y);
      if (far > 1) { x /= far; y /= far; }
    }
    return {
      dx: x * (look.x_px || 0),
      dy: y * (look.y_px || 0),
      turn: x * (look.turn_deg || 0) + y * (look.tilt_deg || 0),
      grow: look.grow_even === true
        ? Math.max(-0.9, Math.abs(x) * (look.grow_x || 0) + Math.abs(y) * (look.grow_y || 0))
        : Math.max(-0.9, x * (look.grow_x || 0) + y * (look.grow_y || 0)),
    };
  }

  // Where a part with `look.follow_ms` looks this frame: it gets to `at` a moment later,
  // closing about two thirds of the way every `follow_ms`, as a trailing part does. `looks`
  // keeps each part's last point; a part reached through several chains is eased once a frame.
  function eased(looks, part, at, now) {
    const target = at || { x: 0, y: 0 };
    let t = looks.get(part.id);
    if (!t) {
      t = { x: target.x, y: target.y, time: now, moving: false };
      looks.set(part.id, t);
    } else if (t.time !== now) {
      const keep = Math.exp(-Math.max(now - t.time, 0) / Math.max(part.look.follow_ms, 1));
      t.x = target.x + (t.x - target.x) * keep;
      t.y = target.y + (t.y - target.y) * keep;
      t.time = now;
      t.moving = Math.abs(t.x - target.x) + Math.abs(t.y - target.y) > 0.001;
      if (!t.moving) { t.x = target.x; t.y = target.y; }
    }
    return t;
  }

  function of(id, now) {
    const face = faces.get(id);
    return face && now - face.at < FRESH_MS ? face : null;
  }

  // The lean and tilt, in the avatar's own pixels, turning round the middle of its bottom
  // edge as a body does.
  function transform(face, canvas) {
    if (!face || (face.x === 0 && face.y === 0 && face.tilt === 0)) return "";
    const w = canvas.width, h = canvas.height;
    const dx = face.x * LEAN * w, dy = face.y * LEAN * h;
    return ` translate(${dx}px, ${dy}px) translate(${w / 2}px, ${h}px) rotate(${face.tilt}deg) translate(${-w / 2}px, ${-h}px)`;
  }

  return { heard, pointed, of, lookOf, partLook, eased, transform, FRESH_MS };
})();
