// How high an avatar jumps while talking (docs/FORMAT.md, `bounce_on_talk`).
//
// `start` jumps once when speech starts. `rhythm` jumps again and again while talking and
// finishes the jump it is in when speech stops. `loudness` rises and falls with the voice; it
// needs a source that reports loudness (the microphone page), and with any other source it
// jumps once like `start`.
"use strict";

(() => {
  // How fast the avatar follows the voice: about this many milliseconds to get most of the way.
  const FOLLOW_MS = 60;

  function once(view, b, now) {
    const t = (now - view.talkStartedAt) / b.duration_ms;
    return t >= 0 && t < 1 ? { jump: Math.sin(Math.PI * t) * b.height_px, moving: true } : { jump: 0, moving: false };
  }

  function rhythm(view, b, talking, now) {
    if (talking) {
      const beats = Math.floor((now - view.talkStartedAt) / b.duration_ms);
      view.beatAt = view.talkStartedAt + Math.max(0, beats) * b.duration_ms;
    }
    if (view.beatAt === undefined) return { jump: 0, moving: false };
    const t = (now - view.beatAt) / b.duration_ms;
    if (t < 0 || t >= 1) return { jump: 0, moving: talking };
    return { jump: Math.sin(Math.PI * t) * b.height_px, moving: true };
  }

  function loudness(view, b, talking, level, now) {
    const target = talking ? level : 0;
    const dt = Math.min(200, Math.max(0, now - (view.liftAt ?? now)));
    view.liftAt = now;
    const lift = view.lift ?? 0;
    const next = lift + (target - lift) * (1 - Math.exp(-dt / FOLLOW_MS));
    view.lift = Math.abs(next - target) < 0.002 ? target : next;
    return { jump: view.lift * b.height_px, moving: view.lift !== target };
  }

  // `level` is this person's loudness from 0 to 1, or undefined when their source does not
  // report it. Returns the jump in canvas pixels and whether the next frame should come soon.
  function at(view, b, talking, level, now) {
    if (!b || !(b.duration_ms > 0)) return { jump: 0, moving: false };
    if (b.kind === "rhythm") return rhythm(view, b, talking, now);
    if (b.kind === "loudness" && level !== undefined) return loudness(view, b, talking, level, now);
    return once(view, b, now);
  }

  window.ftBounce = { at };
})();
