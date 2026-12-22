// Builds avatars with the editor's own code (assets/editor-core.js) and writes them out, so
// check.sh can read them with the independent Python checker and the Rust reader.
// Usage: node tools/editor/editor_check.js <output folder>
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const assets = path.join(__dirname, "../../crates/fluxtuber-server/assets");
global.ftZipStored = require(path.join(assets, "zip.js")).ftZipStored;
const core = require(path.join(assets, "editor-core.js"));

const { png } = require("./test_png.js");

const pic = (fileName, bytes) => ({ fileName, bytes });
const out = process.argv[2];
fs.mkdirSync(out, { recursive: true });

// Picture headers.
assert.deepStrictEqual(core.ftPictureSize(png(720, 720, [0, 0, 0, 0])), { width: 720, height: 720 });
const gif = new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x10, 0x01, 0x20, 0x00]);
assert.deepStrictEqual(core.ftPictureSize(gif), { width: 272, height: 32 });
// VP8L: 14-bit width-1 and height-1 after the 0x2f signature byte.
const webp = new Uint8Array(30);
webp.set([0x52, 0x49, 0x46, 0x46, 0, 0, 0, 0, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x4c]);
webp[20] = 0x2f;
new DataView(webp.buffer).setUint32(21, (1439) | (1079 << 14), true);
assert.deepStrictEqual(core.ftPictureSize(webp), { width: 1440, height: 1080 });
assert.strictEqual(core.ftSniffPicture(new Uint8Array([1, 2, 3])), null);

// Two to four pictures.
const frames = {
  name: "  Сирник  ", author: "Оля", canvas: 1080, kind: "frames",
  frames: {
    idle: pic("idle.png", png(1080, 1080, [200, 160, 60, 255])),
    talk: pic("talk.png", png(1080, 1080, [220, 120, 60, 255])),
    blink: pic("blink.png", png(1080, 1080, [180, 160, 60, 255])),
    talk_blink: null,
    muted: pic("muted.png", png(1080, 1080, [120, 120, 120, 255])),
    deafened: null,
    scream: pic("scream.png", png(1080, 1080, [250, 60, 60, 255])),
  },
  effects: { bounce: true, dim: false, pixelArt: true, blinkInterval: 2500 },
};
const builtFrames = core.ftBuildAvatar(frames);
assert.strictEqual(builtFrames.manifest.name, "Сирник");
assert.deepStrictEqual(builtFrames.manifest.avatar,
  { kind: "frames", idle: "images/idle.png", talk: "images/talk.png", blink: "images/blink.png",
    muted: "images/muted.png", scream: "images/scream.png" });
assert.deepStrictEqual(builtFrames.manifest.effects.scream, { level: 0.75, shake_px: 4 },
  "a scream picture turns screaming on");
assert.strictEqual(builtFrames.manifest.effects.dim_when_silent, null);
assert.strictEqual(builtFrames.manifest.effects.pixel_art, true, "pixel art is written when ticked");
assert.deepStrictEqual(builtFrames.manifest.effects.blink, { interval_ms: 2500, duration_ms: 150 });
assert.deepStrictEqual(builtFrames.warnings, []);
const framesFile = core.ftAvatarFile(builtFrames);
assert.deepStrictEqual(core.ftAvatarFile(core.ftBuildAvatar(frames)), framesFile, "same bytes every time");
fs.writeFileSync(path.join(out, "frames.fluxtuber"), framesFile);

// Layers on a 2K canvas, one of them the wrong size.
const layer = (name, role, colour, wobble = false, size = 1440) =>
  ({ name, role, wobble, picture: pic(`${name}.png`, png(size, size, colour)) });
const rig = {
  name: "Лис", canvas: 1440, kind: "rig",
  layers: [
    layer("body", "always", [240, 120, 30, 255]),
    layer("tail", "always", [250, 140, 40, 255], true),
    layer("eyes", "eyes_open", [0, 0, 0, 255]),
    layer("eyes shut", "eyes_closed", [30, 30, 30, 255], false, 1080),
    layer("mouth", "mouth_closed", [90, 20, 20, 255]),
    layer("mouth open", "mouth_open", [140, 20, 20, 255]),
    layer("mic off", "mic_off", [200, 0, 0, 255]),
    { ...layer("headphones", "sound_off", [0, 0, 200, 255]), stays: true },
    layer("scream", "scream", [200, 20, 20, 255]),
  ],
  effects: { bounce: false, dim: true, blinkInterval: 999 },
};
const builtRig = core.ftBuildAvatar(rig);
const parts = builtRig.manifest.avatar.parts;
assert.strictEqual(parts.length, 9);
assert.deepStrictEqual(parts.map((p) => p.z), [0, 1, 2, 3, 4, 5, 6, 7, 8]);
assert.deepStrictEqual([parts[8].mouth, parts[8].scream, parts[5].scream], ["open", "open", undefined]);
assert.deepStrictEqual(builtRig.manifest.effects.scream, { level: 0.75, shake_px: 5.33 });
assert.deepStrictEqual([parts[6].mic, parts[6].sound, parts[7].mic, parts[7].sound],
  ["closed", undefined, undefined, "closed"]);
assert.strictEqual(parts[0].mic, undefined, "any is left out of the file");
assert.deepStrictEqual([parts[7].ignore_bounce, parts[0].ignore_bounce], [true, undefined],
  "a layer that stays put ignores the jump; others leave it out");
assert.deepStrictEqual(parts[1].wobble, { x_amp: 5.33, x_freq: 0.6, y_amp: 2.67, y_freq: 0.9 });
assert.strictEqual(parts[3].eyes, "closed");
assert.strictEqual(parts[5].mouth, "open");
assert.strictEqual(builtRig.manifest.effects.bounce_on_talk, null);
assert.strictEqual(builtRig.manifest.effects.pixel_art, undefined, "not written when off");
assert.deepStrictEqual(builtRig.manifest.effects.blink, { interval_ms: 4000, duration_ms: 150 });
assert.deepStrictEqual(builtRig.warnings.map((w) => w.code), ["ed_warn_size"]);
fs.writeFileSync(path.join(out, "rig.fluxtuber"), core.ftAvatarFile(builtRig));

// Mistakes a beginner makes.
const code = (state) => {
  try {
    core.ftBuildAvatar(state);
  } catch (e) {
    return e.code;
  }
  return "no error";
};
assert.strictEqual(code({ ...frames, name: " " }), "ed_err_name");
assert.strictEqual(code({ ...frames, canvas: 1000 }), "ed_err_canvas");
assert.strictEqual(code({ ...frames, frames: { ...frames.frames, talk: null } }), "ed_err_frame_talk");
assert.strictEqual(code({ ...frames, frames: { ...frames.frames, idle: pic("a.txt", new Uint8Array(20)) } }),
  "ed_err_not_picture");
assert.strictEqual(code({ ...rig, layers: [] }), "ed_err_no_layers");
const noMouth = core.ftBuildAvatar({ ...rig, layers: rig.layers.slice(0, 2) });
assert.deepStrictEqual(noMouth.warnings.map((w) => w.code), ["ed_warn_no_mouth"]);
assert.strictEqual(noMouth.manifest.effects.blink, null);
assert.strictEqual(noMouth.manifest.effects.scream, undefined, "no scream mouth, no screaming");

console.log("editor: all checks passed");
