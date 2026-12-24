// Runs on the browser's audio thread for the microphone page: every 1024 samples (about 21 ms at
// 48 kHz) it sends the loudness of them as an RMS value and, when there is some sound, the two
// formants vowel-ear.js hears in them, so the page keeps measuring even in a background tab.
// vowel-ear.js is loaded into this thread first.
"use strict";

// Quieter than this (RMS) is no voice, so no formants are looked for.
const VOICE_RMS = 0.003;

class FtLevel extends AudioWorkletProcessor {
  constructor() {
    super();
    this.frame = new Float32Array(1024);
    this.count = 0;
  }

  process(inputs) {
    const channel = inputs[0] && inputs[0][0];
    if (channel) {
      for (let i = 0; i < channel.length; i++) {
        this.frame[this.count++] = channel[i];
        if (this.count === this.frame.length) this.send();
      }
    }
    return true;
  }

  send() {
    let sum = 0;
    for (const v of this.frame) sum += v * v;
    const rms = Math.sqrt(sum / this.frame.length);
    const ear = globalThis.ftVowelEar;
    const formants = ear && rms >= VOICE_RMS ? ear.formants(this.frame, sampleRate) : null;
    this.port.postMessage({ rms, formants });
    this.count = 0;
  }
}

registerProcessor("ft-level", FtLevel);
