// How the avatar moves with the voice: how high it jumps while talking (docs/FORMAT.md,
// `bounce_on_talk`) and whether it screams and shakes when the voice is very loud (`scream`).
//
// `start` jumps once when speech starts. `rhythm` jumps again and again while talking and
// finishes the jump it is in when speech stops. `loudness` rises and falls with the voice; it
// needs a source that reports loudness (the microphone page), and with any other source it
// jumps once like `start`.
"use strict";

(() => {
  // How fast the avatar follows the voice: about this many milliseconds to get most of the way.
  const FOLLOW_MS = 60;

  // How much earlier than a speech event a frame's time can be.
  const EARLY_MS = 100;

  function once(view, b, now) {
    const t = (now - view.talkStartedAt) / b.duration_ms;
    // A frame's time is when the frame began, which can be a moment before the speech event
    // that woke it: the jump is about to start, so frames must keep coming.
    if (t < 0 && t > -EARLY_MS / b.duration_ms) return { jump: 0, moving: true };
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

  // How long screaming lasts after the voice was last loud enough, so short dips between loud
  // syllables do not end it. The studio's preview uses the same (crates/fluxtuber-studio).
  const SCREAM_HOLD_MS = 300;

  // Whether the avatar screams now and how far it is shaken, in canvas pixels. Screaming needs
  // talking and a source that reports loudness. `until` is when screaming ends unless the voice
  // gets loud again, so the overlay can draw that moment.
  function scream(view, s, talking, level, now) {
    const quiet = { screaming: false, dx: 0, dy: 0, until: Infinity };
    if (!s || !talking || level === undefined) {
      view.screamUntil = 0;
      return quiet;
    }
    if (level >= s.level) view.screamUntil = now + SCREAM_HOLD_MS;
    if (!(now < (view.screamUntil || 0))) return quiet;
    // Two quick waves that never line up look like trembling rather than a swing.
    const px = s.shake_px || 0;
    return { screaming: true, dx: px * Math.sin(now / 23), dy: px * Math.sin(now / 17 + 1), until: view.screamUntil };
  }

  // The small jump when the expression or a toggle changes (`bounce_on_mood`): the talking
  // jump's height and length, or a usual small one on avatars that do not jump while talking.
  function onMood(view, fx, now) {
    if (fx.bounce_on_mood !== true || view.moodJumpAt === undefined) return { jump: 0, moving: false };
    const talk = fx.bounce_on_talk;
    const b = talk && talk.duration_ms > 0 && talk.height_px > 0
      ? talk
      : { height_px: (view.manifest.canvas.height * 12) / 1080, duration_ms: 250 };
    const t = (now - view.moodJumpAt) / b.duration_ms;
    // As with `once`: a frame begun just before the change waits for the jump.
    if (t < 0 && t > -EARLY_MS / b.duration_ms) return { jump: 0, moving: true };
    return t >= 0 && t < 1 ? { jump: Math.sin(Math.PI * t) * b.height_px, moving: true } : { jump: 0, moving: false };
  }

  // The squash when the avatar blinks (`squish_on_blink`): the height drops to 1 / (1 + s), rises
  // to 1 + s in a quarter of a second and settles back in a tenth, as a share of the height.
  const SQUISH_UP_MS = 250;
  const SQUISH_BACK_MS = 100;
  function squish(view, amount, now) {
    const t = now - (view.blinkAt ?? -Infinity);
    if (!(amount > 0) || !(t >= 0 && t < SQUISH_UP_MS + SQUISH_BACK_MS)) return { height: 1, moving: false };
    const high = 1 + amount;
    const ease = (x) => Math.sin((Math.PI / 2) * x);
    const height = t < SQUISH_UP_MS
      ? 1 / high + (high - 1 / high) * ease(t / SQUISH_UP_MS)
      : high + (1 - high) * ease((t - SQUISH_UP_MS) / SQUISH_BACK_MS);
    return { height, moving: true };
  }

  // The rest of a talking jump (`shift_px`, `turn_deg`, `grow`), in the same share as the
  // jump's height this frame: a sideways move, and a turn and growth round the middle of the
  // bottom edge, in the avatar's own pixels.
  function sway(b, jump, canvas) {
    const share = b && b.height_px > 0 ? Math.min(Math.max(jump / b.height_px, 0), 1) : 0;
    const turn = share * ((b && b.turn_deg) || 0);
    const grow = 1 + share * ((b && b.grow) || 0);
    const dx = share * ((b && b.shift_px) || 0);
    if (turn === 0 && grow === 1) return { dx, turn: "" };
    const w = canvas.width, h = canvas.height;
    return { dx, turn: ` translate(${w / 2}px, ${h}px) rotate(${turn}deg) scale(${grow}) translate(${-w / 2}px, ${-h}px)` };
  }

  window.ftBounce = { at, scream, onMood, squish, sway };
})();
