// OBS overlay: draws every visible participant and animates them while they talk. The
// address options are read in overlay-options.js, and each avatar is built in overlay-view.js.
"use strict";

ftEffects.configure({ lang: LANG, sound: SOUND, volume: VOLUME });
// A profile picture stands in for an avatar: a round picture that bounces and lights up on talk.
const PICTURE_MANIFEST = {
  canvas: { width: 320, height: 400 },
  avatar: { kind: "frames", idle: "picture", talk: "picture" },
  effects: { dim_when_silent: 0.55, bounce_on_talk: { height_px: 40, duration_ms: 300 } },
};
const stage = document.getElementById("stage");
stage.style.justifyContent = ALIGN;
stage.style.gap = `${GAP}px`;
// With a layout the stage takes the whole page, so a place is a share of the scene.
if (LAYOUT) stage.style.top = "0";
let layout = null; // ?layout=: fluxer id -> { x, y, size }, once read
const manifests = new Map(); // avatar id -> manifest
// avatar id -> its version from the server, put into picture addresses: a page keeps every
// picture it has shown by its address, so a changed avatar needs new addresses.
const versions = new Map();
let people = new Map(); // fluxer id -> view, everyone on the list in list order
let shown = new Map(); // the part of `people` on stage now
let speaking = new Set();
// Who is in the streamer's voice channel. While the bot is not connected it is not active and
// everyone on the list is shown.
let presence = { active: false, inVoice: new Set(), muted: new Set(), deafened: new Set(), pictures: new Map() };
let known = new Set(); // every Fluxer ID on the list, hidden ones too
let strangers = new Map(); // fluxer id -> { url, view } for people in voice who are not on the list
// Loudness from 0 to 1 and the vowel heard, by Fluxer id, where the source reports them (the
// microphone page).
const levels = new Map(), vowels = new Map();
let moods = {}; // fluxer id -> { expression, toggles } for avatars not shown as drawn

function imageUrl(avatarId, path) {
  const version = versions.get(avatarId);
  const v = version ? `&v=${encodeURIComponent(version)}` : "";
  return `/api/avatars/${encodeURIComponent(avatarId)}/image?path=${encodeURIComponent(path)}${v}`;
}

async function manifestFor(avatarId) {
  if (!manifests.has(avatarId)) {
    const r = await fetch(`/api/avatars/${encodeURIComponent(avatarId)}/manifest`);
    if (!r.ok) throw new Error(`avatar ${avatarId}: ${r.status}`);
    versions.set(avatarId, r.headers.get("x-avatar-version") || "");
    manifests.set(avatarId, await r.json());
  }
  return manifests.get(avatarId);
}

// Pictures with the background removed, by picture address and settings. Rebuilt on every
// roster change so changed settings take effect; old object URLs are freed after the swap.
let keyedPictures = new Map();
let previousKeyedPictures = new Map();

function showPicture(img, url, chromaKey) {
  // A loaded picture may change the layout (mirrored parts need its size), so draw once more.
  img.addEventListener("load", wake);
  if (!chromaKey) {
    img.src = url;
    // A keyed picture is drawn once, so only an unkeyed one can start again.
    img.ftAnimated = GIF_MODE && ftAnimation.isAnimated(url) ? url : null;
    return;
  }
  const cacheKey = `${url}|${JSON.stringify(chromaKey)}`;
  let keyed = keyedPictures.get(cacheKey) || previousKeyedPictures.get(cacheKey);
  if (!keyed) keyed = ftKeyedImageUrl(url, chromaKey);
  previousKeyedPictures.delete(cacheKey);
  keyedPictures.set(cacheKey, keyed);
  // If keying fails (for example an old browser), the original picture is better than nothing.
  keyed.then((keyedUrl) => { img.src = keyedUrl; }, () => { img.src = url; });
}

function freeUnusedPictures() {
  for (const keyed of previousKeyedPictures.values()) {
    keyed.then((keyedUrl) => URL.revokeObjectURL(keyedUrl), () => {});
  }
  previousKeyedPictures = new Map();
}


