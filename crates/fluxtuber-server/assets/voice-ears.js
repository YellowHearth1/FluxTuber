// Hears how loud each person in the Fluxer voice channel is and which vowel they make, for
// jumps and screams by loudness and for avatars with mouths drawn for vowels, the same way the
// microphone page hears the streamer (vowel-ear.js in mic-worklet.js on the browser's audio
// thread). voice.js hands it each person's audio track
// as LiveKit delivers it. Nothing is played: the sound goes into the measuring node only, and
// the element Chrome needs to start a remote track is muted. Channels whose sound is end-to-end
// encrypted are not listened to, as the page could not read them.
"use strict";

const ftVoiceEars = (() => {
  let context = null;
  let ready = null;
  // Fluxer ID → { node, source, element, recent, heard, level, levelAt }.
  const ears = new Map();

  async function start() {
    if (!ready) {
      context = new AudioContext();
      ready = (async () => {
        await context.audioWorklet.addModule("/assets/vowel-ear.js");
        await context.audioWorklet.addModule("/assets/mic-worklet.js");
      })();
    }
    await ready;
    if (context.state === "suspended") await context.resume().catch(() => {});
  }

  // Two frames in a row agree before the vowel changes, as on the microphone page, so one odd
  // frame does not flick the mouth.
  function heard(ear, formants) {
    const vowel = globalThis.ftVowelEar ? ftVowelEar.nearest(formants, null) : null;
    ear.recent = [...ear.recent.slice(-1), vowel];
    if (ear.recent.length === 2 && ear.recent[0] === ear.recent[1] && ear.recent[1] !== ear.heard) {
      ear.heard = ear.recent[1];
      return true;
    }
    return false;
  }

  // Loudness as 0 (−60 dB and below) to 1 (full scale), as the microphone page counts it.
  function loudness(rms) {
    const db = 20 * Math.log10(Math.max(rms || 0, 1e-6));
    return Math.min(1, Math.max(0, (db + 60) / 60));
  }

  // A new loudness worth sending: a fiftieth or more away from the last one sent, and not
  // sooner than LEVEL_GAP_MS after it, so a speaker sends at most 20 a second.
  const LEVEL_GAP_MS = 50;
  function louder(ear, rms, now) {
    const level = Math.round(loudness(rms) * 50) / 50;
    if (level === ear.level || now - ear.levelAt < LEVEL_GAP_MS) return false;
    ear.level = level;
    ear.levelAt = now;
    return true;
  }

  // Starts hearing one person's track; `told(vowel)` gets each change of vowel, `null` for
  // none, and `loud(level)` each change of loudness, 0 to 1.
  async function listen(id, mediaStreamTrack, told, loud) {
    forget(id);
    try {
      await start();
    } catch (e) {
      console.warn("FluxTuber: no audio measuring for vowels", e);
      return;
    }
    const stream = new MediaStream([mediaStreamTrack]);
    // Chrome starts the sound of a remote WebRTC track only once an element holds it.
    const element = new Audio();
    element.muted = true;
    element.srcObject = stream;
    element.play().catch(() => {});
    const source = context.createMediaStreamSource(stream);
    const node = new AudioWorkletNode(context, "ft-level");
    const ear = { node, source, element, recent: [], heard: null, level: 0, levelAt: 0 };
    node.port.onmessage = (e) => {
      if (ears.get(id) !== ear || !e.data) return;
      if (heard(ear, e.data.formants)) told(ear.heard);
      if (loud && louder(ear, e.data.rms, performance.now())) loud(ear.level);
    };
    source.connect(node);
    ears.set(id, ear);
  }

  function forget(id) {
    const ear = ears.get(id);
    if (!ear) return;
    ears.delete(id);
    ear.source.disconnect();
    ear.node.port.onmessage = null;
    ear.element.srcObject = null;
  }

  function stopAll() {
    for (const id of [...ears.keys()]) forget(id);
  }

  // The vowel last heard from a person, or null.
  function now(id) {
    const ear = ears.get(id);
    return ear ? ear.heard : null;
  }

  return { listen, forget, stopAll, now, listening: () => [...ears.keys()] };
})();
