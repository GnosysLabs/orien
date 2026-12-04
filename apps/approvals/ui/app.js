const invoke = window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);
const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

let needsPassword = false;
let loading = false;
let lastLoad = 0;
/** A message that outlives the next reload, such as "Signed". */
let kept = null;

let fading;
function notice(text, tone) {
  clearTimeout(fading);
  // Good news goes away by itself; a problem stays until it's dealt with.
  if (text && tone === "good") fading = setTimeout(() => { $("notice").hidden = true; }, 6000);
  $("notice").textContent = text || "";
  $("notice").className = "notice" + (tone ? " " + tone : "");
  $("notice").hidden = !text;
}

/** A steady pearl hue per app, so each keeps its own colour. */
function hue(name) {
  let h = 0;
  for (const c of String(name)) h = (h * 31 + c.codePointAt(0)) % 360;
  // Orien's pearl runs from pink through blue and violet to mint and gold.
  return [330, 225, 265, 160, 40][h % 5];
}

const BUTTON = { submission: "Approve", app: "Sign", exchanges: "Sign" };
const SURE = { submission: "Press again to approve", exchanges: "Press again to sign" };

function rowHtml({ kind, id, name, label, small, glyph, h, quiet }) {
  return `<div class="row">
    <span class="glyph" aria-hidden="true" style="--hue:${h}">${glyph}</span>
    <span class="what"><b>${label}</b><small>${small}</small></span>
    <span class="act">
      <button type="button" class="go${quiet ? " quiet" : ""}" data-kind="${esc(kind)}" data-id="${esc(id)}" data-name="${esc(name)}">${BUTTON[kind]}</button>
    </span>
  </div>`;
}

function row(it) {
  const name = it.name || it.app;
  const by = typeof it.by === "string" && it.by ? ` · by ${esc(it.by)}` : "";
  const submission = it.kind === "submission";
  return rowHtml({
    kind: it.kind,
    id: it.id,
    name: `${name} ${it.version}`,
    label: `${esc(name)} <span class="version">${esc(it.version)}</span>`,
    small: submission ? "New version" + by : "Live in Discover",
    glyph: esc(name.slice(0, 1).toUpperCase()),
    h: hue(name),
    quiet: !submission,
  });
}

const EXCHANGE_GLYPH = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7 4 3 8l4 4"/><path d="M3 8h14"/><path d="m17 20 4-4-4-4"/><path d="M21 16H7"/></svg>';

function exchangeRow(it) {
  const names = it.names.length ? `Orien Exchange, then ${it.names.map(esc).join(", ")}` : "Only Orien Exchange";
  return rowHtml({ kind: "exchanges", id: "list", name: "the exchange list", label: "Exchanges in Orien Wallet", small: names, glyph: EXCHANGE_GLYPH, h: 160 });
}

async function load() {
  if (loading) return;
  loading = true;
  lastLoad = Date.now();
  $("refresh").classList.add("turning");
  if (!$("waiting").innerHTML && !$("unsigned").innerHTML && !$("exchanges").innerHTML) $("loading").hidden = false;
  try {
    const found = await invoke("list");
    const exchanges = found.exchanges || [];
    needsPassword = found.password && !found.unlocked;
    const any = found.waiting.length || found.unsigned.length || exchanges.length;
    $("unlock").hidden = !needsPassword || !any;
    $("waiting").innerHTML = found.waiting.map(row).join("");
    $("exchanges").innerHTML = exchanges.map(exchangeRow).join("");
    $("unsigned").innerHTML = found.unsigned.map(row).join("");
    $("waiting-count").textContent = found.waiting.length;
    $("unsigned-count").textContent = found.unsigned.length;
    $("waiting-box").hidden = !found.waiting.length;
    $("exchanges-box").hidden = !exchanges.length;
    $("unsigned-box").hidden = !found.unsigned.length;
    $("empty").hidden = !!any;
    $("empty-note").textContent = found.signed
      ? `${found.signed} ${found.signed === 1 ? "app is" : "apps are"} in Discover, every one signed by you.`
      : "Nothing is waiting for your signature.";
    if (!found.wallet) notice("Orien's main wallet isn't on this computer, so this app can't sign here.");
    else if (kept) notice(kept.text, kept.tone);
    else notice("");
    $("away").hidden = true;
  } catch (err) {
    $("waiting-box").hidden = $("unsigned-box").hidden = $("exchanges-box").hidden = $("empty").hidden = $("unlock").hidden = true;
    $("waiting").innerHTML = $("unsigned").innerHTML = $("exchanges").innerHTML = "";
    $("away-note").textContent = String(err).replace("Orien's dashboard isn't answering. ", "");
    $("away").hidden = false;
    notice("");
  }
  kept = null;
  $("loading").hidden = true;
  $("refresh").classList.remove("turning");
  loading = false;
}