function shows(visibility, isOpen) {
  return !visibility || visibility === "any" || (visibility === "open") === isOpen;
}

// Style values written last, per element. The animation loop runs every frame, so it writes a
// style only when the value changes: a still avatar then costs the browser almost nothing.
const written = new WeakMap();

// How often a swaying, turning or breathing avatar is drawn while nobody talks.
const SWAY_FRAME_MS = 33;

// Shows or hides one picture of an avatar: at once, or with a cross-fade under ?fade=.
function showImg(img, on) {
  if (img.ftAnimated && on && img.ftShown !== true) ftAnimation.start(img, GIF_MODE === "once");
  img.ftShown = on;
  if (!FADE) {
    put(img, "display", on ? "" : "none");
    return;
  }
  put(img, "display", "");
  put(img, "transition", `opacity ${FADE}ms linear`);
  put(img, "opacity", on ? String(img.ftOpacity ?? 1) : "0");
}

function put(el, prop, value) {
  let last = written.get(el);
  if (!last) { last = {}; written.set(el, last); }
  if (last[prop] === value) return;
  last[prop] = value;
  el.style[prop] = value;
}

// One animation step for one participant. Returns when this avatar next needs a frame: `now`
// while something moves, the next blink otherwise.
function animate(view, id, now) {
  const fx = view.manifest.effects || {};
  // Sound off counts as microphone off. A muted person cannot be heard, so the avatar does not
  // talk even if a stray report says so.
  const deafened = presence.deafened.has(id);
  const muted = deafened || presence.muted.has(id);
  const face = ftFace.of(id, now);
  const talking = (speaking.has(id) || face?.mouthOpen === true) && !muted;
  if (now >= view.nextBlinkAt) {
    view.blinkAt = now;
    view.blinkUntil = now + (fx.blink ? fx.blink.duration_ms : 0);
    view.nextBlinkAt = now + randomBlinkDelay(view.manifest);
  }
  // A tracked face opens and shuts the eyes itself.
  const eyesOpen = face && face.eyesShut !== null ? !face.eyesShut : now >= view.blinkUntil;

  const talkJump = ftBounce.at(view, fx.bounce_on_talk, talking, levels.get(id), now);
  const moodJump = ftBounce.onMood(view, fx, now);
  const jump = Math.max(talkJump.jump, moodJump.jump);
  const bouncing = talkJump.moving || moodJump.moving;
  const loud = ftBounce.scream(view, fx.scream, talking, levels.get(id), now);
  const shaking = loud.screaming && (loud.dx !== 0 || loud.dy !== 0);
  const squish = ftBounce.squish(view, fx.squish_on_blink, now);
  // A part's own hop keeps frames coming for as long as the longest hop lasts.
  const sinceTalk = now - view.talkStartedAt;
  // A frame's time can be a moment before the speech event that woke it (see bounce.js).
  const hopping = view.hopMs > 0 && sinceTalk > -100 && sinceTalk < view.hopMs;
  // Talking moves need every frame; a slow sway, turn or breath looks as smooth at about 30
  // frames a second and costs half as much.
  const still = Math.min(view.nextBlinkAt, view.blinkUntil > now ? view.blinkUntil : Infinity, loud.until);
  let next = bouncing || hopping || shaking || squish.moving ? now : view.moving ? Math.min(now + SWAY_FRAME_MS, still) : still;
  if (face) next = Math.min(next, face.at + ftFace.FRESH_MS);
  // A flickering aura keeps changing, slowly: a step as often as the sway takes.
  if (fx.aura && Number(fx.aura.flicker) !== 0) next = Math.min(next, now + SWAY_FRAME_MS);
  const s = view.scale;
  // A squash keeps the avatar's feet where they are: it is squeezed towards the bottom edge.
  const bottom = squish.height === 1 ? 0 : view.manifest.canvas.height;
  const squash = bottom ? ` translate(0, ${bottom}px) scale(1, ${squish.height}) translate(0, ${-bottom}px)` : "";
  const sway = ftBounce.sway(fx.bounce_on_talk, talkJump.jump, view.manifest.canvas);
  put(view.canvas, "transform", `translate(${(loud.dx + sway.dx) * s}px, ${(loud.dy - jump) * s}px) scale(${s})${sway.turn}${squash}${ftFace.transform(face, view.manifest.canvas)}`);
  const brightness = talking ? (fx.brighten_on_talk ?? 1) : (fx.dim_when_silent ?? 1);
  const costume = view.costume;
  const filters = [ftScreenFilter(fx.screen, view.manifest.canvas), ftHatch(fx.hatch), brightness === 1 ? "" : `brightness(${brightness})`, costume ? costume.filter : "", ftOutline(fx.outline), ftAura(fx.aura, now), ftShadow(fx.shadow)];
  // Only the avatar's own pictures: effect pieces and the name stay as they are drawn. The
  // outline comes after the dimming, so a dimmed avatar keeps a bright line, and the shadow
  // last, so it falls from the outline too.
  const filter = filters.filter(Boolean).join(" ");
  put(view.canvas, "filter", filter);
  if (costume && costume.holder && costume.holder.parentNode === view.root) put(costume.holder, "filter", filter);

  // A costume with whole pictures hides the avatar's own and follows talk and blinks.
  if (costume && costume.frames) {
    const wanted = ftCostumes.frameFor(costume.frames, talking, eyesOpen);
    for (const img of Object.values(costume.frames)) showImg(img, img === wanted);
    for (const img of Object.values(view.frames || {})) showImg(img, false);
    for (const { img } of view.parts) if (img) showImg(img, false);
    return next;
  }

  if (view.frames) {
    const f = view.frames;
    // The avatar's own muted or deafened picture wins over every other frame, then screaming.
    const wanted = (deafened && (f.deafened || f.muted))
      || (muted && f.muted)
      || (loud.screaming && f.scream)
      || (talking ? (!eyesOpen && f.talk_blink) || f.talk : (!eyesOpen && f.blink) || f.idle);
    // An expression's pictures stand in for the avatar's own, except the muted and scream ones.
    const mood = view.moodFrames && !(wanted === f.muted || wanted === f.deafened || wanted === f.scream)
      ? ftCostumes.frameFor(view.moodFrames, talking, eyesOpen)
      : null;
    for (const img of Object.values(f)) showImg(img, !mood && img === wanted);
    for (const img of Object.values(view.moodFrames || {})) showImg(img, img === mood);
    return next;
  }
  const seconds = now / 1000;
  const screaming = ftMouths.screams(view, loud.screaming);
  const worn = view.costume ? view.costume.saved : null;
  const vowel = ftMouths.pick(view, talking, vowels.get(id));
  const lookAt = ftFace.lookOf(id, now);
  for (const { part, img, chain, appliedUrl } of view.parts) {
    if (!img) continue;
    let visible = true;
    let x = 0, y = 0, angle = 0, scale = 1;
    // A part that ignores the jump (and everything hanging from it) is moved back down by it.
    let stays = false;
    let lag = [0, 0];
    for (const p of chain) {
      stays = stays || p.ignore_bounce === true;
      visible = visible && shows(p.mouth, talking) && shows(p.eyes, eyesOpen)
        && shows(p.mic, !muted) && shows(p.sound, !deafened) && shows(p.scream, screaming)
        && ftMouths.shows(p, vowel, screaming) && !(view.hidden && view.hidden.has(p.id));
      let at = lookAt;
      if (p.look && p.look.follow_ms) {
        at = ftFace.eased(view.looks || (view.looks = new Map()), p, lookAt, now);
        if (at.moving) next = Math.min(next, now);
      }
      const looked = ftFace.partLook(p.look, at);
      const nudge = (view.moves && view.moves.get(p.id)) || null;
      let lx = (p.x || 0) + (looked ? looked.dx : 0) + (nudge ? nudge.dx || 0 : 0);
      let ly = (p.y || 0) + (looked ? looked.dy : 0) + (nudge ? nudge.dy || 0 : 0);
      if (p.hop) ly -= ftMotion.hopAt(p.hop, sinceTalk) * (p.hop.height_px || 0);
      if (p.wobble) {
        lx += p.wobble.x_amp * Math.sin(2 * Math.PI * p.wobble.x_freq * seconds);
        ly += p.wobble.y_amp * Math.sin(2 * Math.PI * p.wobble.y_freq * seconds);
      }
      const rad = (angle * Math.PI) / 180;
      x += scale * (lx * Math.cos(rad) - ly * Math.sin(rad));
      y += scale * (lx * Math.sin(rad) + ly * Math.cos(rad));
      angle += (p.rotation_deg || 0) + (p.spin ? ((p.spin.deg_per_s || 0) * seconds) % 360 : 0) + ftMotion.rockAt(p.rock, seconds) + (looked ? looked.turn : 0) + (nudge ? nudge.turn_deg || 0 : 0);
      scale *= (p.scale ?? 1) * ftMotion.breath(p.breathe, seconds) * (looked ? 1 + looked.grow : 1);
      if (p.drag && view.trails) {
        // Where the part would be on screen, in canvas pixels, with the whole avatar's move.
        const wx = x + loud.dx, wy = y + loud.dy - (stays || p.drag.ignore_jump === true ? 0 : jump);
        lag = ftMotion.trail(view.trails, p, wx, wy, now);
        // A part that stays only turns and stretches by its lag.
        if (!p.drag.stay) {
          x += lag[0];
          y += lag[1];
        }
        angle += ftMotion.turnAt(p.drag, lag);
        if (lag[0] !== 0 || lag[1] !== 0) next = Math.min(next, now);
      }
    }
    if (img.ftSheet && !(worn && worn.has(img))) {
      if (visible && img.ftShown !== true) ftSheets.restart(img, now);
      next = Math.min(next, ftSheets.play(img, appliedUrl, now));
    }
    showImg(img, visible);
    if (img.ftBend) ftBend.mirror(img, put);
    if (img.ftShade) ftShade.mirror(img, put);
    if (!visible && !FADE) continue;
    // Only the transform changes, never left and top, so a swaying part needs no layout and,
    // on its own compositor layer, no repaint either.
    if (stays) y += jump;
    const at = `translate(${x - (part.pivot_x || 0)}px, ${y - (part.pivot_y || 0)}px)`;
    const transform = `${at} rotate(${angle}deg) scale(${scale})${ftMotion.squash(part, sinceTalk)}${ftMotion.stretch(part, part.drag ? lag : [0, 0])}${ftMotion.mirror(part, img)}`;
    // A clipped part is placed by clip.js, relative to its parent, once every part has moved.
    if (view.transforms) view.transforms.set(part.id, transform);
    if (!img.ftClip) put(img, "transform", transform);
    if (img.ftRainbowMs) ftRainbow(img, img.ftRainbowMs, now - img.ftRainbowFrom);
    // Where each pivot is, for a bending part whose far end is tied to another part.
    (view.pins || (view.pins = new Map())).set(part.id, [x + loud.dx, y + loud.dy - jump]);
    // A part that bends is drawn bent beside its hidden picture, from where its pivot is now.
    // A lit or leaning part is drawn on its canvas; a part that bends also draws from its lit
    // picture, so that comes first.
    if (img.ftShade) next = Math.min(next, ftShade.follow(img, transform, seconds, now, put, ftShade.activeLight(view), x + loud.dx, y + loud.dy - jump, angle, scale));
    if (img.ftBend) next = Math.min(next, ftBend.follow(img, transform, x + loud.dx, y + loud.dy - jump, angle, scale, view.scale, now, put, view.pins));
  }
  if (view.transforms) {
    ftClip.place(view, view.transforms, view.pictures, put);
    view.transforms.clear();
  }
  return next;
}

