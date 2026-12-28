// Expressions and toggles on an avatar (docs/FORMAT.md "Expressions and toggles"). The rules
// for what shows are the same as `shown` and `flip` in crates/fluxtuber-format/src/
// expression.rs; tools/overlay/expressions_check.js keeps the two in step.
"use strict";

const ftExpressions = (() => {
  // The toggles that are on when the avatar first appears.
  function startToggles(manifest) {
    return new Set((manifest.toggles || []).filter((t) => t.on).map((t) => t.name));
  }

  // The toggles on for a mood from the server: its own list, or the file's start.
  function togglesOf(manifest, mood) {
    return mood && Array.isArray(mood.toggles) ? new Set(mood.toggles) : startToggles(manifest);
  }

  function expressionOf(manifest, mood) {
    const name = mood && mood.expression;
    return name ? (manifest.expressions || []).find((e) => e.name === name) || null : null;
  }

  // Which rig parts are hidden, which pictures are swapped and which parts the mood moves.
  function shown(manifest, mood) {
    const active = expressionOf(manifest, mood);
    const on = togglesOf(manifest, mood);
    const hidden = new Set();
    for (const e of manifest.expressions || []) {
      for (const id of e.show || []) {
        if (!(active && (active.show || []).includes(id))) hidden.add(id);
      }
    }
    if (active) for (const id of active.hide || []) hidden.add(id);
    const toggles = manifest.toggles || [];
    for (const t of toggles) if (!on.has(t.name)) for (const id of t.parts) hidden.add(id);
    for (const t of toggles) {
      if (!on.has(t.name)) continue;
      for (const id of t.parts) if (!(active && (active.hide || []).includes(id))) hidden.delete(id);
    }
    return {
      hidden,
      swaps: active ? { ...(active.parts || {}) } : {},
      moves: new Map(Object.entries((active && active.moves) || {})),
    };
  }

  // Shows a mood on an avatar built by overlay.js. `url(path)` builds a picture address and
  // `show(img, url)` loads it with the avatar's chroma key. Parts a costume wears keep the
  // costume's picture; the mood reaches them when the costume comes off.
  function apply(view, mood) {
    view.mood = mood || {};
    const manifest = view.manifest;
    if (view.frames) {
      const active = expressionOf(manifest, view.mood);
      const name = active && active.frames ? active.name : null;
      if (name === view.moodName) return;
      if (view.moodHolder) view.moodHolder.remove();
      view.moodHolder = null;
      view.moodFrames = null;
      view.moodName = name;
      if (!name) return;
      const holder = document.createElement("div");
      holder.className = "mood";
      holder.style.cssText = `position:absolute;left:0;top:0;width:${manifest.canvas.width}px;height:${manifest.canvas.height}px`;
      const imgs = {};
      for (const [state, path] of Object.entries(active.frames)) {
        const img = new Image();
        img.alt = "";
        img.style.cssText = "position:absolute;left:0;top:0;width:100%;height:100%;display:none";
        view.showPicture(img, view.pictureUrl(path));
        holder.append(img);
        imgs[state] = img;
      }
      view.canvas.append(holder);
      view.moodFrames = imgs;
      return;
    }
    const { hidden, swaps, moves } = shown(manifest, view.mood);
    view.hidden = hidden;
    view.moves = moves;
    const worn = view.costume ? view.costume.saved : null;
    for (const entry of view.parts) {
      if (!entry.img) continue;
      const wanted = view.pictureUrl(swaps[entry.part.id] || entry.part.image);
      if (worn && worn.has(entry.img)) continue;
      if (entry.appliedUrl === wanted) continue;
      entry.appliedUrl = wanted;
      view.showPicture(entry.img, wanted);
    }
  }

  return { startToggles, togglesOf, shown, apply };
})();

if (typeof module !== "undefined") module.exports = ftExpressions;
