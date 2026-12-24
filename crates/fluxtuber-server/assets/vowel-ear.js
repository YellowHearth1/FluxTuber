// Hears which vowel a voice makes, for the microphone page. Each frame of sound gets its two
// lowest resonances of the mouth (formants, F1 and F2) from a linear prediction of the voice,
// and the vowel is the one whose usual F1 and F2 are nearest. The page can store the streamer's
// own F1 and F2 for each vowel, which works far better than the defaults. Pure functions: loaded
// into the audio thread by mic-worklet.js, into the page by mic.html, and run in node checks.
"use strict";

const ftVowelEar = (() => {
  // The vowels, as written in avatar files.
  const VOWELS = ["a", "i", "u", "e", "o"];
  // Usual F1 and F2 in Hz, between a grown man's and a grown woman's voice.
  const DEFAULTS = { a: [760, 1150], i: [290, 2350], u: [330, 880], e: [540, 1850], o: [580, 880] };
  // The voice is looked at at about this rate: formants of vowels lie below 3500 Hz.
  const RATE = 12000;
  // How many past samples the prediction uses; 12 finds about five resonances at 12 kHz.
  const ORDER = 12;
  // A frame further than this from every vowel (in the natural log of F1 and F2) is no vowel.
  const FURTHEST = 0.45;

  // The voice taken down to about 12 kHz (the average of each run of samples), with its higher
  // tones lifted a little, as a prediction of speech wants, and a smooth window on top.
  function prepared(samples, rate) {
    const step = Math.max(1, Math.round(rate / RATE));
    const n = Math.floor(samples.length / step);
    const x = new Float64Array(n);
    for (let i = 0; i < n; i++) {
      let sum = 0;
      for (let j = 0; j < step; j++) sum += samples[i * step + j];
      x[i] = sum / step;
    }
    for (let i = n - 1; i > 0; i--) x[i] -= 0.9 * x[i - 1];
    for (let i = 0; i < n; i++) x[i] *= 0.54 - 0.46 * Math.cos((2 * Math.PI * i) / Math.max(n - 1, 1));
    return { x, rate: rate / step };
  }

  // The prediction's numbers (Levinson-Durbin over the frame's autocorrelation), or null for
  // silence.
  function predictor(x) {
    const r = new Float64Array(ORDER + 1);
    for (let k = 0; k <= ORDER; k++) for (let i = k; i < x.length; i++) r[k] += x[i] * x[i - k];
    if (!(r[0] > 1e-9)) return null;
    r[0] *= 1.0001;
    let a = new Float64Array(ORDER + 1);
    a[0] = 1;
    let error = r[0];
    for (let i = 1; i <= ORDER; i++) {
      let acc = r[i];
      for (let j = 1; j < i; j++) acc += a[j] * r[i - j];
      const k = -acc / error;
      const next = a.slice();
      for (let j = 1; j < i; j++) next[j] = a[j] + k * a[i - j];
      next[i] = k;
      a = next;
      error *= 1 - k * k;
    }
    return a;
  }

  // F1 and F2 in Hz of one frame of samples at `rate`, or null when there is no clear voice:
  // the peaks of the prediction's curve, looked at every 10 Hz.
  function formants(samples, rate) {
    const { x, rate: r } = prepared(samples, rate);
    const a = predictor(x);
    if (!a) return null;
    const peaks = [];
    let before = -Infinity, at = -Infinity;
    for (let hz = 150; hz <= 3500; hz += 10) {
      const w = (2 * Math.PI * hz) / r;
      let re = 0, im = 0;
      for (let j = 0; j <= ORDER; j++) {
        re += a[j] * Math.cos(w * j);
        im -= a[j] * Math.sin(w * j);
      }
      const height = -Math.log(re * re + im * im);
      if (at > before && at >= height) peaks.push(hz - 10);
      before = at;
      at = height;
    }
    const f1 = peaks.find((hz) => hz >= 200 && hz <= 1100);
    const f2 = f1 && peaks.find((hz) => hz > f1 + 150 && hz <= 3000);
    return f2 ? [f1, f2] : null;
  }

  // The vowel nearest to F1 and F2, by the streamer's own `mine` where stored, else the
  // defaults; null when none is near enough.
  function nearest(f, mine) {
    if (!f) return null;
    let best = null, bestDistance = FURTHEST;
    for (const v of VOWELS) {
      const [t1, t2] = (mine && mine[v]) || DEFAULTS[v];
      const d = Math.hypot(Math.log(f[0] / t1), Math.log(f[1] / t2));
      if (d < bestDistance) [best, bestDistance] = [v, d];
    }
    return best;
  }

  // The middle F1 and the middle F2 of many frames, for storing one vowel of the streamer's.
  function middle(frames) {
    if (!frames.length) return null;
    const mid = (list) => list.sort((p, q) => p - q)[Math.floor(list.length / 2)];
    return [mid(frames.map((f) => f[0])), mid(frames.map((f) => f[1]))];
  }

  return { VOWELS, DEFAULTS, formants, nearest, middle };
})();

globalThis.ftVowelEar = ftVowelEar;
if (typeof module !== "undefined") module.exports = ftVowelEar;
