// Checks that the editor texts exist in Ukrainian and English and that every key the pages use is defined.
// Usage: node tools/editor/texts_check.js crates/fluxtuber-server/assets
const fs = require("fs"), vm = require("vm"), path = process.argv[2];
const ctx = { console, module: {}, document: undefined, window: {} }; vm.createContext(ctx);
const texts = ["/i18n/uk.js", "/i18n/en.js", "/i18n.js"].map((f) => fs.readFileSync(path + f, "utf8")).join("\n");
vm.runInContext(texts + "\n;this.FT_TEXTS = FT_TEXTS;", ctx);
vm.runInContext(fs.readFileSync(path + "/editor-texts.js", "utf8"), ctx);
const uk = Object.keys(ctx.FT_TEXTS.uk), en = Object.keys(ctx.FT_TEXTS.en);
const miss = uk.filter(k => !en.includes(k)).concat(en.filter(k => !uk.includes(k)));
const used = new Set();
for (const f of ["editor.html", "editor.js", "editor-core.js", "control.html"]) {
  const s = fs.readFileSync(path + "/" + f, "utf8");
  for (const m of s.matchAll(/data-t="([^"]+)"/g)) used.add(m[1]);
  for (const m of s.matchAll(/\bt\("([A-Za-z_0-9]+)"\)/g)) used.add(m[1]);
  for (const m of s.matchAll(/["'](ed_(?:err|warn)_[a-z_]+)["']/g)) used.add(m[1]);
}
// A key ending in "_" is a prefix that the code completes, like "ed_err_frame_" + key.
const undef = [...used].filter(k => !k.endsWith("_") && !uk.includes(k));
console.log("only in one language:", miss, "used but undefined:", undef);
process.exit(miss.length || undef.length ? 1 : 0);
