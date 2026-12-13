// node tools/rays-playground.mjs [output.html] — one self-contained, offline preview.
// Embed only the Rays presentation code. No Tauri bridge, sign-in, requests or sharing.
import {readFileSync, writeFileSync} from "node:fs";
const read = path => readFileSync(new URL(path, import.meta.url), "utf8");
const wallet = read("../ui/index.html");
function section(start, stop) {
  const i = wallet.indexOf(start), j = wallet.indexOf(stop, i);
  if (i < 0 || j < 0) throw Error("Missing wallet section " + start);
  return wallet.slice(i, j);
}
const parts = {
  theme: section(':root, [data-theme="pearl"]', '  * { box-sizing: border-box; }'),
  css: section("  .rays-sun {", "</style>"),
  chip: section('<button class="rays-chip"', '</button>') + '</button>',
  panels: section('<div id="rays-veil"', '<div id="fl-veil"')
    .replace(/<button [^>]*id="rays-pay-share".*?<\/button>/, "")
    .replace("Your Rays week", "Simulated Sunday payout"),
  effects: section("  const RY_SUN =", '  $("rays-pay-share").onclick')
    .replaceAll("localStorage.", "memory.")
    .replace(/    \$\("rays-pay-line"\).textContent = p.status.*?;/, '    $("rays-pay-line").textContent = "Preview only · No ORN sent";')
    .replace('if (p) ryToast(ryPayoutLabel(p), 0, null);','')
};
const html = read("./rays-playground.html").replace(/<!-- (\w+) -->/g, (_, key) => parts[key]);
if (/\b(?:fetch|invoke|mk|XMLHttpRequest|WebSocket|localStorage|indexedDB|sendBeacon)\b|<script[^>]+src=|rays-pay-share/.test(html))
  throw Error("Unexpected dependency in offline preview");
writeFileSync(process.argv[2] || "Rays Playground.html", html);
