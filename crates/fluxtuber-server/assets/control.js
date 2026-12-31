// Control page: participants, avatars, the OBS link and test buttons.
// User-supplied text is only ever put into the page with textContent, never as HTML.
"use strict";

const $ = (id) => document.getElementById(id);
let avatars = [];
let speaking = new Set();
// Fluxer ID → the expression and toggles the avatar shows now; Fluxer ID → participant.
let moods = {};
const people = new Map();

async function api(method, path, body, contentType = "application/json") {
  let response;
  try {
    response = await fetch(path, {
      method,
      headers: body === undefined ? {} : { "Content-Type": contentType },
      body: body === undefined ? undefined : contentType === "application/json" ? JSON.stringify(body) : body,
    });
  } catch (_) {
    throw new Error(t("errNetwork"));
  }
  if (!response.ok) {
    let info = {};
    try { info = await response.json(); } catch (_) { /* not JSON */ }
    if (info.error === "bad_avatar_file") throw new Error(t("errBadFile"));
    if (info.error && FT_TEXTS.en["err_" + info.error]) {
      const detail = typeof info.picture === "string" ? ` ${info.picture}` : "";
      throw new Error(t("err_" + info.error) + detail);
    }
    throw new Error(info.message || response.statusText);
  }
  return response.status === 204 ? null : response.json();
}

function showError(err) {
  $("error").textContent = err ? `${t("errorPrefix")}: ${err.message}` : "";
}

function avatarSelect(selected) {
  const select = document.createElement("select");
  select.setAttribute("aria-label", t("avatar"));
  for (const a of avatars) {
    const option = document.createElement("option");
    option.value = a.id;
    option.textContent = a.name;
    option.selected = a.id === selected;
    select.append(option);
  }
  return select;
}

// Open "Remove background" panels by avatar id, kept across re-renders so a roster update
// from elsewhere does not throw away settings being tried out.
const chromaPanels = new Map();

function renderAvatars() {
  const list = $("avatars");
  list.replaceChildren();
  for (const a of avatars) {
    const li = document.createElement("li");
    const kind = a.kind === "rig" ? t("kindRig") : t("kindFrames");
    const notes = [kind];
    if (a.builtin) notes.push(t("builtin"));
    if (a.chroma_key) notes.push(t("chromaOn"));
    const title = document.createElement("span");
    title.textContent = `${a.name} (${notes.join(", ")}) `;
    li.append(title);
    if (!a.builtin) {
      const toggle = document.createElement("button");
      toggle.textContent = t("chromaButton");
      toggle.setAttribute("aria-expanded", String(chromaPanels.has(a.id)));
      toggle.addEventListener("click", () => {
        if (chromaPanels.has(a.id)) chromaPanels.delete(a.id); else chromaPanels.set(a.id, ftChromaPanel(a));
        renderAvatars();
      });
      li.append(toggle);
      if (chromaPanels.has(a.id)) li.append(chromaPanels.get(a.id));
    }
    list.append(li);
  }
  const current = $("new-avatar").value;
  $("new-avatar").replaceWith(Object.assign(avatarSelect(current || "example-rig"), { id: "new-avatar" }));
}

function talkButton(p) {
  const button = document.createElement("button");
  button.textContent = t("holdToTalk");
  const set = (value) => api("POST", "/api/speaking", { fluxer_user_id: p.fluxer_user_id, speaking: value }).catch(showError);
  button.addEventListener("pointerdown", () => set(true));
  for (const ev of ["pointerup", "pointerleave", "pointercancel"]) button.addEventListener(ev, () => set(false));
  // Keyboard users: Space or Enter held down works the same way.
  button.addEventListener("keydown", (e) => { if ((e.key === " " || e.key === "Enter") && !e.repeat) set(true); });
  button.addEventListener("keyup", (e) => { if (e.key === " " || e.key === "Enter") set(false); });
  return button;
}

