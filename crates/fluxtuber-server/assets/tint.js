// Part tints for the overlay (docs/FORMAT.md, `tint`). Loaded before overlay.js.
"use strict";

// A part's tint (`#rrggbb`): its picture multiplied by that colour, as an SVG colour matrix
// that every part with the same tint shares. Anything not written as #rrggbb draws as drawn.
const ftTintFilters = new Map();
function ftTint(color) {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(color || "");
  if (!m) return "";
  const id = `ft-tint-${m.slice(1).join("").toLowerCase()}`;
  if (!ftTintFilters.has(id)) {
    const [r, g, b] = m.slice(1).map((h) => Math.round((parseInt(h, 16) / 255) * 10000) / 10000);
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("width", "0");
    svg.setAttribute("height", "0");
    svg.style.position = "absolute";
    const filter = document.createElementNS(ns, "filter");
    filter.id = id;
    filter.setAttribute("color-interpolation-filters", "sRGB");
    const matrix = document.createElementNS(ns, "feColorMatrix");
    matrix.setAttribute("type", "matrix");
    matrix.setAttribute("values", `${r} 0 0 0 0  0 ${g} 0 0 0  0 0 ${b} 0 0  0 0 0 1 0`);
    filter.append(matrix);
    svg.append(filter);
    document.body.append(svg);
    ftTintFilters.set(id, `url(#${id})`);
  }
  return ftTintFilters.get(id);
}

// A rainbow part (`rainbow_ms`): its picture multiplied by a pure colour whose hue starts at red
// and goes round once every `period` milliseconds, as fluxtuber_format::manifest::rainbow_at
// counts. Each such picture has a filter of its own, changed in place, at most a step a degree.
let ftRainbowCount = 0;
function ftRainbowAt(period, ms) {
  let share = (ms / Math.max(1, period)) % 1;
  if (share < 0) share += 1;
  const turn = share * 6;
  const sector = Math.floor(turn);
  const f = turn - sector;
  const up = Math.round(f * 255), down = Math.round((1 - f) * 255);
  return [[255, up, 0], [down, 255, 0], [0, 255, up], [0, down, 255], [up, 0, 255], [255, 0, down]][sector];
}
function ftRainbow(img, period, ms) {
  if (!img.ftRainbowMatrix) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("width", "0");
    svg.setAttribute("height", "0");
    svg.style.position = "absolute";
    const filter = document.createElementNS(ns, "filter");
    filter.id = `ft-rainbow-${++ftRainbowCount}`;
    filter.setAttribute("color-interpolation-filters", "sRGB");
    const matrix = document.createElementNS(ns, "feColorMatrix");
    matrix.setAttribute("type", "matrix");
    filter.append(matrix);
    svg.append(filter);
    document.body.append(svg);
    img.ftRainbowMatrix = matrix;
    img.style.filter = `url(#${filter.id})`;
  }
  const step = Math.floor((ms / Math.max(1, period)) * 360);
  if (img.ftRainbowStep === step) return;
  img.ftRainbowStep = step;
  const [r, g, b] = ftRainbowAt(period, (step / 360) * period).map((c) => Math.round((c / 255) * 10000) / 10000);
  img.ftRainbowMatrix.setAttribute("values", `${r} 0 0 0 0  0 ${g} 0 0 0  0 0 ${b} 0 0  0 0 0 1 0`);
}

if (typeof module !== "undefined") module.exports = { ftTint, ftRainbowAt, ftRainbow };

