// Control page: the "Remove background" panel of one avatar, with a live before/after preview.
// Needs chroma.js, i18n.js and the api() helper of control.js.
"use strict";

// Previews are drawn small so the sliders react at once even on big 4K pictures.
const FT_PREVIEW_SIDE = 320;
const FT_SLIDERS = [
  { field: "similarity", label: "chromaSimilarity", max: 1 },
  { field: "smoothness", label: "chromaSmoothness", max: 0.5 },
  { field: "spill", label: "chromaSpill", max: 0.5 },
];
const FT_DEFAULT_KEY = { color: "#00ff00", similarity: 0.4, smoothness: 0.08, spill: 0.1 };

function ftHex(value) {
  return value.toString(16).padStart(2, "0");
}

function ftLabelled(textKey, input) {
  const label = document.createElement("label");
  label.className = "field";
  const span = document.createElement("span");
  span.textContent = t(textKey);
  label.append(span, input);
  return label;
}

// Builds the panel element for one avatar summary from GET /api/avatars.
function ftChromaPanel(avatar) {
  const key = { ...FT_DEFAULT_KEY, ...(avatar.chroma_key || {}) };
  const panel = document.createElement("div");
  panel.className = "chroma-panel";

  const hint = document.createElement("p");
  hint.className = "muted";
  hint.textContent = t("chromaHint");

  const before = document.createElement("canvas");
  before.className = "preview pick";
  before.title = t("chromaPick");
  const after = document.createElement("canvas");
  after.className = "preview checker";
  const previews = document.createElement("div");
  previews.className = "row";
  previews.append(ftLabelled("chromaBefore", before), ftLabelled("chromaAfter", after));

  const color = Object.assign(document.createElement("input"), { type: "color", value: key.color });
  const controls = document.createElement("div");
  controls.className = "row";
  controls.append(ftLabelled("chromaColor", color));
  const sliders = {};
  for (const s of FT_SLIDERS) {
    const input = Object.assign(document.createElement("input"), {
      type: "range", min: "0", max: String(s.max), step: "0.01", value: String(key[s.field]),
    });
    sliders[s.field] = input;
    controls.append(ftLabelled(s.label, input));
  }

  const status = document.createElement("p");
  status.setAttribute("role", "status");
  const save = Object.assign(document.createElement("button"), { className: "primary", textContent: t("chromaSave") });
  const off = Object.assign(document.createElement("button"), { textContent: t("chromaOff") });
  off.hidden = !avatar.chroma_key;
  const buttons = document.createElement("div");
  buttons.className = "row";
  buttons.append(save, off);
  panel.append(hint, previews, controls, buttons, status);

  const current = () => ({
    color: color.value,
    similarity: Number(sliders.similarity.value),
    smoothness: Number(sliders.smoothness.value),
    spill: Number(sliders.spill.value),
  });

  let picture = null;
  let pending = false;
  const redraw = () => {
    if (!picture || pending) return;
    pending = true;
    requestAnimationFrame(() => {
      pending = false;
      const keyed = ftKeyedCanvas(picture, current(), FT_PREVIEW_SIDE);
      after.width = keyed.width;
      after.height = keyed.height;
      after.getContext("2d").drawImage(keyed, 0, 0);
    });
  };

  if (avatar.preview) {
    const url = `/api/avatars/${encodeURIComponent(avatar.id)}/image?path=${encodeURIComponent(avatar.preview)}`;
    ftLoadImage(url).then((img) => {
      picture = img;
      const plain = ftKeyedCanvas(img, null, FT_PREVIEW_SIDE);
      before.width = plain.width;
      before.height = plain.height;
      before.getContext("2d", { willReadFrequently: true }).drawImage(plain, 0, 0);
      redraw();
    }, () => { status.textContent = t("chromaNoPreview"); });
  }

  // Clicking the "before" picture takes the background colour from the spot that was clicked.
  before.addEventListener("click", (e) => {
    const box = before.getBoundingClientRect();
    const x = Math.floor(((e.clientX - box.left) / box.width) * before.width);
    const y = Math.floor(((e.clientY - box.top) / box.height) * before.height);
    const [r, g, b, a] = before.getContext("2d").getImageData(x, y, 1, 1).data;
    if (a === 0) return;
    color.value = `#${ftHex(r)}${ftHex(g)}${ftHex(b)}`;
    redraw();
  });
  color.addEventListener("input", redraw);
  for (const input of Object.values(sliders)) input.addEventListener("input", redraw);

  const send = async (body) => {
    status.textContent = "";
    try {
      await api("PUT", `/api/avatars/${encodeURIComponent(avatar.id)}/chroma-key`, body);
      status.textContent = t("chromaSaved");
      off.hidden = body === null;
    } catch (e) {
      status.textContent = `${t("errorPrefix")}: ${e.message}`;
    }
  };
  save.addEventListener("click", () => send(current()));
  off.addEventListener("click", () => send(null));
  return panel;
}