// The avatar's expression and toggles, switched at once on every OBS scene. Empty for avatars
// that have none, so a live update can always replace it.
function moodBox(p) {
  const box = document.createElement("div");
  box.className = "row moods";
  const avatar = avatars.find((a) => a.id === p.avatar);
  if (!avatar) return box;
  const mood = moods[p.fluxer_user_id] || {};
  const person = encodeURIComponent(p.fluxer_user_id);
  const send = (method, path, body) => api(method, path, body).then(() => showError(null), showError);
  if ((avatar.expressions || []).length) {
    const label = document.createElement("label");
    const select = document.createElement("select");
    const choices = [["", t("moodAsDrawn")], ...avatar.expressions.map((e) => [e.name, e.label || e.name])];
    for (const [value, text] of choices) {
      select.append(new Option(text, value, false, (mood.expression || "") === value));
    }
    select.addEventListener("change", () =>
      send("PUT", `/api/people/${person}/expression`, { expression: select.value || null }));
    label.append(t("moodExpression"), " ", select);
    box.append(label);
  }
  for (const toggle of avatar.toggles || []) {
    const label = document.createElement("label");
    const check = document.createElement("input");
    check.type = "checkbox";
    check.checked = Array.isArray(mood.toggles) ? mood.toggles.includes(toggle.name) : toggle.on;
    check.addEventListener("change", () =>
      send("POST", `/api/people/${person}/toggles/${encodeURIComponent(toggle.name)}`, { on: check.checked }));
    label.append(check, " ", toggle.label || toggle.name);
    box.append(label);
  }
  return box;
}

function renderPeople(participants) {
  const box = $("people");
  box.replaceChildren();
  people.clear();
  $("empty").hidden = participants.length > 0;
  for (const p of participants) {
    people.set(p.fluxer_user_id, p);
    const row = document.createElement("div");
    row.className = "participant" + (speaking.has(p.fluxer_user_id) ? " talking" : "");
    row.dataset.id = p.fluxer_user_id;
    const info = document.createElement("div");
    const who = document.createElement("div");
    who.className = "who";
    who.textContent = p.display_name;
    const id = document.createElement("div");
    id.className = "muted";
    id.textContent = `${t("fluxerId")}: ${p.fluxer_user_id}`;
    info.append(who, id);

    const controls = document.createElement("div");
    controls.className = "row";
    const select = avatarSelect(p.avatar);
    select.addEventListener("change", () => save({ ...p, avatar: select.value }));
    const label = document.createElement("label");
    const visible = document.createElement("input");
    visible.type = "checkbox";
    visible.checked = p.visible;
    visible.addEventListener("change", () => save({ ...p, visible: visible.checked }));
    label.append(visible, " ", t("visible"));
    const remove = document.createElement("button");
    remove.className = "danger";
    remove.textContent = t("remove");
    remove.addEventListener("click", async () => {
      if (!confirm(t("removeConfirm"))) return;
      try { await api("DELETE", `/api/participants/${p.fluxer_user_id}`); showError(null); } catch (e) { showError(e); }
    });
    controls.append(select, label, talkButton(p));
    // The person's avatars to switch between are ticked in the program; here one button steps.
    if ((p.wardrobe || []).length > 1) {
      const next = document.createElement("button");
      next.textContent = t("nextAvatar");
      next.addEventListener("click", () =>
        api("POST", `/api/people/${p.fluxer_user_id}/avatar/next`, {}).then(() => showError(null), showError));
      controls.append(next);
    }
    controls.append(remove);
    row.append(info, controls, moodBox(p));
    box.append(row);
  }
}

async function save(p) {
  try {
    await api("PUT", `/api/participants/${encodeURIComponent(p.fluxer_user_id)}`, {
      display_name: p.display_name, avatar: p.avatar, visible: p.visible,
    });
    showError(null);
    return true;
  } catch (e) {
    showError(e);
    return false;
  }
}

async function refresh() {
  try {
    avatars = await api("GET", "/api/avatars");
    const state = await api("GET", "/api/state");
    speaking = new Set(state.speaking);
    moods = state.moods || {};
    renderAvatars();
    renderPeople(state.participants);
    ftRedeems.rosterChanged(state.participants);
  } catch (e) {
    showError(e);
  }
}