// The browser draws a frame only when an avatar changes. A still avatar between blinks asks
// for none, so an OBS scene with resting friends costs next to nothing.
let frameRequested = false;
let wakeTimer = null;
// When the avatars next need drawing; frames before then are skipped. Events reset it.
let dueAt = 0;

function wake() {
  dueAt = 0;
  if (wakeTimer !== null) { clearTimeout(wakeTimer); wakeTimer = null; }
  if (!frameRequested) { frameRequested = true; requestAnimationFrame(frame); }
}

function frame(now) {
  frameRequested = false;
  // A frame that comes too early for a slow sway draws nothing, so the screen's own frame
  // rate, not a timer, keeps the sway even.
  if (now < dueAt - 4) {
    frameRequested = true;
    requestAnimationFrame(frame);
    return;
  }
  let next = Infinity;
  for (const [id, view] of shown) next = Math.min(next, animate(view, id, now));
  dueAt = next;
  // Anything sooner than about four frames away waits frame by frame; later, a timer.
  if (next - now < 64) {
    frameRequested = true;
    requestAnimationFrame(frame);
  } else if (next !== Infinity) {
    wakeTimer = setTimeout(wake, next - now - 16);
  }
}

async function reloadRoster() {
  const state = await (await fetch("/api/state")).json();
  if (LAYOUT) layout = (state.layouts || {})[LAYOUT] || {};
  speaking = new Set(state.speaking);
  readPresence(state.presence);
  for (const [k, v] of keyedPictures) previousKeyedPictures.set(k, v);
  keyedPictures = new Map();
  const next = new Map();
  known = new Set(state.participants.map((p) => p.fluxer_user_id));
  for (const p of state.participants) {
    if (!p.visible || (ONLY && !ONLY.has(p.fluxer_user_id)) || HIDE.has(p.fluxer_user_id)) continue;
    // People from a linked room carry the room's name in `via`.
    if ((ROOM === "local" && p.via !== undefined) || (ROOM === "linked" && p.via === undefined)) continue;
    try {
      next.set(p.fluxer_user_id, buildView(p, await manifestFor(p.avatar)));
    } catch (e) {
      console.warn("FluxTuber: skipping", p.fluxer_user_id, e);
    }
  }
  people = next;
  showPresent();
  freeUnusedPictures();
  resumeCostumes().catch(console.warn);
}

