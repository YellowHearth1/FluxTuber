// Parts drawn only where their parent's picture is (`clip`), like a clipping mask in a drawing
// program. The clipped picture goes into a box that carries the parent's picture as a mask and
// moves exactly as the parent's picture does; inside it, the part is placed relative to the
// parent. Loaded before overlay.js.
"use strict";

const ftClip = (() => {
  // Puts a clipped part's picture into its own masked box on the avatar's canvas. Returns false
  // when the part can not be clipped (no parent picture, or a sprite sheet that shows one frame
  // of a bigger picture), so the caller draws it whole.
  function attach(canvas, img, part, parent) {
    if (!part.clip || !parent || !parent.image || (parent.sheet && parent.sheet.columns * parent.sheet.rows > 1)) {
      return false;
    }
    const box = document.createElement("div");
    box.className = "clip";
    // The mask is painted inside the box only, so the box takes the parent picture's size.
    box.style.cssText = "position:absolute;left:0;top:0;overflow:visible;transform-origin:0 0;"
      + "mask-repeat:no-repeat;-webkit-mask-repeat:no-repeat;mask-position:0 0;-webkit-mask-position:0 0";
    canvas.append(box);
    box.append(img);
    // Inside the box the part is placed by a whole matrix, so it turns about the box's corner.
    img.style.transformOrigin = "0 0";
    img.ftClip = { box, parent: parent.id };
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
  function place(view, transforms, pictures, put) {
    for (const { part, img } of view.parts) {
      if (!img || !img.ftClip) continue;
      const parentImg = pictures.get(img.ftClip.parent);
      const parentPart = parentImg && parentImg.ftPart;
      const shown = parentImg && parentImg.style.display !== "none" && parentImg.naturalWidth > 0;
      put(img.ftClip.box, "display", shown ? "block" : "none");
      if (!shown || !transforms.has(part.id) || !transforms.has(parentPart.id)) continue;
      const parentMatrix = matrixOf(transforms.get(parentPart.id), parentPart.pivot_x || 0, parentPart.pivot_y || 0);
      const own = matrixOf(transforms.get(part.id), part.pivot_x || 0, part.pivot_y || 0);
      const box = img.ftClip.box;
      put(box, "transform", parentMatrix.toString());
      put(img, "transform", parentMatrix.inverse().multiply(own).toString());
      const mask = `url("${parentImg.currentSrc || parentImg.src}")`;
      put(box, "maskImage", mask);
      put(box, "webkitMaskImage", mask);
      const size = `${parentImg.naturalWidth}px ${parentImg.naturalHeight}px`;
      put(box, "maskSize", size);
      put(box, "webkitMaskSize", size);
      put(box, "width", `${parentImg.naturalWidth}px`);
      put(box, "height", `${parentImg.naturalHeight}px`);
    }
  }

  return { attach, matrixOf, place };
})();

if (typeof module !== "undefined") module.exports = ftClip;
