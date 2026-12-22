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