// Avatars are built anew on every roster change and on a reload, so costumes that are still
// on are put back from the server's list (docs/effects/SPEC.md §6.3).
async function resumeCostumes() {
  const worn = await (await fetch("/api/costumes")).json();
  if (!Array.isArray(worn)) return;
  for (const item of worn) {
    const view = people.get(item.fluxer_user_id);
    if (!view) continue;
    const extra = { seed: item.seed, hits: item.hits, params: item.params, target: view.name, input: item.input || "", costume: item.costume };
    ftEffects.resume(view.root, item.effect, extra, item.remaining_ms).catch(console.warn);
  }
}

function readPresence(p) {
  if (!p) return;
  presence = {
    active: Boolean(p.active),
    inVoice: new Set(p.in_voice || []),
    muted: new Set(p.muted || []),
    deafened: new Set(p.deafened || []),
    pictures: new Map(Object.entries(p.pictures || {})),
  };
}

// Views for people in voice who are not on the list, kept while their picture stays the same.
function strangerViews() {
  const next = new Map();
  if (!presence.active || !PICTURES) { strangers = next; return next; }
  for (const id of presence.inVoice) {
    const url = presence.pictures.get(id);
    if (known.has(id) || !url || (ONLY && !ONLY.has(id)) || HIDE.has(id)) continue;
    const old = strangers.get(id);
    next.set(id, old && old.url === url ? old : { url, view: buildView({ picture: url }, PICTURE_MANIFEST) });
  }
  strangers = next;
  return next;
}

