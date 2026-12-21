// Runs on the browser's audio thread for the microphone page: sends the loudness of the last
// 20 ms or so as an RMS value, so the page keeps measuring even in a background tab.
"use strict";

class FtLevel extends AudioWorkletProcessor {
  constructor() {
    super();
    this.sum = 0;
    this.count = 0;
  }

  process(inputs) {
    const channel = inputs[0] && inputs[0][0];
    if (channel) {
      for (let i = 0; i < channel.length; i++) this.sum += channel[i] * channel[i];
      this.count += channel.length;
      // 1024 samples are about 21 ms at 48 kHz.
      if (this.count >= 1024) {
        this.port.postMessage(Math.sqrt(this.sum / this.count));
        this.sum = 0;
        this.count = 0;
      }
    }
    return true;
  }
}

registerProcessor("ft-level", FtLevel);
