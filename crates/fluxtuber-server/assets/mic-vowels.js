// The vowel part of the microphone page: turns the formants mic-worklet.js hears into the vowel
// sent with the talk (for avatars with mouths drawn for vowels), and lets the streamer store
// their own F1 and F2 for each vowel: press a vowel, say it long, and the page keeps the middle
// of what it heard. Stored in this browser only.
"use strict";

const ftMicVowels = (() => {
  const KEY = "fluxtuber-mic-vowels";
  // Frames of one vowel stored at a time: about a second of voice.
  const FRAMES = 40;
  // How long the page waits for the voice while storing a vowel.
  const WAIT_MS = 8000;
  let mine = {};
  let recent = [];
  let heard = null;
  let storing = null;

  try {
    mine = JSON.parse(localStorage.getItem(KEY) || "{}") || {};
  } catch {
    mine = {};
  }

  const $ = (id) => document.getElementById(id);
  const name = (v) => t(`vowel_${v}`);

  function show() {
    $("mic-heard").textContent = heard ? `${t("micHeard")}: ${name(heard)}` : t("micHeardNone");
  }

  function showStored() {
    for (const button of $("mic-vowel-buttons").children) {
      button.classList.toggle("done", Boolean(mine[button.dataset.vowel]));
    }
    $("mic-vowels-reset").hidden = Object.keys(mine).length === 0;
  }

  function finish(message) {
    if (storing) clearTimeout(storing.timer);
    storing = null;
    $("mic-vowel-status").textContent = message;
    showStored();
  }

  function store(vowel) {
    if (storing) clearTimeout(storing.timer);
    storing = { vowel, frames: [], timer: setTimeout(() => finish(t("micVowelNoVoice")), WAIT_MS) };
    $("mic-vowel-status").textContent = t("micVowelSay").replace("{v}", name(vowel));
  }

  // One frame from the audio thread while the page listens. Returns the vowel heard now, or null.
  // A vowel counts once two frames in a row agree, so one odd frame does not flick the mouth.
  function hear(formants, talking) {
    if (!talking) {
      recent = [];
      if (heard !== null) { heard = null; show(); }
      return null;
    }
    if (storing && formants) {
      storing.frames.push(formants);
      if (storing.frames.length >= FRAMES) {
        const vowel = storing.vowel;
        mine[vowel] = ftVowelEar.middle(storing.frames);
        localStorage.setItem(KEY, JSON.stringify(mine));
        finish(t("micVowelStored").replace("{v}", name(vowel)));
      }
    }
    recent = [...recent.slice(-1), ftVowelEar.nearest(formants, mine)];
    if (recent.length === 2 && recent[0] === recent[1] && recent[1] !== heard) {
      heard = recent[1];
      show();
    }
    return heard;
  }

  function init() {
    const box = $("mic-vowel-buttons");
    for (const v of ftVowelEar.VOWELS) {
      const button = document.createElement("button");
      button.dataset.vowel = v;
      button.textContent = name(v);
      button.addEventListener("click", () => store(v));
      box.append(button);
    }
    $("mic-vowels-reset").addEventListener("click", () => {
      mine = {};
      localStorage.removeItem(KEY);
      finish(t("micVowelsCleared"));
    });
    show();
    showStored();
  }

  return { hear, init, now: () => heard };
})();
