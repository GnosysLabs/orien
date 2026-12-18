// Preview page for the canvas profile effects: every effect on mock profiles
// at the sizes the wallet shows them, using the real effect code.
// Also used by shot.mjs to render still frames for checking (window.fxShot).
import { run, seeded, type Box, type Fx } from '../src/features/looks/fx/engine.ts';
import { catalogue, type Entry } from './catalogue.ts';
import { effects } from '../src/features/looks/fx/index.ts';
const ready = catalogue.filter(e => effects[e.key]);
const q = new URLSearchParams(location.search);

// A dusk landscape banner, to see effects over a picture as well as the plain header.
const PHOTO = `url("data:image/svg+xml,${encodeURIComponent(`<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 600 200' preserveAspectRatio='xMidYMid slice'>
<defs><linearGradient id='s' x1='0' y1='0' x2='0' y2='1'><stop offset='0' stop-color='#1b2340'/><stop offset='.55' stop-color='#6b4a72'/><stop offset='.85' stop-color='#d9876b'/><stop offset='1' stop-color='#f0b27a'/></linearGradient>
<radialGradient id='g' cx='.72' cy='.86' r='.3'><stop offset='0' stop-color='#ffd9a0' stop-opacity='.9'/><stop offset='1' stop-color='#ffd9a0' stop-opacity='0'/></radialGradient></defs>
<rect width='600' height='200' fill='url(#s)'/><rect width='600' height='200' fill='url(#g)'/>
<path d='M0 150 L70 110 L120 135 L190 85 L260 130 L330 95 L400 140 L470 100 L540 128 L600 105 L600 200 L0 200Z' fill='#3a2a45'/>
<path d='M0 175 L90 140 L170 165 L250 130 L340 168 L430 138 L520 170 L600 150 L600 200 L0 200Z' fill='#1e1628'/></svg>`)}")`;

