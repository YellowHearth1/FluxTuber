// Microphone page: listens to a microphone in this browser and tells FluxTuber when the chosen
// person talks, for streaming without Fluxer voice. Loudness comes from mic-worklet.js on the
// audio thread; the page turns it into "talking" with a threshold and a hold time, and sends a
// change with POST /api/speaking.
"use strict";

const $ = (id) => document.getElementById(id);
const store = (key, value) => localStorage.setItem(`fluxtuber-mic-${key}`, value);
const stored = (key) => localStorage.getItem(`fluxtuber-mic-${key}`);

let context = null;
let stream = null;
let talking = false;
let lastLoud = 0;

// Loudness as 0 (−60 dB and below) to 1 (full scale).
function level(rms) {
  const db = 20 * Math.log10(Math.max(rms, 1e-6));
  return Math.min(1, Math.max(0, (db + 60) / 60));
}

async function send(on) {
  const person = $("mic-who").value;
  if (!person) return;
  try {
    await fetch("/api/speaking", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ fluxer_user_id: person, speaking: on }),
      keepalive: true,
    });
  } catch (_) {
    $("mic-status").textContent = t("errNetwork");
  }
}

function setTalking(on) {
  if (on === talking) return;
  talking = on;
  $("mic-talking").textContent = t(on ? "micTalking" : "micQuiet");
  send(on);
}

function onLevel(rms) {
  const value = level(rms);
  $("mic-bar").style.width = `${Math.round(value * 100)}%`;
  const now = performance.now();
  if (value * 100 >= Number($("mic-threshold").value)) {
    lastLoud = now;
    setTalking(true);
  } else if (talking && now - lastLoud > Number($("mic-hold").value)) {
    setTalking(false);
  }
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
    await context.audioWorklet.addModule("/assets/mic-worklet.js");
    const node = new AudioWorkletNode(context, "ft-level");
    node.port.onmessage = (e) => onLevel(e.data);
    context.createMediaStreamSource(stream).connect(node);
    $("mic-status").textContent = t("micOn");
    $("mic-start").hidden = true;
    $("mic-stop").hidden = false;
    await listDevices();
  } catch (e) {
    $("mic-status").textContent = `${t("micFailed")} ${e.message}`;
    await stop();
  }
}

async function stop() {
  if (stream) for (const track of stream.getTracks()) track.stop();
  if (context) await context.close();
  stream = null;
  context = null;
  setTalking(false);
  $("mic-bar").style.width = "0";
  $("mic-start").hidden = false;
  $("mic-stop").hidden = true;
}

function showSliders() {
  $("mic-threshold-label").textContent = `${t("micThreshold")}: ${$("mic-threshold").value}`;
  $("mic-hold-label").textContent = `${t("micHold")}: ${$("mic-hold").value} ${t("micMs")}`;
  $("mic-mark").style.left = `${$("mic-threshold").value}%`;
}

async function init() {
  ftTranslatePage();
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
  who.addEventListener("change", () => { setTalking(false); store("who", who.value); });
  $("mic-device").addEventListener("change", () => { store("device", $("mic-device").value); if (context) start(); });
  $("mic-start").addEventListener("click", start);
  $("mic-stop").addEventListener("click", stop);
  // Closing the page must not leave the avatar talking.
  window.addEventListener("pagehide", () => { if (talking) send(false); });
  if (navigator.mediaDevices) await listDevices().catch(() => {});
}

init();
