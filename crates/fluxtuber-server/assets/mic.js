// Microphone page: listens to a microphone in this browser and tells FluxTuber when the chosen
// person talks, for streaming without Fluxer voice. Loudness comes from mic-worklet.js on the
// audio thread; the page turns it into "talking" with a threshold and a hold time, and sends
// who talks, how loud and which vowel (mic-vowels.js) over the /api/mic socket. The server makes the person quiet when the
// socket closes, so a closed or frozen tab does not leave the avatar talking.
"use strict";

const $ = (id) => document.getElementById(id);
const store = (key, value) => localStorage.setItem(`fluxtuber-mic-${key}`, value);
const stored = (key) => localStorage.getItem(`fluxtuber-mic-${key}`);

let context = null;
let stream = null;
let socket = null;
let talking = false;
// Switched off by the streamer: the person shows as muted and does not talk.
let muted = false;
// Push-to-talk: the talk key is held, on this page or by a hotkey through the server.
let held = false;
const pushToTalk = () => $("mic-ptt").checked;
let lastLoud = 0;
let lastSent = 0;
// The person the last message spoke for, so a change of person can make the old one quiet.
let sentFor = "";

// The shortest gap between two loudness messages while talking.
const SEND_GAP_MS = 50;

// Loudness as 0 (−60 dB and below) to 1 (full scale).
function level(rms) {
  const db = 20 * Math.log10(Math.max(rms, 1e-6));
  return Math.min(1, Math.max(0, (db + 60) / 60));
}

function openSocket() {
  const proto = location.protocol === "https:" ? "wss" : "ws";
  socket = new WebSocket(`${proto}://${location.host}/api/mic`);
  const mine = socket;
  socket.onclose = () => {
    if (socket !== mine) return;
    socket = null;
    // The server is back after a restart: carry on while the microphone is still listening.
    if (context) {
      $("mic-status").textContent = t("errNetwork");
      setTimeout(() => { if (context && !socket) openSocket(); }, 2000);
    }
  };
  socket.onmessage = (e) => {
    let msg;
    try { msg = JSON.parse(e.data); } catch { return; }
    if (msg.t !== "mic_control" || msg.fluxer_user_id !== $("mic-who").value) return;
    if (typeof msg.hold === "boolean") setHeld(msg.hold);
    if (msg.mute) setMuted(msg.mute === "flip" ? !muted : msg.mute === "on");
  };
  socket.onopen = () => {
    if (!context) return;
    $("mic-status").textContent = t(muted ? "micMuted" : "micOn");
    // The server forgets a closed page, so tell it again after a reconnect.
    if (muted) send($("mic-who").value, false, 0);
  };
}

function send(person, on, loudness) {
  if (!person || !socket || socket.readyState !== WebSocket.OPEN) return;
  const off = muted && person === $("mic-who").value;
  const vowel = on ? ftMicVowels.now() : null;
  socket.send(JSON.stringify({ t: "mic", fluxer_user_id: person, speaking: on, level: on ? loudness : 0, muted: off, vowel }));
  lastSent = performance.now();
  sentFor = person;
}

// How far the voice is above the talking threshold, from 0 to 1: quiet talk lifts an avatar a
// little, shouting lifts it all the way.
function aboveThreshold(value) {
  const threshold = Number($("mic-threshold").value) / 100;
  return threshold >= 1 ? 0 : Math.min(1, Math.max(0, (value - threshold) / (1 - threshold)));
}

function setTalking(on, value = 0) {
  if (on === talking) return;
  talking = on;
  $("mic-talking").textContent = t(on ? "micTalking" : "micQuiet");
  send($("mic-who").value, on, aboveThreshold(value));
}

// Measuring the quiet, as the microphone in the program does (local_mic/quiet.rs): 3 seconds
// of silence, and the threshold goes 0.1 (6 dB) above the loudest sound heard, between 10 and 85.
const QUIET_MS = 3000;
let quiet = null;