const css = `
:root { color-scheme: dark; --ground:#0b0b0c; --deep:#000; --surface:#151517; --hover:#1d1d20; --ink:#f3f3f5; --dim:#9b9ba2; --line:#262629; --accent:#d2d2de; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--deep); color: var(--ink); font: 14px/1.45 -apple-system, "Segoe UI", system-ui, sans-serif; -webkit-font-smoothing: antialiased; }
button { font: inherit; color: inherit; cursor: pointer; }
.page { max-width: 1240px; margin: 0 auto; padding: 0 0 80px; border-inline: 1px solid var(--line); min-height: 100vh; background: var(--ground); }
header.top { padding: 28px 28px 18px; border-bottom: 1px solid var(--line); }
header.top h1 { margin: 0 0 6px; font-size: 26px; font-weight: 600; letter-spacing: -.02em; }
header.top p { margin: 0; color: var(--dim); max-width: 70ch; }
.bar { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; padding: 12px 28px; border-bottom: 1px solid var(--line); position: sticky; top: 0; z-index: 20; background: #0b0b0cee; backdrop-filter: blur(10px); }
.chip { border: 0; background: var(--surface); border-radius: 99px; padding: 7px 14px; min-height: 34px; color: var(--dim); }
.chip[aria-pressed=true] { background: #2a2a2f; color: var(--ink); }
.sep { width: 1px; height: 22px; background: var(--line); margin: 0 4px; }
.spacer { flex: 1; }
.cost { color: var(--dim); font-variant-numeric: tabular-nums; font-size: 12px; }
.stage { display: grid; grid-template-columns: minmax(0, 1fr) 360px; border-bottom: 1px solid var(--line); }
.stage > * { min-width: 0; }
.big { padding: 26px 28px; border-right: 1px solid var(--line); }
.side { padding: 26px 24px; display: flex; flex-direction: column; gap: 18px; }
.label { color: var(--dim); font-size: 12px; text-transform: uppercase; letter-spacing: .08em; margin: 0 0 10px; }
.title { display: flex; align-items: baseline; gap: 10px; margin: 18px 0 4px; }
.title h2 { margin: 0; font-size: 22px; font-weight: 600; }
.title .tag { font-size: 12px; color: var(--dim); }
.blurb { color: var(--dim); margin: 0; }
.price { display: inline-block; margin-top: 10px; background: var(--surface); border-radius: 99px; padding: 4px 12px; color: var(--ink); font-size: 13px; }

/* Desktop profile header: 3:1 cover, portrait and name side by side. */
.identity { position: relative; isolation: isolate; display: flex; align-items: center; gap: 18px; padding: 18px 26px; min-height: 240px;
  background: linear-gradient(135deg, var(--hover), var(--ground)); border: 1px solid var(--line); overflow: hidden; }
.identity.plain { min-height: 112px; }
.photo .identity { background: ${PHOTO} center / cover; }
.photo .identity::before { content: ''; position: absolute; inset: 0; background: linear-gradient(90deg, #08090cbe, #08090c70 42%, transparent 90%); }
.identity .face { width: 88px; height: 88px; flex: none; position: relative; }
.identity h3 { position: relative; margin: 0; font-size: 30px; font-weight: 650; letter-spacing: -.025em; color: #fff; text-shadow: 0 1px 6px #000a; }

/* Mini profile: 96px banner, 64px avatar on its bottom edge, name below. */
.mini { width: 340px; max-width: 100%; background: var(--surface); border-radius: 14px; overflow: hidden; border: 1px solid var(--line); }
.mini .top { position: relative; isolation: isolate; padding-bottom: 32px; }
.mini .banner { height: 96px; background: linear-gradient(135deg, var(--hover), var(--ground)); }
.photo .mini .banner { background: ${PHOTO} center / cover; }
.mini .face { position: absolute; left: 16px; bottom: 0; width: 64px; height: 64px; box-shadow: 0 0 0 4px var(--surface); border-radius: 50%; }
.mini .who { padding: 8px 16px 16px; }
.mini .who b { font-size: 17px; }
.mini .who small { display: block; color: var(--dim); margin-top: 2px; }

/* Shop tile scene. */
.tile { width: 280px; max-width: 100%; border: 1px solid var(--line); border-radius: 12px; overflow: hidden; background: var(--surface); }
.tile .scene { position: relative; isolation: isolate; height: 80px; background: linear-gradient(135deg, var(--hover), var(--ground)); }
.photo .tile .scene { background: ${PHOTO} center / cover; }
.tile .scene .face { position: absolute; left: 14px; top: 12px; width: 56px; height: 56px; }
.tile .meta { padding: 10px 14px 12px; display: flex; justify-content: space-between; align-items: center; }
.tile .meta span { color: var(--dim); font-size: 12px; }

.face { border-radius: 50%; background: radial-gradient(circle at 35% 30%, #ffd7a8, #e07a5f 45%, #3d2c5e); display: grid; place-items: center; color: #fff; font-weight: 700; font-size: 22px; }
.mini .face { font-size: 18px; }
/* The effect sits over the banner and behind the avatar and name. */
canvas.fx { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; z-index: 0; display: block; }
.face, .identity h3 { z-index: 1; }

.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); }
.card { border-right: 1px solid var(--line); border-bottom: 1px solid var(--line); padding: 18px; background: none; border-top: 0; border-left: 0; text-align: left; display: block; }
.card:hover { background: #ffffff05; }
.card[aria-current=true] { background: #ffffff0a; }
.card .mini { width: 100%; }
.card .row { display: flex; justify-content: space-between; align-items: baseline; margin-top: 12px; }
.card .row b { font-weight: 600; }
.card .row span { color: var(--dim); font-size: 12px; }
.new { color: #b5ffd6; } .redo { color: #f9dda4; }
@media (max-width: 900px) { .stage { grid-template-columns: 1fr; } .big { border-right: 0; border-bottom: 1px solid var(--line); } }
@media (max-width: 600px) { .big, .side { padding: 18px 14px; } .identity { min-height: 150px; padding: 14px; } .identity .face { width: 64px; height: 64px; } .identity h3 { font-size: 22px; } header.top, .bar { padding-inline: 14px; } }
`;

function mount(canvas: HTMLCanvasElement, key: string, dense = 1) {
  const fx = effects[key];
  return fx ? run(canvas, fx, { dense }) : () => {};
}

const tagOf = (e: Entry) => e.fresh ? '<span class="new">New</span>' : '<span class="redo">Redone</span>';

