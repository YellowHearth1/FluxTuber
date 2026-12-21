// Animated pictures (GIF, WebP, APNG) in the overlay under ?gif=restart and ?gif=once: start
// from the first frame each time a picture appears, and with "once" stop on the last frame.
// The browser starts a picture again only for a new address, so each start gets a fresh
// object URL for bytes fetched once.
"use strict";

const ftAnimation = (() => {
  const bytes = new Map(); // picture address → Promise<Blob>
  const lasts = new Map(); // picture address → Promise<{ ms, still } | null>

  // Whether a picture address names a file kind that can be animated.
  function isAnimated(url) {
    const path = new URLSearchParams(url.split("?")[1] || "").get("path") || url;
    return /\.(gif|webp|apng)$/i.test(path);
  }

  function blob(url) {
    if (!bytes.has(url)) bytes.set(url, fetch(url).then((r) => r.blob()));
    return bytes.get(url);
  }

  function typeOf(url, b) {
    if (b.type) return b.type;
    const path = new URLSearchParams(url.split("?")[1] || "").get("path") || url;
    if (/\.gif$/i.test(path)) return "image/gif";
    if (/\.webp$/i.test(path)) return "image/webp";
    return "image/apng";
  }

  // How long one play lasts and a picture of its last frame, read with the browser's own
  // decoder; null where the browser has none (the picture then just starts again).
  function lastFrame(url) {
    if (!lasts.has(url)) {
      lasts.set(url, blob(url).then(async (b) => {
        if (typeof ImageDecoder === "undefined") return null;
        const decoder = new ImageDecoder({ data: await b.arrayBuffer(), type: typeOf(url, b) });
        try {
          await decoder.tracks.ready;
          const count = decoder.tracks.selectedTrack.frameCount;
          let micros = 0;
          let last = null;
          for (let i = 0; i < count; i++) {
            const { image } = await decoder.decode({ frameIndex: i });
            micros += image.duration || 0;
            if (last) last.close();
            last = image;
          }
          const canvas = document.createElement("canvas");
          canvas.width = last.displayWidth;
          canvas.height = last.displayHeight;
          canvas.getContext("2d").drawImage(last, 0, 0);
          last.close();
          const still = await new Promise((done) => canvas.toBlob(done, "image/png"));
          return { ms: micros / 1000, still: URL.createObjectURL(still) };
        } finally {
          decoder.close();
        }
      }).catch(() => null));
    }
    return lasts.get(url);
  }

  // Starts `img.ftAnimated` from its first frame; with `once`, swaps in the last frame when
  // one play is over. A later start or another picture cancels the pending swap.
  function start(img, once) {
    const url = img.ftAnimated;
    const ticket = (img.ftTicket || 0) + 1;
    img.ftTicket = ticket;
    const current = () => img.ftAnimated === url && img.ftTicket === ticket;
    blob(url).then((b) => {
      if (!current()) return;
      if (img.ftRestartUrl) URL.revokeObjectURL(img.ftRestartUrl);
      img.ftRestartUrl = URL.createObjectURL(b);
      img.src = img.ftRestartUrl;
      if (!once) return;
      lastFrame(url).then((info) => {
        if (info) setTimeout(() => { if (current()) img.src = info.still; }, info.ms);
      });
    }, () => {});
  }

  return { isAnimated, start };
})();

if (typeof module !== "undefined") module.exports = ftAnimation;
