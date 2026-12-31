// Parts drawn only where their parent's picture is (`clip`), or where one of the other parts in
// `clip_to` is drawn, like a clipping mask in a drawing program; with `clip_invert` only where
// that picture is not. The clipped picture goes into a box that carries the mask's picture and
// moves exactly as that picture does; inside it, the part is placed relative to it. An inside-out
// mask is a box far larger than the picture, masked everywhere but where the picture is.
// Loaded before overlay.js.
"use strict";

const ftClip = (() => {
  // Puts a clipped part's picture into its own masked box on the avatar's canvas. Returns false
  // when the part can not be clipped (no parent picture, or a sprite sheet that shows one frame
  // of a bigger picture), so the caller draws it whole.
  function attach(canvas, img, part, parent, byId) {
    const usable = (m) => m && m.image && m.id !== part.id && !(m.sheet && m.sheet.columns * m.sheet.rows > 1);
    const wanted = part.clip_to && part.clip_to.length ? part.clip_to.map((id) => byId && byId.get(id)) : part.clip ? [parent] : [];
    const masks = wanted.filter(usable).map((m) => m.id);
    if (!masks.length) return false;
    const box = document.createElement("div");
    box.className = "clip";
    // The mask is painted inside the box only, so the box takes the parent picture's size.
    box.style.cssText = "position:absolute;left:0;top:0;overflow:visible;transform-origin:0 0;"
      + "mask-repeat:no-repeat;-webkit-mask-repeat:no-repeat;mask-position:0 0;-webkit-mask-position:0 0";
    canvas.append(box);
    box.append(img);
    // Inside the box the part is placed by a whole matrix, so it turns about the box's corner.
    img.style.transformOrigin = "0 0";
    img.ftClip = { box, masks, invert: part.clip_invert === true };
    return true;
  }

  // The whole transform of a picture as a matrix about the canvas's corner: its CSS transform
  // turns about its pivot, so the pivot is moved to the corner and back around it.
  function matrixOf(transform, pivotX, pivotY) {
    return new DOMMatrix(`translate(${pivotX}px, ${pivotY}px) ${transform || ""} translate(${-pivotX}px, ${-pivotY}px)`);
  }

  // Moves every clipped part's box with its parent's picture and places the part inside it.
  // `transforms` holds each part's transform for this frame by part id, `pictures` each part's
  // picture by id, and `put(el, prop, value)` writes a style only when it changes.
  // `room` is how far an inside-out mask reaches past its picture on every side, in its pixels.
  function place(view, transforms, pictures, put) {
    const canvas = (view.manifest && view.manifest.canvas) || { width: 1000, height: 1000 };
    const room = 2 * Math.max(canvas.width, canvas.height);
    for (const { part, img } of view.parts) {
      if (!img || !img.ftClip) continue;
      const { box, masks, invert } = img.ftClip;
      // The first mask part that shows now.
      const maskImg = masks.map((id) => pictures.get(id)).find((m) => m && m.style.display !== "none" && m.naturalWidth > 0 && transforms.has(m.ftPart.id));
      if (!transforms.has(part.id)) continue;
      const own = matrixOf(transforms.get(part.id), part.pivot_x || 0, part.pivot_y || 0);
      if (!maskImg) {
        // Nothing to clip to: an ordinary clip shows nothing, an inside-out one the whole part.
        put(box, "display", invert ? "block" : "none");
        if (invert) {
          put(box, "transform", "none");
          put(img, "transform", own.toString());
          for (const prop of ["maskImage", "webkitMaskImage"]) put(box, prop, "none");
        }
        continue;
      }
      put(box, "display", "block");
      const maskPart = maskImg.ftPart;
      const maskMatrix = matrixOf(transforms.get(maskPart.id), maskPart.pivot_x || 0, maskPart.pivot_y || 0);
      const w = maskImg.naturalWidth, h = maskImg.naturalHeight;
      const pad = invert ? room : 0;
      const boxMatrix = maskMatrix.translate(-pad, -pad);
      put(box, "transform", boxMatrix.toString());
      put(img, "transform", boxMatrix.inverse().multiply(own).toString());
      const url = `url("${maskImg.currentSrc || maskImg.src}")`;
      const mask = invert ? `${url}, linear-gradient(#000, #000)` : url;
      put(box, "maskImage", mask);
      put(box, "webkitMaskImage", mask);
      const size = invert ? `${w}px ${h}px, 100% 100%` : `${w}px ${h}px`;
      put(box, "maskSize", size);
      put(box, "webkitMaskSize", size);
      const at = invert ? `${pad}px ${pad}px, 0 0` : "0 0";
      put(box, "maskPosition", at);
      put(box, "webkitMaskPosition", at);
      put(box, "maskComposite", invert ? "exclude" : "add");
      put(box, "webkitMaskComposite", invert ? "xor" : "source-over");
      put(box, "width", `${w + 2 * pad}px`);
      put(box, "height", `${h + 2 * pad}px`);
    }
  }

  return { attach, matrixOf, place };
})();

if (typeof module !== "undefined") module.exports = ftClip;