function page() {
  document.head.insertAdjacentHTML('beforeend', `<style>${css}</style>`);
  document.body.innerHTML = `<div class="page">
    <header class="top"><h1>Profile effects</h1>
      <p>${ready.length} effects for the Rays shop, ${ready.filter(e => e.fresh).length} new and ${ready.filter(e => !e.fresh).length} redone, drawn live with the same code the wallet will run. Pick one to see it on a full profile, a mini profile and a shop tile.</p></header>
    <div class="bar">
      <button class="chip" data-only="all" aria-pressed="true">All</button>
      <button class="chip" data-only="new" aria-pressed="false">New</button>
      <button class="chip" data-only="redo" aria-pressed="false">Redone</button>
      <span class="sep"></span>
      <button class="chip" data-banner="plain" aria-pressed="true">No banner</button>
      <button class="chip" data-banner="photo" aria-pressed="false">Photo banner</button>
      <span class="spacer"></span><span class="cost" id="cost"></span>
    </div>
    <section class="stage">
      <div class="big">
        <p class="label">Profile</p>
        <div class="identity"><div class="face" style="font-size:30px">R</div><h3>rowan</h3><canvas class="fx" id="hero"></canvas></div>
        <div class="title"><h2 id="name"></h2><span class="tag" id="tag"></span></div>
        <p class="blurb" id="blurb"></p><span class="price" id="price"></span>
      </div>
      <div class="side">
        <div><p class="label">Mini profile</p>
          <div class="mini"><div class="top"><div class="banner"></div><div class="face">R</div><canvas class="fx" id="mini"></canvas></div>
          <div class="who"><b>rowan</b><small>Joined March 2026</small></div></div></div>
        <div><p class="label">Shop tile</p>
          <div class="tile"><div class="scene"><div class="face">R</div><canvas class="fx" id="tile"></canvas></div>
          <div class="meta"><b id="tileName"></b><span id="tilePrice"></span></div></div></div>
      </div>
    </section>
    <section class="grid" id="grid"></section>
  </div>`;

  let stops: (() => void)[] = [];
  let current = q.get('fx') && effects[q.get('fx')!] ? q.get('fx')! : (ready.find(e => e.key === 'aurora') ?? ready[0])?.key;
  function show(key?: string) {
    if (!key) return;
    current = key;
    stops.forEach(stop => stop());
    // Fresh canvases each time: a canvas keeps its 2D context for good.
    stops = ['hero', 'mini', 'tile'].map(id => {
      const old = document.getElementById(id)!, canvas = document.createElement('canvas');
      canvas.className = 'fx'; canvas.id = id; old.replaceWith(canvas);
      return mount(canvas, key, id === 'tile' ? .6 : 1);
    });
    const e = catalogue.find(x => x.key === key)!;
    document.getElementById('name')!.textContent = e.label;
    document.getElementById('tag')!.innerHTML = `${e.group} · ${tagOf(e)}`;
    document.getElementById('blurb')!.textContent = e.blurb;
    document.getElementById('price')!.textContent = `${e.price} Rays`;
    document.getElementById('tileName')!.textContent = e.label;
    document.getElementById('tilePrice')!.textContent = `${e.price} Rays`;
    document.querySelectorAll('.card').forEach(card => card.setAttribute('aria-current', String((card as HTMLElement).dataset.key === key)));
  }

  const grid = document.getElementById('grid')!;
  for (const e of ready) {
    const card = document.createElement('button');
    card.className = 'card'; card.dataset.key = e.key; card.dataset.fresh = String(e.fresh);
    card.innerHTML = `<div class="mini"><div class="top"><div class="banner"></div><div class="face">R</div><canvas class="fx"></canvas></div>
      <div class="who"><b>rowan</b><small>${e.group}</small></div></div>
      <div class="row"><b>${e.label}</b><span>${tagOf(e)} · ${e.price} Rays</span></div>`;
    card.addEventListener('click', () => { show(e.key); window.scrollTo({ top: 0, behavior: 'smooth' }); });
    grid.append(card);
    mount(card.querySelector('canvas')!, e.key);
  }
  document.querySelectorAll<HTMLButtonElement>('[data-only]').forEach(chip => chip.addEventListener('click', () => {
    document.querySelectorAll('[data-only]').forEach(c => c.setAttribute('aria-pressed', String(c === chip)));
    grid.querySelectorAll<HTMLElement>('.card').forEach(card => {
      const only = chip.dataset.only;
      card.hidden = only === 'new' ? card.dataset.fresh !== 'true' : only === 'redo' ? card.dataset.fresh === 'true' : false;
    });
  }));
  document.querySelectorAll<HTMLButtonElement>('[data-banner]').forEach(chip => chip.addEventListener('click', () => {
    document.querySelectorAll('[data-banner]').forEach(c => c.setAttribute('aria-pressed', String(c === chip)));
    document.body.classList.toggle('photo', chip.dataset.banner === 'photo');
  }));
  show(current);

  // Frame cost readout.
  let frames = 0, from = performance.now();
  const cost = document.getElementById('cost')!;
  const count = (now: number) => {
    frames++;
    if (now - from > 1000) { cost.textContent = `${Math.round(frames * 1000 / (now - from))} fps`; frames = 0; from = now; }
    requestAnimationFrame(count);
  };
  requestAnimationFrame(count);
}

