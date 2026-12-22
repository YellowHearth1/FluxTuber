// Avatar editor page: picks pictures, shows a live preview and saves a .fluxtuber file.
// The file itself is built by editor-core.js. Names typed by the person only reach the page
// through textContent and input values, never as HTML.
"use strict";

const $ = (id) => document.getElementById(id);
const UPLOAD_TYPE = "application/x-fluxtuber";
// Hints in file names that guess a layer's role, in English and Ukrainian.
const GUESS = {
  scream: /scream|shout|yell|крик|крич|вереск/i,
  mouth: /mouth|рот|губ/i,
  eyes: /eye|оч|blink|морг/i,
  sound: /deaf|headphone|навушн|глух/i,
  mic: /mute|mic|мікро|микро/i,
  closed: /clos|shut|закр|заплющ|blink|морг/i,
  open: /open|talk|відкр|говор/i,
  sway: /hair|tail|ear|волос|хвіст|хвост|вух/i,
};
const WOBBLE_PREVIEW = { x: 4, xf: 0.6, y: 2, yf: 0.9 };

const state = {
  frames: { idle: null, talk: null, blink: null, talk_blink: null, muted: null, deafened: null, scream: null },
  layers: [],
};
const urls = new Map(); // picture -> object URL for thumbnails and the preview
let talking = false;
let blinking = false;
// Screaming is loud talking, so it is only shown while talking too.
let screaming = false;
// Preview of the owner's voice state: 0 = microphone on, 1 = microphone off, 2 = sound off.
let voice = 0;
const VOICE_TEXTS = ["edVoiceOn", "edVoiceMuted", "edVoiceDeafened"];

function urlFor(picture) {
  if (!urls.has(picture)) urls.set(picture, URL.createObjectURL(new Blob([picture.bytes])));
  return urls.get(picture);
}

function forget(picture) {
  if (picture && urls.has(picture)) {
    URL.revokeObjectURL(urls.get(picture));
    urls.delete(picture);
  }
}

async function readPicture(file) {
  return { fileName: file.name, bytes: new Uint8Array(await file.arrayBuffer()) };
}

function el(tag, props = {}, children = []) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "text") node.textContent = v;
    else if (k === "aria-label") node.setAttribute(k, v);
    else node[k] = v;
  }
  for (const child of children) node.append(child);
  return node;
}

function kind() {
  return document.querySelector("input[name=ed-kind]:checked").value;
}

function currentState() {
  return {
    name: $("ed-name").value,
    author: $("ed-author").value,
    canvas: Number($("ed-canvas").value),
    kind: kind(),
    frames: state.frames,
    layers: state.layers,
    effects: {
      bounce: $("ed-bounce").checked,
      dim: $("ed-dim").checked,
      pixelArt: $("ed-pixel-art").checked,
      blinkInterval: Number($("ed-blink").value),
    },
  };
}

// ---- pictures (2 to 4 whole frames) ----

function renderFrames() {
  const list = $("ed-frames");
  list.replaceChildren();
  for (const key of FT_FRAME_KEYS) {
    const picture = state.frames[key];
    const input = el("input", { type: "file", accept: "image/png,image/gif,image/webp", hidden: true });
    input.addEventListener("change", async () => {
      if (!input.files[0]) return;
      forget(state.frames[key]);
      state.frames[key] = await readPicture(input.files[0]);
      changed();
    });
    const row = el("div", { className: "frame-row" }, [
      picture ? el("img", { className: "thumb", src: urlFor(picture), alt: "" }) : el("span", { className: "thumb empty" }),
      el("div", {}, [
        el("div", { className: "who", text: t("ed_frame_" + key) }),
        el("div", { className: "muted", text: picture ? picture.fileName : t("ed_frame_hint_" + key) }),
      ]),
      el("label", { className: "button" }, [el("span", { text: t(picture ? "edReplace" : "edChoose") }), input]),
    ]);
    if (picture && key !== "idle" && key !== "talk") {
      const remove = el("button", { className: "danger", text: t("edRemove") });
      remove.addEventListener("click", () => { forget(state.frames[key]); state.frames[key] = null; changed(); });
      row.append(remove);
    }
    list.append(row);
  }
}

// ---- layers (parts drawn over the whole canvas) ----

function guessRole(fileName) {
  if (GUESS.sound.test(fileName)) return "sound_off";
  if (GUESS.mic.test(fileName)) return "mic_off";
  if (GUESS.eyes.test(fileName)) return GUESS.closed.test(fileName) ? "eyes_closed" : "eyes_open";
  if (GUESS.scream.test(fileName)) return "scream";
  if (GUESS.mouth.test(fileName)) return GUESS.open.test(fileName) ? "mouth_open" : "mouth_closed";
  return "always";
}

function moveLayer(index, by) {
  const to = index + by;
  if (to < 0 || to >= state.layers.length) return;
  [state.layers[index], state.layers[to]] = [state.layers[to], state.layers[index]];
  changed();
}