function thresholdFor(loudest) {
  return Math.min(85, Math.max(10, Math.round((loudest + 0.1) * 100)));
}

function measureQuiet() {
  quiet = { loudest: 0, until: performance.now() + QUIET_MS };
  $("mic-quiet-measure").disabled = true;
  $("mic-quiet-status").textContent = t("micQuietListening");
}

function hearQuiet(value) {
  if (!quiet) return;
  quiet.loudest = Math.max(quiet.loudest, value);
  if (performance.now() < quiet.until) return;
  const pct = thresholdFor(quiet.loudest);
  quiet = null;
  $("mic-threshold").value = String(pct);
  store("threshold", String(pct));
  showSliders();
  $("mic-quiet-measure").disabled = !context;
  $("mic-quiet-status").textContent = t("micQuietDone").replace("{pct}", pct);
}

function onLevel({ rms, formants }) {
  const value = level(rms);
  hearQuiet(value);
  $("mic-bar").style.width = `${Math.round(value * 100)}%`;
  if (muted) return;
  const now = performance.now();
  const allowed = !pushToTalk() || held;
  if (allowed && value * 100 >= Number($("mic-threshold").value)) {
    lastLoud = now;
    setTalking(true, value);
  } else if (talking && (!allowed || now - lastLoud > Number($("mic-hold").value))) {
    setTalking(false);
  }
  const before = ftMicVowels.now();
  const vowel = ftMicVowels.hear(formants, talking);
  if (talking && (vowel !== before || now - lastSent >= SEND_GAP_MS)) send($("mic-who").value, true, aboveThreshold(value));
}

async function listDevices() {
  const select = $("mic-device");
  const wanted = stored("device") || "";
  const devices = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === "audioinput");
  select.replaceChildren(new Option(t("micDefault"), ""));
  for (const d of devices) {
    if (!d.deviceId || d.deviceId === "default") continue;
    select.append(new Option(d.label || d.deviceId.slice(0, 8), d.deviceId, false, d.deviceId === wanted));
  }
}

function setMuted(on) {
  muted = on;
  const button = $("mic-mute");
  button.textContent = t(on ? "micUnmute" : "micMute");
  button.setAttribute("aria-pressed", String(on));
  if (context) $("mic-status").textContent = t(on ? "micMuted" : "micOn");
  if (on) talking = false;
  $("mic-talking").textContent = t("micQuiet");
  send($("mic-who").value, false, 0);
}

// The talk key went down or up. Letting go stops the talking at once, without the hold time.
function setHeld(on) {
  held = on;
  $("mic-hold-button").setAttribute("aria-pressed", String(on));
  if (!on && talking) setTalking(false);
}

async function start() {
  await stop();
  if (!$("mic-who").value) {
    $("mic-status").textContent = t("micNobody");
    return;
  }
  try {
    const device = $("mic-device").value;
    stream = await navigator.mediaDevices.getUserMedia({
      audio: { deviceId: device ? { exact: device } : undefined, echoCancellation: false, autoGainControl: false, noiseSuppression: true },
    });
    context = new AudioContext();
    await context.audioWorklet.addModule("/assets/vowel-ear.js");
    await context.audioWorklet.addModule("/assets/mic-worklet.js");
    const node = new AudioWorkletNode(context, "ft-level");
    node.port.onmessage = (e) => onLevel(e.data);
    context.createMediaStreamSource(stream).connect(node);
    showDetails();
    openSocket();
    $("mic-start").hidden = true;
    $("mic-stop").hidden = false;
    $("mic-mute").hidden = false;
    $("mic-quiet-measure").disabled = false;
    await listDevices();
  } catch (e) {
    $("mic-status").textContent = `${t("micFailed")} ${e.message}`;
    await stop();
  }
}

