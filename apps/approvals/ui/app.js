const invoke = window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);
const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

let needsPassword = false;

function notice(text, calm) {
  $("notice").textContent = text || "";
  $("notice").classList.toggle("calm", !!calm);
  $("notice").hidden = !text;
}

function row(it) {
  const name = it.name || it.app;
  const by = typeof it.by === "string" && it.by ? ` · by ${esc(it.by)}` : "";
  const submission = it.kind === "submission";
  return `<div class="row">
    <span class="glyph" aria-hidden="true">${esc(name.slice(0, 1).toUpperCase())}</span>
    <span class="what"><b>${esc(name)} <span class="version">${esc(it.version)}</span></b><small>${submission ? "New version" + by : "Live in Discover"}</small></span>
    <button type="button" class="go${submission ? "" : " sign"}" data-kind="${esc(it.kind)}" data-id="${esc(it.id)}" data-name="${esc(name)} ${esc(it.version)}">${submission ? "Approve" : "Sign"}</button>
  </div>`;
}

async function load() {
  $("loading").hidden = false;
  notice("");
  try {
    const found = await invoke("list");
    needsPassword = found.password && !found.unlocked;
    $("unlock").hidden = !needsPassword || (!found.waiting.length && !found.unsigned.length);
    $("waiting").innerHTML = found.waiting.map(row).join("");
    $("unsigned").innerHTML = found.unsigned.map(row).join("");
    $("waiting-box").hidden = !found.waiting.length;
    $("unsigned-box").hidden = !found.unsigned.length;
    const none = !found.waiting.length && !found.unsigned.length;
    $("empty").hidden = !none;
    $("empty-note").textContent = `Nothing waiting. ${found.signed} ${found.signed === 1 ? "app is" : "apps are"} in Discover, all signed.`;
    if (!found.wallet) notice("Orien's main wallet isn't on this computer, so this app can't sign here.");
  } catch (err) {
    $("waiting-box").hidden = $("unsigned-box").hidden = $("empty").hidden = true;
    notice(String(err));
  }
  $("loading").hidden = true;
}

document.addEventListener("click", async (e) => {
  const button = e.target.closest(".go");
  if (!button || button.disabled) return;
  const kind = button.dataset.kind;
  // A second press confirms an approval: this app's window has no
  // confirm boxes (a web view in an app shows none, and says no).
  if (kind === "submission" && !button.classList.contains("sure")) {
    for (const other of document.querySelectorAll(".go.sure")) { other.classList.remove("sure"); other.textContent = "Approve"; }
    button.classList.add("sure");
    button.textContent = "Press again to approve";
    notice(`Approving puts ${button.dataset.name} in Discover for everyone.`, true);
    return;
  }
  if (needsPassword && !$("password").value) {
    notice("Type your main wallet's password first.");
    $("password").focus();
    return;
  }
  notice("");
  const label = button.textContent;
  button.disabled = true;
  button.innerHTML = '<span class="spin"></span>Signing';
  try {
    await invoke("approve", { kind, id: button.dataset.id, password: $("password").value || null });
    needsPassword = false;
    $("password").value = "";
    $("unlock").hidden = true;
    button.classList.add("done");
    button.textContent = kind === "submission" ? "Approved" : "Signed";
    setTimeout(load, 900);
  } catch (err) {
    const text = String(err);
    if (text === "password: needed") { needsPassword = true; $("unlock").hidden = false; $("password").focus(); notice("Type your main wallet's password."); }
    else if (text === "password: wrong") { $("password").select(); notice("That isn't your main wallet's password."); }
    else notice(text);
    button.disabled = false;
    button.classList.remove("sure");
    button.textContent = kind === "submission" ? "Approve" : label;
  }
});

$("refresh").onclick = load;
load();
