// Builds one person's avatar for the OBS overlay: the pictures of its frames or rig parts,
// its costume pictures and what the animation loop in overlay.js keeps for it. Loaded before
// overlay.js, whose helpers (imageUrl, showPicture, wake, moods) it calls once the page runs.
"use strict";

// How often the eyes blink varies by up to this share of the interval, so friends do not blink
// in sync like robots.
const BLINK_JITTER = 0.5;

// The CSS for the blend modes of rig parts (docs/FORMAT.md, `blend`).
const BLENDS = { multiply: "multiply", screen: "screen", add: "plus-lighter", overlay: "overlay" };

// Builds the DOM for one participant and returns an object the animation loop updates.
function buildView(participant, manifest) {
  const scale = SIZE / manifest.canvas.height;
  const root = document.createElement("div");
  root.className = participant.picture ? "avatar picture" : "avatar";
  root.style.width = `${manifest.canvas.width * scale}px`;
  root.style.height = `${SIZE}px`;
  const canvas = document.createElement("div");
  canvas.className = "canvas";
  canvas.style.width = `${manifest.canvas.width}px`;
  canvas.style.height = `${manifest.canvas.height}px`;
  // Pixel art stays sharp when scaled; the setting is inherited by every picture of the
  // avatar, costumes included, but not by effects, which draw outside the canvas.
  if (manifest.effects && manifest.effects.pixel_art === true) canvas.style.imageRendering = "pixelated";
  // An outline or a shadow is a filter over the whole avatar: on a layer of its own, the jump
  // and the shake only move the layer, and the filter is worked out again only when a picture
  // in it changes.
  if (manifest.effects && (manifest.effects.outline || manifest.effects.shadow || manifest.effects.aura || manifest.effects.screen)) canvas.style.willChange = "transform";
  ftScreen(canvas, manifest.effects && manifest.effects.screen, manifest.canvas);
  root.append(canvas);
  if (LABELS && participant.display_name) {
    const label = document.createElement("div");
    label.className = "ft-name";
    // Names come from the streamer's list: text only, never HTML.
    label.textContent = participant.display_name;
    label.style.fontSize = `${Math.round(Math.min(32, Math.max(12, SIZE * 0.07)))}px`;
    // Wider than a narrow avatar, but never over the next one.
    label.style.maxWidth = `${Math.max(manifest.canvas.width * scale + GAP, 80)}px`;
    root.append(label);
  }

  const view = {
    root, canvas, scale, manifest,
    // For effect texts that name whom they play on.
    name: participant.display_name || "",
    talkStartedAt: -Infinity,
    nextBlinkAt: performance.now() + randomBlinkDelay(manifest),
    blinkUntil: 0,
    parts: [],
    // Each part's picture by part id, and this frame's transforms while some part is clipped.
    pictures: new Map(),
    transforms: null,
    // Wobbling parts move all the time; everything else changes only on blinks and talk.
    moving: false,
    // Rig parts the expression and toggles hide now (expressions.js).
    hidden: new Set(),
    pictureUrl: (path) => imageUrl(participant.avatar, path),
    showPicture: (img, url) => ftSheets.restore(img, url) || showPicture(img, url, manifest.chroma_key),
  };
  const body = manifest.avatar;
  if (body.kind === "frames") {
    view.frames = {};
    for (const key of ["idle", "talk", "blink", "talk_blink", "muted", "deafened", "scream"]) {
      if (!body[key]) continue;
      const img = new Image();
      if (participant.picture) {
        img.addEventListener("load", wake);
        img.src = participant.picture;
      } else {
        showPicture(img, imageUrl(participant.avatar, body[key]), manifest.chroma_key);
      }
      img.style.display = "none";
      canvas.append(img);
      view.frames[key] = img;
    }
  } else {
    const byId = new Map(body.parts.map((p) => [p.id, p]));
    for (const part of [...body.parts].sort((a, b) => (a.z || 0) - (b.z || 0))) {
      let img = null;
      if (part.image) {
        img = new Image();
        const url = imageUrl(participant.avatar, part.image);
        if (ftSheets.valid(part.sheet)) {
          const source = (u) => (manifest.chroma_key ? ftKeyedImageUrl(u, manifest.chroma_key) : Promise.resolve(u));
          ftSheets.attach(img, url, part.sheet, source, wake, () => showPicture(img, url, manifest.chroma_key));
        } else {
          showPicture(img, url, manifest.chroma_key);
        }
        img.style.transformOrigin = `${part.pivot_x || 0}px ${part.pivot_y || 0}px`;
        // How the part mixes with those under it, like a layer in a drawing program. The
        // avatar's canvas is its own group, so a part never mixes with the game behind OBS.
        img.style.mixBlendMode = BLENDS[part.blend] || "normal";
        img.ftOpacity = Number.isFinite(part.opacity) ? Math.min(1, Math.max(0, part.opacity)) : 1;
        const tint = ftTint(part.tint);
        if (tint) img.style.filter = tint;
        if (part.rainbow_ms > 0) {
          img.ftRainbowMs = part.rainbow_ms;
          img.ftRainbowFrom = performance.now();
        }
        if (img.ftOpacity < 1) img.style.opacity = String(img.ftOpacity);
        img.ftPart = part;
        view.pictures.set(part.id, img);
        if (ftClip.attach(canvas, img, part, byId.get(part.parent), byId)) view.transforms = new Map();
        else {
          canvas.append(img);
          ftBend.attach(img, part, wake);
          ftShade.attach(img, part, wake, ftShade.hasLight(manifest), part.normal_map ? imageUrl(participant.avatar, part.normal_map) : null);
        }
      }
      const chain = ancestors(part, byId);
      // A rainbow only changes colour: frames keep coming, but the picture needs no layer.
      if (img && img.ftRainbowMs) view.moving = true;
      if (img && img.ftShade && img.ftShade.twists) view.moving = true;
      if (chain.some((p) => p.wobble || p.spin || p.rock || p.breathe)) {
        view.moving = true;
        // Moves every frame: its own compositor layer saves repainting the avatar.
        if (img) img.style.willChange = "transform";
      }
      if (chain.some((p) => p.drag)) view.trails = new Map();
      for (const p of chain) if (p.hop) view.hopMs = Math.max(view.hopMs || 0, p.hop.duration_ms || 250);
      view.parts.push({ part, img, chain, appliedUrl: img ? imageUrl(participant.avatar, part.image) : null });
    }
  }
  ftCostumes.attach(
    view,
    {
      avatar: (path) => imageUrl(participant.avatar, path),
      effect: (effectId, path) => `/api/effects/${encodeURIComponent(effectId)}/media?path=${encodeURIComponent(path)}`,
    },
    (img, url, keyed) => {
      // A costume's picture never starts again; afterCostume gives the part its own back.
      img.ftAnimated = null;
      if (keyed) return showPicture(img, url, manifest.chroma_key);
      img.addEventListener("load", wake);
      img.src = url;
    },
    wake,
  );
  if (!participant.picture) {
    // A costume that comes off shows whatever mood came on meanwhile.
    view.afterCostume = () => {
      for (const e of view.parts) {
        if (e.img && !manifest.chroma_key) e.img.ftAnimated = GIF_MODE && e.appliedUrl && ftAnimation.isAnimated(e.appliedUrl) ? e.appliedUrl : null;
      }
      ftExpressions.apply(view, view.mood);
    };
    ftExpressions.apply(view, moods[participant.fluxer_user_id]);
  }
  return view;
}

// Parent chain from the root down to the part itself.
function ancestors(part, byId) {
  const chain = [];
  let current = part;
  while (current && chain.length <= byId.size) {
    chain.unshift(current);
    current = current.parent ? byId.get(current.parent) : null;
  }
  return chain;
}

function randomBlinkDelay(manifest) {
  const blink = manifest.effects && manifest.effects.blink;
  if (!blink) return Infinity;
  return blink.interval_ms * (1 - BLINK_JITTER / 2 + Math.random() * BLINK_JITTER);
}
