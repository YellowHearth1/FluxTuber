// Which talking mouth shows. A mouth drawn for one vowel (`vowel` on a part, docs/FORMAT.md)
// takes the place of the plain talking mouth while the microphone page hears that vowel, and a
// scream mouth takes the place of both while the avatar screams. Loaded before overlay.js;
// pure functions, also run in node checks.
"use strict";

const ftMouths = (() => {
  // The vowels this avatar has mouths for, and whether it has a plain talking mouth too.
  // Worked out once per avatar and kept on its view.
  function mouths(view) {
    if (!view.vowelMouths) {
      const drawn = new Set();
      let plain = false;
      for (const { part } of view.parts) {
        if (part.vowel) drawn.add(part.vowel);
        else if (part.mouth === "open" && (part.scream || "any") === "any") plain = true;
      }
      view.vowelMouths = { drawn, plain };
    }
    return view.vowelMouths;
  }

  // Whether the scream mouth shows: while the avatar screams, if it has one. Without one the
  // talking mouth stays.
  function screams(view, screaming) {
    if (view.canScream === undefined) view.canScream = view.parts.some(({ part }) => part.scream === "open");
    return screaming && view.canScream;
  }

  // Which vowel's mouth shows now, or null for none. A vowel the avatar has no mouth for, or
  // talk with no vowel heard (Fluxer voice), shows the plain talking mouth; an avatar drawn
  // only with vowel mouths then shows its "a" mouth, or its first one.
  function pick(view, talking, heard) {
    if (!talking) return null;
    const { drawn, plain } = mouths(view);
    if (heard && drawn.has(heard)) return heard;
    if (plain || drawn.size === 0) return null;
    return drawn.has("a") ? "a" : [...drawn][0];
  }

  // Whether one part of the chain may show while `picked` is the vowel shown and the avatar
  // screams with a scream mouth of its own: a vowel mouth only for its own vowel, a plain
  // talking mouth only while no vowel mouth shows, and neither while the scream mouth does.
  function shows(part, picked, screaming) {
    if (part.vowel) return part.vowel === picked && !screaming;
    return !((picked || screaming) && part.mouth === "open" && (part.scream || "any") === "any");
  }

  return { screams, pick, shows };
})();

if (typeof module !== "undefined") module.exports = ftMouths;