function setMark(id, view) {
  const mark = presence.deafened.has(id) ? "deafened" : presence.muted.has(id) ? "muted" : "";
  if (mark === (view.root.dataset.mark || "")) return;
  if (mark) view.root.dataset.mark = mark;
  else delete view.root.dataset.mark;
}

// Puts on stage the people who are in voice (or everyone), in list order, with their marks.
function showPresent() {
  const next = new Map();
  for (const [id, view] of people) {
    if (SHOW_ALL || !presence.active || presence.inVoice.has(id)) next.set(id, view);
  }
  for (const [id, stranger] of strangerViews()) next.set(id, stranger.view);
  for (const [id, view] of next) setMark(id, view);
  const before = [...shown.values()];
  const after = [...next.values()];
  const same = before.length === after.length && after.every((view, i) => view === before[i]);
  shown = next;
  if (!same || stage.childElementCount !== after.length) {
    stage.replaceChildren(...[...next].map(([id, v]) => standIn(id, v)));
  }
  wake();
}

// What goes on stage for one person: their avatar, or its box on the layout (layout.js).
function standIn(id, view) {
  return ftLayout.standIn(view, layout && layout[id]);
}

function connect() {
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const socket = new WebSocket(`${proto}://${location.host}/ws?overlay=true`);
  socket.onmessage = (msg) => {
    const ev = JSON.parse(msg.data);
    if (ev.t === "snapshot") {
      speaking = new Set(ev.speaking);
      readPresence(ev.presence);
      moods = ev.moods || {};
      for (const [id, view] of people) ftExpressions.apply(view, moods[id]);
      showPresent();
    }
    if (ev.t === "mood") {
      const before = JSON.stringify(moods[ev.fluxer_user_id] || {});
      moods[ev.fluxer_user_id] = { expression: ev.expression, toggles: ev.toggles };
      const view = people.get(ev.fluxer_user_id);
      if (view) {
        ftExpressions.apply(view, moods[ev.fluxer_user_id]);
        // A change, not a repeat of the same mood, starts the mood jump.
        if (JSON.stringify(moods[ev.fluxer_user_id]) !== before) view.moodJumpAt = performance.now();
        wake();
      }
    }
    if (ev.t === "presence") { readPresence(ev); showPresent(); }
    if (ev.t === "roster") { manifests.clear(); reloadRoster().catch(console.warn); }
    if (ev.t === "effect") {
      const view = shown.get(ev.fluxer_user_id);
      if (view) ftEffects.play(view.root, ev.effect, ev.viewer, SHOW_NAMES, { seed: ev.seed, hits: ev.hits, params: ev.params, target: view.name, input: ev.input || "", costume: ev.costume }).catch(console.warn);
    }
    if (ev.t === "stop_effects") ftEffects.stopAll();
    if (ev.t === "costume_off") {
      const view = people.get(ev.fluxer_user_id);
      if (view) ftEffects.takeOff(view.root);
    }
    if (ev.t === "level") { levels.set(ev.fluxer_user_id, ev.level); wake(); }
    if (ev.t === "vowel") { vowels.set(ev.fluxer_user_id, ev.vowel); wake(); }
    if (ev.t === "face") { ftFace.heard(ev, performance.now()); wake(); }
    if (ev.t === "look") { ftFace.pointed(ev); wake(); }
    if (ev.t === "speaking") {
      if (ev.speaking) {
        speaking.add(ev.fluxer_user_id);
        const view = people.get(ev.fluxer_user_id);
        if (view) view.talkStartedAt = performance.now();
      } else {
        speaking.delete(ev.fluxer_user_id);
      }
      wake();
    }
  };
  // OBS keeps the page open for hours; reconnect quietly after a restart of the server.
  socket.onclose = () => setTimeout(connect, 2000);
}

if (MARKS) document.body.classList.add("marks");
connect();
wake();
