// What a face tracker says about each person (face.rs on the server): eyes shut, mouth open,
// and how far the head leans and tilts. A face that has not been seen for a second no longer
// counts, so the avatar goes back to blinking by itself and stands straight.
"use strict";

const ftFace = (() => {
  const FRESH_MS = 1000;
  // A full lean moves the avatar by this share of its size.
  const LEAN = 0.04;
  const faces = new Map();

  function heard(ev, now) {
    faces.set(ev.fluxer_user_id, {
      eyesShut: typeof ev.eyes_shut === "boolean" ? ev.eyes_shut : null,
      mouthOpen: typeof ev.mouth_open === "boolean" ? ev.mouth_open : null,
      x: Number(ev.x) || 0,
      y: Number(ev.y) || 0,
      tilt: Number(ev.tilt) || 0,
      at: now,
    });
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

  return { heard, of, transform, FRESH_MS };
})();