// What the browser opened, for when the level looks wrong: the device, how often it measures
// and whether it cleans up the sound.
function showDetails() {
  const track = stream.getAudioTracks()[0];
  const set = track && track.getSettings ? track.getSettings() : {};
  const parts = [
    track && track.label ? track.label : t("micDefault"),
    `${context.sampleRate} Hz`,
    set.channelCount ? t("micChannels").replace("{n}", set.channelCount) : "",
    t(set.noiseSuppression ? "micNoiseOn" : "micNoiseOff"),
  ];
  $("mic-details").textContent = parts.filter(Boolean).join(" · ");
}

async function stop() {
  if (stream) for (const track of stream.getTracks()) track.stop();
  if (context) await context.close();
  stream = null;
  context = null;
  setTalking(false);
  if (socket) socket.close();
  socket = null;
  $("mic-bar").style.width = "0";
  $("mic-details").textContent = "";
  $("mic-start").hidden = false;
  $("mic-stop").hidden = true;
  $("mic-mute").hidden = true;
  quiet = null;
  $("mic-quiet-measure").disabled = true;
  muted = false;
  $("mic-mute").textContent = t("micMute");
  $("mic-mute").setAttribute("aria-pressed", "false");
}

function showSliders() {
  $("mic-threshold-label").textContent = `${t("micThreshold")}: ${$("mic-threshold").value}`;
  $("mic-hold-label").textContent = `${t("micHold")}: ${$("mic-hold").value} ${t("micMs")}`;
  $("mic-mark").style.left = `${$("mic-threshold").value}%`;
}

async function init() {
  ftTranslatePage();
  ftMicVowels.init();
  for (const key of ["threshold", "hold"]) {
    const input = $(`mic-${key}`);
    if (stored(key)) input.value = stored(key);
    input.addEventListener("input", () => { store(key, input.value); showSliders(); });
  }
  showSliders();
  const state = await (await fetch("/api/state")).json();
  const who = $("mic-who");
  for (const p of state.participants) {
    who.append(new Option(`${p.display_name} (${p.fluxer_user_id})`, p.fluxer_user_id, false, p.fluxer_user_id === stored("who")));
  }
  who.addEventListener("change", () => {
    if (sentFor && sentFor !== who.value) send(sentFor, false, 0);
    talking = false;
    $("mic-talking").textContent = t("micQuiet");
    store("who", who.value);
  });
  $("mic-device").addEventListener("change", () => { store("device", $("mic-device").value); if (context) start(); });
  $("mic-start").addEventListener("click", start);
  $("mic-stop").addEventListener("click", stop);
  $("mic-mute").addEventListener("click", () => setMuted(!muted));
  $("mic-quiet-measure").addEventListener("click", measureQuiet);
  const ptt = $("mic-ptt");
  ptt.checked = stored("ptt") === "1";
  const showPtt = () => { $("mic-hold-button").hidden = !ptt.checked; };
  showPtt();
  ptt.addEventListener("change", () => { store("ptt", ptt.checked ? "1" : "0"); showPtt(); setHeld(false); });
  const holdButton = $("mic-hold-button");
  holdButton.addEventListener("pointerdown", () => setHeld(true));
  for (const ev of ["pointerup", "pointerleave", "pointercancel"]) holdButton.addEventListener(ev, () => { if (held) setHeld(false); });
  // M (the key, whatever the keyboard layout) switches the microphone while this page has the
  // keyboard, but not while typing or choosing in a list.
  document.addEventListener("keydown", (e) => {
    const busy = e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement;
    if (e.code === "KeyM" && context && !busy && !e.ctrlKey && !e.altKey && !e.metaKey) setMuted(!muted);
  });
  // Closing the page must not leave the avatar talking. The server does it too when the socket
  // closes; this is quicker.
  window.addEventListener("pagehide", () => { if (talking) send($("mic-who").value, false, 0); });
  if (navigator.mediaDevices) await listDevices().catch(() => {});
}

init();
