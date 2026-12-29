// Listens to the Fluxer voice channel and tells the server who is speaking.
//
// Runs only when the overlay address has ?voice=<key> (the FluxTuber settings copy it into the
// OBS address). The server hands this page the LiveKit grant of the FluxTuber bot; the page joins
// the room with the official LiveKit client, never plays a sound, and reports LiveKit's
// "active speakers" back, and, where the channel is not end-to-end encrypted, how loud each
// speaker is and the vowel they make (voice-ears.js). Every overlay then animates from the usual event stream.
"use strict";

(function () {
  const key = new URLSearchParams(location.search).get("voice");
  if (!key) return;

  const LIVEKIT_SCRIPT = "/assets/vendor/livekit-client.umd.js";
  const SOCKET_RETRY_MS = 3000;
  const REJOIN_DELAY_MS = 5000;

  let socket = null;
  let room = null;
  let botId = null;
  let speakingNow = new Set();
  let liveKitLoaded = null;
  // voice-ears.js, when the page loaded it: a top-level const is no property of the window.
  const ears = typeof ftVoiceEars === "object" ? ftVoiceEars : null;

  function send(message) {
    if (socket && socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
  }

  function loadLiveKit() {
    if (!liveKitLoaded) {
      liveKitLoaded = new Promise((resolve, reject) => {
        if (window.LivekitClient) return resolve(window.LivekitClient);
        const script = document.createElement("script");
        script.src = LIVEKIT_SCRIPT;
        script.onload = () => resolve(window.LivekitClient);
        script.onerror = () => { liveKitLoaded = null; reject(new Error("LiveKit script")); };
        document.head.append(script);
      });
    }
    return liveKitLoaded;
  }

  // Fluxer names LiveKit participants user_<id>_<connection>, and stage speakers m:<id>
  // (Fluxer's voice documentation). The fluxer.user_id attribute wins when present.
  function fluxerId(participant) {
    const fromAttribute = participant.attributes && participant.attributes["fluxer.user_id"];
    if (fromAttribute && /^\d+$/.test(fromAttribute)) return fromAttribute;
    const match = /^user_(\d+)_/.exec(participant.identity) || /^m:(\d+)$/.exec(participant.identity);
    return match ? match[1] : null;
  }

  // Whether someone is still in the room: LiveKit can send a list of speakers a moment after
  // one of them left, which would open their mouth again for good.
  function present(participant) {
    const people = room && room.remoteParticipants;
    return !people || typeof people.has !== "function" || people.has(participant.identity);
  }

  function report(speakers) {
    const next = new Set();
    for (const participant of speakers) {
      if (!present(participant)) continue;
      const id = fluxerId(participant);
      if (id && id !== botId) next.add(id);
    }
    for (const id of next) {
      if (speakingNow.has(id)) continue;
      send({ t: "speaking", fluxer_user_id: id, speaking: true });
      // The vowel heard so far goes along, as the server forgets it when someone stops.
      const vowel = ears ? ears.now(id) : null;
      if (vowel) send({ t: "vowel", fluxer_user_id: id, vowel });
    }
    for (const id of speakingNow) {
      if (!next.has(id)) send({ t: "speaking", fluxer_user_id: id, speaking: false });
    }
    speakingNow = next;
  }

  async function leave() {
    const old = room;
    room = null;
    report([]);
    if (ears) ears.stopAll();
    if (old) await old.disconnect();
  }

  async function join(grant) {
    await leave();
    botId = grant.bot_user_id;
    let LK;
    try {
      LK = await loadLiveKit();
    } catch (e) {
      console.warn("FluxTuber: the LiveKit client did not load", e);
      return;
    }
    // No adaptive stream or dynacast: the page shows no video and plays no audio. Remote audio
    // tracks are subscribed (LiveKit only reports speakers one is subscribed to) but never
    // attached to an element, so nothing reaches OBS's audio mixer.
    const current = new LK.Room({ adaptiveStream: false, dynacast: false });
    room = current;
    current.on(LK.RoomEvent.ActiveSpeakersChanged, (speakers) => {
      if (room === current) report(speakers);
    });
    // Each person's sound, for their loudness and the vowel their mouth shows; not for
    // encrypted channels.
    if (!grant.encrypted && ears) {
      current.on(LK.RoomEvent.TrackSubscribed, (track, _publication, participant) => {
        const id = fluxerId(participant);
        if (room !== current || track.kind !== "audio" || !id || id === botId) return;
        ears.listen(
          id,
          track.mediaStreamTrack,
          (vowel) => { if (room === current) send({ t: "vowel", fluxer_user_id: id, vowel }); },
          (level) => { if (room === current) send({ t: "level", fluxer_user_id: id, level }); },
        );
      });
      current.on(LK.RoomEvent.TrackUnsubscribed, (track, _publication, participant) => {
        const id = fluxerId(participant);
        if (id && track.kind === "audio") ears.forget(id);
      });
    }
    // Someone who leaves while speaking gets no new list of speakers from LiveKit, so their
    // mouth would stay open: they stop here.
    current.on(LK.RoomEvent.ParticipantDisconnected, (participant) => {
      const id = fluxerId(participant);
      if (room !== current || !id || !speakingNow.has(id)) return;
      speakingNow.delete(id);
      send({ t: "speaking", fluxer_user_id: id, speaking: false });
    });
    current.on(LK.RoomEvent.Disconnected, () => {
      if (room !== current) return;
      room = null;
      report([]);
      setTimeout(() => send({ t: "regrant" }), REJOIN_DELAY_MS);
    });
    try {
      await current.connect(grant.endpoint, grant.token, { autoSubscribe: true });
    } catch (e) {
      console.warn("FluxTuber: could not join the voice room", e);
      if (room === current) {
        room = null;
        setTimeout(() => send({ t: "regrant" }), REJOIN_DELAY_MS);
      }
    }
  }

  function connect() {
    const scheme = location.protocol === "https:" ? "wss" : "ws";
    socket = new WebSocket(`${scheme}://${location.host}/ws/voice?key=${encodeURIComponent(key)}`);
    socket.onmessage = (event) => {
      let message;
      try {
        message = JSON.parse(event.data);
      } catch {
        return;
      }
      if (message.t === "grant") join(message);
      else if (message.t === "no_grant") leave();
      // "standby": another overlay listens already; this one takes over when it closes.
    };
    socket.onclose = () => {
      leave();
      setTimeout(connect, SOCKET_RETRY_MS);
    };
  }

  connect();
})();