function connectEvents() {
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const socket = new WebSocket(`${proto}://${location.host}/ws`);
  socket.onmessage = (msg) => {
    const ev = JSON.parse(msg.data);
    if (ev.t === "roster") refresh();
    if (ev.t === "speaking") {
      if (ev.speaking) speaking.add(ev.fluxer_user_id); else speaking.delete(ev.fluxer_user_id);
      const row = document.querySelector(`.participant[data-id="${CSS.escape(ev.fluxer_user_id)}"]`);
      if (row) row.classList.toggle("talking", ev.speaking);
    }
    if (ev.t === "mood") {
      moods[ev.fluxer_user_id] = { expression: ev.expression, toggles: ev.toggles };
      const row = document.querySelector(`.participant[data-id="${CSS.escape(ev.fluxer_user_id)}"]`);
      const p = people.get(ev.fluxer_user_id);
      if (row && p) row.querySelector(".moods").replaceWith(moodBox(p));
    }
  };
  socket.onclose = () => setTimeout(connectEvents, 2000);
}

// Sends the picked files to the importer: one file as it is, several packed into one zip.
async function importFiles(files) {
  if (files.length === 0) return;
  const result = $("import-result");
  result.replaceChildren();
  const main = files.find((f) => /\.(fluxtuber|pngremix|save|kra|ora|psd|xml)$/i.test(f.name)) || files[0];
  const name = main.name.replace(/\.[^.]*$/, "");
  try {
    let body;
    if (files.length === 1) {
      body = await files[0].arrayBuffer();
    } else {
      const packed = [];
      for (const f of files) packed.push({ name: f.name, bytes: new Uint8Array(await f.arrayBuffer()) });
      body = ftZipStored(packed);
    }
    const reply = await api("POST", `/api/import?name=${encodeURIComponent(name)}`, body,
      "application/x-fluxtuber-import");
    showError(null);
    const done = document.createElement("p");
    done.textContent = t("importDone");
    result.append(done);
    showFoundParts(result, reply.parts || []);
    offerShrink(result, reply);
    if (reply.warnings.length) {
      const list = document.createElement("ul");
      for (const w of reply.warnings) {
        const item = document.createElement("li");
        item.textContent = w.detail ? `${t("warn_" + w.code)} (${w.detail})` : t("warn_" + w.code);
        list.append(item);
      }
      result.append(list);
    }
  } catch (e) {
    showError(e);
  }
  $("upload").value = "";
}

// A very big imported canvas (for example a drawing made at 4K by accident) is heavy for OBS;
// one button shrinks the whole avatar to 1080 pixels on its longer side.
const SHRINK_ABOVE = 2160;
const SHRINK_TO = 1080;
function offerShrink(result, reply) {
  const c = reply.canvas;
  if (!c || Math.max(c.width, c.height) <= SHRINK_ABOVE) return;
  const line = document.createElement("p");
  line.textContent = `${c.width} × ${c.height}. ${t("importBig")} `;
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = t("importShrink");
  button.addEventListener("click", async () => {
    button.disabled = true;
    try {
      const done = await api("POST", `/api/avatars/${encodeURIComponent(reply.id)}/shrink`, { side: SHRINK_TO });
      line.textContent = `${t("importShrunk")} ${done.after.width} × ${done.after.height}.`;
    } catch (e) {
      button.disabled = false;
      showError(e);
    }
  });
  line.append(button);
  result.append(line);
}

// What the import found in a layered drawing: the roles guessed from the layer names, the
// swaying parts, and what is still missing (src/report.rs in fluxtuber-import).
function showFoundParts(result, parts) {
  if (!parts.length) return;
  const list = document.createElement("ul");
  const line = (text) => {
    const item = document.createElement("li");
    item.textContent = text;
    list.append(item);
  };
  line(t("importParts") + parts.length);
  const roles = ["mouth_open", "mouth_closed", "scream", "eyes_open", "eyes_closed", "mic_off", "sound_off"];
  for (const role of roles) {
    const names = parts.filter((p) => p.role === role).map((p) => p.name);
    if (names.length) line(`${t("role_" + role)}: ${names.join(", ")}`);
  }
  const swaying = parts.filter((p) => p.sways).map((p) => p.name);
  if (swaying.length) line(`${t("importSways")}: ${swaying.join(", ")}`);
  if (!parts.some((p) => p.role === "mouth_open")) line(t("importNoMouth"));
  if (!parts.some((p) => p.role === "eyes_closed")) line(t("importNoBlink"));
  result.append(list);
}

