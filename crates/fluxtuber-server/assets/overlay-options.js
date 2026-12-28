// The OBS overlay's address options (all optional), read once for overlay.js:
//   ?size=240     height of each avatar in pixels
//   ?gap=24       space between avatars in pixels
//   ?only=1,2,3   show only these Fluxer IDs (handy for one OBS scene per friend)
//   ?names=0      hide the viewer's name during redeem effects
//   ?all=1        show everyone on the list, also people who are not in the voice channel
//   ?marks=1      put a small mark on people who muted their microphone or turned sound off
//   ?pictures=0   do not show the Fluxer profile picture of people in voice who are not on the list
//   ?room=local   only this room's own people; ?room=linked only people from linked rooms
//   ?layout=duo   people stand where the layout "duo" puts them (the studio's OBS page);
//                 anyone it does not place stands in the row
"use strict";

const params = new URLSearchParams(location.search);
const SIZE = clampNumber(params.get("size"), 240, 32, 2160);
const GAP = clampNumber(params.get("gap"), 24, 0, 1000);
const idList = (name) => new Set((params.get(name) || "").split(",").map((s) => s.trim()).filter(Boolean));
const ONLY = params.get("only") ? idList("only") : null;
// ?hide=ID1,ID2: never these people, for example yourself on a scene for guests.
const HIDE = idList("hide");
const SHOW_NAMES = params.get("names") !== "0";
const SHOW_ALL = params.get("all") === "1";
const MARKS = params.get("marks") === "1";
const PICTURES = params.get("pictures") !== "0";
const LAYOUT = /^[a-z0-9][a-z0-9-]{0,31}$/.test(params.get("layout") || "") ? params.get("layout") : null;
const ROOM = ["local", "linked"].includes(params.get("room")) ? params.get("room") : "all";
// Language of effect texts: ?lang=uk or ?lang=en, else the browser's own.
const LANG = (params.get("lang") || navigator.language || "en").toLowerCase().startsWith("uk") ? "uk" : "en";
// Effect sounds: ?sound=0 mutes them, ?volume=0.5 makes them quieter (SPEC §3.3).
const SOUND = params.get("sound") !== "0";
// ?labels=1: each person's name under their avatar.
const LABELS = params.get("labels") === "1";
// Where the row of avatars stands: left, right or (by default) in the middle.
const ALIGN = { left: "flex-start", right: "flex-end" }[params.get("align")] || "center";
const VOLUME = clampNumber(params.get("volume"), 1, 0, 1);
// ?fade=120: pictures that swap (talking, blinking, expressions, costumes) cross-fade over
// this many milliseconds instead of switching at once.
const FADE = clampNumber(params.get("fade"), 0, 0, 1000);
// ?gif=restart: an animated GIF, WebP or APNG starts from its first frame each time it
// appears, for example a talking picture when someone starts to talk; ?gif=once also stops it
// on its last frame (animation.js).
const GIF_MODE = ["restart", "once"].includes(params.get("gif")) ? params.get("gif") : null;

function clampNumber(text, fallback, min, max) {
  const n = Number(text);
  return Number.isFinite(n) && text !== null ? Math.min(max, Math.max(min, n)) : fallback;
}
