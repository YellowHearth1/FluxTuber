// Interface texts in Ukrainian and English, from i18n/uk.js and i18n/en.js, which the server
// sends in front of this file as one /assets/i18n.js. Keys are English; add a key to both.
"use strict";

const FT_TEXTS = { uk: FT_TEXTS_UK, en: FT_TEXTS_EN };

function ftLanguage() {
  const saved = localStorage.getItem("fluxtuber-lang");
  if (saved && FT_TEXTS[saved]) return saved;
  return (navigator.language || "").toLowerCase().startsWith("uk") ? "uk" : "en";
}

function t(key) {
  const lang = ftLanguage();
  return (FT_TEXTS[lang] && FT_TEXTS[lang][key]) || FT_TEXTS.en[key] || key;
}

// Fills every element that has data-t="key" with its text.
function ftTranslatePage() {
  document.documentElement.lang = ftLanguage();
  for (const el of document.querySelectorAll("[data-t]")) el.textContent = t(el.dataset.t);
}