/** A small burst of pearl from the button, for something truly done. */
function burst(button) {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const box = button.getBoundingClientRect();
  const holder = document.createElement("div");
  holder.className = "burst";
  holder.style.left = `${box.left + box.width / 2}px`;
  holder.style.top = `${box.top + box.height / 2}px`;
  const colours = ["#f4b6d4", "#b8c7ff", "#d3b6ff", "#a6ead6", "#f9dda4"];
  for (let i = 0; i < 14; i++) {
    const dot = document.createElement("i");
    const angle = (i / 14) * Math.PI * 2 + Math.random() * 0.3;
    const far = 38 + Math.random() * 26;
    dot.style.setProperty("--x", `${Math.cos(angle) * far}px`);
    dot.style.setProperty("--y", `${Math.sin(angle) * far}px`);
    dot.style.setProperty("--c", colours[i % colours.length]);
    holder.appendChild(dot);
  }
  document.body.appendChild(holder);
  setTimeout(() => holder.remove(), 900);
}

/** Puts a button that asked to be sure back as it was. */
function settle(button) {
  button.classList.remove("sure");
  button.textContent = BUTTON[button.dataset.kind];
  button.parentElement.querySelector(".cancel")?.remove();
  clearTimeout(button.wait);
}

function settleAll() {
  for (const other of document.querySelectorAll(".go.sure")) settle(other);
}

document.addEventListener("click", async (e) => {
  if (e.target.closest(".cancel")) {
    settle(e.target.closest(".act").querySelector(".go"));
    notice("");
    return;
  }
  const button = e.target.closest(".go");
  if (!button || button.disabled) return;
  const kind = button.dataset.kind;
  // A second press confirms anything everyone will see: this app's window
  // has no confirm boxes (a web view in an app shows none, and says no).
  if (needsPassword && !$("password").value) {
    notice("Type your main wallet's password first.", "calm");
    $("password").focus();
    return;
  }
  if (SURE[kind] && !button.classList.contains("sure")) {
    settleAll();
    button.classList.add("sure");
    button.textContent = SURE[kind];
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "cancel";
    cancel.textContent = "Cancel";
    button.before(cancel);
    notice(kind === "exchanges" ? "Signing shows this list of exchanges in everyone's Orien Wallet." : `Approving puts ${button.dataset.name} in Discover for everyone.`, "calm");
    // Left alone, it stops asking.
    button.wait = setTimeout(() => { settle(button); notice(""); }, 8000);
    return;
  }
  clearTimeout(button.wait);
  button.parentElement.querySelector(".cancel")?.remove();
  notice("");
  button.disabled = true;
  button.classList.remove("sure");
  button.innerHTML = '<span class="spin"></span>Signing';
  try {
    await invoke("approve", { kind, id: button.dataset.id, password: $("password").value || null });
    needsPassword = false;
    $("password").value = "";
    $("unlock").hidden = true;
    button.classList.add("done");
    button.textContent = kind === "submission" ? "Approved" : "Signed";
    button.closest(".row").classList.add("signed");
    burst(button);
    kept = {
      text: kind === "exchanges"
        ? "Signed. Wallets pick up the new exchange list within a few minutes."
        : kind === "submission"
          ? `${button.dataset.name} is approved and in Discover.`
          : `${button.dataset.name} is signed.`,
      tone: "good",
    };
    notice(kept.text, "good");
    setTimeout(load, 1200);
  } catch (err) {
    const text = String(err);
    if (text === "password: needed") { needsPassword = true; $("unlock").hidden = false; $("password").focus(); notice("Type your main wallet's password.", "calm"); }
    else if (text === "password: wrong") { $("password").select(); notice("That isn't your main wallet's password."); }
    else notice(text);
    button.disabled = false;
    button.textContent = BUTTON[kind];
  }
});

$("password").addEventListener("keydown", (e) => {
  if (e.key === "Enter") document.querySelector(".go:not(.done)")?.focus();
});

$("refresh").onclick = load;
$("again").onclick = load;
// Coming back to the window looks again, so what waits is always current.
// Not when it was looked at moments ago: the click that brings the window
// forward would otherwise redraw the row under the pointer.
window.addEventListener("focus", () => {
  if (Date.now() - lastLoad > 20000 && !document.querySelector(".go.sure, .go:disabled")) load();
});
load();
