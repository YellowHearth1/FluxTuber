// Avatar editor without the page: reads picture sizes and turns the editor's choices into a
// .fluxtuber file (docs/FORMAT.md). Kept free of the DOM so tools/editor/editor_check.js can run
// it in node and hand the result to the independent Python checker and the Rust reader.
"use strict";

// Square canvases, named the way drawing programs and screens name them.
const FT_CANVAS_PRESETS = [
  { id: "720p", size: 720 },
  { id: "1080p", size: 1080 },
  { id: "2k", size: 1440 },
  { id: "4k", size: 2160 },
  { id: "8k", size: 4320 },
];

// Effect sizes in the format are canvas pixels; these are tuned for a 1080 canvas and scaled.
const FT_REFERENCE_CANVAS = 1080;
const FT_BOUNCE_HEIGHT = 12;
const FT_BOUNCE_MS = 250;
const FT_DIM_WHEN_SILENT = 0.6;
const FT_BLINK_MS = 150;
const FT_BLINK_INTERVALS = [2500, 4000, 6000];
// A soft sway for hair, ears or a tail: a few pixels, slower than speech.
const FT_WOBBLE = { x_amp: 4, x_freq: 0.6, y_amp: 2, y_freq: 0.9 };
const FT_MAX_LAYERS = 64;
const FT_MAX_NAME = 100;

// What a layer does. "always" layers are always drawn.
const FT_LAYER_ROLES = [
  "always", "mouth_open", "mouth_closed", "scream", "eyes_open", "eyes_closed", "mic_off", "sound_off",
];
// "muted" and "deafened" are optional pictures shown instead of all others while the owner's
// microphone or sound is off in voice; "scream" is shown instead of talking when the voice is
// very loud (docs/FORMAT.md).
const FT_FRAME_KEYS = ["idle", "talk", "blink", "talk_blink", "muted", "deafened", "scream"];
// The usual screaming, as the studio's editor makes it: from three quarters of the way to full
// loudness, with a small shake sized for the canvas.
const FT_SCREAM_LEVEL = 0.75;
const FT_SCREAM_SHAKE = 4;

