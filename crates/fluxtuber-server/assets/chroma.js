// Chroma key: turns pixels close to a background colour transparent.
// Used by the overlay to draw avatars and by the control page to preview the settings.
// The avatar file keeps the original pictures; docs/FORMAT.md describes the `chroma_key` fields.
"use strict";

// BT.709 colour difference coefficients: Cb and Cr of an RGB colour in 0..1, centred on 0.5.
function ftChroma(r, g, b) {
  return [
    -0.114572 * r - 0.385428 * g + 0.5 * b + 0.5,
    0.5 * r - 0.454153 * g - 0.045847 * b + 0.5,
  ];
}

// Brightness weights of the same standard, used to grey out leftover background tint.
const FT_LUMA = [0.2126, 0.7152, 0.0722];
// Keeps a zero-width edge from dividing by zero; far below one step of an 8-bit colour.
const FT_MIN_EDGE = 1e-4;
// A key colour whose chroma is closer than this to grey (white paper, black, grey) has no hue
// to compare, so plain RGB distance is used instead and shadows are not keyed.
const FT_NEUTRAL_CHROMA = 0.05;
// Stretches RGB distance (0..1 after dividing by the cube diagonal) so the default similarity
// of 0.4 removes colours within about 4% of a white, grey or black key: uneven paper goes,
// pale skin and light shading stay.
const FT_NEUTRAL_SCALE = 10;

function ftParseColor(hex) {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex || "");
  if (!m) return null;
  return [parseInt(m[1], 16) / 255, parseInt(m[2], 16) / 255, parseInt(m[3], 16) / 255];
}

function ftClamp01(x) {
  return x < 0 ? 0 : x > 1 ? 1 : x;
}

// Background in shadow keeps its hue but loses colour strength. Colours along the key's hue
// down to this share of its strength count as the key itself, so shadows are removed too while
// grey, black and white (no hue at all) stay well away from it.
const FT_SHADOW_SHARE = 0.6;

// Returns how far each colour is from the key, measured in units of the key's colour strength
// for coloured keys, and in stretched RGB distance for white, grey or black keys.
function ftDistanceFrom(rgb) {
  const [keyCb, keyCr] = ftChroma(rgb[0], rgb[1], rgb[2]);
  const kx = keyCb - 0.5;
  const ky = keyCr - 0.5;
  const strength = Math.hypot(kx, ky);
  if (strength < FT_NEUTRAL_CHROMA) {
    const scale = FT_NEUTRAL_SCALE / Math.sqrt(3);
    return { neutral: true, of: (r, g, b) => Math.hypot(r - rgb[0], g - rgb[1], b - rgb[2]) * scale };
  }
  const ux = kx / strength;
  const uy = ky / strength;
  return {
    neutral: false,
    of: (r, g, b) => {
      const [cb, cr] = ftChroma(r, g, b);
      const px = cb - 0.5;
      const py = cr - 0.5;
      // Nearest point on the ray that starts at FT_SHADOW_SHARE of the key and runs outwards.
      const along = Math.max(px * ux + py * uy, FT_SHADOW_SHARE * strength);
      return Math.hypot(px - along * ux, py - along * uy) / strength;
    },
  };
}

// Changes RGBA pixels (a Uint8ClampedArray, as in ImageData.data) in place.
function ftApplyChromaKey(pixels, key) {
  const rgb = ftParseColor(key.color);
  if (!rgb) return;
  const distance = ftDistanceFrom(rgb);
  const similarity = key.similarity;
  const smoothness = Math.max(key.smoothness, FT_MIN_EDGE);
  const spill = Math.max(key.spill, FT_MIN_EDGE);
  for (let i = 0; i < pixels.length; i += 4) {
    if (pixels[i + 3] === 0) continue;
    const r = pixels[i] / 255;
    const g = pixels[i + 1] / 255;
    const b = pixels[i + 2] / 255;
    const beyond = distance.of(r, g, b) - similarity;
    // Smoothstep gives a soft edge without a hard ring where the fade starts.
    const t = ftClamp01(beyond / smoothness);
    pixels[i + 3] = Math.round(pixels[i + 3] * t * t * (3 - 2 * t));
    const keep = distance.neutral ? 1 : ftClamp01(beyond / spill);
    if (keep < 1) {
      const grey = FT_LUMA[0] * r + FT_LUMA[1] * g + FT_LUMA[2] * b;
      pixels[i] = Math.round((grey + (r - grey) * keep) * 255);
      pixels[i + 1] = Math.round((grey + (g - grey) * keep) * 255);
      pixels[i + 2] = Math.round((grey + (b - grey) * keep) * 255);
    }
  }
}

// Draws an image with the key applied and returns its pixels as a canvas.
// `maxSide` shrinks big pictures for quick previews; 0 keeps the full size.
function ftKeyedCanvas(image, key, maxSide = 0) {
  const scale = maxSide > 0 ? Math.min(1, maxSide / Math.max(image.naturalWidth, image.naturalHeight)) : 1;
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
  canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
  if (key) {
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height);
    ftApplyChromaKey(data.data, key);
    ctx.putImageData(data, 0, 0);
  }
  return canvas;
}

function ftLoadImage(url) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error(`could not load ${url}`));
    img.src = url;
  });
}

// Loads a picture, applies the key and returns an object URL of the result (a PNG).
async function ftKeyedImageUrl(url, key) {
  const canvas = ftKeyedCanvas(await ftLoadImage(url), key);
  const blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!blob) throw new Error("could not encode the keyed picture");
  return URL.createObjectURL(blob);
}

if (typeof module !== "undefined") module.exports = { ftApplyChromaKey, ftChroma, ftParseColor };