// --- Stills for checking -------------------------------------------------------
// fxShot(key, w, h, times, dense, banner) draws the effect over a mock header
// (dark gradient or the photo, an avatar and a name) at each time, side by
// side, and returns a PNG data URL plus the average ms per frame (update+draw).
async function fxShot(key: string, w = 760, h = 240, times = [1, 2.5, 5, 9], dense = 1, banner: 'plain' | 'photo' = 'plain', dpr = 1) {
  const fx = effects[key];
  if (!fx) throw new Error('No effect ' + key);
  const photo = new Image();
  if (banner === 'photo') { photo.src = PHOTO.slice(5, -2); await photo.decode(); }
  const box: Box = { w, h, dpr, dense, still: false };
  const pad = 10, sheet = document.createElement('canvas');
  sheet.width = (w * dpr + pad) * times.length + pad; sheet.height = h * dpr + pad * 2 + 18;
  const out = sheet.getContext('2d')!;
  out.fillStyle = '#000'; out.fillRect(0, 0, sheet.width, sheet.height);
  const layer = document.createElement('canvas'); layer.width = w * dpr; layer.height = h * dpr;
  const ctx = layer.getContext('2d')!;
  const state = fx.setup(box, seeded());
  let t = 0, spent = 0, frames = 0;
  const warm = fx.warm ?? 4;
  if (fx.update) for (let k = 0; k < warm * 30; k++) fx.update(state, box, (t += 1 / 30), 1 / 30);
  else t = warm;
  const start = t;
  for (let i = 0; i < times.length; i++) {
    const target = start + times[i]!;
    while (t < target - 1e-6) {
      const dt = Math.min(1 / 60, target - t);
      const began = performance.now();
      fx.update?.(state, box, (t += dt), dt);
      if (!fx.update) t += dt;
      ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
      ctx.clearRect(0, 0, layer.width, layer.height);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      fx.draw(ctx, state, box, t);
      spent += performance.now() - began; frames++;
    }
    const x = pad + i * (w * dpr + pad), y = pad;
    out.save(); out.translate(x, y); out.scale(dpr, dpr);
    if (banner === 'photo') {
      const s = Math.max(w / 600, h / 200);
      out.drawImage(photo, (w - 600 * s) / 2, (h - 200 * s) / 2, 600 * s, 200 * s);
      const g = out.createLinearGradient(0, 0, w, 0); g.addColorStop(0, '#08090cbe'); g.addColorStop(.42, '#08090c70'); g.addColorStop(.9, '#08090c00');
      out.fillStyle = g; out.fillRect(0, 0, w, h);
    } else {
      const g = out.createLinearGradient(0, 0, w, h); g.addColorStop(0, '#1d1d20'); g.addColorStop(1, '#0b0b0c');
      out.fillStyle = g; out.fillRect(0, 0, w, h);
    }
    // The effect goes over the banner and behind the avatar and name.
    out.drawImage(layer, 0, 0, w, h);
    const r = Math.min(44, h * .3), cy = h * .5;
    const av = out.createRadialGradient(26 + r * .7, cy - r * .4, 2, 26 + r, cy, r);
    av.addColorStop(0, '#ffd7a8'); av.addColorStop(.45, '#e07a5f'); av.addColorStop(1, '#3d2c5e');
    out.fillStyle = av; out.beginPath(); out.arc(26 + r, cy, r, 0, Math.PI * 2); out.fill();
    out.fillStyle = '#fff'; out.font = `650 ${Math.round(r * .7)}px system-ui, sans-serif`; out.textBaseline = 'middle';
    out.fillText('rowan', 26 + r * 2 + 18, cy);
    out.restore();
    out.fillStyle = '#9b9ba2'; out.font = '12px system-ui, sans-serif'; out.textBaseline = 'top';
    out.fillText(`${key}  t=${times[i]}s`, x, y + h * dpr + 4);
  }
  return { png: sheet.toDataURL('image/png'), ms: +(spent / frames).toFixed(3) };
}
(window as any).fxShot = fxShot;
(window as any).fxKeys = ready.map(e => e.key);

if (!q.has('shot')) page();
