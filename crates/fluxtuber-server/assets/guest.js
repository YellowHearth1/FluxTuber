// The guest pages of the public door: an invite link (/join/TOKEN) and where a signed-in
// guest stands (/guest). Both are the same page; the address says which.
"use strict";

(function () {
  const $ = (id) => document.getElementById(id);

  function problem(code) {
    const text = t("guestErr_" + code);
    $("guest-problem").textContent = text === "guestErr_" + code ? t("guestErr_server") : text;
    $("guest-problem").hidden = false;
  }

  async function join(token) {
    const reply = await fetch("/guest/api/invite/" + encodeURIComponent(token));
    if (!reply.ok) {
      problem(reply.status === 429 ? "slow_down" : "server");
      return;
    }
    const invite = await reply.json();
    if (!invite.ok) {
      problem(invite.reason);
      return;
    }
    if (!invite.ready) {
      problem("not_ready");
      return;
    }
    $("guest-invite").value = token;
    $("guest-label").textContent = invite.label;
    $("guest-label").hidden = !invite.label;
    $("guest-join").hidden = false;
  }

  async function standing() {
    const reply = await fetch("/guest/api/me");
    if (reply.status === 401) {
      $("guest-nothing").hidden = false;
      return;
    }
    if (!reply.ok) {
      problem("server");
      return;
    }
    const me = await reply.json();
    const name = me.name || "";
    const say = {
      member: t("guestMember"),
      waiting: t("guestWaiting"),
      banned: t("guestErr_banned"),
      outside: t("guestOutside"),
    }[me.standing] || "";
    $("guest-standing").textContent = say.replace("{name}", name);
    $("guest-leave").textContent = me.standing === "waiting" ? t("guestCancel") : t("guestLeave");
    $("guest-leave").hidden = me.standing !== "member" && me.standing !== "waiting";
    $("guest-avatar").hidden = me.standing !== "member";
    // The host may take no guest microphones; then the page says so instead.
    $("guest-mic").hidden = me.standing !== "member" || me.mics === false;
    $("guest-mic-off").hidden = me.standing !== "member" || me.mics !== false;
    showAvatar(me.avatar);
    $("guest-share").hidden = me.standing !== "member";
    $("guest-share-on").checked = me.share_linked !== false;
    $("guest-in").hidden = false;
    document.dispatchEvent(new CustomEvent("ft-standing", { detail: me }));
    if (me.standing === "waiting") setTimeout(standing, 10000);
  }

  function showAvatar(avatar) {
    const line = $("guest-avatar-state");
    if (!avatar) {
      line.textContent = t("guestAvatarNone");
      return;
    }
    const say = { pending: "guestAvatarPending", shown: "guestAvatarShown", refused: "guestAvatarRefused" };
    line.textContent = t(say[avatar.review] || "guestAvatarNone").replace("{name}", avatar.name || "");
  }

  async function sendAvatar() {
    const file = $("guest-avatar-file").files[0];
    if (!file) return;
    $("guest-avatar-send").disabled = true;
    $("guest-problem").hidden = true;
    try {
      const reply = await fetch("/guest/avatar", {
        method: "PUT",
        headers: { "Content-Type": "application/x-fluxtuber" },
        body: file,
      });
      if (!reply.ok) {
        const why = reply.status === 413 ? "too_big" : reply.status === 429 ? "slow_down"
          : reply.status === 422 ? "bad_avatar" : "server";
        problem(why);
        return;
      }
      await standing();
    } finally {
      $("guest-avatar-send").disabled = false;
    }
  }

  $("guest-avatar-file").addEventListener("change", () => {
    $("guest-avatar-send").disabled = !$("guest-avatar-file").files.length;
  });
  $("guest-avatar-send").addEventListener("click", sendAvatar);
  $("guest-share-on").addEventListener("change", async () => {
    const on = $("guest-share-on").checked;
    const reply = await fetch("/guest/api/share", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ on }),
    });
    if (!reply.ok) {
      $("guest-share-on").checked = !on;
      problem(reply.status === 401 ? "signed_out" : "server");
    }
  });

  ftTranslatePage();
  const error = new URLSearchParams(location.search).get("e");
  if (error) problem(error);
  const joining = location.pathname.match(/^\/join\/([A-Za-z0-9_-]{8,100})$/);
  if (joining) join(joining[1]);
  else standing();
})();
