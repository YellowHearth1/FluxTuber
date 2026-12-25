// Pairing a guest's own FluxTuber program (docs/instance-voice/DESIGN.md §5.3). The program
// opens /join/TOKEN?pair=ID or /guest?pair=ID; the id is kept for the tab while the guest signs
// in with Fluxer, then the page shows the program's code and asks whether it matches.
"use strict";

(function () {
  const $ = (id) => document.getElementById(id);
  const KEY = "ftPair";
  const ID = /^[A-Za-z0-9_-]{16,64}$/;

  const asked = new URLSearchParams(location.search).get("pair");
  if (asked && ID.test(asked)) sessionStorage.setItem(KEY, asked);
  const pair = sessionStorage.getItem(KEY);
  if (!pair || !ID.test(pair)) return;

  function done(key) {
    sessionStorage.removeItem(KEY);
    $("guest-pair").hidden = true;
    $("guest-pair-done").textContent = t(key);
    $("guest-pair-done").hidden = false;
  }

  async function show() {
    const reply = await fetch("/guest/api/pair/" + encodeURIComponent(pair));
    if (reply.status === 404) {
      done("guestPairGone");
      return;
    }
    if (!reply.ok) return;
    const asking = await reply.json();
    $("guest-pair-ask").textContent = t("guestPairAsk").replace("{name}", asking.device_name);
    $("guest-pair-code").textContent = asking.code;
    $("guest-pair").hidden = false;
  }

  async function answer(yes) {
    $("guest-pair-yes").disabled = true;
    $("guest-pair-no").disabled = true;
    const reply = await fetch("/guest/pair/" + encodeURIComponent(pair) + (yes ? "/approve" : "/deny"), {
      method: "POST",
    });
    if (reply.status === 404) done("guestPairGone");
    else if (reply.ok) done(yes ? "guestPairApproved" : "guestPairDenied");
    $("guest-pair-yes").disabled = false;
    $("guest-pair-no").disabled = false;
  }

  $("guest-pair-yes").addEventListener("click", () => answer(true));
  $("guest-pair-no").addEventListener("click", () => answer(false));
  // Only a member may let a program talk for them; a guest still waiting sees it once let in.
  document.addEventListener("ft-standing", (e) => {
    if (e.detail.standing === "member" && $("guest-pair").hidden && $("guest-pair-done").hidden) show();
  });
})();