// The avatar's outline (`effects.outline`): an SVG filter that grows the pictures' shape by
// `width_px` in every direction, fills it with the colour and lays the pictures over it. One
// filter is made for each colour and thickness and shared.
const ftOutlineFilters = new Map();
function ftOutline(outline) {
  const m = outline && /^#([0-9a-f]{6})$/i.exec(outline.color || "");
  const w = outline && Number(outline.width_px);
  if (!m || !(w > 0)) return "";
  const id = `ft-outline-${m[1].toLowerCase()}-${String(w).replace(".", "_")}`;
  if (!ftOutlineFilters.has(id)) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("width", "0");
    svg.setAttribute("height", "0");
    svg.style.position = "absolute";
    const filter = document.createElementNS(ns, "filter");
    filter.id = id;
    // Room round the shape for the line.
    for (const [k, v] of [["x", "-20%"], ["y", "-20%"], ["width", "140%"], ["height", "140%"]]) filter.setAttribute(k, v);
    filter.setAttribute("color-interpolation-filters", "sRGB");
    const grow = document.createElementNS(ns, "feMorphology");
    grow.setAttribute("in", "SourceAlpha");
    grow.setAttribute("operator", "dilate");
    grow.setAttribute("radius", String(w));
    grow.setAttribute("result", "grown");
    const flood = document.createElementNS(ns, "feFlood");
    flood.setAttribute("flood-color", outline.color);
    const fill = document.createElementNS(ns, "feComposite");
    fill.setAttribute("in2", "grown");
    fill.setAttribute("operator", "in");
    const merge = document.createElementNS(ns, "feMerge");
    for (const input of ["", "SourceGraphic"]) {
      const node = document.createElementNS(ns, "feMergeNode");
      if (input) node.setAttribute("in", input);
      merge.append(node);
    }
    filter.append(grow, flood, fill, merge);
    svg.append(filter);
    document.body.append(svg);
    ftOutlineFilters.set(id, `url(#${id})`);
  }
  return ftOutlineFilters.get(id);
}

// A soft shadow under the whole avatar (`effects.shadow`): one drop shadow of the avatar's
// shape, moved and blurred. `blur_px` is CSS's blur radius: the edge fades over about that many
// pixels.
function ftShadow(shadow) {
  const m = shadow && /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(shadow.color || "");
  if (!m) return "";
  const n = (v, d) => (Number.isFinite(Number(v)) ? Number(v) : d);
  const opacity = Math.min(1, Math.max(0, n(shadow.opacity, 0.5)));
  if (opacity === 0) return "";
  const [r, g, b] = [m[1], m[2], m[3]].map((h) => parseInt(h, 16));
  const blur = Math.max(0, n(shadow.blur_px, 12));
  return `drop-shadow(${n(shadow.x_px, 0)}px ${n(shadow.y_px, 8)}px ${blur}px rgba(${r}, ${g}, ${b}, ${opacity}))`;
}

// A flickering glow round the whole avatar (`effects.aura`): one drop shadow with no offset, in
// the aura's colour, reaching `size_px`. Two slow waves of different lengths make it breathe
// without repeating in an obvious way; `flicker` says how far it dims and shrinks.
function ftAura(aura, now) {
  const m = aura && /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(aura.color || "");
  if (!m) return "";
  const n = (v, d) => (Number.isFinite(Number(v)) ? Number(v) : d);
  const size = Math.max(1, n(aura.size_px, 16));
  const flicker = Math.min(1, Math.max(0, n(aura.flicker, 0.5)));
  const t = n(now, 0) / 1000;
  // 0 to 1, from two waves of 1.7 s and 2.9 s.
  const wave = 0.5 + 0.25 * Math.sin(t * 3.7) + 0.25 * Math.sin(t * 2.17 + 1.3);
  const alpha = 1 - 0.6 * flicker * wave;
  const reach = size * (1 - 0.35 * flicker * wave);
  const [r, g, b] = [m[1], m[2], m[3]].map((h) => parseInt(h, 16));
  return `drop-shadow(0px 0px ${reach.toFixed(1)}px rgba(${r}, ${g}, ${b}, ${alpha.toFixed(3)}))`;
}