// "Start with my computer": a .desktop file in the XDG autostart folder (src/autostart.rs).
function showAutostart(view) {
  const section = $("autostart-section");
  section.hidden = !view.available;
  if (!view.available) return;
  const status = view.status;
  $("autostart-on").checked = status.on && status.ours;
  $("autostart-on").disabled = status.on && !status.ours;
  let note = "";
  if (status.on && !status.ours) note = t("autostartForeign");
  else if (status.on && !status.current) note = t("autostartOutdated");
  else if (status.on) note = t("autostartDone");
  $("autostart-note").textContent = note;
}

function setupAutostart() {
  api("GET", "/api/autostart").then(showAutostart).catch(showError);
  $("autostart-on").addEventListener("change", () => {
    const box = $("autostart-on");
    box.disabled = true;
    api("PUT", "/api/autostart", { on: box.checked })
      .then((view) => { showError(null); showAutostart(view); })
      .catch((err) => {
        showError(err);
        return api("GET", "/api/autostart").then(showAutostart);
      })
      .catch(showError);
  });
}

function setup() {
  ftTranslatePage();
  for (const el of document.querySelectorAll("[data-t-placeholder]")) el.placeholder = t(el.dataset.tPlaceholder);
  $("lang").value = ftLanguage();
  // The drawing template's layer names follow the page's language, its size the picked stream.
  const templateLink = () => {
    const side = $("template-side").value;
    const simple = $("template-simple").checked;
    $("template-link").href = `/api/drawing-template?lang=${ftLanguage()}&side=${side}&simple=${simple}`;
    $("template-link").download = `fluxtuber-template${simple ? "-simple" : ""}-${side}.ora`;
  };
  templateLink();
  $("template-side").addEventListener("change", templateLink);
  $("template-simple").addEventListener("change", templateLink);
  $("lang").addEventListener("change", () => { localStorage.setItem("fluxtuber-lang", $("lang").value); location.reload(); });

  // The voice key lets the OBS page listen to the Fluxer voice channel, so it is part of the link.
  $("obs-url").value = `${location.origin}/overlay`;
  api("GET", "/api/fluxer")
    .then((fluxer) => { $("obs-url").value = `${location.origin}/overlay?voice=${encodeURIComponent(fluxer.voice_key)}`; })
    .catch(showError);
  $("copy-obs").addEventListener("click", async () => {
    await navigator.clipboard.writeText($("obs-url").value);
    $("copy-obs").textContent = t("copied");
    setTimeout(() => { $("copy-obs").textContent = t("copy"); }, 1500);
  });
  $("copy-ai").addEventListener("click", () => navigator.clipboard.writeText(t("aiDescription")));

  $("add-example").addEventListener("click", () =>
    save({ fluxer_user_id: "1", display_name: t("exampleName"), avatar: "example-rig", visible: true }));

  $("add-form").addEventListener("submit", (e) => {
    e.preventDefault();
    // A number for someone on your own Fluxer server, or number@server for anyone else.
    const id = $("new-id").value.trim().toLowerCase();
    const name = $("new-name").value.trim();
    if (!/^[0-9]{1,20}(@[a-z0-9.-]+(:[0-9]{1,5})?)?$/.test(id)) return showError(new Error(t("errNumber")));
    if (!name) return showError(new Error(t("errName")));
    save({ fluxer_user_id: id, display_name: name, avatar: $("new-avatar").value, visible: true })
      .then((ok) => { if (ok) { $("new-id").value = ""; $("new-name").value = ""; } });
  });

  $("upload").addEventListener("change", () => importFiles([...$("upload").files]));

  ftRedeems.setup();
  setupAutostart();
  refresh();
  connectEvents();
}

setup();
