// Scene layouts (`?layout=name`): a person with a place stands in a box whose bottom middle is
// at that place, as a share of the scene, sized against ?size. Effects move the avatar inside
// the box, so they never fight the place. Loaded before overlay.js.
"use strict";

const ftLayout = (() => {
  // The element to put on stage for a view: the view's own avatar without a place, else its
  // box, moved to the place.
  function standIn(view, place) {
    if (!place) return view.root;
    if (!view.placeBox) {
      view.placeBox = document.createElement("div");
      view.placeBox.className = "place";
    }
    const box = view.placeBox;
    box.style.left = `${place.x * 100}%`;
    box.style.top = `${place.y * 100}%`;
    box.style.transform = `translate(-50%, -100%) scale(${place.size || 1})`;
    if (view.root.parentNode !== box) box.append(view.root);
    return box;
  }

  return { standIn };
})();
