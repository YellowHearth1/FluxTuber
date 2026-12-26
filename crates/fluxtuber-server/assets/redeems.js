// Control page, "Redeems" section: rules, test buttons, "stop all" and the Twitch and
// SyrnykCast connections. Uses api(), t() and $() from control.js and i18n.js.
// User-supplied and platform text is only ever put into the page with textContent.
"use strict";

const ftRedeems = (() => {
  // How often link states and the recent list are refreshed while the page is open.
  const POLL_MS = 3000;
  let rules = [];
  let effects = [];
  let roster = [];
  let dirty = false;

  function el(tag, props = {}, children = []) {
    const node = document.createElement(tag);
    const { ariaLabel, ...rest } = props;
    Object.assign(node, rest);
    if (ariaLabel) node.setAttribute("aria-label", ariaLabel);
    for (const c of children) node.append(c);
    return node;
  }

  function option(value, text, selected) {
    return el("option", { value, textContent: text, selected });
  }

  function personSelect(selected, withNone) {
    const select = el("select", { ariaLabel: t("rdPerson") });
    if (withNone) select.append(option("", t("rdNobody"), !selected));
    for (const p of roster) select.append(option(p.fluxer_user_id, p.display_name, p.fluxer_user_id === selected));
    if (selected && !roster.some((p) => p.fluxer_user_id === selected)) select.append(option(selected, selected, true));
    return select;
  }

  // Effects come from the server as { id, name }; a name is a string or { uk, en }.
  function effectName(effect) {
    const name = effect.name;
    if (typeof name === "string") return name;
    return (name && (name[ftLanguage()] || name.en || Object.values(name)[0])) || effect.id;
  }

  function effectNameById(id) {
    const effect = effects.find((e) => e.id === id);
    return effect ? effectName(effect) : id;
  }

  function effectSelect(selected) {
    const select = el("select", { ariaLabel: t("rdEffect") });
    for (const e of effects) select.append(option(e.id, effectName(e), e.id === selected));
    return select;
  }

  function changed() {
    dirty = true;
    $("rd-save").disabled = false;
  }

  function targetKind(rule) {
    return rule.target.kind;
  }

  function renderRule(rule, index) {
    const row = el("div", { className: "rule" });
    const on = el("input", { type: "checkbox", checked: rule.enabled });
    on.addEventListener("change", () => { rule.enabled = on.checked; changed(); });
    const commandRule = rule.trigger && rule.trigger.kind === "command";
    const rewardLabel = t(commandRule ? "rdCommand" : "rdReward");
    const reward = el("input", { type: "text", value: rule.reward, maxLength: 100, placeholder: rewardLabel });
    reward.setAttribute("aria-label", rewardLabel);
    reward.addEventListener("input", () => { rule.reward = reward.value; changed(); });
    // What sets the rule off: a reward, a follow, subscription, gift, cheer or raid on Twitch,
    // or a timer.
    const kindNow = (rule.trigger && rule.trigger.kind) || "reward";
    const trigger = el("select", { ariaLabel: t("rdTrigger") });
    for (const k of ["reward", "follow", "subscribe", "gift", "cheer", "raid", "command", "timer"]) trigger.append(option(k, t("tr_" + k), kindNow === k));
    trigger.addEventListener("change", () => {
      const k = trigger.value;
      if (k === "reward") delete rule.trigger;
      else if (k === "timer") rule.trigger = { kind: k, every_seconds: 60 };
      else rule.trigger = ["gift", "cheer", "raid"].includes(k) ? { kind: k, at_least: 1 } : { kind: k };
      if (k === "timer") rule.source = "any";
      else if (k !== "reward") rule.source = "twitch";
      changed();
      render();
    });
    const atLeast = el("input", { type: "number", min: 1, max: 1000000, step: 1, value: (rule.trigger && rule.trigger.at_least) || 1, className: "short" });
    atLeast.addEventListener("input", () => { rule.trigger.at_least = Math.max(1, Math.min(1000000, Math.round(Number(atLeast.value) || 1))); changed(); });
    const seconds = (field, min, fallback) => {
      const box = el("input", { type: "number", min, max: 86400, step: 1, value: (rule.trigger && rule.trigger[field]) || fallback, className: "short" });
      box.addEventListener("input", () => {
        const n = Math.max(0, Math.min(86400, Math.round(Number(box.value) || 0)));
        if (n) rule.trigger[field] = n; else delete rule.trigger[field];
        changed();
      });
      return box;
    };
    const timerExtra = () => el("span", {}, [
      el("label", { className: "muted" }, [t("rdEvery") + " ", seconds("every_seconds", 10, 60)]), " ",
      el("label", { className: "muted" }, [t("rdSpread") + " ", seconds("spread_seconds", 0, 0)]),
    ]);
    const triggerExtra = kindNow === "reward" || kindNow === "command" ? reward
      : kindNow === "timer" ? timerExtra()
      : rule.trigger && rule.trigger.at_least !== undefined ? el("label", { className: "muted" }, [t("rdAtLeast") + " ", atLeast]) : el("span");

    const source = el("select", { ariaLabel: t("rdSource") });
    for (const s of ["any", "twitch", "syrnykcast"]) source.append(option(s, t("src_" + s), rule.source === s));
    source.addEventListener("change", () => { rule.source = source.value; changed(); render(); });

    const effect = effectSelect(rule.effect);
    effect.addEventListener("change", () => { rule.effect = effect.value; changed(); });

    const kind = el("select", { ariaLabel: t("rdTarget") });
    for (const k of ["everyone", "person", "from_text", "speaking", "quiet", "random"]) kind.append(option(k, t("tg_" + k), targetKind(rule) === k));
    kind.addEventListener("change", () => {
      rule.target = kind.value === "person" ? { kind: "person", fluxer_user_id: roster[0] ? roster[0].fluxer_user_id : "" }
        : kind.value === "from_text" ? { kind: "from_text" } : { kind: kind.value };
      changed();
      render();
    });
    const targetExtra = el("span");
    if (rule.target.kind === "person") {
      const who = personSelect(rule.target.fluxer_user_id, false);
      who.addEventListener("change", () => { rule.target.fluxer_user_id = who.value; changed(); });
      targetExtra.append(who);
    } else if (rule.target.kind === "from_text") {
      const fallback = personSelect(rule.target.fallback || "", true);
      fallback.addEventListener("change", () => {
        if (fallback.value) rule.target.fallback = fallback.value; else delete rule.target.fallback;
        changed();
      });
      targetExtra.append(el("label", { className: "muted", textContent: t("rdFallback") + " " }, [fallback]));
    }

    const cooldown = el("input", { type: "number", min: 0, max: 3600, step: 1, value: rule.cooldown_seconds || 0, className: "short" });
    cooldown.addEventListener("input", () => { rule.cooldown_seconds = Math.max(0, Math.min(3600, Math.round(Number(cooldown.value) || 0))); changed(); });

    const parts = [
      el("label", {}, [on, " ", t("rdOn")]),
      // Follows, subscriptions, bits and raids come only from Twitch: no platform to pick.
      trigger, triggerExtra, ...(kindNow === "reward" ? [source] : []), effect, kind, targetExtra,
      el("label", { className: "muted" }, [t("rdCooldown") + " ", cooldown]),
    ];
    if (rule.source !== "twitch" && kindNow === "reward") {
      const done = el("input", { type: "checkbox", checked: !!rule.mark_done });
      done.addEventListener("change", () => { rule.mark_done = done.checked; changed(); });
      parts.push(el("label", { className: "muted" }, [done, " ", t("rdMarkDone")]));
    }
    const test = el("button", { textContent: t("rdTest") });
    test.addEventListener("click", () => testRule(index));
    const remove = el("button", { className: "danger", textContent: t("remove") });
    remove.addEventListener("click", () => { rules.splice(index, 1); changed(); render(); });
    parts.push(test, remove);
    row.append(el("div", { className: "row" }, parts));
    return row;
  }

  function render() {
    $("rd-rules").replaceChildren(...rules.map(renderRule));
    $("rd-no-rules").hidden = rules.length > 0;
    const tryEffect = $("rd-try-effect");
    const picked = tryEffect.value || (effects[0] && effects[0].id);
    tryEffect.replaceChildren(...effectSelect(picked).children);
    tryEffect.value = picked;
    const who = $("rd-try-who");
    const current = who.value;
    who.replaceChildren(option("", t("tg_everyone"), !current));
    for (const p of roster) who.append(option(p.fluxer_user_id, p.display_name, p.fluxer_user_id === current));
  }

  async function saveRules() {
    try {
      rules = await api("PUT", "/api/redeems/rules", rules);
      dirty = false;
      $("rd-save").disabled = true;
      showStatus(t("rdSaved"));
      render();
      return true;
    } catch (e) {
      showStatus(e.message);
      return false;
    }
  }

  async function testRule(index) {
    if (dirty && !(await saveRules())) return;
    const rule = rules[index];
    if (!rule) return;
    const input = rule.target.kind === "from_text" ? prompt(t("rdTestText"), roster[0] ? roster[0].display_name : "") : "";
    if (input === null) return;
    try {
      await api("POST", `/api/redeems/rules/${encodeURIComponent(rule.id)}/test`, { input });
      showStatus(t("rdPlayed"));
    } catch (e) {
      showStatus(e.message);
    }
  }

  function showStatus(text) {
    $("rd-status").textContent = text;
  }

  // One line that says how a platform connection is doing.
  function renderLink(box, link) {
    box.replaceChildren();
    const state = link ? link.state : "off";
    if (state === "pairing") {
      box.append(t("rdPairing") + " ");
      if (/^https?:\/\//.test(link.approve_url)) {
        box.append(el("a", { href: link.approve_url, target: "_blank", rel: "noopener noreferrer", textContent: link.approve_url }));
      } else {
        box.append(link.approve_url);
      }
      box.append(" " + t("rdCode") + " ", el("strong", { textContent: link.code }));
      return;
    }
    if (state === "connected") {
      box.append(t("rdConnected") + (link.name ? ` ${link.name}` : ""));
      return;
    }
    if (state === "needs_setup") {
      const reason = link.reason || "";
      const key = reason.startsWith("revoked") ? "why_revoked" : "why_" + reason;
      box.append(FT_TEXTS.en[key] ? t(key) : `${t("rdNeedsSetup")} (${reason})`);
      return;
    }
    box.append(t(state === "connecting" ? "rdConnecting" : "rdOff"));
  }

  function renderLog(log) {
    const list = $("rd-log");
    list.replaceChildren();
    $("rd-no-log").hidden = log.length > 0;
    for (const entry of log) {
      const time = new Date(entry.at).toLocaleTimeString();
      const outcome = entry.outcome.result === "fired"
        ? `${effectNameById(entry.outcome.effect)} → ${entry.outcome.targets.map(nameOf).join(", ")}`
        : t("skip_" + entry.outcome.reason);
      const what = entry.trigger ? `${t("tr_" + entry.trigger)}${entry.amount ? ` (${entry.amount})` : ""}` : entry.reward;
      list.append(el("li", { textContent: `${time} · ${t("src_" + entry.source)} · ${what} · ${entry.viewer ? `${entry.viewer}: ` : ""}${outcome}` }));
    }
  }

  function nameOf(id) {
    const p = roster.find((x) => x.fluxer_user_id === id);
    return p ? p.display_name : id;
  }

  async function poll(first) {
    try {
      const view = await api("GET", "/api/redeems");
      effects = view.effects;
      renderLink($("sc-link"), view.syrnykcast.link);
      renderLink($("tw-link"), view.twitch.link);
      $("tw-again").hidden = !view.twitch.sign_in_again;
      if (first) {
        if (view.syrnykcast.url) $("sc-url").value = view.syrnykcast.url;
        if (view.twitch.client_id) $("tw-client").value = view.twitch.client_id;
      }
      if (first || !dirty) {
        rules = view.rules;
        render();
      }
      renderLog(view.log);
    } catch (_) {
      // The main error line already says when the program does not answer.
    }
  }

  async function connect(path, body, box) {
    try {
      const link = await api("POST", path, body);
      renderLink(box, link);
    } catch (e) {
      box.textContent = e.message;
    }
  }

  async function disconnect(path, box) {
    try {
      await api("DELETE", path);
      renderLink(box, null);
    } catch (e) {
      box.textContent = e.message;
    }
  }

  function setup() {
    $("rd-add").addEventListener("click", () => {
      rules.push({ id: "", enabled: true, source: "any", reward: "", effect: (effects[0] && effects[0].id) || "shake",
        target: { kind: "from_text" }, cooldown_seconds: 0, mark_done: false });
      changed();
      render();
    });
    $("rd-save").addEventListener("click", saveRules);
    $("rd-save").disabled = true;
    $("rd-stop").addEventListener("click", () => api("POST", "/api/effects/stop", {}).then(() => showStatus(t("rdStopped")), (e) => showStatus(e.message)));
    $("rd-try").addEventListener("click", () => {
      const who = $("rd-try-who").value;
      api("POST", "/api/effects", who ? { effect: $("rd-try-effect").value, fluxer_user_id: who } : { effect: $("rd-try-effect").value })
        .then(() => showStatus(t("rdPlayed")), (e) => showStatus(e.message));
    });
    $("sc-connect").addEventListener("click", () => connect("/api/redeems/syrnykcast", { url: $("sc-url").value }, $("sc-link")));
    $("sc-disconnect").addEventListener("click", () => disconnect("/api/redeems/syrnykcast", $("sc-link")));
    $("tw-connect").addEventListener("click", () => connect("/api/redeems/twitch", { client_id: $("tw-client").value }, $("tw-link")));
    $("tw-disconnect").addEventListener("click", () => disconnect("/api/redeems/twitch", $("tw-link")));
    poll(true);
    setInterval(() => poll(false), POLL_MS);
  }

  function rosterChanged(participants) {
    roster = participants.filter((p) => p.visible);
    if (effects.length) render();
  }

  return { setup, rosterChanged };
})();
