// How a part moves on its own in the overlay: breathing, hopping with its squash, and mirroring
// about its own centre. Loaded before overlay.js; pure functions, also run in node checks.
"use strict";

const ftMotion = (() => {
  // The size factor of a breathing part at this moment: 1 plus or minus its amount.
  function breath(b, seconds) {
    if (!b || !b.amount) return 1;
    return 1 + b.amount * Math.sin((2 * Math.PI * seconds * 1000) / (b.period_ms || 3000));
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

  return { breath, hopAt, squash, mirror };
})();

if (typeof module !== "undefined") module.exports = ftMotion;
