// Sprite sheets in the overlay (docs/FORMAT.md, `sheet`): a part's picture holds its frames in
// a grid. Each frame is cut out once into its own picture, and the overlay shows one at a time,
// so a frame is drawn at its own size and the part's pivot sits inside it. Loaded before
// overlay.js; the timing functions also run in node for tools/overlay checks.
"use strict";

const ftSheets = (() => {
  const cut = new Map(); // picture address and grid → Promise<frame addresses>

  // Whether a part's sheet can be played; anything else shows the picture whole.
  function valid(sheet) {
    if (!sheet || typeof sheet !== "object") return false;
    const ok = (n, max) => Number.isInteger(n) && n >= 1 && n <= max;
    const rows = sheet.rows ?? 1;
    return ok(sheet.columns, 64) && ok(rows, 64) && sheet.columns * rows > 1;
  }

  function count(sheet) {
    return sheet.columns * (sheet.rows ?? 1);
  }

  // The frame to show `ms` after the part appeared.
  function index(sheet, ms) {
    const n = count(sheet);
    const fps = Number(sheet.fps) || 0;
    if (fps <= 0) return Math.min(n - 1, Math.max(0, sheet.frame | 0));
    const i = Math.floor((Math.max(0, ms) * fps) / 1000);
    return sheet.once ? Math.min(i, n - 1) : i % n;
  }

  // How many milliseconds after `ms` the frame changes next; Infinity when it never does.
  function nextChange(sheet, ms) {
    const fps = Number(sheet.fps) || 0;
    if (fps <= 0) return Infinity;
    const i = Math.floor((Math.max(0, ms) * fps) / 1000);
    if (sheet.once && i >= count(sheet) - 1) return Infinity;
    return Math.max(1, ((i + 1) * 1000) / fps - ms);
  }

  // The frames of a picture as their own addresses, in order. `source` gives the address to
  // cut from (for example one with the background removed).
  function frames(url, sheet, source) {
    const rows = sheet.rows ?? 1;
    const key = `${url}|${sheet.columns}x${rows}`;
    if (!cut.has(key)) cut.set(key, (async () => {
      const img = new Image();
      img.src = await source(url);
      await img.decode();
      const w = img.naturalWidth / sheet.columns;
      const h = img.naturalHeight / rows;
      const out = [];
      for (let r = 0; r < rows; r++) {
        for (let c = 0; c < sheet.columns; c++) {
          const canvas = document.createElement("canvas");
          canvas.width = Math.max(1, Math.round(w));
          canvas.height = Math.max(1, Math.round(h));
          canvas.getContext("2d").drawImage(img, c * w, r * h, w, h, 0, 0, canvas.width, canvas.height);
          const blob = await new Promise((done) => canvas.toBlob(done));
          out.push(URL.createObjectURL(blob));
        }
      }
      return out;
    })());
    return cut.get(key);
  }

  // Starts showing a part's sheet on its picture element: the element stays empty until the
  // frames are cut, then `play` puts the right one in. If cutting fails, `whole` shows the
  // picture as it is.
  function attach(img, url, sheet, source, wake, whole) {
    img.ftSheet = { url, sheet, frames: null, shown: -1, start: performance.now() };
    img.addEventListener("load", wake);
    frames(url, sheet, source).then(
      (list) => { img.ftSheet.frames = list; wake(); },
      () => { img.ftSheet = null; whole(); },
    );
  }

  // Shows the frame due at `now` while the part shows its own picture, and says when the next
  // frame is due (Infinity when none is).
  function play(img, appliedUrl, now) {
    const s = img.ftSheet;
    if (!s || !s.frames || appliedUrl !== s.url) return Infinity;
    const ms = now - s.start;
    const i = index(s.sheet, ms);
    if (i !== s.shown) {
      s.shown = i;
      img.src = s.frames[i];
    }
    return now + nextChange(s.sheet, ms);
  }

  // Starts a `restart` sheet from its first frame again, for a part that appears.
  function restart(img, now) {
    const s = img.ftSheet;
    if (!s || !s.sheet.restart) return;
    s.start = now;
    s.shown = -1;
  }

  // Puts the frame shown last back, for a part that shows its own picture again after an
  // expression or a costume; false when the picture is not this part's sheet.
  function restore(img, url) {
    const s = img.ftSheet;
    if (!s || s.url !== url) return false;
    if (s.frames) img.src = s.frames[Math.max(0, s.shown)];
    return true;
  }

  return { valid, count, index, nextChange, frames, attach, play, restart, restore };
})();

if (typeof module !== "undefined") module.exports = ftSheets;