// The avatar on an old screen (`effects.screen`). With a background the canvas gets the
// screen's colour behind the pictures, and a layer over them draws the lines across, a darker
// edge and a light band that rolls down; the band moves by the browser's own animation, so the
// avatar is not drawn again for it. With `background: null` the lines are part of the filter
// instead (ftScreenFilter), so they fall on the avatar's own shape only.
function ftScreenOk(screen) {
  return !!screen && (screen.background === null || /^#[0-9a-f]{6}$/i.test(screen.background || ""));
}

function ftScreenNumber(v, d) {
  return Number.isFinite(Number(v)) ? Math.min(1, Math.max(0, Number(v))) : d;
}

// About 160 lines over the height, as on a small old set, and never thinner than 3 pixels.
function ftScreenStep(size) {
  return Math.max(3, Math.round(((size && size.height) || 512) / 160));
}

function ftScreen(canvas, screen, size) {
  if (!ftScreenOk(screen) || screen.background === null) return;
  const lines = ftScreenNumber(screen.lines, 0.4);
  const roll = ftScreenNumber(screen.roll, 0.3);
  canvas.style.background = screen.background;
  const layer = document.createElement("div");
  layer.className = "ft-screen";
  const step = ftScreenStep(size);
  const layers = [];
  if (lines > 0) {
    layers.push(`repeating-linear-gradient(to bottom, rgba(0, 0, 0, 0) 0px, rgba(0, 0, 0, 0) ${step / 2}px, rgba(0, 0, 0, ${lines}) ${step / 2}px, rgba(0, 0, 0, ${lines}) ${step}px)`);
  }
  layers.push("radial-gradient(ellipse at center, rgba(0, 0, 0, 0) 60%, rgba(0, 0, 0, 0.45) 100%)");
  layer.style.backgroundImage = layers.join(", ");
  if (roll > 0) {
    const band = document.createElement("div");
    band.className = "ft-roll";
    band.style.backgroundImage = `linear-gradient(to bottom, rgba(255, 255, 255, 0), rgba(255, 255, 255, ${(roll * 0.35).toFixed(3)}), rgba(255, 255, 255, 0))`;
    layer.append(band);
  }
  canvas.append(layer);
}

// The screen's colours standing a little apart (red moved right, green left, blue in place),
// and with no background the lines across the avatar's shape: one SVG filter for each set of
// numbers.
const ftSplitFilters = new Map();
function ftScreenFilter(screen, size) {
  if (!ftScreenOk(screen)) return "";
  const px = Math.round(Math.min(30, Math.max(0, Number(screen.split_px) || 0)) * 2) / 2;
  const lines = screen.background === null ? ftScreenNumber(screen.lines, 0.4) : 0;
  if (px === 0 && lines === 0) return "";
  const step = ftScreenStep(size);
  const id = `ft-split-${String(px).replace(".", "_")}-${Math.round(lines * 100)}-${step}`;
  if (!ftSplitFilters.has(id)) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("width", "0");
    svg.setAttribute("height", "0");
    svg.style.position = "absolute";
    const filter = document.createElementNS(ns, "filter");
    filter.id = id;
    for (const [k, v] of [["x", "-5%"], ["y", "0%"], ["width", "110%"], ["height", "100%"]]) filter.setAttribute(k, v);
    filter.setAttribute("color-interpolation-filters", "sRGB");
    const el = (name, attrs) => {
      const e = document.createElementNS(ns, name);
      for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
      filter.append(e);
      return e;
    };
    let source = "SourceGraphic";
    if (px > 0) {
      const rows = ["1 0 0 0 0", "0 1 0 0 0", "0 0 1 0 0"];
      [["red", px], ["green", -px], ["blue", 0]].forEach(([name, dx], i) => {
        const values = ["0 0 0 0 0", "0 0 0 0 0", "0 0 0 0 0", "0 0 0 1 0"];
        values[i] = rows[i];
        el("feColorMatrix", { in: "SourceGraphic", type: "matrix", values: values.join("  "), result: `${name}-kept` });
        el("feOffset", { in: `${name}-kept`, dx, result: name });
      });
      el("feComposite", { in: "red", in2: "green", operator: "arithmetic", k2: 1, k3: 1, result: "yellow" });
      el("feComposite", { in: "yellow", in2: "blue", operator: "arithmetic", k2: 1, k3: 1, result: "apart" });
      source = "apart";
    }
    if (lines > 0) {
      // One tile of the lines: clear on top, dark below, repeated down the whole avatar and
      // kept to its shape, then laid over it.
      const tile = `<svg xmlns='http://www.w3.org/2000/svg' width='1' height='${step}'><rect y='${step / 2}' width='1' height='${step / 2}' fill='black' fill-opacity='${lines}'/></svg>`;
      const image = el("feImage", { x: 0, y: 0, width: 1, height: step, preserveAspectRatio: "none", result: "tile" });
      image.setAttribute("href", `data:image/svg+xml,${encodeURIComponent(tile)}`);
      el("feTile", { in: "tile", result: "lines" });
      el("feComposite", { in: "lines", in2: source, operator: "in", result: "shaped" });
      el("feComposite", { in: "shaped", in2: source, operator: "over" });
    }
    svg.append(filter);
    document.body.append(svg);
    ftSplitFilters.set(id, `url(#${id})`);
  }
  return ftSplitFilters.get(id);
}

