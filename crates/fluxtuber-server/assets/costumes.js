// The avatar side of effects (docs/effects/SPEC.md §4 and §8): where effects aim on an avatar,
// and putting a costume on and taking it off. overlay.js attaches one of these to each avatar
// element as `root.ftAvatar`; effects.js calls it. Nothing here starts timers: how long a
// costume stays on and how it comes and goes is effects.js's job.
"use strict";

const ftCostumes = (() => {
  const STATES = ["idle", "talk", "blink", "talk_blink"];
  const POINTS = ["head", "face", "body", "feet"];
  const FILTERS = [
    ["hue_deg", (v) => `hue-rotate(${v}deg)`],
    ["saturate", (v) => `saturate(${v})`],
    ["brightness", (v) => `brightness(${v})`],
    ["grayscale", (v) => `grayscale(${v})`],
    ["invert", (v) => `invert(${v})`],
  ];

  // The avatar's own points as fractions of its box: `anchors` in canvas pixels, divided by
  // the canvas. The avatar box is the canvas scaled, so the fractions are the same.
  function points(manifest) {
    const a = manifest.anchors;
    if (!a) return null;
    const { width, height } = manifest.canvas;
    const out = { anchors: {} };
    for (const name of POINTS) {
      if (a[name]) out.anchors[name] = { x: a[name].x / width, y: a[name].y / height };
    }
    if (a.hit_box) {
      const b = a.hit_box;
      out.drawn = { x: b.x / width, y: b.y / height, w: b.w / width, h: b.h / height };
    }
    return out;
  }

  // Number forms in a filter are plain numbers here; anything else counts as "no change".
  function filterOf(source) {
    return FILTERS
      .filter(([key]) => typeof source[key] === "number")
      .map(([key, css]) => css(source[key]))
      .join(" ");
  }

  // What the avatar wears for a costume action: frames (with how they fit), part pictures, or
  // a colour filter. `null` when there is nothing to wear (no such costume and no fallback).
  function look(view, a, urls) {
    const manifest = view.manifest;
    const source = a.source || {};
    const effectFrames = () => (a.frames ? { frames: map(a.frames, urls.effect), fit: a.fit } : null);
    if (source.from === "avatar") {
      const own = (manifest.costumes || []).find((c) => c.name === source.costume);
      if (own) {
        return {
          frames: own.frames ? map(own.frames, urls.avatar) : null,
          parts: own.parts ? map(own.parts, urls.avatar) : null,
          fit: "canvas",
          keyed: true,
        };
      }
      return a.fallback === "effect_frames" ? effectFrames() : null;
    }
    if (source.from === "effect") return effectFrames();
    if (source.from === "parts") {
      if (!view.parts.length || !source.parts) return null;
      // Effects may name parts by id or by the name shown in the editor.
      const parts = {};
      for (const { part } of view.parts) {
        const path = source.parts[part.id] ?? source.parts[part.name];
        if (path) parts[part.id] = urls.effect(path);
      }
      return Object.keys(parts).length ? { parts } : null;
    }
    if (source.from === "filter") {
      const filter = filterOf(source);
      return filter ? { filter } : null;
    }
    return null;
  }

  // The drawn box when the avatar file gives none (SPEC §4): the part of the avatar's own
  // pictures that has pixels, as fractions of the avatar element. Parts count with their
  // rectangles; whole-canvas frames are measured by their see-through pixels, on a copy at
  // most 128 pixels wide, kept per picture. `null` when nothing can be measured yet.
  const ALPHA_SIDE = 128;
  const ALPHA_SOLID = 16;
  const alphaBoxes = new Map();

  function alphaBox(img) {
    const key = img.currentSrc || img.src;
    if (alphaBoxes.has(key)) return alphaBoxes.get(key);
    let box = null;
    try {
      const s = Math.min(1, ALPHA_SIDE / Math.max(img.naturalWidth, img.naturalHeight));
      const w = Math.max(1, Math.round(img.naturalWidth * s));
      const h = Math.max(1, Math.round(img.naturalHeight * s));
      const canvas = document.createElement("canvas");
      canvas.width = w;
      canvas.height = h;
      const g = canvas.getContext("2d", { willReadFrequently: true });
      g.drawImage(img, 0, 0, w, h);
      const data = g.getImageData(0, 0, w, h).data;
      let x0 = w, y0 = h, x1 = -1, y1 = -1;
      for (let y = 0; y < h; y++) {
        for (let x = 0; x < w; x++) {
          if (data[(y * w + x) * 4 + 3] <= ALPHA_SOLID) continue;
          if (x < x0) x0 = x;
          if (x > x1) x1 = x;
          if (y < y0) y0 = y;
          if (y > y1) y1 = y;
        }
      }
      if (x1 >= 0) box = { x: x0 / w, y: y0 / h, w: (x1 - x0 + 1) / w, h: (y1 - y0 + 1) / h };
    } catch (e) {
      // A picture the page may not read (another site's): its whole rectangle counts.
      box = null;
    }
    if (alphaBoxes.size >= 64) alphaBoxes.clear();
    alphaBoxes.set(key, box);
    return box;
  }

  function autoDrawn(view) {
    if (typeof document === "undefined" || !view.root.getBoundingClientRect) return null;
    const outer = view.root.getBoundingClientRect();
    if (!outer.width || !outer.height) return null;
    let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
    for (const img of view.canvas.querySelectorAll("img")) {
      if (img.style.display === "none" || img.style.opacity === "0" || !img.naturalWidth || img.closest(".costume")) continue;
      const r = img.getBoundingClientRect();
      if (!r.width || !r.height) continue;
      // Frames cover the whole canvas, so only their pixels tell where the avatar is.
      const inner = view.frames ? alphaBox(img) : null;
      const b = inner
        ? { left: r.left + r.width * inner.x, top: r.top + r.height * inner.y, w: r.width * inner.w, h: r.height * inner.h }
        : { left: r.left, top: r.top, w: r.width, h: r.height };
      left = Math.min(left, b.left);
      top = Math.min(top, b.top);
      right = Math.max(right, b.left + b.w);
      bottom = Math.max(bottom, b.top + b.h);
    }
    if (!(right > left && bottom > top)) return null;
    const clamp = (v) => Math.min(1, Math.max(0, v));
    const x = clamp((left - outer.left) / outer.width);
    const y = clamp((top - outer.top) / outer.height);
    const w = clamp((right - outer.left) / outer.width) - x;
    const h = clamp((bottom - outer.top) / outer.height) - y;
    return w > 0 && h > 0 ? { x, y, w, h } : null;
  }

  // The avatar's points: its file's own, with the measured drawn box when the file has none.
  function pointsOf(view) {
    const own = points(view.manifest) || { anchors: {} };
    if (!own.drawn) {
      const measured = autoDrawn(view);
      if (measured) own.drawn = measured;
    }
    return own;
  }

  function map(object, url) {
    const out = {};
    for (const [key, path] of Object.entries(object)) out[key] = url(path);
    return out;
  }

  // Pictures of a frames costume, each hidden until animate() shows it. `fit: canvas` puts
  // them on the avatar's own canvas; `avatar_box` scales them into the drawn box,
  // bottom-centred.
  function frameNodes(view, frames, fit, show) {
    const holder = document.createElement("div");
    holder.className = "costume";
    const imgs = {};
    if (fit === "canvas") {
      holder.style.cssText = `position:absolute;left:0;top:0;width:${view.manifest.canvas.width}px;height:${view.manifest.canvas.height}px`;
      view.canvas.append(holder);
    } else {
      const box = pointsOf(view).drawn || { x: 0, y: 0, w: 1, h: 1 };
      holder.style.cssText = `position:absolute;left:${box.x * 100}%;top:${box.y * 100}%;width:${box.w * 100}%;height:${box.h * 100}%`;
      view.root.append(holder);
    }
    for (const state of STATES) {
      if (!frames[state]) continue;
      const img = new Image();
      img.alt = "";
      img.style.cssText = fit === "canvas"
        ? "position:absolute;left:0;top:0;width:100%;height:100%;display:none"
        : "position:absolute;left:0;top:0;width:100%;height:100%;object-fit:contain;object-position:50% 100%;display:none";
      show(img, frames[state]);
      holder.append(img);
      imgs[state] = img;
    }
    return { holder, imgs };
  }

  // Puts `found` (from look()) on the avatar; takes off whatever it wore before.
  function wear(view, found, show) {
    takeOff(view);
    const costume = { filter: found.filter || "", saved: new Map(), holder: null, frames: null };
    if (found.frames && found.frames.idle) {
      const nodes = frameNodes(view, found.frames, found.fit, show);
      costume.holder = nodes.holder;
      costume.frames = nodes.imgs;
    }
    if (found.parts) {
      for (const entry of view.parts) {
        const url = found.parts[entry.part.id];
        if (!url || !entry.img) continue;
        costume.saved.set(entry.img, entry.img.src);
        show(entry.img, url);
      }
    }
    view.costume = costume;
  }

  function takeOff(view) {
    const costume = view.costume;
    if (!costume) return;
    if (costume.holder) costume.holder.remove();
    for (const [img, src] of costume.saved) img.src = src;
    view.costume = null;
    if (view.afterCostume) view.afterCostume();
  }

  // The costume frame for a state: the same fallbacks as avatar frames.
  function frameFor(frames, talking, eyesOpen) {
    if (talking) return (!eyesOpen && frames.talk_blink) || frames.talk || frames.idle;
    return (!eyesOpen && frames.blink) || frames.idle;
  }

  // Hooks for one avatar element. `urls.avatar(path)` and `urls.effect(effectId, path)` build
  // picture addresses; `show(img, url, keyed)` loads a picture (with the avatar's chroma key
  // when keyed); `changed()` asks for a redraw.
  function attach(view, urls, show, changed) {
    view.costume = null;
    view.root.ftAvatar = {
      points: () => pointsOf(view),
      // The pictures of the rig part with this id, or else with this name (effects move them).
      part(key) {
        const parts = view.parts || [];
        const byId = parts.filter(({ part, img }) => img && part.id === key);
        const found = byId.length ? byId : parts.filter(({ part, img }) => img && part.name === key);
        // A part that bends is drawn on its canvas, so that is what moves.
        return found.map(({ img }) => (img.ftBend ? img.ftBend.canvas : img));
      },
      // The pictures knocked back when a thrown thing hits (parts with `hit` and the parts
      // hanging from them), each with the nearest such part's `hit` and whether it is that part.
      hits() {
        const out = [];
        for (const { part, img, chain } of view.parts || []) {
          const holder = img && [...(chain || [part])].reverse().find((p) => p.hit);
          if (holder) out.push({ img: img.ftBend ? img.ftBend.canvas : img, hit: holder.hit, own: holder === part });
        }
        return out;
      },
      wear(a, effectId) {
        const found = look(view, a, { avatar: urls.avatar, effect: (path) => urls.effect(effectId, path) });
        if (!found) return false;
        wear(view, found, (img, url) => show(img, url, Boolean(found.keyed)));
        changed();
        return true;
      },
      takeOff() {
        takeOff(view);
        changed();
      },
    };
  }

  return { attach, frameFor, points, look, filterOf };
})();

if (typeof module !== "undefined") module.exports = ftCostumes;
