// The guest's own microphone on the guest page (docs/instance-voice/DESIGN.md §6): loudness is
// measured here, on the guest's device, by mic-worklet.js, and only "talking or not" and a
// loudness step from 0 to 15 go to the streamer over /guest/ws. No sound leaves this device.
"use strict";

(function () {
  const $ = (id) => document.getElementById(id);
  const store = (key, value) => localStorage.setItem(`fluxtuber-guest-mic-${key}`, value);
  const stored = (key) => localStorage.getItem(`fluxtuber-guest-mic-${key}`);

  // Talking ends this long after the voice drops below the threshold.
  const HOLD_MS = 250;
  // The shortest gap between two loudness frames while talking.
  const SEND_GAP_MS = 100;
  // While talking, the page says so again at least this often: the room takes silence as
  // gone quiet after 2 s.
  const KEEP_MS = 1000;
  const PING_MS = 20000;
  const STEPS = 15;

  let context = null;
  let stream = null;
  let socket = null;
  let talking = false;
  let muted = false;
  let lastLoud = 0;
  let lastSent = 0;
  let lastStep = -1;
  let ping = null;
  let retry = 1000;

  // Loudness as 0 (−60 dB and below) to 1 (full scale).
  function level(rms) {
    const db = 20 * Math.log10(Math.max(rms, 1e-6));
    return Math.min(1, Math.max(0, (db + 60) / 60));
  }

  function threshold() {
    return Number($("guest-mic-threshold").value) / 100;
  }

  function step(value) {
    const t0 = threshold();
    const above = t0 >= 1 ? 0 : Math.min(1, Math.max(0, (value - t0) / (1 - t0)));
    return Math.round(above * STEPS);
  }

  function say(key) {
    $("guest-mic-status").textContent = t(key);
  }

  function send(frame) {
    if (!socket || socket.readyState !== WebSocket.OPEN) return;
    socket.send(JSON.stringify(frame));
    lastSent = performance.now();
  }

  function openSocket() {
    const proto = location.protocol === "https:" ? "wss" : "ws";
    socket = new WebSocket(`${proto}://${location.host}/guest/ws`);
    const mine = socket;
    socket.onopen = () => {
      retry = 1000;
      say(muted ? "guestMicMuted" : "guestMicOn");
      if (muted) send({ t: "mute", on: true });
    };
    socket.onmessage = (e) => {
      let msg;
      try { msg = JSON.parse(e.data); } catch { return; }
      if (msg.t === "status" && msg.standing !== "member") {
        stop();
        say("guestMicOut");
      } else if (msg.t === "status" && msg.mics === false) {
        stop();
        say("guestMicOff");
      }
    };
    socket.onclose = () => {
      if (socket !== mine) return;
      socket = null;
      if (!context) return;
      say("guestMicLost");
      setTimeout(() => { if (context && !socket) openSocket(); }, retry);
      retry = Math.min(retry * 2, 30000);
    };
  }

  function setTalking(on, value) {
    if (on === talking) return;
    talking = on;
    $("guest-mic-talking").textContent = t(on ? "micTalking" : "micQuiet");
    lastStep = on ? step(value) : 0;
    send({ t: "sp", on, lv: lastStep });
  }

  function onLevel({ rms }) {
    const value = level(rms);
    $("guest-mic-bar").style.width = `${Math.round(value * 100)}%`;
    if (muted) return;
    const now = performance.now();
    if (value >= threshold()) {
      lastLoud = now;
      setTalking(true, value);
    } else if (talking && now - lastLoud > HOLD_MS) {
      setTalking(false, 0);
    }
    if (talking && now - lastSent >= SEND_GAP_MS) {
      const s = step(value);
      if (s !== lastStep || now - lastSent >= KEEP_MS) {
        lastStep = s;
        send({ t: "sp", on: true, lv: s });
      }
    }
  }

  function setMuted(on) {
    muted = on;
    $("guest-mic-mute").textContent = t(on ? "micUnmute" : "micMute");
    $("guest-mic-mute").setAttribute("aria-pressed", String(on));
    if (on) {
      talking = false;
      $("guest-mic-talking").textContent = t("micQuiet");
    }
    send({ t: "mute", on });
    if (context) say(on ? "guestMicMuted" : "guestMicOn");
  }

  async function start() {
    await stop();
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: false, autoGainControl: false, noiseSuppression: true },
      });
      context = new AudioContext();
      await context.audioWorklet.addModule("/assets/mic-worklet.js");
      const node = new AudioWorkletNode(context, "ft-level");
      node.port.onmessage = (e) => onLevel(e.data);
      context.createMediaStreamSource(stream).connect(node);
      openSocket();
      ping = setInterval(() => send({ t: "ping" }), PING_MS);
      $("guest-mic-start").hidden = true;
      $("guest-mic-stop").hidden = false;
      $("guest-mic-mute").hidden = false;
    } catch (e) {
      $("guest-mic-status").textContent = `${t("micFailed")} ${e.message}`;
      await stop();
    }
  }

  async function stop() {
    if (talking) send({ t: "sp", on: false, lv: 0 });
    talking = false;
    if (ping) clearInterval(ping);
    ping = null;
    if (stream) for (const track of stream.getTracks()) track.stop();
    const was = context;
    context = null;
    stream = null;
    if (was) await was.close();
    if (socket) socket.close();
    socket = null;
    $("guest-mic-bar").style.width = "0";
    $("guest-mic-start").hidden = false;
    $("guest-mic-stop").hidden = true;
    $("guest-mic-mute").hidden = true;
    muted = false;
  }

  function showThreshold() {
    $("guest-mic-threshold-label").textContent = `${t("micThreshold")}: ${$("guest-mic-threshold").value}`;
    $("guest-mic-mark").style.left = `${$("guest-mic-threshold").value}%`;
  }

  const input = $("guest-mic-threshold");
  if (stored("threshold")) input.value = stored("threshold");
  input.addEventListener("input", () => { store("threshold", input.value); showThreshold(); });
  showThreshold();
  $("guest-mic-start").addEventListener("click", start);
  $("guest-mic-stop").addEventListener("click", () => { stop(); say("guestMicStopped"); });
  $("guest-mic-mute").addEventListener("click", () => setMuted(!muted));
  window.addEventListener("pagehide", () => { if (talking) send({ t: "sp", on: false, lv: 0 }); });
})();