function renderLayers() {
  const list = $("ed-layers");
  list.replaceChildren();
  // Shown top layer first, the way drawing programs list them.
  for (let index = state.layers.length - 1; index >= 0; index--) {
    const layer = state.layers[index];
    const name = el("input", { type: "text", value: layer.name, maxLength: 64, "aria-label": t("edLayerName") });
    name.addEventListener("change", () => { layer.name = name.value; });
    const role = el("select", { "aria-label": t("edLayerRole") });
    for (const r of FT_LAYER_ROLES) role.append(el("option", { value: r, text: t("ed_role_" + r) }));
    role.value = layer.role;
    role.addEventListener("change", () => { layer.role = role.value; changed(); });
    const wobble = el("input", { type: "checkbox", checked: layer.wobble });
    wobble.addEventListener("change", () => { layer.wobble = wobble.checked; changed(); });
    const stays = el("input", { type: "checkbox", checked: layer.stays === true });
    stays.addEventListener("change", () => { layer.stays = stays.checked; changed(); });
    const up = el("button", { text: "↑", "aria-label": t("edUp") });
    up.addEventListener("click", () => moveLayer(index, 1));
    const down = el("button", { text: "↓", "aria-label": t("edDown") });
    down.addEventListener("click", () => moveLayer(index, -1));
    const remove = el("button", { className: "danger", text: t("edRemove") });
    remove.addEventListener("click", () => { forget(layer.picture); state.layers.splice(index, 1); changed(); });
    list.append(el("li", { className: "layer" }, [
      el("img", { className: "thumb", src: urlFor(layer.picture), alt: "" }),
      el("div", { className: "layer-fields" }, [
        name, role,
        el("label", { className: "row" }, [wobble, el("span", { text: t("edSway") })]),
        el("label", { className: "row" }, [stays, el("span", { text: t("edStays") })]),
      ]),
      el("div", { className: "row" }, [up, down, remove]),
    ]));
  }
}

async function addLayers(files) {
  for (const file of files) {
    const picture = await readPicture(file);
    const stem = file.name.replace(/\.[^.]*$/, "");
    state.layers.push({ name: stem, picture, role: guessRole(file.name), wobble: GUESS.sway.test(file.name) });
  }
  changed();
}

// ---- preview ----

function previewPictures() {
  if (kind() === "frames") {
    const f = state.frames;
    const pick = (voice === 2 && (f.deafened || f.muted))
      || (voice >= 1 && f.muted)
      || (screaming && talking && voice === 0 && f.scream)
      || (talking && voice === 0
        ? (blinking && f.talk_blink) || f.talk || f.idle
        : (blinking && f.blink) || f.idle);
    return pick ? [{ picture: pick, wobble: false }] : [];
  }
  // A scream mouth takes the place of the talking mouth, as in the overlay.
  const screams = screaming && talking && voice === 0 && state.layers.some((x) => x.role === "scream");
  return state.layers.filter((l) => {
    if (l.role === "mic_off") return voice >= 1;
    if (l.role === "sound_off") return voice === 2;
    if (l.role === "scream") return screams;
    if (l.role === "mouth_open") return talking && voice === 0 && !screams;
    if (l.role === "mouth_closed") return !(talking && voice === 0);
    if (l.role === "eyes_open") return !blinking || !state.layers.some((x) => x.role === "eyes_closed");
    if (l.role === "eyes_closed") return blinking;
    return true;
  });
}

function renderPreview() {
  const box = $("ed-avatar");
  box.replaceChildren(...previewPictures().map((l) =>
    el("img", { src: urlFor(l.picture), alt: "", className: l.wobble ? "wobble" : "" })));
  box.style.filter = !(talking && voice === 0) && $("ed-dim").checked ? "brightness(0.6)" : "";
  box.style.imageRendering = $("ed-pixel-art").checked ? "pixelated" : "";
  $("ed-voice").textContent = t(VOICE_TEXTS[voice]);
}

function swayLoop(time) {
  const s = time / 1000;
  // Amplitudes are for a 1080 canvas; the stage shows the canvas at its own width.
  const scale = $("ed-stage").clientWidth / 1080;
  for (const img of document.querySelectorAll("#ed-avatar img.wobble")) {
    const x = WOBBLE_PREVIEW.x * Math.sin(2 * Math.PI * WOBBLE_PREVIEW.xf * s) * scale;
    const y = WOBBLE_PREVIEW.y * Math.sin(2 * Math.PI * WOBBLE_PREVIEW.yf * s) * scale;
    img.style.transform = `translate(${x}px, ${y}px)`;
  }
  requestAnimationFrame(swayLoop);
}

function setTalking(on) {
  if (on === talking) return;
  talking = on;
  if (on && $("ed-bounce").checked && $("ed-avatar").animate) {
    $("ed-avatar").animate([{ translate: "0 0" }, { translate: "0 -4%" }, { translate: "0 0" }],
      { duration: 250, easing: "ease-out" });
  }
  renderPreview();
}

