// Checks what the overlay's Fluxer voice listener (voice.js) tells the server, with a stubbed
// LiveKit room and socket; no browser needed.
//
// Usage: node tools/overlay/voice_room_check.js crates/fluxtuber-server/assets
const vm = require("vm");
const fs = require("fs");
const path = require("path");

const sent = [];
const sockets = [];
function FakeSocket() { this.readyState = 1; this.send = (m) => sent.push(JSON.parse(m)); sockets.push(this); }
FakeSocket.OPEN = 1;
const rooms = [];
class Room {
  constructor() { this.handlers = {}; this.remoteParticipants = new Map(); rooms.push(this); }
  on(event, fn) { (this.handlers[event] ||= []).push(fn); return this; }
  emit(event, ...args) { for (const fn of this.handlers[event] || []) fn(...args); }
  async connect() {}
  async disconnect() {}
}
const RoomEvent = {};
for (const name of ["ActiveSpeakersChanged", "TrackSubscribed", "TrackUnsubscribed", "ParticipantDisconnected", "Disconnected"]) RoomEvent[name] = name;
const ctx = {
  location: { search: "?voice=key", protocol: "http:", host: "x" }, URLSearchParams,
  WebSocket: FakeSocket, setTimeout: () => 0, console, JSON, Set, Map, Promise, Object,
  LivekitClient: { Room, RoomEvent },
};
ctx.window = ctx;
vm.createContext(ctx);
// The page loads voice-ears.js first, as a script whose top-level const is no property of the
// window; a stand-in of the same kind here.
vm.runInContext(`const ftVoiceEars = { heard: [], now: (id) => id === "5" ? "o" : null,
  listen(id, track, told, loud) { this.heard.push(id); told("a"); loud(0.5); }, forget() {}, stopAll() {} };`, ctx);
vm.runInContext(fs.readFileSync(path.join(process.argv[2], "voice.js"), "utf8"), ctx);

const say = (label, got, want) => {
  const a = JSON.stringify(got), b = JSON.stringify(want);
  console.log((a === b ? "ok  " : "FAIL") + " " + label + ": " + a);
  if (a !== b) process.exitCode = 1;
};
const person = (id) => ({ identity: `user_${id}_1`, attributes: {} });

(async () => {
  sockets[0].onmessage({ data: JSON.stringify({ t: "grant", bot_user_id: "900", endpoint: "ws://lk", token: "t", encrypted: false }) });
  await new Promise((r) => setImmediate(r));
  const room = rooms[0];
  const take = () => sent.splice(0);
  room.remoteParticipants.set("user_5_1", person(5));
  room.remoteParticipants.set("user_6_1", person(6));
  room.emit("TrackSubscribed", { kind: "audio", mediaStreamTrack: {} }, {}, person(6));
  say("the ears hear a new speaker", take(), [{ t: "vowel", fluxer_user_id: "6", vowel: "a" }, { t: "level", fluxer_user_id: "6", level: 0.5 }]);
  room.emit("ActiveSpeakersChanged", [person(5), { identity: "user_900_1", attributes: {} }]);
  say("speaking, with the vowel heard so far, and never the bot", take(),
    [{ t: "speaking", fluxer_user_id: "5", speaking: true }, { t: "vowel", fluxer_user_id: "5", vowel: "o" }]);
  room.remoteParticipants.delete("user_5_1");
  room.emit("ParticipantDisconnected", person(5));
  say("leaving while speaking stops", take(), [{ t: "speaking", fluxer_user_id: "5", speaking: false }]);
  room.emit("ActiveSpeakersChanged", [person(5)]);
  say("a late list does not bring back someone who left", take(), []);
  room.emit("ActiveSpeakersChanged", [person(6)]);
  say("someone still there starts", take(), [{ t: "speaking", fluxer_user_id: "6", speaking: true }]);
  room.emit("Disconnected");
  say("the room going away stops everyone", take(), [{ t: "speaking", fluxer_user_id: "6", speaking: false }]);
})();
