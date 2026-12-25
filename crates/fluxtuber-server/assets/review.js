// The host's look at an avatar a guest sent, before it can show on stream: its name, its
// canvas and every picture in it, with the two buttons that decide.
"use strict";

(function () {
  const $ = (id) => document.getElementById(id);
  const person = new URLSearchParams(location.search).get("person") || "";
  const base = "/api/room/people/" + encodeURIComponent(person) + "/avatar";

  function status(key) {
    $("review-status").textContent = t(key);
  }

  async function load() {
    const reply = await fetch(base + "/pending");
    if (!reply.ok) {
      status("reviewNothing");
      return;
    }
    const avatar = await reply.json();
    $("review-about").textContent = t("reviewAbout")
      .replace("{name}", avatar.name)
      .replace("{w}", avatar.width)
      .replace("{h}", avatar.height)
      .replace("{n}", avatar.images.length);
    const box = $("review-pictures");
    box.replaceChildren();
    for (const path of avatar.images) {
      const figure = document.createElement("figure");
      const img = document.createElement("img");
      img.src = base + "/pending/image?path=" + encodeURIComponent(path);
      img.alt = path;
      img.loading = "lazy";
      const caption = document.createElement("figcaption");
      caption.textContent = path;
      figure.append(img, caption);
      box.append(figure);
    }
    $("review-show").disabled = false;
    $("review-refuse").disabled = false;
  }

  async function decide(what, done) {
    $("review-show").disabled = true;
    $("review-refuse").disabled = true;
    const reply = await fetch(base + "/" + what, { method: "POST" });
    status(reply.ok ? done : "reviewFailed");
    if (reply.ok) $("review-pictures").replaceChildren();
  }

  ftTranslatePage();
  $("review-show").addEventListener("click", () => decide("show", "reviewShown"));
  $("review-refuse").addEventListener("click", () => decide("refuse", "reviewRefused"));
  load();
})();