// A button that does something while it is held down, by mouse, touch or keyboard.
function holdButton(button, hold) {
  button.addEventListener("pointerdown", () => hold(true));
  for (const end of ["pointerup", "pointerleave", "pointercancel"]) button.addEventListener(end, () => hold(false));
  button.addEventListener("keydown", (e) => { if (e.key === " " || e.key === "Enter") { e.preventDefault(); hold(true); } });
  button.addEventListener("keyup", () => hold(false));
}

function blinkOnce() {
  blinking = true;
  renderPreview();
  setTimeout(() => { blinking = false; renderPreview(); }, 150);
}

// Blinks on its own at the chosen pace, a little irregularly like the overlay does.
function blinkLoop() {
  blinkOnce();
  const interval = Number($("ed-blink").value);
  setTimeout(blinkLoop, interval * (0.6 + Math.random() * 0.8));
}

// ---- saving ----

function build() {
  showError(null);
  $("ed-warnings").replaceChildren();
  try {
    const built = ftBuildAvatar(currentState());
    for (const w of built.warnings) $("ed-warnings").append(el("li", { text: `${t(w.code)} ${w.detail || ""}`.trim() }));
    return { built, file: ftAvatarFile(built) };
  } catch (e) {
    showError(e.code ? new Error(`${t(e.code)} ${e.detail || ""}`.trim()) : e);
    return null;
  }
}

// The same readable messages the control page shows for a refused file.
function serverMessage(reply) {
  if (reply.error === "bad_avatar_file") return t("errBadFile");
  if (reply.error && FT_TEXTS.en["err_" + reply.error]) return t("err_" + reply.error);
  return reply.message;
}

async function save() {
  const result = build();
  if (!result) return;
  $("ed-save").disabled = true;
  $("ed-status").textContent = "";
  try {
    const response = await fetch("/api/avatars", {
      method: "POST", headers: { "Content-Type": UPLOAD_TYPE }, body: result.file,
    });
    let reply = {};
    try { reply = await response.json(); } catch (_) { /* empty */ }
    if (!response.ok) throw new Error(serverMessage(reply) || response.statusText);
    $("ed-status").textContent = t("edSaved");
  } catch (e) {
    showError(e instanceof TypeError ? new Error(t("errNetwork")) : e);
  } finally {
    $("ed-save").disabled = false;
  }
}

function download() {
  const result = build();
  if (!result) return;
  const link = el("a", {
    href: URL.createObjectURL(new Blob([result.file], { type: UPLOAD_TYPE })),
    download: `${result.built.manifest.name}.fluxtuber`,
  });
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(link.href), 10000);
  $("ed-status").textContent = t("edDownloaded");
}

// An error replaces an older "saved" line, so the two never show together.
function showError(err) {
  if (err) $("ed-status").textContent = "";
  $("error").textContent = err ? `${t("errorPrefix")}: ${err.message}` : "";
}

function changed() {
  const rig = kind() === "rig";
  $("ed-frames-section").hidden = rig;
  $("ed-layers-section").hidden = !rig;
  if (rig) renderLayers();
  else renderFrames();
  renderPreview();
}

function setup() {
  ftTranslatePage();
  $("lang").value = ftLanguage();
  $("lang").addEventListener("change", () => { localStorage.setItem("fluxtuber-lang", $("lang").value); location.reload(); });
  for (const preset of FT_CANVAS_PRESETS) {
    $("ed-canvas").append(el("option", { value: preset.size, text: t("ed_canvas_" + preset.id) }));
  }
  $("ed-canvas").value = "1080";
  for (const ms of FT_BLINK_INTERVALS) $("ed-blink").append(el("option", { value: ms, text: t("ed_blink_" + ms) }));
  $("ed-blink").value = "4000";
  for (const radio of document.querySelectorAll("input[name=ed-kind]")) radio.addEventListener("change", changed);
  $("ed-add-layers").addEventListener("change", () => {
    addLayers([...$("ed-add-layers").files]).catch(showError);
    $("ed-add-layers").value = "";
  });
  $("ed-dim").addEventListener("change", renderPreview);
  $("ed-pixel-art").addEventListener("change", renderPreview);
  holdButton($("ed-talk"), (on) => setTalking(on));
  holdButton($("ed-scream"), (on) => { screaming = on; setTalking(on); renderPreview(); });
  $("ed-blink-now").addEventListener("click", blinkOnce);
  $("ed-voice").addEventListener("click", () => { voice = (voice + 1) % 3; renderPreview(); });
  $("ed-save").addEventListener("click", save);
  $("ed-download").addEventListener("click", download);
  changed();
  requestAnimationFrame(swayLoop);
  setTimeout(blinkLoop, Number($("ed-blink").value));
}

setup();
