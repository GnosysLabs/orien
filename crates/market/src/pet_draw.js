// Made by apps/wallet/frontend/scripts/pet-faces.ts from the app's orien.ts
// and outfits.ts, types taken out. Never edit it here: change those, then run
// the script. The Market runs it to draw Orien faces (pet_face.rs).
var orien = (() => {
const { dress } = (() => {
// What an Orien can wear, drawn by code over the creature its seed draws.
// They sell in the Rays shop (Outfits tab) and are dressed in the Orien's
// chat. The Market knows only ids, slots and prices (shop.rs); the art lives
// here, and an id this app doesn't know draws nothing.
//
// Every piece is laid against the creature's own outline: a hat sits where
// the head is as wide as its brim, glasses sit on the eyes wherever they
// are (one eye, two, or two of different sizes), a scarf hugs the body's
// edges. So one drawing fits all six shapes and all four stages.

const OUTFIT_SLOTS = ['hat', 'face', 'neck', 'back', 'aura']         ;

/** The creature, as the outfit sees it (viewBox units of drawOrien). */

/** Where each piece goes: under everything (behind its glow), behind the
 *  body, in front of the body (moving with it), and over the whole scene. */

const f1 = (n        ) => n.toFixed(1);
const star4 = (x        , y        , s        ) =>
  `M${f1(x)},${f1(y - s)}Q${f1(x + s * .18)},${f1(y - s * .18)} ${f1(x + s)},${f1(y)}Q${f1(x + s * .18)},${f1(y + s * .18)} ${f1(x)},${f1(y + s)}Q${f1(x - s * .18)},${f1(y + s * .18)} ${f1(x - s)},${f1(y)}Q${f1(x - s * .18)},${f1(y - s * .18)} ${f1(x)},${f1(y - s)}Z`;
function star5(x        , y        , outer        , inner        ) {
  let d = '';
  for (let i = 0; i < 10; i++) {
    const a = -Math.PI / 2 + i * Math.PI / 5, q = i % 2 ? inner : outer;
    d += (i ? 'L' : 'M') + f1(x + Math.cos(a) * q) + ',' + f1(y + Math.sin(a) * q);
  }
  return d + 'Z';
}
const heart = (x        , y        , s        ) =>
  `M${f1(x)},${f1(y + s * .9)}C${f1(x - s * 1.6)},${f1(y - s * .1)} ${f1(x - s * .9)},${f1(y - s * 1.3)} ${f1(x)},${f1(y - s * .45)}C${f1(x + s * .9)},${f1(y - s * 1.3)} ${f1(x + s * 1.6)},${f1(y - s * .1)} ${f1(x)},${f1(y + s * .9)}Z`;
const GOLD = ['#fff4c2', '#ffd34d', '#d99a06'];

/** The height on top of the head where the body is `w` wide each side. */
function seat(F     , w        ) {
  let low = F.ty, high = F.cy;
  for (let i = 0; i < 18; i++) {
    const mid = (low + high) / 2;
    if (F.span(mid) < w) low = mid; else high = mid;
  }
  return high;
}
/** Where the eyes are: centre, size (lens radius) and kind. */
function eyesOf(F     ) {
  const k = F.little ? 1.15 : 1, ey = F.fy - 4;
  if (F.eyes === 'cyclops') return [{ x: F.cx, y: ey - 2, r: 23 * k }];
  if (F.eyes === 'mismatch') return [{ x: F.cx - 21, y: ey, r: 17 * k }, { x: F.cx + 21, y: ey + 1, r: 11.5 * k }];
  return [{ x: F.cx - 21, y: ey, r: 15 * k }, { x: F.cx + 21, y: ey, r: 15 * k }];
}
const neckline = (F     ) => F.fy + 27;

// ---- Hats ----------------------------------------------------------------

function party(F     )                  {
  const b = seat(F, 14) + 5, x = F.cx, g = F.id + 'pc';
  const dots = [[-6, -8, '#fff'], [4, -15, '#8ff0ff'], [-2, -24, '#fff'], [6, -4, '#ffe066'], [-1, -33, '#8ff0ff']]
    .map(([dx, dy, c]) => `<circle cx="${x + (dx          )}" cy="${b + (dy          )}" r="2.1" fill="${c}"/>`).join('');
  return {
    defs: `<linearGradient id="${g}" x1="0" x2="1"><stop offset="0" stop-color="#ff8cc4"/><stop offset=".6" stop-color="#ff4f9a"/><stop offset="1" stop-color="#d93a7c"/></linearGradient>`,
    front: `<g transform="rotate(-12 ${x} ${b})"><path d="M${x - 15},${b} L${x},${b - 44} L${x + 15},${b}Z" fill="url(#${g})"/>${dots}`
      + `<path d="M${x - 16},${b} Q${x},${b + 5} ${x + 16},${b}" stroke="#ffe066" stroke-width="4" fill="none" stroke-linecap="round"/>`
      + `<circle cx="${x}" cy="${b - 46}" r="6.5" fill="#ffe066"/><circle cx="${x - 2}" cy="${b - 48}" r="2.2" fill="#fff" opacity=".8"/></g>`,
    top: b - 53,
  };
}

function beanie(F     )                  {
  // Down to where the head is wide, but never over the eyes of a tall, narrow head.
  const b = Math.min(seat(F, F.rx * .8), F.ty + F.ry * .4), w = F.span(b) + 3, x = F.cx, rise = b - F.ty + 12, g = F.id + 'bn';
  const dome = `M${f1(x - w)},${f1(b)} C${f1(x - w)},${f1(b - rise * 1.3)} ${f1(x + w)},${f1(b - rise * 1.3)} ${f1(x + w)},${f1(b)}Z`;
  const peak = b - rise * .975;
  let ribs = '';
  for (let i = -w + 5; i < w - 2; i += 6) ribs += `<path d="M${f1(x + i)},${f1(b - 7)} V${f1(b + 5)}" stroke="#2f50c4" stroke-width="1.6" opacity=".55"/>`;
  const knit = [-.5, 0, .5].map(k => `<path d="M${f1(x + w * k)},${f1(b - 8)} Q${f1(x + w * k * 1.1)},${f1(b - rise * .55)} ${f1(x + w * k * .55)},${f1(peak + 4)}" stroke="#3a62e0" stroke-width="1.6" fill="none" opacity=".6"/>`).join('');
  return {
    defs: `<radialGradient id="${g}" cx=".35" cy=".25" r=".9"><stop offset="0" stop-color="#8fb3ff"/><stop offset=".6" stop-color="#4f7dff"/><stop offset="1" stop-color="#3355d6"/></radialGradient>`,
    front: `<path d="${dome}" fill="url(#${g})"/>${knit}<rect x="${f1(x - w - 2)}" y="${f1(b - 8)}" width="${f1(2 * w + 4)}" height="14" rx="7" fill="#3a62e0"/>${ribs}`
      + `<circle cx="${x}" cy="${f1(peak - 5)}" r="9" fill="#f4f6ff"/><circle cx="${x - 3}" cy="${f1(peak - 8)}" r="3" fill="#fff"/>`
      + `<circle cx="${x + 3}" cy="${f1(peak - 2)}" r="4" fill="#d9def5" opacity=".7"/>`,
    top: peak - 14,
  };
}

function flowers(F     )                  {
  const b = seat(F, F.rx * .6) + 3, w = F.span(b) * .95, x = F.cx;
  const at = (t        ) => [x + t * w, b - 7 * (1 - t * t) + 1]         ;
  const tones = ['#ff8fc7', '#fff4fb', '#c9a6ff', '#ffd27a', '#ff8fc7'];
  let vine = `<path d="M${f1(at(-1)[0])},${f1(at(-1)[1])} Q${x},${f1(b - 15)} ${f1(at(1)[0])},${f1(at(1)[1])}" stroke="#4caf6a" stroke-width="2.4" fill="none"/>`;
  let blooms = '';
  [-.95, -.48, 0, .48, .95].forEach((t, i) => {
    const [fx, fy] = at(t), tone = tones[i] , s = i === 2 ? 1.2 : 1;
    for (let p = 0; p < 5; p++) {
      const a = p * Math.PI * 2 / 5 - Math.PI / 2;
      blooms += `<circle cx="${f1(fx + Math.cos(a) * 4.4 * s)}" cy="${f1(fy + Math.sin(a) * 4.4 * s)}" r="${f1(3.9 * s)}" fill="${tone}"/>`;
    }
    blooms += `<circle cx="${f1(fx)}" cy="${f1(fy)}" r="${f1(2.6 * s)}" fill="#ffc93d"/>`;
  });
  [-.72, -.24, .24, .72].forEach((t, i) => {
    const [lx, ly] = at(t);
    vine += `<ellipse cx="${f1(lx)}" cy="${f1(ly - 3)}" rx="5" ry="2.4" fill="#7ad36b" transform="rotate(${i % 2 ? 30 : -30} ${f1(lx)} ${f1(ly - 3)})"/>`;
  });
  return { front: vine + blooms, top: b - 20 };
}

function wizard(F     )                  {
  const b = seat(F, 24) + 4, x = F.cx, g = F.id + 'wz';
  const cone = `M${x - 23},${b - 1} Q${x - 12},${b - 30} ${x - 2},${b - 50} Q${x + 6},${b - 64} ${x + 22},${b - 62} Q${x + 12},${b - 56} ${x + 9},${b - 44} Q${x + 14},${b - 22} ${x + 23},${b - 1}Z`;
  const tip = F.still ? '' : ' class="tw"';
  return {
    defs: `<linearGradient id="${g}" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#7a63ff"/><stop offset="1" stop-color="#2d2283"/></linearGradient>`,
    front: `<path d="${cone}" fill="url(#${g})"/><path d="M${x - 19},${b - 9} Q${x},${b - 13} ${x + 19},${b - 9} L${x + 20},${b - 4} Q${x},${b - 8} ${x - 20},${b - 4}Z" fill="#ffd34d"/>`
      + `<ellipse cx="${x}" cy="${b}" rx="37" ry="8" fill="#3b2c9e"/><ellipse cx="${x}" cy="${b - 1.5}" rx="33" ry="5.5" fill="#5240c4"/>`
      + `<path d="${star4(x - 6, b - 24, 4)}" fill="#ffe7ad"/><path d="${star4(x + 7, b - 33, 3)}" fill="#fff"/>`
      + `<path d="M${x + 4},${b - 20} a5 5 0 1 0 5 -6 a4 4 0 1 1 -5 6Z" fill="#ffe7ad"/>`
      + `<path${tip} d="${star4(x + 23, b - 62, 5.5)}" fill="#fff6d6"/>`,
    top: b - 70,
  };
}

function halo(F     )                  {
  const y = F.ty - 16, x = F.cx;
  return {
    front: `<g class="float"><ellipse cx="${x}" cy="${y}" rx="25" ry="7" stroke="#ffe27a" stroke-width="9" fill="none" opacity=".25"/>`
      + `<ellipse cx="${x}" cy="${y}" rx="25" ry="7" stroke="#ffd34d" stroke-width="4.5" fill="none"/>`
      + `<ellipse cx="${x}" cy="${y - .6}" rx="25" ry="7" stroke="#fffbe6" stroke-width="1.4" fill="none" opacity=".85"/></g>`,
    top: y - 12,
  };
}

function crown(F     )                  {
  const b = seat(F, 21) + 5, x = F.cx, g = F.id + 'cr';
  const body = `M${x - 21},${b} L${x - 24},${b - 21} L${x - 12},${b - 10} L${x},${b - 26} L${x + 12},${b - 10} L${x + 24},${b - 21} L${x + 21},${b}Z`;
  return {
    defs: `<linearGradient id="${g}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${GOLD[0]}"/><stop offset=".45" stop-color="${GOLD[1]}"/><stop offset="1" stop-color="${GOLD[2]}"/></linearGradient>`,
    front: `<path d="${body}" fill="url(#${g})" stroke="#c98a00" stroke-width="1.2" stroke-linejoin="round"/>`
      + `<path d="M${x - 21},${b - 5} H${x + 21}" stroke="#c98a00" stroke-width="1.4"/>`
      + [[-24, -21], [0, -26], [24, -21]].map(([dx, dy]) => `<circle cx="${x + dx }" cy="${b + dy  - 1}" r="2.8" fill="#fff4c2"/>`).join('')
      + `<path d="M${x},${b - 9} l4,4 l-4,4 l-4,-4Z" fill="#ff5d8f"/><circle cx="${x - 13}" cy="${b - 3.5}" r="2.4" fill="#5fd3ff"/><circle cx="${x + 13}" cy="${b - 3.5}" r="2.4" fill="#5fd3ff"/>`
      + `<path d="M${x - 17},${b - 7} L${x - 19},${b - 16}" stroke="#fff" stroke-width="1.6" stroke-linecap="round" opacity=".7"/>`,
    top: b - 31,
  };
}

// ---- Face ----------------------------------------------------------------

function glasses(F     )                  {
  const eyes = eyesOf(F);
  let s = eyes.map(e => `<circle cx="${e.x}" cy="${e.y}" r="${f1(e.r)}" fill="#fff" fill-opacity=".14" stroke="#2a2236" stroke-width="3.2"/>`
    + `<path d="M${f1(e.x - e.r * .55)},${f1(e.y - e.r * .5)} Q${f1(e.x - e.r * .2)},${f1(e.y - e.r * .78)} ${f1(e.x + e.r * .15)},${f1(e.y - e.r * .72)}" stroke="#fff" stroke-width="1.8" fill="none" stroke-linecap="round" opacity=".75"/>`).join('');
  const [l, r] = [eyes[0] , eyes.at(-1) ];
  if (eyes.length > 1) s += `<path d="M${f1(l.x + l.r)},${f1(l.y - 2)} Q${F.cx},${f1(l.y - 8)} ${f1(r.x - r.r)},${f1(r.y - 2)}" stroke="#2a2236" stroke-width="3" fill="none"/>`;
  s += `<path d="M${f1(l.x - l.r)},${f1(l.y - 2)} L${f1(l.x - l.r - 10)},${f1(l.y - 5)}M${f1(r.x + r.r)},${f1(r.y - 2)} L${f1(r.x + r.r + 10)},${f1(r.y - 5)}" stroke="#2a2236" stroke-width="3" stroke-linecap="round"/>`;
  return { front: s };
}

function mask(F     )                  {
  const x = F.cx, y = F.fy - 4, eyes = eyesOf(F);
  const outer = `M${x - 45},${y - 9} Q${x - 24},${y - 22} ${x},${y - 12} Q${x + 24},${y - 22} ${x + 45},${y - 9} Q${x + 48},${y + 12} ${x + 27},${y + 14} Q${x + 10},${y + 13} ${x},${y + 6} Q${x - 10},${y + 13} ${x - 27},${y + 14} Q${x - 48},${y + 12} ${x - 45},${y - 9}Z`;
  const holes = eyes.map(e => { const rx = e.r * .8, ry = e.r * .72; return ` M${f1(e.x - rx)},${f1(e.y)} a${f1(rx)} ${f1(ry)} 0 1 0 ${f1(rx * 2)} 0 a${f1(rx)} ${f1(ry)} 0 1 0 ${f1(-rx * 2)} 0Z`; }).join('');
  return {
    front: `<path d="M${x + 43},${y - 6} q14,-2 22,-12 q-4,10 -2,18 q-8,-6 -20,-2Z" fill="#c9304e"/>`
      + `<path fill-rule="evenodd" d="${outer}${holes}" fill="#ff4d6d" stroke="#c9304e" stroke-width="1.4"/>`
      + `<path d="M${x - 38},${y - 9} Q${x - 22},${y - 17} ${x - 6},${y - 10}" stroke="#ff9fb1" stroke-width="2" fill="none" stroke-linecap="round"/>`,
  };
}

function shades(F     )                  {
  const x = F.cx, y = F.fy - 4, w = F.eyes === 'cyclops' ? 46 : 41;
  const lens = (from        , to        ) => `M${from},${y - 10} H${to} Q${to + (to > from ? 1 : -1)},${y + 13} ${(from + to) / 2},${y + 13} Q${from - (to > from ? 1 : -1)},${y + 13} ${from},${y - 10}Z`;
  const pair = F.eyes === 'cyclops' ? lens(x - 30, x + 30) : lens(x - w, x - 4) + lens(x + 4, x + w);
  return {
    front: `<path d="${pair}" fill="#141018"/><rect x="${x - w - 2}" y="${y - 13}" width="${2 * w + 4}" height="5" rx="2.5" fill="#141018"/>`
      + `<path d="M${x - w + 8},${y - 4} L${x - w + 15},${y - 4}M${x + 12},${y - 4} L${x + 19},${y - 4}" stroke="#fff" stroke-width="2.4" stroke-linecap="round" opacity=".75"/>`
      + `<path d="M${x - w + 9},${y + 3} L${x - w + 22},${y - 6}" stroke="#7a6bff" stroke-width="1.6" stroke-linecap="round" opacity=".5"/>`,
  };
}

function stars(F     )                  {
  const eyes = eyesOf(F);
  let s = eyes.map(e => `<path d="${star5(e.x, e.y + 1, e.r * 1.15, e.r * .58)}" fill="#ff5fa8" fill-opacity=".82" stroke="#ffd1e6" stroke-width="1.8" stroke-linejoin="round"/>`
    + `<path d="${star4(e.x - e.r * .35, e.y - e.r * .25, e.r * .22)}" fill="#fff"/>`).join('');
  const [l, r] = [eyes[0] , eyes.at(-1) ];
  if (eyes.length > 1) s += `<path d="M${f1(l.x + l.r * .85)},${f1(l.y - 3)} Q${F.cx},${f1(l.y - 8)} ${f1(r.x - r.r * .85)},${f1(r.y - 3)}" stroke="#ffd1e6" stroke-width="2.4" fill="none"/>`;
  return { front: s };
}

function monocle(F     )                  {
  const e = eyesOf(F).at(-1) , r = Math.max(12, e.r * .95);
  return {
    front: `<circle cx="${e.x}" cy="${e.y}" r="${f1(r)}" fill="#fff" fill-opacity=".14" stroke="${GOLD[1]}" stroke-width="3"/>`
      + `<circle cx="${e.x}" cy="${e.y}" r="${f1(r + 1.6)}" stroke="${GOLD[2]}" stroke-width=".8" fill="none"/>`
      + `<path d="M${f1(e.x + r * .7)},${f1(e.y + r * .72)} Q${f1(e.x + r + 12)},${f1(e.y + 26)} ${f1(e.x + 4)},${f1(e.y + 44)}" stroke="${GOLD[1]}" stroke-width="1.5" fill="none" stroke-dasharray="2.5 1.5"/>`
      + `<path d="M${f1(e.x - r * .5)},${f1(e.y - r * .45)} Q${f1(e.x - r * .1)},${f1(e.y - r * .8)} ${f1(e.x + r * .3)},${f1(e.y - r * .6)}" stroke="#fff" stroke-width="1.8" fill="none" stroke-linecap="round" opacity=".8"/>`,
  };
}

function visor(F     )                  {
  const x = F.cx, y = F.fy - 4, g = F.id + 'vs', k = F.id + 'vk';
  const band = `M${x - 47},${y - 13} L${x + 47},${y - 13} L${x + 43},${y + 11} L${x + 9},${y + 11} L${x},${y + 5} L${x - 9},${y + 11} L${x - 43},${y + 11}Z`;
  const scan = F.still ? '' : `<rect class="scan" x="${x - 50}" y="${y - 14}" width="100" height="3" fill="#e9fdff" opacity=".7"/>`;
  return {
    defs: `<linearGradient id="${g}" x1="0" x2="1"><stop offset="0" stop-color="#5ff6ff"/><stop offset=".5" stop-color="#9aa6ff"/><stop offset="1" stop-color="#ff8fe0"/></linearGradient><clipPath id="${k}"><path d="${band}"/></clipPath>`,
    front: `<path d="${band}" fill="none" stroke="#7ff6ff" stroke-width="6" opacity=".22" stroke-linejoin="round"/>`
      + `<path d="${band}" fill="url(#${g})" fill-opacity=".5" stroke="#d6fcff" stroke-width="1.5" stroke-linejoin="round"/>`
      + `<g clip-path="url(#${k})">${scan}<path d="M${x - 40},${y - 8} H${x + 40}" stroke="#fff" stroke-width="1.2" opacity=".55"/></g>`
      + `<rect x="${x - 52}" y="${y - 9}" width="7" height="14" rx="2" fill="#2a2a3c"/><rect x="${x + 45}" y="${y - 9}" width="7" height="14" rx="2" fill="#2a2a3c"/>`
      + `<circle cx="${x + 48.5}" cy="${y - 4}" r="1.6" fill="#7ff6ff"/>`,
  };
}

// ---- Neck ----------------------------------------------------------------

function collar(F     , y        , inset = .86) {
  const w = F.span(y) * inset;
  return { w, d: `M${f1(F.cx - w)},${f1(y - 4)} Q${F.cx},${f1(y + 10)} ${f1(F.cx + w)},${f1(y - 4)}` };
}

function bow(F     )                  {
  const x = F.cx, y = neckline(F) + 3;
  return {
    front: `<path d="M${x},${y} C${x - 6},${y - 9} ${x - 20},${y - 13} ${x - 19},${y} C${x - 20},${y + 13} ${x - 6},${y + 9} ${x},${y}Z" fill="#ff4f8b"/>`
      + `<path d="M${x},${y} C${x + 6},${y - 9} ${x + 20},${y - 13} ${x + 19},${y} C${x + 20},${y + 13} ${x + 6},${y + 9} ${x},${y}Z" fill="#ff4f8b"/>`
      + `<path d="M${x - 5},${y - 2} Q${x - 13},${y - 6} ${x - 15},${y}M${x + 5},${y - 2} Q${x + 13},${y - 6} ${x + 15},${y}" stroke="#c42a64" stroke-width="1.5" fill="none" opacity=".7"/>`
      + `<rect x="${x - 4.5}" y="${y - 5.5}" width="9" height="11" rx="3.5" fill="#ff86b0"/>`,
  };
}

function scarf(F     )                  {
  const x = F.cx, y = neckline(F), w = F.span(y) * .93;
  const band = `M${f1(x - w)},${f1(y - 7)} Q${x},${f1(y + 8)} ${f1(x + w)},${f1(y - 7)} L${f1(x + w * 1.02)},${f1(y + 6)} Q${x},${f1(y + 23)} ${f1(x - w * 1.02)},${f1(y + 6)}Z`;
  const tail = `M${x + 12},${y + 8} L${x + 26},${y + 8} L${x + 31},${y + 37} L${x + 18},${y + 39}Z`;
  return {
    front: `<path d="${tail}" fill="#e8434f"/><path d="M${x + 18},${y + 39} l1,4 M${x + 22},${y + 38.4} l1,4 M${x + 26},${y + 37.8} l1,4 M${x + 30},${y + 37.2} l1,4" stroke="#e8434f" stroke-width="2" stroke-linecap="round"/>`
      + `<path d="M${x + 15},${y + 20} L${x + 28},${y + 19}M${x + 16},${y + 28} L${x + 29},${y + 27}" stroke="#fff1dc" stroke-width="2.4"/>`
      + `<path d="${band}" fill="#ff5d6c"/>`
      + `<path d="M${f1(x - w * .9)},${f1(y)} Q${x},${f1(y + 15)} ${f1(x + w * .9)},${f1(y)}" stroke="#fff1dc" stroke-width="2.6" fill="none" opacity=".85"/>`
      + `<path d="M${x + 10},${y + 7} Q${x + 18},${y + 2} ${x + 26},${y + 6} Q${x + 20},${y + 15} ${x + 10},${y + 7}Z" fill="#e8434f"/>`,
  };
}

function bell(F     )                  {
  const y = neckline(F), c = collar(F, y, .8), x = F.cx;
  return {
    front: `<path d="${c.d}" stroke="#d93a5b" stroke-width="6.5" fill="none" stroke-linecap="round"/><path d="${c.d}" stroke="#ff7a93" stroke-width="1.6" fill="none" stroke-linecap="round" transform="translate(0 -1.6)"/>`
      + `<circle cx="${x}" cy="${y + 13}" r="7.5" fill="${GOLD[1]}" stroke="${GOLD[2]}" stroke-width="1.4"/><path d="M${x - 4.5},${y + 14.5} H${x + 4.5}" stroke="#8a6500" stroke-width="1.6"/>`
      + `<circle cx="${x}" cy="${y + 17}" r="1.4" fill="#8a6500"/><circle cx="${x - 2.6}" cy="${y + 10}" r="1.8" fill="#fff" opacity=".8"/>`,
  };
}

function pearls(F     )                  {
  const y = neckline(F), w = F.span(y) * .8, x = F.cx;
  let s = '';
  for (let i = 0; i <= 12; i++) {
    const t = i / 12 * 2 - 1, px = x + t * w, py = y - 4 + 14 * (1 - t * t);
    s += `<circle cx="${f1(px)}" cy="${f1(py)}" r="3.3" fill="#f6f2ff"/><circle cx="${f1(px - 1)}" cy="${f1(py - 1.1)}" r="1.1" fill="#fff"/>`;
  }
  return { front: s + `<circle cx="${x}" cy="${y + 17}" r="4.6" fill="#fff4fb"/><circle cx="${x - 1.4}" cy="${y + 15.6}" r="1.5" fill="#fff"/><circle cx="${x + 1.2}" cy="${y + 18.6}" r="2" fill="#e6d9ff" opacity=".7"/>` };
}

function pendant(F     )                  {
  const y = neckline(F), c = collar(F, y, .7), x = F.cx, glint = F.still ? '' : ' class="tw"';
  return {
    front: `<path d="${c.d}" stroke="${GOLD[1]}" stroke-width="1.8" fill="none"/>`
      + `<path d="${star4(x, y + 15, 10)}" fill="${GOLD[1]}" stroke="${GOLD[2]}" stroke-width=".8"/><path d="${star4(x, y + 15, 4.2)}" fill="#fff"/>`
      + `<path${glint} d="${star4(x + 8, y + 8, 2.6)}" fill="#fff"/>`,
  };
}

function medal(F     )                  {
  const y = neckline(F) - 2, x = F.cx, g = F.id + 'md';
  return {
    defs: `<radialGradient id="${g}" cx=".35" cy=".3" r=".8"><stop offset="0" stop-color="${GOLD[0]}"/><stop offset=".6" stop-color="${GOLD[1]}"/><stop offset="1" stop-color="${GOLD[2]}"/></radialGradient>`,
    front: `<path d="M${x - 9},${y - 2} L${x - 2},${y + 12} L${x + 2},${y + 12} L${x - 3},${y - 2}Z" fill="#ff9f43"/><path d="M${x + 9},${y - 2} L${x + 2},${y + 12} L${x - 2},${y + 12} L${x + 3},${y - 2}Z" fill="#6a74f5"/>`
      + `<circle cx="${x}" cy="${y + 19}" r="9" fill="url(#${g})" stroke="${GOLD[2]}" stroke-width="1"/>`
      // A tiny pickaxe: the first miners are legend where Oriens come from.
      + `<path d="M${x - 5},${y + 16.5} Q${x},${y + 13} ${x + 5},${y + 16.5}" stroke="#7a5200" stroke-width="2" fill="none" stroke-linecap="round"/><path d="M${x},${y + 15} L${x},${y + 24}" stroke="#7a5200" stroke-width="1.8" stroke-linecap="round"/>`,
  };
}

// ---- Back ----------------------------------------------------------------

function backpack(F     )                  {
  const { cx, cy, rx, ry } = F, x0 = cx + rx * .35, top = cy - ry * .62, g = F.id + 'bp';
  const strap = (s        ) => {
    const y1 = cy - ry * .42, y2 = cy + ry * .3, w1 = F.span(y1) - 5, w2 = F.span(y2) - 4;
    return `<path d="M${f1(cx + s * w1)},${f1(y1)} Q${f1(cx + s * (w1 - 6))},${f1((y1 + y2) / 2)} ${f1(cx + s * w2)},${f1(y2)}" stroke="#8a5a1f" stroke-width="5" fill="none" stroke-linecap="round"/>`
      + `<rect x="${f1(cx + s * (w1 - 3) - 3.5)}" y="${f1((y1 + y2) / 2 - 3)}" width="7" height="6" rx="1.5" fill="${GOLD[1]}"/>`;
  };
  return {
    defs: `<linearGradient id="${g}" x1="0" x2="0" y1="0" y2="1"><stop offset="0" stop-color="#ffc46b"/><stop offset="1" stop-color="#d98a2b"/></linearGradient>`,
    back: `<path d="M${f1(x0 + 26)},${f1(top - 4)} V${f1(top - 30)}" stroke="#8a5a1f" stroke-width="1.8"/><path d="M${f1(x0 + 26)},${f1(top - 30)} l16,5 l-16,5Z" fill="${F.gl}"/>`
      + `<rect x="${f1(x0)}" y="${f1(top)}" width="${f1(rx * .65 + 14)}" height="${f1(ry * 1.2)}" rx="13" fill="url(#${g})"/>`
      + `<path d="M${f1(x0)},${f1(top + 18)} Q${f1(x0 + rx * .33 + 7)},${f1(top + 26)} ${f1(x0 + rx * .65 + 14)},${f1(top + 18)}" stroke="#a8641c" stroke-width="2" fill="none"/>`
      + `<rect x="${f1(x0 + rx * .65 - 4)}" y="${f1(top + ry * .55)}" width="16" height="${f1(ry * .45)}" rx="6" fill="#e9a346" stroke="#a8641c" stroke-width="1.5"/>`,
    front: strap(-1) + strap(1),
  };
}

function cape(F     )                  {
  const { cx, cy, rx, ry } = F, g = F.id + 'cp';
  // Caught by the wind: it billows out behind one side, rippling at the hem.
  const top = cy - ry * .55, X = (k        ) => f1(cx - rx * k), Y = (k        ) => f1(cy + ry * k);
  const d = `M${f1(cx + rx * .55)},${f1(top)} Q${X(.2)},${f1(top - 6)} ${X(.6)},${f1(top)} C${X(1.35)},${Y(-.5)} ${X(1.75)},${Y(-.1)} ${X(1.72)},${Y(.32)}`
    + ` Q${X(1.55)},${Y(.36)} ${X(1.5)},${Y(.55)} Q${X(1.3)},${Y(.58)} ${X(1.22)},${Y(.8)} Q${X(1)},${Y(.8)} ${X(.9)},${Y(1.02)}`
    + ` L${f1(cx + rx * .85)},${Y(1.02)} Q${f1(cx + rx * 1.12)},${Y(.4)} ${f1(cx + rx * .55)},${f1(top)}Z`;
  return {
    defs: `<linearGradient id="${g}" x1="1" x2="0" y1="0" y2="1"><stop offset="0" stop-color="#ff6b72"/><stop offset=".55" stop-color="#e5484d"/><stop offset="1" stop-color="#9c1f2b"/></linearGradient>`,
    back: `<g class="sway"><path d="${d}" fill="url(#${g})"/>`
      + `<path d="M${X(.75)},${Y(-.3)} Q${X(1.3)},${Y(-.1)} ${X(1.45)},${Y(.35)}M${X(.7)},${Y(0)} Q${X(1.05)},${Y(.3)} ${X(1.1)},${Y(.62)}" stroke="#7d1620" stroke-width="2.2" fill="none" opacity=".45" stroke-linecap="round"/>`
      + `<path d="M${X(1.65)},${Y(.05)} Q${X(1.7)},${Y(.2)} ${X(1.68)},${Y(.3)}" stroke="#ffb0b4" stroke-width="2" fill="none" opacity=".6" stroke-linecap="round"/></g>`,
  };
}

function wings(F     , kind                             )                  {
  const { cx, cy, rx, ry } = F, flap = F.still ? '' : 'flap ';
  const side = (s        ) => {
    const sx = cx + s * rx * .55, sy = cy - ry * .3, X = (d        ) => f1(cx + s * (rx + d));
    if (kind === 'bat') {
      const d = `M${f1(sx)},${f1(sy)} Q${X(14)},${f1(cy - ry * 1.05)} ${X(48)},${f1(cy - ry * .82)} Q${X(42)},${f1(cy - ry * .3)} ${X(40)},${f1(cy - ry * .05)} Q${X(32)},${f1(cy - ry * .2)} ${X(26)},${f1(cy + ry * .08)} Q${X(18)},${f1(cy - ry * .08)} ${X(10)},${f1(cy + ry * .2)} Q${X(2)},${f1(cy + ry * .05)} ${f1(cx + s * rx * .7)},${f1(cy + ry * .25)}Z`;
      return `<g class="${flap}${s < 0 ? 'l' : 'r'}"><path d="${d}" fill="#4b2a72"/><path d="M${f1(sx)},${f1(sy)} L${X(48)},${f1(cy - ry * .82)}M${X(16)},${f1(cy - ry * .7)} L${X(26)},${f1(cy + ry * .08)}M${X(30)},${f1(cy - ry * .78)} L${X(40)},${f1(cy - ry * .05)}" stroke="#8d66c9" stroke-width="2" fill="none" stroke-linecap="round"/></g>`;
    }
    if (kind === 'fairy') {
      const u = `<ellipse cx="${X(18)}" cy="${f1(cy - ry * .48)}" rx="27" ry="17" transform="rotate(${s * -28} ${X(18)} ${f1(cy - ry * .48)})" fill="#8ff0ff" fill-opacity=".32" stroke="#c9fbff" stroke-width="1.6"/>`;
      const l = `<ellipse cx="${X(9)}" cy="${f1(cy + ry * .08)}" rx="18" ry="11" transform="rotate(${s * 22} ${X(9)} ${f1(cy + ry * .08)})" fill="#ffb3e1" fill-opacity=".34" stroke="#ffdcf1" stroke-width="1.6"/>`;
      const vein = `<path d="M${f1(sx)},${f1(sy)} Q${X(16)},${f1(cy - ry * .5)} ${X(36)},${f1(cy - ry * .62)}" stroke="#fff" stroke-width="1" fill="none" opacity=".6"/>`;
      return `<g class="${flap}${s < 0 ? 'l' : 'r'}">${u}${l}${vein}<path d="${star4(+X(30), cy - ry * .6, 2.4)}" fill="#fff"/></g>`;
    }
    // Feathers: three rows, long at the tip, short at the shoulder.
    let rows = '';
    for (const [i, len, tone] of [[0, 52, '#e9e6ff'], [1, 40, '#f6f4ff'], [2, 28, '#ffffff']]                              ) {
      const y0 = cy - ry * (.5 - i * .14);
      let d = `M${f1(sx)},${f1(sy + i * 4)} Q${X(len * .5)},${f1(y0 - 30 + i * 8)} ${X(len)},${f1(y0 - 14 + i * 6)}`;
      for (let k = 0; k < 4; k++) d += ` Q${X(len - k * len / 4 - 2)},${f1(y0 + 6 + i * 4)} ${X(len - (k + 1) * len / 4)},${f1(y0 - 2 + i * 6 + k * 3)}`;
      rows += `<path d="${d} L${f1(sx)},${f1(sy + 12 + i * 4)}Z" fill="${tone}" stroke="#c9c0ff" stroke-width="1"/>`;
    }
    return `<g class="${flap}${s < 0 ? 'l' : 'r'}">${rows}</g>`;
  };
  return { back: side(-1) + side(1) };
}

function jetpack(F     )                  {
  const { cx, cy, ry } = F, g = F.id + 'jp', flick = F.still ? '' : ' class="flick"';
  const tank = (s        ) => {
    const x = cx + s * (F.span(cy - ry * .1) + 2) - 10, top = cy - ry * .55, h = ry * .95;
    return `<rect x="${f1(x)}" y="${f1(top)}" width="20" height="${f1(h)}" rx="10" fill="url(#${g})"/>`
      + `<rect x="${f1(x)}" y="${f1(top + 9)}" width="20" height="5" fill="#ff5d6c"/>`
      + `<path d="M${f1(x + 4)},${f1(top + h - 1)} L${f1(x + 16)},${f1(top + h - 1)} L${f1(x + 14)},${f1(top + h + 6)} L${f1(x + 6)},${f1(top + h + 6)}Z" fill="#555a6e"/>`
      + `<path${flick} d="M${f1(x + 6)},${f1(top + h + 6)} Q${f1(x + 10)},${f1(top + h + 30)} ${f1(x + 14)},${f1(top + h + 6)}Z" fill="#ffb347"/>`
      + `<path${flick} d="M${f1(x + 8)},${f1(top + h + 6)} Q${f1(x + 10)},${f1(top + h + 18)} ${f1(x + 12)},${f1(top + h + 6)}Z" fill="#fff6d6"/>`;
  };
  return {
    defs: `<linearGradient id="${g}" x1="0" x2="1"><stop offset="0" stop-color="#8a90a8"/><stop offset=".35" stop-color="#f2f4fa"/><stop offset="1" stop-color="#6b7088"/></linearGradient>`,
    back: tank(-1) + tank(1),
  };
}

// ---- Aura ----------------------------------------------------------------

/** Things circling the Orien: half behind it, half in front, the same
 *  moving copy clipped twice. `make` draws one at 0,0. */
function orbit(F     , key        , count        , R        , r        , oy        , seconds        , make                       )                  {
  const { cx } = F, back = F.id + key + 'b', front = F.id + key + 'f';
  const path = `M${cx + R},${oy} A${R} ${r} 0 1 1 ${cx - R},${oy} A${R} ${r} 0 1 1 ${cx + R},${oy}`;
  const ring = Array.from({ length: count }, (_, i) => {
    const at = i / count;
    if (F.still) {
      const a = at * Math.PI * 2;
      return `<g transform="translate(${f1(cx + Math.cos(a) * R)} ${f1(oy + Math.sin(a) * r)})">${make(i)}</g>`;
    }
    return `<g>${make(i)}<animateMotion dur="${seconds}s" begin="${f1(-at * seconds)}s" repeatCount="indefinite" path="${path}"/></g>`;
  }).join('');
  return {
    defs: `<clipPath id="${back}"><rect x="-60" y="-60" width="320" height="${oy + 60}"/></clipPath><clipPath id="${front}"><rect x="-60" y="${oy}" width="320" height="300"/></clipPath>`,
    back: `<g clip-path="url(#${back})">${ring}</g>`,
    front: `<g clip-path="url(#${front})">${ring}</g>`,
  };
}

function sparkles(F     )                  {
  const { cx, cy } = F;
  return {
    over: [[-80, -30, 9, 0], [76, -48, 7, .4], [84, 24, 10, .8], [-72, 40, 7, 1.2], [-34, -84, 6, .6], [44, -86, 8, 1]]
      .map(([x, y, s, d]) => `<path class="tw" style="animation-delay:${d}s" d="${star4(cx + x , cy + y , s )}" fill="#fff8d6"/>`).join(''),
  };
}

function notes(F     )                  {
  const { cx, cy } = F, tones = ['#fff3c4', '#ffb3e1', '#8ff0ff', '#d3c4ff'];
  const note = (x        , y        , i        , two         ) => {
    const c = tones[i % tones.length] ;
    const one = (hx        ) => `<ellipse cx="${hx}" cy="${y}" rx="4.6" ry="3.4" transform="rotate(-22 ${hx} ${y})" fill="${c}"/><path d="M${hx + 3.8},${y - 1} V${y - 17}" stroke="${c}" stroke-width="1.8"/>`;
    return two ? `${one(x)}${one(x + 11)}<path d="M${x + 3.8},${y - 17} L${x + 14.8},${y - 19} V${y - 15} L${x + 3.8},${y - 13}Z" fill="${c}"/>`
      : `${one(x)}<path d="M${x + 3.8},${y - 17} q6,3 5,10 q-1,-5 -5,-6Z" fill="${c}"/>`;
  };
  return {
    over: [[-84, -10, 0], [70, -54, 1.1], [80, 18, 2.2], [-60, -66, 3.3]].map(([x, y, d], i) =>
      `<g class="drift" style="animation-delay:${d}s">${note(cx + x , cy + y , i, i % 2 === 1)}</g>`).join(''),
  };
}

function hearts(F     )                  {
  return orbit(F, 'h', 3, 90, 22, F.cy - 4, 7, i => `<path d="${heart(0, 0, 9)}" fill="${['#ff7aa8', '#ff9ec4', '#ff5f95'][i]}"/><circle cx="-3.4" cy="-4" r="2" fill="#fff" opacity=".7"/>`);
}

function moon(F     )                  {
  return orbit(F, 'm', 1, 94, 26, F.cy - F.ry * .45, 11, () =>
    `<circle r="11" fill="#f4f1d0"/><circle cx="-3.5" cy="-3" r="3" fill="#d8d3a8"/><circle cx="3.8" cy="3.6" r="2" fill="#d8d3a8"/><circle cx="4" cy="-4.4" r="1.3" fill="#d8d3a8"/>`);
}

function blocks(F     )                  {
  const tones                             = [['#ffe2a8', '#ffc46b', '#e09b3a'], ['#ffd0ea', '#ff9ad5', '#d9659f'], ['#ddd4ff', '#b9a8ff', '#8a77e0'], ['#c9fbff', '#8ff0ff', '#4fbcd0']];
  const cube = (i        ) => {
    const [t, l, r] = tones[i] , s = 8;
    return `<path d="M0,${-s} L${s},${-s / 2} L0,0 L${-s},${-s / 2}Z" fill="${t}"/><path d="M${-s},${-s / 2} L0,0 L0,${s} L${-s},${s / 2}Z" fill="${l}"/><path d="M${s},${-s / 2} L0,0 L0,${s} L${s},${s / 2}Z" fill="${r}"/>`;
  };
  const o = orbit(F, 'k', 4, 92, 20, F.cy + 4, 9, cube);
  // The chain they came down: a faint ring of links behind and in front.
  const R = 92, r = 20, oy = F.cy + 4, cx = F.cx;
  const ring = (sweep       ) => `<path d="M${cx + R},${oy} A${R} ${r} 0 0 ${sweep} ${cx - R},${oy}" stroke="#ffffff" stroke-width="1.2" stroke-dasharray="5 4" fill="none" opacity=".35"/>`;
  return { ...o, back: ring(0) + o.back, front: ring(1) + o.front };
}

function sunrays(F     )                  {
  const { cx, cy } = F;
  let s = '';
  for (let i = 0; i < 12; i++) s += `<rect x="${cx - 4}" y="${cy - 110}" width="8" height="${i % 2 ? 26 : 34}" rx="4" fill="${F.gl}" opacity=".5" transform="rotate(${i * 30} ${cx} ${cy})"/>`;
  return { under: `<g class="spin" style="transform-origin:${cx}px ${cy}px">${s}</g>` };
}

/** Every piece by its shop id. */
const PIECES                        = {
  'hat-party': { slot: 'hat', draw: party },
  'hat-beanie': { slot: 'hat', draw: beanie },
  'hat-flowers': { slot: 'hat', draw: flowers },
  'hat-wizard': { slot: 'hat', draw: wizard },
  'hat-halo': { slot: 'hat', draw: halo },
  'hat-crown': { slot: 'hat', draw: crown },
  'face-glasses': { slot: 'face', draw: glasses },
  'face-mask': { slot: 'face', draw: mask },
  'face-shades': { slot: 'face', draw: shades },
  'face-stars': { slot: 'face', draw: stars },
  'face-monocle': { slot: 'face', draw: monocle },
  'face-visor': { slot: 'face', draw: visor },
  'neck-bow': { slot: 'neck', draw: bow },
  'neck-scarf': { slot: 'neck', draw: scarf },
  'neck-bell': { slot: 'neck', draw: bell },
  'neck-pearls': { slot: 'neck', draw: pearls },
  'neck-pendant': { slot: 'neck', draw: pendant },
  'neck-medal': { slot: 'neck', draw: medal },
  'back-backpack': { slot: 'back', draw: backpack },
  'back-cape': { slot: 'back', draw: cape },
  'back-bat': { slot: 'back', draw: F => wings(F, 'bat') },
  'back-fairy': { slot: 'back', draw: F => wings(F, 'fairy') },
  'back-jetpack': { slot: 'back', draw: jetpack },
  'back-feathers': { slot: 'back', draw: F => wings(F, 'feather') },
  'aura-notes': { slot: 'aura', draw: notes },
  'aura-hearts': { slot: 'aura', draw: hearts },
  'aura-sparkles': { slot: 'aura', draw: sparkles },
  'aura-moon': { slot: 'aura', draw: moon },
  'aura-blocks': { slot: 'aura', draw: blocks },
  'aura-sunrays': { slot: 'aura', draw: sunrays },
};

/** The Orien outfits are shown on when there's none of your own to dress. */
const SAMPLE_ORIEN = 13;

const isOutfitSlot = (slot        )                     => (OUTFIT_SLOTS                     ).includes(slot);

/** Only the outfit's slots from a look, or nothing when none are worn. */
function outfitOf(look                                                              )                {
  if (!look) return null;
  const out         = {};
  for (const slot of OUTFIT_SLOTS) if (look[slot]) out[slot] = look[slot];
  return Object.keys(out).length ? out : null;
}

/** The outfit drawn for one creature. `close` (small faces in lists) keeps
 *  only what's on its head, face and neck. Neck before face before hat, so
 *  a hat's brim sits over glasses and glasses over a scarf's top. */
function dress(outfit                           , F     , close = false)         {
  const out         = { defs: '', under: '', back: '', front: '', over: '', top: Infinity };
  if (!outfit) return out;
  const order               = close ? ['neck', 'face', 'hat'] : ['aura', 'back', 'neck', 'face', 'hat'];
  for (const slot of order) {
    const id = outfit[slot], piece = id ? PIECES[id] : undefined;
    if (!piece || piece.slot !== slot) continue;
    const drawn = piece.draw(F);
    out.defs += drawn.defs ?? '';
    out.under += drawn.under ?? '';
    out.back += drawn.back ?? '';
    out.front += drawn.front ?? '';
    out.over += drawn.over ?? '';
    if (drawn.top != null) out.top = Math.min(out.top, drawn.top);
  }
  return out;
}
return { dress };
})();
// How an Orien (the pet) looks, drawn by code from its seed. The Market
// keeps only the seed and the name; every app draws the same creature from
// it. Never reorder or change the draws below: that would change how every
// Orien already hatched looks. What it wears (outfits.ts) is drawn over it.
//
// The Market runs this file and outfits.ts too (types stripped, in
// crates/market/src/pet_draw.js) to make each Orien's face its profile
// picture, for wallets that can't draw Oriens (1.x, the iPhone and Android
// apps). After changing either, run scripts/pet-faces.ts; tests/
// pet-face.test.ts fails until you do.

/** Its level by days fed: Visitor, Local at 7, Regular at 30, Legend at 100. */

// A Market from before the levels were renamed still sends these.
const RENAMED                        = { Baby: 'Visitor', Young: 'Local', Grown: 'Regular', Radiant: 'Legend' };
/** The level as this app names it, whichever name the Market sent. */
const level = (stage        )        => RENAMED[stage] ?? stage         ;
/** The Market's moods: fed today, or 1, 2, 3 and 4+ days without food. */

function rng(seed        ) {
  let a = seed >>> 0;
  return () => {
    a = a + 0x6D2B79F5 | 0;
    let t = Math.imul(a ^ a >>> 15, 1 | a);
    t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
    return ((t ^ t >>> 14) >>> 0) / 4294967296;
  };
}
const pick =     (r              , list              ) => list[Math.floor(r() * list.length)] ;
const f1 = (n        ) => n.toFixed(1);
function mix(from        , to        , k        ) {
  const parts = (x        ) => [1, 3, 5].map(i => parseInt(x.slice(i, i + 2), 16));
  const a = parts(from), b = parts(to);
  return '#' + a.map((v, i) => Math.round(v + (b[i]  - v) * k).toString(16).padStart(2, '0')).join('');
}

const PALETTES            = [
  { b: '#ffb86b', a: '#ff6f7d', g: '#ffcf7a' }, { b: '#3fd3c4', a: '#3a8bff', g: '#76f3ff' },
  { b: '#9d86ff', a: '#ff79d2', g: '#c3a6ff' }, { b: '#86cf63', a: '#2f9e6e', g: '#bff58a' },
  { b: '#ff7a59', a: '#ffc93d', g: '#ff9d6b' }, { b: '#9fd2ff', a: '#6b8cff', g: '#d2eeff' },
  { b: '#ff8db6', a: '#a86bff', g: '#ffb3cf' }, { b: '#ffcf54', a: '#ff8f1f', g: '#ffe184' },
  { b: '#6a74f5', a: '#33d6ff', g: '#9aa3ff' }, { b: '#ff9a7c', a: '#35d1b1', g: '#ffc1ad' },
  { b: '#d3a6ff', a: '#5fe3ff', g: '#e6c6ff' }, { b: '#7ee8c3', a: '#ff8fa3', g: '#aef7dc' },
];
const PRISM          = { b: '#ffb3e1', a: '#7a5cff', g: '#ffffff', rare: 'prism' };
const COSMIC          = { b: '#2b2266', a: '#9f8cff', g: '#8d7bff', rare: 'cosmic' };
const SHAPES = ['orb', 'bean', 'drop', 'bun', 'star', 'cloud'];
const EYES = ['round', 'round', 'sparkle', 'sparkle', 'sleepy', 'dot', 'happy', 'star', 'cyclops', 'mismatch'];
const MOUTHS = ['smile', 'smile', 'cat', 'o', 'fang'];
const EARS = ['none', 'cat', 'bunny', 'antenna', 'horns', 'sprout', 'flame', 'rays'];
const MARKS = ['none', 'spots', 'belly', 'belly', 'stripes', 'freckles'];
const TAILS = ['none', 'none', 'wisp', 'comet', 'fluffy', 'leaf', 'ring'];

const cache = new Map               ();
/** The Orien that `seed` draws: 12 coats plus two rare ones (4% each). */
function looks(seed        )        {
  const known = cache.get(seed);
  if (known) return known;
  const r = rng(seed), x = r();
  const pal = x < .04 ? PRISM : x < .08 ? COSMIC : pick(r, PALETTES);
  const made = { seed, pal, shape: pick(r, SHAPES), eyes: pick(r, EYES), mouth: pick(r, MOUTHS), ears: pick(r, EARS),
    mark: pick(r, MARKS), tail: pick(r, TAILS) };
  if (cache.size > 64) cache.clear();
  cache.set(seed, made);
  return made;
}

const DIM                                           = {
  orb: [58, 54, 1], bean: [55, 58, 1], drop: [54, 56, 1.18], bun: [66, 46, 1], star: [58, 56, 1.13], cloud: [60, 52, 1.05],
};
function point(shape        , cx        , cy        , rx        , ry        , angle        ) {
  let r = 1;
  if (shape === 'star') r = 1 + .13 * Math.cos(5 * (angle + Math.PI / 2));
  if (shape === 'cloud') r = 1 + .05 * Math.cos(8 * (angle + Math.PI / 2));
  const c = Math.cos(angle), s = Math.sin(angle);
  let x = c * rx * r, y = s * ry * r;
  if (shape === 'drop') { const t = (s + 1) / 2; x *= .55 + .45 * Math.pow(t, .6); if (y < 0) y *= 1.18; }
  if (shape === 'bean') x *= 1 + .08 * s;
  if (shape === 'bun') { x = Math.sign(c) * Math.pow(Math.abs(c), .6) * rx; y = Math.sign(s) * Math.pow(Math.abs(s), .75) * ry; }
  return [cx + x, cy + y]         ;
}
function bodyPath(shape        , cx        , cy        , rx        , ry        ) {
  const n = 48, p                                = [];
  for (let i = 0; i < n; i++) p.push(point(shape, cx, cy, rx, ry, i / n * Math.PI * 2 - Math.PI / 2));
  let d = `M${f1(p[0] [0])},${f1(p[0] [1])}`;
  for (let i = 0; i < n; i++) {
    const p0 = p[(i - 1 + n) % n] , q1 = p[i] , q2 = p[(i + 1) % n] , p3 = p[(i + 2) % n] ;
    d += `C${f1(q1[0] + (q2[0] - p0[0]) / 6)},${f1(q1[1] + (q2[1] - p0[1]) / 6)} ${f1(q2[0] - (p3[0] - q1[0]) / 6)},${f1(q2[1] - (p3[1] - q1[1]) / 6)} ${f1(q2[0])},${f1(q2[1])}`;
  }
  return d + 'Z';
}
const star4 = (x        , y        , s        ) =>
  `M${x},${y - s}Q${x + s * .18},${y - s * .18} ${x + s},${y}Q${x + s * .18},${y + s * .18} ${x},${y + s}Q${x - s * .18},${y + s * .18} ${x - s},${y}Q${x - s * .18},${y - s * .18} ${x},${y - s}Z`;
function star5(x        , y        , outer        , inner        ) {
  let d = '';
  for (let i = 0; i < 10; i++) {
    const a = -Math.PI / 2 + i * Math.PI / 5, q = i % 2 ? inner : outer;
    d += (i ? 'L' : 'M') + f1(x + Math.cos(a) * q) + ',' + f1(y + Math.sin(a) * q);
  }
  return d + 'Z';
}
const INK = '#1c1628';

function eyeSet(T       , G          , face                               ) {
  const { cx, fy } = G, dx = 21, ey = fy - 4, out           = [];
  if (face === 'asleep') {
    for (const s of [-1, 1]) out.push(`<path d="M${cx + s * dx - 9},${ey} Q${cx + s * dx},${ey + 7} ${cx + s * dx + 9},${ey}" stroke="${INK}" stroke-width="3.4" fill="none" stroke-linecap="round"/>`);
    return out.join('');
  }
  const one = (x        , y        , k        , type        ) => {
    if (type === 'dot') return `<ellipse cx="${x}" cy="${y}" rx="${5.5 * k}" ry="${7 * k}" fill="${INK}"/><circle cx="${x - 1.6 * k}" cy="${y - 2.6 * k}" r="${1.8 * k}" fill="#fff"/>`;
    if (type === 'happy') return `<path d="M${x - 9 * k},${y + 3} Q${x},${y - 9 * k} ${x + 9 * k},${y + 3}" stroke="${INK}" stroke-width="3.6" fill="none" stroke-linecap="round"/>`;
    const big = type === 'sparkle' || type === 'cyclops';
    let s = `<ellipse cx="${x}" cy="${y}" rx="${(big ? 13 : 11) * k}" ry="${(big ? 14 : 12) * k}" fill="#fff"/>`;
    if (type === 'star') s += `<path d="${star5(x, y + 1, 8.5 * k, 3.8 * k)}" fill="${T.pal.a}"/><circle cx="${x}" cy="${y + 1}" r="${2.4 * k}" fill="${INK}"/>`;
    else if (big) s += `<circle cx="${x}" cy="${y + 1.5}" r="${9.5 * k}" fill="${mix(T.pal.a, '#000000', .15)}"/><circle cx="${x}" cy="${y + 1.5}" r="${5.6 * k}" fill="${INK}"/><circle cx="${x + 3.5 * k}" cy="${y + 5 * k}" r="${1.6 * k}" fill="#fff" opacity=".8"/>`;
    else s += `<circle cx="${x}" cy="${y + 1.5}" r="${7 * k}" fill="${INK}"/>`;
    if (type !== 'star') s += `<circle cx="${x - 3.2 * k}" cy="${y - 3.6 * k}" r="${2.8 * k}" fill="#fff"/>`;
    if (type === 'sleepy') s += `<path d="M${x - 12 * k},${y - 1} Q${x},${y - 15 * k} ${x + 12 * k},${y - 1} L${x + 12 * k},${y - 16 * k} L${x - 12 * k},${y - 16 * k}Z" fill="${T.pal.b}"/><path d="M${x - 11.5 * k},${y - 1} Q${x},${y - 4 * k} ${x + 11.5 * k},${y - 1}" stroke="${INK}" stroke-width="2" fill="none"/>`;
    return s;
  };
  const k = G.little ? 1.15 : 1;
  if (T.eyes === 'cyclops') out.push(one(cx, ey - 2, 1.35 * k, 'cyclops'));
  else if (T.eyes === 'mismatch') { out.push(one(cx - dx, ey, 1.12 * k, 'round')); out.push(one(cx + dx, ey + 1, .7 * k, 'round')); }
  else for (const s of [-1, 1]) out.push(one(cx + s * dx, ey, k, T.eyes));
  const brows = face === 'hungry'
    ? `<path d="M${cx - 30},${ey - 17} L${cx - 13},${ey - 21}M${cx + 30},${ey - 17} L${cx + 13},${ey - 21}" stroke="${INK}" stroke-width="3" stroke-linecap="round"/>` : '';
  return `<g class="eyes">${out.join('')}</g>${brows}`;
}

function mouthOf(T       , G          , face                               , eat         ) {
  const x = G.cx, y = G.fy + 15;
  if (eat) return `<g class="mouth"><ellipse cx="${x}" cy="${y + 1}" rx="8" ry="7" fill="${INK}"/><ellipse cx="${x}" cy="${y + 4}" rx="4.5" ry="2.6" fill="#ff7d92"/></g>`;
  if (face === 'asleep') return `<g class="mouth"><ellipse cx="${x}" cy="${y + 1}" rx="3" ry="3.6" fill="${INK}"/></g>`;
  if (face === 'hungry') return `<g class="mouth"><path d="M${x - 7},${y + 3} Q${x},${y - 3} ${x + 7},${y + 3}" stroke="${INK}" stroke-width="3" fill="none" stroke-linecap="round"/></g>`;
  const mouths                         = {
    smile: `<path d="M${x - 8},${y - 1} Q${x},${y + 7} ${x + 8},${y - 1}" stroke="${INK}" stroke-width="3" fill="none" stroke-linecap="round"/>`,
    cat: `<path d="M${x - 9},${y - 1} Q${x - 4.5},${y + 5} ${x},${y - 1} Q${x + 4.5},${y + 5} ${x + 9},${y - 1}" stroke="${INK}" stroke-width="2.8" fill="none" stroke-linecap="round"/>`,
    o: `<ellipse cx="${x}" cy="${y + 1}" rx="3.6" ry="4.6" fill="${INK}"/>`,
    fang: `<path d="M${x - 9},${y - 1} Q${x},${y + 8} ${x + 9},${y - 1}" stroke="${INK}" stroke-width="3" fill="none" stroke-linecap="round"/><path d="M${x + 2},${y + 2.4} L${x + 4.5},${y + 7} L${x + 6.5},${y + 1.4}Z" fill="#fff"/>`,
  };
  return `<g class="mouth">${mouths[T.mouth] ?? ''}</g>`;
}

function earsOf(T       , G          ) {
  const { cx, ty, b, a, gl } = G, dk = mix(b, '#000000', .18), lt = mix(b, '#ffffff', .35);
  const side = (draw                       ) => [-1, 1].map(draw).join('');
  switch (T.ears) {
    case 'cat': return side(s => `<path d="M${cx + s * 14},${ty + 16} L${cx + s * 40},${ty - 18} L${cx + s * 46},${ty + 26}Z" fill="${dk}"/><path d="M${cx + s * 22},${ty + 14} L${cx + s * 38},${ty - 6} L${cx + s * 41},${ty + 18}Z" fill="${a}" opacity=".7"/>`);
    case 'bunny': return side(s => `<ellipse cx="${cx + s * 20}" cy="${ty - 16}" rx="11" ry="30" transform="rotate(${s * 14} ${cx + s * 20} ${ty - 16})" fill="${dk}"/><ellipse cx="${cx + s * 20}" cy="${ty - 14}" rx="5" ry="20" transform="rotate(${s * 14} ${cx + s * 20} ${ty - 14})" fill="${a}" opacity=".6"/>`);
    case 'antenna': return side(s => `<path d="M${cx + s * 12},${ty + 10} Q${cx + s * 18},${ty - 18} ${cx + s * 30},${ty - 28}" stroke="${dk}" stroke-width="3.5" fill="none" stroke-linecap="round"/><circle class="tw" cx="${cx + s * 31}" cy="${ty - 29}" r="7" fill="${gl}"/>`);
    case 'horns': return side(s => `<path d="M${cx + s * 14},${ty + 12} Q${cx + s * 24},${ty - 16} ${cx + s * 38},${ty - 22} Q${cx + s * 30},${ty - 4} ${cx + s * 30},${ty + 16}Z" fill="${lt}" stroke="${dk}" stroke-width="1.5"/>`);
    case 'sprout': return `<path d="M${cx},${ty + 8} Q${cx + 2},${ty - 8} ${cx},${ty - 16}" stroke="#4caf6a" stroke-width="3.5" fill="none" stroke-linecap="round"/><path d="M${cx},${ty - 14} Q${cx - 22},${ty - 30} ${cx - 28},${ty - 14} Q${cx - 14},${ty - 6} ${cx},${ty - 14}Z" fill="#7ad36b"/><path d="M${cx},${ty - 16} Q${cx + 20},${ty - 36} ${cx + 28},${ty - 20} Q${cx + 14},${ty - 10} ${cx},${ty - 16}Z" fill="#9be37f"/>`;
    case 'flame': return `<path class="flick" d="M${cx},${ty - 30} Q${cx + 16},${ty - 12} ${cx + 10},${ty + 6} Q${cx},${ty + 12} ${cx - 10},${ty + 6} Q${cx - 16},${ty - 10} ${cx - 3},${ty - 18} Q${cx - 2},${ty - 8} ${cx + 3},${ty - 12} Q${cx + 6},${ty - 20} ${cx},${ty - 30}Z" fill="${gl}"/><path class="flick" d="M${cx},${ty - 14} Q${cx + 7},${ty - 4} ${cx + 4},${ty + 6} L${cx - 4},${ty + 6} Q${cx - 7},${ty - 4} ${cx},${ty - 14}Z" fill="#fff" opacity=".7"/>`;
    case 'rays': {
      let s = '';
      for (let i = -2; i <= 2; i++) s += `<rect x="${cx - 3.5}" y="${ty - 26}" width="7" height="20" rx="3.5" fill="${gl}" transform="rotate(${i * 22} ${cx} ${ty + 16})"/>`;
      return s;
    }
  }
  return '';
}

function tailOf(T       , G          , part                  ) {
  const { cx, cy, rx, ry, b, a, gl, id } = G, dk = mix(b, '#000000', .15), sx = cx + rx * .82, sy = cy + ry * .45;
  if (T.tail === 'ring') {
    const arc = (sweep        ) => `<path d="M${cx - 88},${cy + 6} A88 19 0 0 ${sweep} ${cx + 88},${cy + 6}" stroke="${a}" stroke-width="6" fill="none" opacity=".9" transform="rotate(-12 ${cx} ${cy + 6})"/>`;
    return part === 'back' ? arc(1) : arc(0);
  }
  if (part !== 'back') return '';
  switch (T.tail) {
    case 'wisp': return `<path d="M${sx - 6},${sy} C${sx + 26},${sy + 12} ${sx + 40},${sy - 26} ${sx + 22},${sy - 36}" stroke="${dk}" stroke-width="10" fill="none" stroke-linecap="round"/><circle cx="${sx + 20}" cy="${sy - 37}" r="6" fill="${gl}"/>`;
    case 'comet': return `<path d="M${sx - 10},${sy - 12} L${sx + 66},${sy - 36} L${sx - 4},${sy + 10}Z" fill="url(#${id}c)"/>`;
    case 'fluffy': return `<circle cx="${sx + 12}" cy="${sy + 2}" r="13" fill="${mix(b, '#ffffff', .3)}"/><circle cx="${sx + 22}" cy="${sy - 9}" r="10" fill="${mix(b, '#ffffff', .45)}"/><circle cx="${sx + 8}" cy="${sy - 12}" r="8" fill="${mix(b, '#ffffff', .2)}"/>`;
    case 'leaf': return `<path d="M${sx - 4},${sy} Q${sx + 30},${sy - 6} ${sx + 44},${sy - 30} Q${sx + 14},${sy - 30} ${sx - 4},${sy}Z" fill="${a}"/><path d="M${sx},${sy - 2} Q${sx + 22},${sy - 12} ${sx + 40},${sy - 28}" stroke="#fff" stroke-width="1.5" opacity=".5" fill="none"/>`;
  }
  return '';
}

function markOf(T       , G          ) {
  const { cx, cy, rx, ry, a, b, seed } = G, r = rng(seed + 7);
  switch (T.mark) {
    case 'spots': {
      let s = '';
      for (let i = 0; i < 6; i++) s += `<circle cx="${f1(cx + (r() - .5) * rx * 1.7)}" cy="${f1(cy + (r() - .5) * ry * 1.5)}" r="${f1(5 + r() * 8)}" fill="${a}" opacity=".32"/>`;
      return s;
    }
    case 'belly': return `<ellipse cx="${cx}" cy="${cy + ry * .42}" rx="${rx * .6}" ry="${ry * .48}" fill="${mix(b, '#ffffff', .55)}" opacity=".85"/>`;
    case 'stripes': return [0, 1, 2].map(i => `<path d="M${cx - rx - 5},${cy - ry * .55 + i * 15} Q${cx},${cy - ry * .75 + i * 15} ${cx + rx + 5},${cy - ry * .55 + i * 15}" stroke="${a}" stroke-width="6" fill="none" opacity=".3"/>`).join('');
    case 'freckles': return [[-34, 10], [-27, 16], [-38, 18], [34, 10], [27, 16], [38, 18]].map(([x, y]) => `<path d="${star4(cx + x , G.fy + y , 3.2)}" fill="#fff" opacity=".62"/>`).join('');
  }
  return '';
}

const SCALE                        = { Visitor: .64, Local: .82, Regular: 1, Legend: 1 };
let ids = 0;

/** The face an Orien shows for its mood. */
function face(mood                  ) {
  return mood === 'sleepy' || mood === 'asleep' ? 'asleep' : mood === 'hungry' || mood === 'missed' ? 'hungry' : 'happy';
}

/**
 * The whole creature as SVG markup (viewBox 0 0 200 210), standing on its
 * shadow. `close` draws only the head and body filling the frame, for small
 * faces in lists and beside messages.
 */
function drawOrien(seed        , options                                                                                                          = {}) {
  const T = looks(seed), id = 'orien' + (++ids), stage = level(options.stage ?? 'Regular'), mood = face(options.mood);
  const close = !!options.close, k = close ? 1 : SCALE[stage] ?? 1;
  const [rx, ry, tk] = DIM[T.shape] , cx = 100, cy = 186 - ry, ty = cy - ry * tk, fy = T.shape === 'bun' ? cy - 2 : cy - 6;
  const pal = T.pal, b = pal.b;
  const G           = { cx, cy, rx, ry, ty, fy, b, a: pal.a, gl: pal.g, id, seed: T.seed, little: stage === 'Visitor' };
  const body = bodyPath(T.shape, cx, cy, rx, ry);
  let defs = `<radialGradient id="${id}b" cx="36%" cy="28%" r="80%"><stop offset="0" stop-color="${mix(b, '#ffffff', .42)}"/><stop offset=".55" stop-color="${b}"/><stop offset="1" stop-color="${mix(b, '#000000', .28)}"/></radialGradient>`;
  if (pal.rare === 'prism') {
    const turn = options.still ? '' : '<animateTransform attributeName="gradientTransform" type="rotate" from="0 .5 .5" to="360 .5 .5" dur="8s" repeatCount="indefinite"/>';
    defs = `<linearGradient id="${id}b" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffb3e1"/><stop offset=".25" stop-color="#ffe29a"/><stop offset=".5" stop-color="#9ff7d9"/><stop offset=".75" stop-color="#9fc4ff"/><stop offset="1" stop-color="#d6a8ff"/>${turn}</linearGradient>`;
  }
  defs += `<radialGradient id="${id}g"><stop offset="0" stop-color="${pal.g}" stop-opacity="${stage === 'Legend' ? .75 : .38}"/><stop offset="1" stop-color="${pal.g}" stop-opacity="0"/></radialGradient><clipPath id="${id}k"><path d="${body}"/></clipPath><linearGradient id="${id}c" x1="0" x2="1"><stop offset="0" stop-color="${pal.g}"/><stop offset="1" stop-color="${pal.g}" stop-opacity="0"/></linearGradient>`;
  let cosmic = '';
  if (pal.rare === 'cosmic') {
    const r = rng(T.seed + 3);
    for (let i = 0; i < 16; i++) cosmic += `<circle cx="${f1(cx + (r() - .5) * rx * 1.8)}" cy="${f1(cy + (r() - .5) * ry * 1.8)}" r="${f1(.8 + r() * 1.6)}" fill="#fff" opacity="${f1(.5 + r() * .5)}"/>`;
  }
  const dk = mix(b, '#000000', .2);
  const zz = !close && mood === 'asleep' ? [0, 1, 2].map(i => `<text class="zz" x="${cx + 34}" y="${ty + 6}" font-size="${14 + i * 3}" font-weight="700" fill="#cfd0ff">z</text>`).join('') : '';
  const radiant = !close && stage === 'Legend' ? [[-86, -20], [80, -60], [90, 30], [-60, -80]].map(([x, y], i) => `<path class="tw" style="animation-delay:${i * .45}s" d="${star4(cx + x , cy + y , 6)}" fill="#fff"/>`).join('') : '';
  const limbs = [-1, 1].map(s => `<ellipse cx="${cx + s * 22}" cy="${cy + ry - 3}" rx="13" ry="8" fill="${dk}"/><ellipse cx="${cx + s * (rx - 3)}" cy="${cy + 12}" rx="9" ry="13" transform="rotate(${s * -24} ${cx + s * (rx - 3)} ${cy + 12})" fill="${dk}"/>`).join('');
  const cheeks = [-1, 1].map(s => `<ellipse cx="${cx + s * 33}" cy="${fy + 10}" rx="8" ry="5" fill="#ff7fa6" opacity=".42"/>`).join('');
  const wear = dress(options.outfit, { cx, cy, rx, ry, ty, fy, gl: pal.g, a: pal.a, eyes: T.eyes, little: G.little, id,
    span: spanOf(T.shape, cx, cy, rx, ry), still: !!options.still }, close);
  // Close up: the body and its ears fill a square frame, with room for a hat.
  const top = Math.min(ty - 26, wear.top - 3), side = Math.max(2 * rx + 40, cy + ry + 8 - top), middle = (top + cy + ry + 8) / 2;
  const view = close ? `${f1(cx - side / 2)} ${f1(middle - side / 2)} ${f1(side)} ${f1(side)}` : '0 0 200 210';
  return `<svg class="pet ${stage} ${mood}${options.eat ? ' eat' : ''}" viewBox="${view}" aria-hidden="true"><defs>${defs}${wear.defs}</defs>`
    + `<g transform="translate(100 196) scale(${k}) translate(-100 -196)">`
    + (close ? '' : `<ellipse class="glow" cx="${cx}" cy="${cy}" rx="98" ry="92" fill="url(#${id}g)"/>${wear.under}<ellipse cx="${cx}" cy="194" rx="${rx * .85}" ry="7" fill="#000" opacity=".4"/>`)
    + `<g class="bod">${wear.back}${close ? '' : tailOf(T, G, 'back')}${earsOf(T, G)}${limbs}<path d="${body}" fill="url(#${id}b)"/>`
    + `<g clip-path="url(#${id}k)">${cosmic}${markOf(T, G)}<ellipse cx="${cx + rx * .3}" cy="${cy + ry * .75}" rx="${rx * .9}" ry="${ry * .45}" fill="#000" opacity=".12"/><ellipse cx="${cx - rx * .35}" cy="${cy - ry * .55}" rx="${rx * .28}" ry="${ry * .16}" fill="#fff" opacity=".3" transform="rotate(-25 ${cx - rx * .35} ${cy - ry * .55})"/></g>`
    + `${cheeks}${eyeSet(T, G, mood)}${mouthOf(T, G, mood, !!options.eat)}${close ? '' : tailOf(T, G, 'front')}${wear.front}${zz}</g>${wear.over}${radiant}</g></svg>`;
}

/** Half the body's width at height y, from its outline: for outfits to fit. */
function spanOf(shape        , cx        , cy        , rx        , ry        ) {
  const n = 96, p                                = [];
  for (let i = 0; i < n; i++) p.push(point(shape, cx, cy, rx, ry, i / n * Math.PI * 2 - Math.PI / 2));
  return (y        ) => {
    let most = 0;
    for (let i = 0; i < n; i++) {
      const [x1, y1] = p[i] , [x2, y2] = p[(i + 1) % n] ;
      if ((y1 - y) * (y2 - y) > 0 || y1 === y2) continue;
      most = Math.max(most, Math.abs(x1 + (y - y1) / (y2 - y1) * (x2 - x1) - cx));
    }
    return most;
  };
}

// The egg's shell: narrower at the top, full at the bottom (viewBox 0 0 120 150).
const SHELL = 'M60 9C84 9 106 51 106 91C106 121 86 142 60 142C34 142 14 121 14 91C14 51 36 9 60 9Z';
/** Is (x, y) on the shell, `pad` inside its edge? */
function onShell(x        , y        , pad = 0) {
  const ry = y < 91 ? 82 - pad : 51 - pad;
  return ((x - 60) / (46 - pad)) ** 2 + ((y - 91) / ry) ** 2 < 1;
}
// Flecks in the shell, the same on every egg.
let flecks = '';
function fleckMarks() {
  if (flecks) return flecks;
  const r = rng(0x0e66);
  for (let n = 0; n < 34;) {
    const x = 14 + r() * 92, y = 9 + r() * 133, size = r(), fade = r();
    if (!onShell(x, y, 5)) continue;
    n++;
    flecks += n % 3 ? `<circle cx="${f1(x)}" cy="${f1(y)}" r="${f1(.4 + size * .5)}" fill="#5a46c0" opacity="${(.06 + fade * .08).toFixed(2)}"/>`
      : `<circle cx="${f1(x)}" cy="${f1(y)}" r="${f1(.35 + size * .4)}" fill="#fff" opacity="${(.4 + fade * .45).toFixed(2)}"/>`;
  }
  return flecks;
}
// Stars on a ring around the shell, seen from just above, so the line bends
// with the egg. Smaller towards the edges where the shell turns away.
const RING                             = [[21, 103, 1.3], [33, 110, 1.9], [47, 107, 2.6], [63, 115, 2], [78, 111, 2.8], [91, 103, 1.8], [100, 94, 1.2]];
const SKY                             = [[80, 46, 2], [33, 60, 1.6], [71, 24, 1.3], [92, 72, 1.2]];
// Light that drifts up around the egg: x, y, size, delay, shape.
const MOTES                                             = [[10, 118, 1.6, 0, 1], [108, 108, 1.2, 1.4, 0], [18, 64, 1, 2.6, 0], [104, 52, 2.4, .7, 1], [30, 26, 1.1, 3.4, 0], [94, 20, 1.4, 2, 0]];
const MOTE_TONES = ['#ffe2a8', '#ffb3e1', '#8ff0ff', '#ffffff'];

/** The egg before hatching (viewBox 0 0 120 150). It glows from inside
 *  with something alive, its pearl shell catching the light. States:
 *  idle, w1 w2 w3 (hatching, cracks spread), pop, and still: the small
 *  one for lists, with fewer, bolder details that read at avatar size. */
function drawEgg(state = 'idle') {
  const id = 'egg' + (++ids), small = state === 'still', u = (k        ) => `url(#${id}${k})`;
  const stop = (at        , color        , opacity = 1) => `<stop offset="${at}" stop-color="${color}"${opacity < 1 ? ` stop-opacity="${opacity}"` : ''}/>`;
  const defs = `<clipPath id="${id}k"><path d="${SHELL}"/></clipPath>`
    // The shell: pearl where the light lands, deep violet where it turns away.
    + `<radialGradient id="${id}e" cx=".37" cy=".27" r=".86">${stop(0, '#fffefa')}${stop(.2, '#f7f1ff')}${stop(.46, '#e0d3ff')}${stop(.72, '#ab95f6')}${stop(.9, '#6e58cc')}${stop(1, '#4a37a8')}</radialGradient>`
    // Mother-of-pearl: the title's four colours washed over the shell.
    + `<linearGradient id="${id}o" x1="0" y1="0" x2="1" y2="1">${stop(0, '#ffe2a8')}${stop(.38, '#ffb3e1')}${stop(.68, '#b9a8ff')}${stop(1, '#8ff0ff')}</linearGradient>`
    // The light of what's inside, through the shell.
    + `<radialGradient id="${id}i" gradientUnits="userSpaceOnUse" cx="60" cy="94" r="44">${stop(0, '#fff3cf', .95)}${stop(.3, '#ffd08f', .6)}${stop(.62, '#ff9ad5', .22)}${stop(1, '#ff9ad5', 0)}</radialGradient>`
    // The side turned away from the light.
    + `<radialGradient id="${id}d" cx=".36" cy=".26" r=".92">${stop(0, '#2a1a72', 0)}${stop(.5, '#2a1a72', 0)}${stop(.8, '#2a1a72', .26)}${stop(1, '#2a1a72', .55)}</radialGradient>`
    // Shadow pooling at the bottom of the shell.
    + `<radialGradient id="${id}a" gradientUnits="userSpaceOnUse" cx="66" cy="152" r="56">${stop(0, '#24135f', .6)}${stop(.55, '#24135f', .18)}${stop(1, '#24135f', 0)}</radialGradient>`
    // The edge: warm where the key light grazes it, cool where light from behind wraps round.
    + `<linearGradient id="${id}r" gradientUnits="userSpaceOnUse" x1="22" y1="18" x2="100" y2="140">${stop(0, '#ffe2a8')}${stop(.32, '#ffb3e1')}${stop(.62, '#b9a8ff')}${stop(1, '#8ff0ff')}</linearGradient>`
    + `<radialGradient id="${id}s">${stop(0, '#fff', .95)}${stop(.45, '#fff', .45)}${stop(1, '#fff', 0)}</radialGradient>`
    // A band of colour that sweeps across now and then.
    + `<linearGradient id="${id}w">${stop(0, '#8ff0ff', 0)}${stop(.3, '#8ff0ff', .38)}${stop(.5, '#ffffff', .62)}${stop(.7, '#ffb3e1', .4)}${stop(1, '#ffe2a8', 0)}</linearGradient>`
    + `<radialGradient id="${id}h">${stop(0, '#ffd98a', small ? .5 : .8)}${stop(.5, '#ff9ad5', small ? .26 : .5)}${stop(.7, '#ff9ad5', small ? .1 : .28)}${stop(.86, '#b9a8ff', small ? .03 : .1)}${stop(1, '#b9a8ff', 0)}</radialGradient>`
    + `<radialGradient id="${id}x">${stop(0, '#fffaf0')}${stop(.28, '#ffe2a8', .85)}${stop(.6, '#ffb3e1', .3)}${stop(1, '#ffb3e1', 0)}</radialGradient>`
    + (small ? '' : `<radialGradient id="${id}g">${stop(0, '#ffb3e1', .42)}${stop(.5, '#b9a8ff', .16)}${stop(1, '#b9a8ff', 0)}</radialGradient>`
      + `<radialGradient id="${id}y" gradientUnits="userSpaceOnUse" cx="60" cy="82" r="76">${stop(.4, '#ffe2a8', .5)}${stop(.62, '#ffb3e1', .22)}${stop(1, '#b9a8ff', 0)}</radialGradient>`
      + `<radialGradient id="${id}c">${stop(0, '#000', .5)}${stop(1, '#000', 0)}</radialGradient>`);

  const halo = small ? `<ellipse class="eglow" cx="60" cy="86" rx="54" ry="60" fill="${u('h')}"/>`
    : `<ellipse class="eglow" cx="60" cy="84" rx="66" ry="72" fill="${u('h')}"/>`;
  // Soft rays turning slowly behind it, like the Orien sunrise.
  const rays = small ? '' : `<g class="rays" fill="${u('y')}">${Array.from({ length: 12 }, (_, i) => {
    const a = i * Math.PI / 6 + .13, r = i % 2 ? 64 : 76;
    // Three wedges, each narrower and fainter, so the edges are soft.
    return [.085, .05, .022].map((w, j) => `<path opacity="${[.22, .3, .45][j]}" d="M60,82L${f1(60 + Math.cos(a - w) * r)},${f1(82 + Math.sin(a - w) * r)}L${f1(60 + Math.cos(a + w) * r)},${f1(82 + Math.sin(a + w) * r)}Z"/>`).join('');
  }).join('')}</g>`;
  const ground = small ? '' : `<ellipse cx="60" cy="144" rx="50" ry="7" fill="${u('g')}"/><ellipse class="eshadow" cx="60" cy="143.5" rx="31" ry="4.6" fill="${u('c')}"/>`;
  const motes = small ? '' : `<g class="motes">${MOTES.map(([x, y, s, delay, sparkle], i) => {
    const tone = MOTE_TONES[i % MOTE_TONES.length] , style = `style="animation-delay:${delay}s"`;
    return sparkle ? `<path class="mote" ${style} d="${star4(x, y, s * 1.8)}" fill="${tone}"/>` : `<circle class="mote" ${style} cx="${x}" cy="${y}" r="${s}" fill="${tone}"/>`;
  }).join('')}</g>`;
  // Gold stars on the shell, twinkling in turn.
  const stars = small ? '' : `<g class="sky"><path d="M${RING.map(([x, y]) => `${x},${y}`).join('L')}" stroke="#ffd98a" stroke-width=".5" fill="none" opacity=".4" stroke-linejoin="round"/>`
    + [...RING, ...SKY].map(([x, y, s], i) => s > 1.7
      ? `<path class="glint" style="animation-delay:${(i * .73 % 4).toFixed(2)}s" d="${star4(x, y, s * 1.5)}" fill="#ffe7ad"/>`
      : `<path d="${star4(x, y, s * 1.5)}" fill="#ffd98a" opacity=".75"/>`).join('') + '</g>';
  // The sparkle at its heart: light from inside, shining through.
  const heart = `<g class="heart"><circle cx="60" cy="84" r="${small ? 24 : 21}" fill="${u('x')}"/>`
    + (small ? '' : `<path d="M27,84L60,83L93,84L60,85ZM60,60L60.9,84L60,106L59.1,84Z" fill="#fff" opacity=".62"/>`)
    + `<path d="${star4(60, 84, small ? 19 : 14)}" fill="#fff"/>`
    + `<path d="${star4(60, 84, small ? 9 : 7.5)}" fill="#fff" opacity=".8" transform="rotate(45 60 84)"/>`
    + `<path d="${star4(60, 84, small ? 7 : 5)}" fill="#ffcf7a"/><circle cx="60" cy="84" r="1.8" fill="#fff"/></g>`;
  // Where it cracks: light leaks out through each line.
  const crack = (n        , d        ) => `<path class="ck ck${n}" d="${d}" stroke="#ffd98a" stroke-width="5" opacity=".35" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`
    + `<path class="ck ck${n}" d="${d}" stroke="#fff6dc" stroke-width="2.6" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`
    + `<path class="ck ck${n}" d="${d}" stroke="#3b2a86" stroke-width="1" fill="none" stroke-linejoin="round" stroke-linecap="round"/>`;
  // When it hatches: a flash of light and a ring of sparks.
  const burst = small ? '' : `<g class="burst"><circle cx="60" cy="82" r="58" fill="${u('x')}"/>${Array.from({ length: 12 }, (_, i) => {
    const a = i * Math.PI / 6 + .26, inner = 30, outer = i % 2 ? 56 : 70, w = .05;
    return `<path d="M${f1(60 + Math.cos(a) * inner)},${f1(82 + Math.sin(a) * inner)}L${f1(60 + Math.cos(a - w) * (outer - 8))},${f1(82 + Math.sin(a - w) * (outer - 8))}L${f1(60 + Math.cos(a) * outer)},${f1(82 + Math.sin(a) * outer)}L${f1(60 + Math.cos(a + w) * (outer - 8))},${f1(82 + Math.sin(a + w) * (outer - 8))}Z" fill="${i % 2 ? '#ffe2a8' : '#fff'}"/>`;
  }).join('')}</g>`;

  return `<svg class="egg ${state}" viewBox="0 0 120 150" aria-hidden="true"><defs>${defs}</defs>${rays}${halo}${ground}`
    + `<g class="ef"><g class="eb"><path d="${SHELL}" fill="${u('e')}"/>`
    + `<g clip-path="${u('k')}">`
    // Mother-of-pearl turning slowly, as if the egg turned in the light.
    + `<circle class="opal" cx="60" cy="78" r="92" fill="${u('o')}" opacity="${small ? .2 : .26}"/>`
    + `<ellipse class="core" cx="60" cy="94" rx="44" ry="44" fill="${u('i')}"/>`
    + (small ? '' : fleckMarks())
    + `<rect x="10" y="5" width="100" height="140" fill="${u('d')}"/>`
    + `<rect x="10" y="80" width="100" height="70" fill="${u('a')}"/>`
    + `<g class="sheen"><rect x="-70" y="-30" width="${small ? 30 : 26}" height="210" fill="${u('w')}" transform="rotate(24 -40 75)"/></g>`
    + (small ? [[18, .2], [11, .25], [5, .55]] : [[16, .1], [10, .14], [5, .2], [2.2, .6]]).map(([w, o]) => `<path d="${SHELL}" fill="none" stroke="${u('r')}" stroke-width="${w}" opacity="${o}"/>`).join('')
    + stars + heart
    // Highlights: a soft window of light, its hot spot, and the light from behind on the far edge.
    + `<ellipse cx="41" cy="41" rx="11" ry="20" fill="${u('s')}" transform="rotate(-24 41 41)"/>`
    + `<ellipse cx="38.5" cy="33.5" rx="${small ? 4.4 : 3.3}" ry="${small ? 8 : 6.6}" fill="#fff" opacity=".95" transform="rotate(-24 38.5 33.5)"/>`
    + (small ? '' : `<path d="M95 56C100 67 102.5 79 103 90" stroke="#fff" stroke-width="1.5" stroke-linecap="round" fill="none" opacity=".4"/>`
      + `<path d="M101.5 106C98 121 86 133 70 137.5" stroke="#bff8ff" stroke-width="1.4" stroke-linecap="round" fill="none" opacity=".55"/>`)
    + `</g>`
    + (small ? '' : crack(1, 'M15 76L21 79.5L24.5 78L27 84L23.5 90L29 92L34.5 96.5L31 101.5L32.5 106L40 109L43.5 113') + crack(2, 'M105 68L100.5 73L96 75.5L98 80.5L100 86L94 88L89 91.5L92.5 96L91 101L84.5 104L82 108.5L84.5 114'))
    + (small ? '' : `<path class="eflash" d="${SHELL}" fill="#fffaf0" opacity="0"/>`)
    + `</g></g>${motes}${burst}</svg>`;
}
return { drawOrien, looks };
})();
