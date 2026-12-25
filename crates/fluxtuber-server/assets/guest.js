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
    $("guest-in").hidden = false;
  }

  ftTranslatePage();
  const error = new URLSearchParams(location.search).get("e");
  if (error) problem(error);
  const joining = location.pathname.match(/^\/join\/([A-Za-z0-9_-]{8,100})$/);
  if (joining) join(joining[1]);
  else standing();
})();