function ftSniffPicture(bytes) {
  const starts = (sig) => sig.every((b, i) => bytes[i] === b);
  if (starts([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) return "png";
  if (starts([0x47, 0x49, 0x46, 0x38])) return "gif";
  if (starts([0x52, 0x49, 0x46, 0x46]) && bytes[8] === 0x57 && bytes[9] === 0x45
      && bytes[10] === 0x42 && bytes[11] === 0x50) return "webp";
  return null;
}

// Width and height from the file header, or null when the header is too short or unknown.
function ftPictureSize(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const kind = ftSniffPicture(bytes);
  try {
    if (kind === "png") return { width: view.getUint32(16), height: view.getUint32(20) };
    if (kind === "gif") return { width: view.getUint16(6, true), height: view.getUint16(8, true) };
    if (kind === "webp") {
      const chunk = String.fromCharCode(bytes[12], bytes[13], bytes[14], bytes[15]);
      if (chunk === "VP8X") {
        const u24 = (o) => bytes[o] | (bytes[o + 1] << 8) | (bytes[o + 2] << 16);
        return { width: u24(24) + 1, height: u24(27) + 1 };
      }
      if (chunk === "VP8L") {
        const bits = view.getUint32(21, true);
        return { width: (bits & 0x3fff) + 1, height: ((bits >>> 14) & 0x3fff) + 1 };
      }
      if (chunk === "VP8 ") {
        return { width: view.getUint16(26, true) & 0x3fff, height: view.getUint16(28, true) & 0x3fff };
      }
    }
  } catch (_) {
    return null;
  }
  return null;
}

// A problem the person has to fix; `code` is an i18n key.
class FtEditorError extends Error {
  constructor(code, detail) {
    super(code);
    this.code = code;
    this.detail = detail || "";
  }
}

// Checks one picture and returns its file name inside the archive.
function ftPictureEntry(picture, stem, canvas, warnings) {
  const kind = ftSniffPicture(picture.bytes);
  if (!kind) throw new FtEditorError("ed_err_not_picture", picture.fileName);
  const size = ftPictureSize(picture.bytes);
  if (size && (size.width !== canvas || size.height !== canvas)) {
    warnings.push({ code: "ed_warn_size", detail: `${picture.fileName}: ${size.width}×${size.height}` });
  }
  return { name: `images/${stem}.${kind}`, bytes: picture.bytes };
}

function ftScaled(value, canvas) {
  return Math.round(value * canvas / FT_REFERENCE_CANVAS * 100) / 100;
}

// state: {
//   name, author, canvas,
//   kind: "frames" | "rig",
//   frames: { idle, talk, blink, talk_blink, muted, deafened }, each null or { fileName, bytes: Uint8Array },
//   layers: [{ name, picture: { fileName, bytes }, role, wobble, stays }], bottom first,
//   effects: { bounce, dim, blinkInterval }
// }
// Returns { manifest, files, warnings }; throws FtEditorError when something is missing.
function ftBuildAvatar(state) {
  const name = (state.name || "").trim();
  if (!name || [...name].length > FT_MAX_NAME) throw new FtEditorError("ed_err_name");
  const canvas = state.canvas;
  if (!FT_CANVAS_PRESETS.some((p) => p.size === canvas)) throw new FtEditorError("ed_err_canvas");
  const warnings = [];
  const files = [];
  let avatar;
  let canBlink = false;
  let canScream = false;
  if (state.kind === "frames") {
    avatar = { kind: "frames" };
    for (const key of FT_FRAME_KEYS) {
      const picture = state.frames[key];
      if (!picture) {
        if (key === "idle" || key === "talk") throw new FtEditorError("ed_err_frame_" + key);
        continue;
      }
      const entry = ftPictureEntry(picture, key.replace("_", "-"), canvas, warnings);
      files.push(entry);
      avatar[key] = entry.name;
    }
    canBlink = Boolean(state.frames.blink);
    canScream = Boolean(state.frames.scream);
    if (state.frames.talk_blink && !state.frames.blink) warnings.push({ code: "ed_warn_talk_blink" });
  } else if (state.kind === "rig") {
    const layers = state.layers.filter((l) => l.picture);
    if (layers.length === 0) throw new FtEditorError("ed_err_no_layers");
    if (layers.length > FT_MAX_LAYERS) throw new FtEditorError("ed_err_too_many_layers");
    const parts = layers.map((layer, index) => {
      if (!FT_LAYER_ROLES.includes(layer.role)) throw new FtEditorError("ed_err_role");
      const stem = `layer-${String(index + 1).padStart(2, "0")}`;
      const entry = ftPictureEntry(layer.picture, stem, canvas, warnings);
      files.push(entry);
      // Every layer covers the whole canvas, so it sits at the canvas corner with no pivot.
      const part = { id: `p${index + 1}`, name: (layer.name || "").trim().slice(0, 64), image: entry.name, z: index };
      if (layer.role === "mouth_open") part.mouth = "open";
      if (layer.role === "mouth_closed") part.mouth = "closed";
      if (layer.role === "eyes_open") part.eyes = "open";
      if (layer.role === "eyes_closed") part.eyes = "closed";
      if (layer.role === "mic_off") part.mic = "closed";
      if (layer.role === "sound_off") part.sound = "closed";
      if (layer.role === "scream") { part.mouth = "open"; part.scream = "open"; }
      if (layer.stays === true) part.ignore_bounce = true;
      if (layer.wobble) {
        part.wobble = {};
        for (const [k, v] of Object.entries(FT_WOBBLE)) {
          part.wobble[k] = k.endsWith("_amp") ? ftScaled(v, canvas) : v;
        }
      }
      return part;
    });
    const roles = new Set(layers.map((l) => l.role));
    if (!roles.has("mouth_open")) warnings.push({ code: "ed_warn_no_mouth" });
    canBlink = roles.has("eyes_closed");
    canScream = roles.has("scream");
    avatar = { kind: "rig", parts };
  } else {
    throw new FtEditorError("ed_err_kind");
  }
  const effects = state.effects || {};
  const interval = FT_BLINK_INTERVALS.includes(effects.blinkInterval) ? effects.blinkInterval : 4000;
  const manifest = {
    format: "fluxtuber-avatar",
    format_version: 1,
    name,
    canvas: { width: canvas, height: canvas },
    avatar,
    effects: {
      bounce_on_talk: effects.bounce === false ? null
        : { height_px: ftScaled(FT_BOUNCE_HEIGHT, canvas), duration_ms: FT_BOUNCE_MS },
      brighten_on_talk: null,
      dim_when_silent: effects.dim === false ? null : FT_DIM_WHEN_SILENT,
      blink: canBlink ? { interval_ms: interval, duration_ms: FT_BLINK_MS } : null,
    },
  };
  if (effects.pixelArt === true) manifest.effects.pixel_art = true;
  if (canScream) manifest.effects.scream = { level: FT_SCREAM_LEVEL, shake_px: ftScaled(FT_SCREAM_SHAKE, canvas) };
  const author = (state.author || "").trim();
  if (author) manifest.author = author.slice(0, FT_MAX_NAME);
  files.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  return { manifest, files, warnings };
}

// The whole .fluxtuber file: manifest first, pictures in name order (docs/FORMAT.md).
function ftAvatarFile(built) {
  const manifest = new TextEncoder().encode(JSON.stringify(built.manifest, null, 2));
  return ftZipStored([{ name: "fluxtuber.json", bytes: manifest }, ...built.files]);
}

if (typeof module !== "undefined") {
  module.exports = {
    FT_CANVAS_PRESETS, FT_LAYER_ROLES, FT_FRAME_KEYS, FT_BLINK_INTERVALS,
    ftSniffPicture, ftPictureSize, ftBuildAvatar, ftAvatarFile, FtEditorError,
  };
}