// Slanted lines across the avatar's own shape (`effects.hatch`): one square tile with its line,
// repeated over the avatar, kept to its shape and laid over it, as one SVG filter for each set
// of numbers.
const ftHatchFilters = new Map();
function ftHatch(hatch) {
  const m = hatch && /^#[0-9a-f]{6}$/i.exec(hatch.color || "");
  if (!m) return "";
  const num = (v, d) => (Number.isFinite(Number(v)) ? Number(v) : d);
  const opacity = Math.min(1, Math.max(0, num(hatch.opacity, 0.5)));
  if (opacity === 0) return "";
  const step = Math.round(Math.min(200, Math.max(3, num(hatch.spacing_px, 12))));
  const rising = hatch.rising === true;
  const id = `ft-hatch-${m[0].slice(1).toLowerCase()}-${step}-${Math.round(opacity * 100)}-${rising ? "r" : "f"}`;
  if (!ftHatchFilters.has(id)) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("width", "0");
    svg.setAttribute("height", "0");
    svg.style.position = "absolute";
    const filter = document.createElementNS(ns, "filter");
    filter.id = id;
    filter.setAttribute("color-interpolation-filters", "sRGB");
    const el = (name, attrs) => {
      const e = document.createElementNS(ns, name);
      for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
      filter.append(e);
      return e;
    };
    // The line and its neighbours one tile to each side, so the corners join up.
    const width = Math.max(1, step / 4);
    const lines = [-step, 0, step]
      .map((dx) => (rising ? `M${dx} ${step}L${dx + step} 0` : `M${dx} 0L${dx + step} ${step}`))
      .join("");
    const tile = `<svg xmlns='http://www.w3.org/2000/svg' width='${step}' height='${step}'><path d='${lines}' stroke='${m[0]}' stroke-opacity='${opacity}' stroke-width='${width}'/></svg>`;
    const image = el("feImage", { x: 0, y: 0, width: step, height: step, preserveAspectRatio: "none", result: "tile" });
    image.setAttribute("href", `data:image/svg+xml,${encodeURIComponent(tile)}`);
    el("feTile", { in: "tile", result: "lines" });
    el("feComposite", { in: "lines", in2: "SourceGraphic", operator: "in", result: "shaped" });
    el("feComposite", { in: "shaped", in2: "SourceGraphic", operator: "over" });
    svg.append(filter);
    document.body.append(svg);
    ftHatchFilters.set(id, `url(#${id})`);
  }
  return ftHatchFilters.get(id);
}
