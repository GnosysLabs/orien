// What an Orien can wear, drawn by code over the creature its seed draws.
// They sell in the Rays shop (Outfits tab) and are dressed in the Orien's
// chat. The Market knows only ids, slots and prices (shop.rs); the art lives
// here, and an id this app doesn't know draws nothing.
//
// Every piece is laid against the creature's own outline: a hat sits where
// the head is as wide as its brim, glasses sit on the eyes wherever they
// are (one eye, two, or two of different sizes), a scarf hugs the body's
// edges. So one drawing fits all six shapes and all four stages.

export const OUTFIT_SLOTS = ['hat', 'face', 'neck', 'back', 'aura'] as const;
export type OutfitSlot = typeof OUTFIT_SLOTS[number];
export type Outfit = Partial<Record<OutfitSlot, string | null>>;

/** The creature, as the outfit sees it (viewBox units of drawOrien). */
export type Fit = {
  cx: number; cy: number; rx: number; ry: number; ty: number; fy: number;
  /** Its glow and accent colours, for pieces that match its coat. */
  gl: string; a: string;
  /** How its eyes are drawn, and a Baby's bigger eyes. */
  eyes: string; little: boolean;
  /** A prefix that keeps this drawing's ids apart from others on the page. */
  id: string;
  /** Half the body's width at height y. */
  span: (y: number) => number;
  still: boolean;
};

/** Where each piece goes: behind the body, in front of it, or over the scene.
 *  Extra width and height keep the full outfit inside a square avatar. */
export type Layers = { defs: string; radius: number; back: string; front: string; over: string; top: number };

const f1 = (n: number) => n.toFixed(1);
const star4 = (x: number, y: number, s: number) =>
  `M${f1(x)},${f1(y - s)}Q${f1(x + s * .18)},${f1(y - s * .18)} ${f1(x + s)},${f1(y)}Q${f1(x + s * .18)},${f1(y + s * .18)} ${f1(x)},${f1(y + s)}Q${f1(x - s * .18)},${f1(y + s * .18)} ${f1(x - s)},${f1(y)}Q${f1(x - s * .18)},${f1(y - s * .18)} ${f1(x)},${f1(y - s)}Z`;
function star5(x: number, y: number, outer: number, inner: number) {
  let d = '';
  for (let i = 0; i < 10; i++) {
    const a = -Math.PI / 2 + i * Math.PI / 5, q = i % 2 ? inner : outer;
    d += (i ? 'L' : 'M') + f1(x + Math.cos(a) * q) + ',' + f1(y + Math.sin(a) * q);
  }
  return d + 'Z';
}
const heart = (x: number, y: number, s: number) =>
  `M${f1(x)},${f1(y + s * .9)}C${f1(x - s * 1.6)},${f1(y - s * .1)} ${f1(x - s * .9)},${f1(y - s * 1.3)} ${f1(x)},${f1(y - s * .45)}C${f1(x + s * .9)},${f1(y - s * 1.3)} ${f1(x + s * 1.6)},${f1(y - s * .1)} ${f1(x)},${f1(y + s * .9)}Z`;
const GOLD = ['#fff4c2', '#ffd34d', '#d99a06'];

/** The height on top of the head where the body is `w` wide each side. */
function seat(F: Fit, w: number) {
  let low = F.ty, high = F.cy;
  for (let i = 0; i < 18; i++) {
    const mid = (low + high) / 2;
    if (F.span(mid) < w) low = mid; else high = mid;
  }
  return high;
}
/** Where the eyes are: centre, size (lens radius) and kind. */
function eyesOf(F: Fit) {
  const k = F.little ? 1.15 : 1, ey = F.fy - 4;
  if (F.eyes === 'cyclops') return [{ x: F.cx, y: ey - 2, r: 23 * k }];
  if (F.eyes === 'mismatch') return [{ x: F.cx - 21, y: ey, r: 17 * k }, { x: F.cx + 21, y: ey + 1, r: 11.5 * k }];
  return [{ x: F.cx - 21, y: ey, r: 15 * k }, { x: F.cx + 21, y: ey, r: 15 * k }];
}
const neckline = (F: Fit) => F.fy + 27;

type Piece = { slot: OutfitSlot; draw: (F: Fit) => Partial<Layers> };

// ---- Hats ----------------------------------------------------------------

function party(F: Fit): Partial<Layers> {
  const b = seat(F, 14) + 5, x = F.cx, g = F.id + 'pc';
  const dots = [[-6, -8, '#fff'], [4, -15, '#8ff0ff'], [-2, -24, '#fff'], [6, -4, '#ffe066'], [-1, -33, '#8ff0ff']]
    .map(([dx, dy, c]) => `<circle cx="${x + (dx as number)}" cy="${b + (dy as number)}" r="2.1" fill="${c}"/>`).join('');
  return {
    defs: `<linearGradient id="${g}" x1="0" x2="1"><stop offset="0" stop-color="#ff8cc4"/><stop offset=".6" stop-color="#ff4f9a"/><stop offset="1" stop-color="#d93a7c"/></linearGradient>`,
    front: `<g transform="rotate(-12 ${x} ${b})"><path d="M${x - 15},${b} L${x},${b - 44} L${x + 15},${b}Z" fill="url(#${g})"/>${dots}`
      + `<path d="M${x - 16},${b} Q${x},${b + 5} ${x + 16},${b}" stroke="#ffe066" stroke-width="4" fill="none" stroke-linecap="round"/>`
      + `<circle cx="${x}" cy="${b - 46}" r="6.5" fill="#ffe066"/><circle cx="${x - 2}" cy="${b - 48}" r="2.2" fill="#fff" opacity=".8"/></g>`,
    top: b - 53,
  };
}

function beanie(F: Fit): Partial<Layers> {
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

function flowers(F: Fit): Partial<Layers> {
  const b = seat(F, F.rx * .6) + 3, w = F.span(b) * .95, x = F.cx;
  const at = (t: number) => [x + t * w, b - 7 * (1 - t * t) + 1] as const;
  const tones = ['#ff8fc7', '#fff4fb', '#c9a6ff', '#ffd27a', '#ff8fc7'];
  let vine = `<path d="M${f1(at(-1)[0])},${f1(at(-1)[1])} Q${x},${f1(b - 15)} ${f1(at(1)[0])},${f1(at(1)[1])}" stroke="#4caf6a" stroke-width="2.4" fill="none"/>`;
  let blooms = '';
  [-.95, -.48, 0, .48, .95].forEach((t, i) => {
    const [fx, fy] = at(t), tone = tones[i]!, s = i === 2 ? 1.2 : 1;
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

function wizard(F: Fit): Partial<Layers> {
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

function halo(F: Fit): Partial<Layers> {
  const y = F.ty - 16, x = F.cx;
  return {
    front: `<g class="float"><ellipse cx="${x}" cy="${y}" rx="25" ry="7" stroke="#ffe27a" stroke-width="9" fill="none" opacity=".25"/>`
      + `<ellipse cx="${x}" cy="${y}" rx="25" ry="7" stroke="#ffd34d" stroke-width="4.5" fill="none"/>`
      + `<ellipse cx="${x}" cy="${y - .6}" rx="25" ry="7" stroke="#fffbe6" stroke-width="1.4" fill="none" opacity=".85"/></g>`,
    top: y - 12,
  };
}

function crown(F: Fit): Partial<Layers> {
  const b = seat(F, 21) + 5, x = F.cx, g = F.id + 'cr';
  const body = `M${x - 21},${b} L${x - 24},${b - 21} L${x - 12},${b - 10} L${x},${b - 26} L${x + 12},${b - 10} L${x + 24},${b - 21} L${x + 21},${b}Z`;
  return {
    defs: `<linearGradient id="${g}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${GOLD[0]}"/><stop offset=".45" stop-color="${GOLD[1]}"/><stop offset="1" stop-color="${GOLD[2]}"/></linearGradient>`,
    front: `<path d="${body}" fill="url(#${g})" stroke="#c98a00" stroke-width="1.2" stroke-linejoin="round"/>`
      + `<path d="M${x - 21},${b - 5} H${x + 21}" stroke="#c98a00" stroke-width="1.4"/>`
      + [[-24, -21], [0, -26], [24, -21]].map(([dx, dy]) => `<circle cx="${x + dx!}" cy="${b + dy! - 1}" r="2.8" fill="#fff4c2"/>`).join('')
      + `<path d="M${x},${b - 9} l4,4 l-4,4 l-4,-4Z" fill="#ff5d8f"/><circle cx="${x - 13}" cy="${b - 3.5}" r="2.4" fill="#5fd3ff"/><circle cx="${x + 13}" cy="${b - 3.5}" r="2.4" fill="#5fd3ff"/>`
      + `<path d="M${x - 17},${b - 7} L${x - 19},${b - 16}" stroke="#fff" stroke-width="1.6" stroke-linecap="round" opacity=".7"/>`,
    top: b - 31,
  };
}

// ---- Face ----------------------------------------------------------------

function glasses(F: Fit): Partial<Layers> {
  const eyes = eyesOf(F);
  let s = eyes.map(e => `<circle cx="${e.x}" cy="${e.y}" r="${f1(e.r)}" fill="#fff" fill-opacity=".14" stroke="#2a2236" stroke-width="3.2"/>`
    + `<path d="M${f1(e.x - e.r * .55)},${f1(e.y - e.r * .5)} Q${f1(e.x - e.r * .2)},${f1(e.y - e.r * .78)} ${f1(e.x + e.r * .15)},${f1(e.y - e.r * .72)}" stroke="#fff" stroke-width="1.8" fill="none" stroke-linecap="round" opacity=".75"/>`).join('');
  const [l, r] = [eyes[0]!, eyes.at(-1)!];
  if (eyes.length > 1) s += `<path d="M${f1(l.x + l.r)},${f1(l.y - 2)} Q${F.cx},${f1(l.y - 8)} ${f1(r.x - r.r)},${f1(r.y - 2)}" stroke="#2a2236" stroke-width="3" fill="none"/>`;
  s += `<path d="M${f1(l.x - l.r)},${f1(l.y - 2)} L${f1(l.x - l.r - 10)},${f1(l.y - 5)}M${f1(r.x + r.r)},${f1(r.y - 2)} L${f1(r.x + r.r + 10)},${f1(r.y - 5)}" stroke="#2a2236" stroke-width="3" stroke-linecap="round"/>`;
  return { front: s };
}

function mask(F: Fit): Partial<Layers> {
  const x = F.cx, y = F.fy - 4, eyes = eyesOf(F);
  const outer = `M${x - 45},${y - 9} Q${x - 24},${y - 22} ${x},${y - 12} Q${x + 24},${y - 22} ${x + 45},${y - 9} Q${x + 48},${y + 12} ${x + 27},${y + 14} Q${x + 10},${y + 13} ${x},${y + 6} Q${x - 10},${y + 13} ${x - 27},${y + 14} Q${x - 48},${y + 12} ${x - 45},${y - 9}Z`;
  const holes = eyes.map(e => { const rx = e.r * .8, ry = e.r * .72; return ` M${f1(e.x - rx)},${f1(e.y)} a${f1(rx)} ${f1(ry)} 0 1 0 ${f1(rx * 2)} 0 a${f1(rx)} ${f1(ry)} 0 1 0 ${f1(-rx * 2)} 0Z`; }).join('');
  return {
    front: `<path d="M${x + 43},${y - 6} q14,-2 22,-12 q-4,10 -2,18 q-8,-6 -20,-2Z" fill="#c9304e"/>`
      + `<path fill-rule="evenodd" d="${outer}${holes}" fill="#ff4d6d" stroke="#c9304e" stroke-width="1.4"/>`
      + `<path d="M${x - 38},${y - 9} Q${x - 22},${y - 17} ${x - 6},${y - 10}" stroke="#ff9fb1" stroke-width="2" fill="none" stroke-linecap="round"/>`,
  };
}

function shades(F: Fit): Partial<Layers> {
  const x = F.cx, y = F.fy - 4, w = F.eyes === 'cyclops' ? 46 : 41;
  const lens = (from: number, to: number) => `M${from},${y - 10} H${to} Q${to + (to > from ? 1 : -1)},${y + 13} ${(from + to) / 2},${y + 13} Q${from - (to > from ? 1 : -1)},${y + 13} ${from},${y - 10}Z`;
  const pair = F.eyes === 'cyclops' ? lens(x - 30, x + 30) : lens(x - w, x - 4) + lens(x + 4, x + w);
  return {
    front: `<path d="${pair}" fill="#141018"/><rect x="${x - w - 2}" y="${y - 13}" width="${2 * w + 4}" height="5" rx="2.5" fill="#141018"/>`
      + `<path d="M${x - w + 8},${y - 4} L${x - w + 15},${y - 4}M${x + 12},${y - 4} L${x + 19},${y - 4}" stroke="#fff" stroke-width="2.4" stroke-linecap="round" opacity=".75"/>`
      + `<path d="M${x - w + 9},${y + 3} L${x - w + 22},${y - 6}" stroke="#7a6bff" stroke-width="1.6" stroke-linecap="round" opacity=".5"/>`,
  };
}

function stars(F: Fit): Partial<Layers> {
  const eyes = eyesOf(F);
  let s = eyes.map(e => `<path d="${star5(e.x, e.y + 1, e.r * 1.15, e.r * .58)}" fill="#ff5fa8" fill-opacity=".82" stroke="#ffd1e6" stroke-width="1.8" stroke-linejoin="round"/>`
    + `<path d="${star4(e.x - e.r * .35, e.y - e.r * .25, e.r * .22)}" fill="#fff"/>`).join('');
  const [l, r] = [eyes[0]!, eyes.at(-1)!];
  if (eyes.length > 1) s += `<path d="M${f1(l.x + l.r * .85)},${f1(l.y - 3)} Q${F.cx},${f1(l.y - 8)} ${f1(r.x - r.r * .85)},${f1(r.y - 3)}" stroke="#ffd1e6" stroke-width="2.4" fill="none"/>`;
  return { front: s };
}

function monocle(F: Fit): Partial<Layers> {
  const e = eyesOf(F).at(-1)!, r = Math.max(12, e.r * .95);
  return {
    front: `<circle cx="${e.x}" cy="${e.y}" r="${f1(r)}" fill="#fff" fill-opacity=".14" stroke="${GOLD[1]}" stroke-width="3"/>`
      + `<circle cx="${e.x}" cy="${e.y}" r="${f1(r + 1.6)}" stroke="${GOLD[2]}" stroke-width=".8" fill="none"/>`
      + `<path d="M${f1(e.x + r * .7)},${f1(e.y + r * .72)} Q${f1(e.x + r + 12)},${f1(e.y + 26)} ${f1(e.x + 4)},${f1(e.y + 44)}" stroke="${GOLD[1]}" stroke-width="1.5" fill="none" stroke-dasharray="2.5 1.5"/>`
      + `<path d="M${f1(e.x - r * .5)},${f1(e.y - r * .45)} Q${f1(e.x - r * .1)},${f1(e.y - r * .8)} ${f1(e.x + r * .3)},${f1(e.y - r * .6)}" stroke="#fff" stroke-width="1.8" fill="none" stroke-linecap="round" opacity=".8"/>`,
  };
}

function visor(F: Fit): Partial<Layers> {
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

function collar(F: Fit, y: number, inset = .86) {
  const w = F.span(y) * inset;
  return { w, d: `M${f1(F.cx - w)},${f1(y - 4)} Q${F.cx},${f1(y + 10)} ${f1(F.cx + w)},${f1(y - 4)}` };
}

function bow(F: Fit): Partial<Layers> {
  const x = F.cx, y = neckline(F) + 3;
  return {
    front: `<path d="M${x},${y} C${x - 6},${y - 9} ${x - 20},${y - 13} ${x - 19},${y} C${x - 20},${y + 13} ${x - 6},${y + 9} ${x},${y}Z" fill="#ff4f8b"/>`
      + `<path d="M${x},${y} C${x + 6},${y - 9} ${x + 20},${y - 13} ${x + 19},${y} C${x + 20},${y + 13} ${x + 6},${y + 9} ${x},${y}Z" fill="#ff4f8b"/>`
      + `<path d="M${x - 5},${y - 2} Q${x - 13},${y - 6} ${x - 15},${y}M${x + 5},${y - 2} Q${x + 13},${y - 6} ${x + 15},${y}" stroke="#c42a64" stroke-width="1.5" fill="none" opacity=".7"/>`
      + `<rect x="${x - 4.5}" y="${y - 5.5}" width="9" height="11" rx="3.5" fill="#ff86b0"/>`,
  };
}

function scarf(F: Fit): Partial<Layers> {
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

function bell(F: Fit): Partial<Layers> {
  const y = neckline(F), c = collar(F, y, .8), x = F.cx;
  return {
    front: `<path d="${c.d}" stroke="#d93a5b" stroke-width="6.5" fill="none" stroke-linecap="round"/><path d="${c.d}" stroke="#ff7a93" stroke-width="1.6" fill="none" stroke-linecap="round" transform="translate(0 -1.6)"/>`
      + `<circle cx="${x}" cy="${y + 13}" r="7.5" fill="${GOLD[1]}" stroke="${GOLD[2]}" stroke-width="1.4"/><path d="M${x - 4.5},${y + 14.5} H${x + 4.5}" stroke="#8a6500" stroke-width="1.6"/>`
      + `<circle cx="${x}" cy="${y + 17}" r="1.4" fill="#8a6500"/><circle cx="${x - 2.6}" cy="${y + 10}" r="1.8" fill="#fff" opacity=".8"/>`,
  };
}

function pearls(F: Fit): Partial<Layers> {
  const y = neckline(F), w = F.span(y) * .8, x = F.cx;
  let s = '';
  for (let i = 0; i <= 12; i++) {
    const t = i / 12 * 2 - 1, px = x + t * w, py = y - 4 + 14 * (1 - t * t);
    s += `<circle cx="${f1(px)}" cy="${f1(py)}" r="3.3" fill="#f6f2ff"/><circle cx="${f1(px - 1)}" cy="${f1(py - 1.1)}" r="1.1" fill="#fff"/>`;
  }
  return { front: s + `<circle cx="${x}" cy="${y + 17}" r="4.6" fill="#fff4fb"/><circle cx="${x - 1.4}" cy="${y + 15.6}" r="1.5" fill="#fff"/><circle cx="${x + 1.2}" cy="${y + 18.6}" r="2" fill="#e6d9ff" opacity=".7"/>` };
}

function pendant(F: Fit): Partial<Layers> {
  const y = neckline(F), c = collar(F, y, .7), x = F.cx, glint = F.still ? '' : ' class="tw"';
  return {
    front: `<path d="${c.d}" stroke="${GOLD[1]}" stroke-width="1.8" fill="none"/>`
      + `<path d="${star4(x, y + 15, 10)}" fill="${GOLD[1]}" stroke="${GOLD[2]}" stroke-width=".8"/><path d="${star4(x, y + 15, 4.2)}" fill="#fff"/>`
      + `<path${glint} d="${star4(x + 8, y + 8, 2.6)}" fill="#fff"/>`,
  };
}

function medal(F: Fit): Partial<Layers> {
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

function backpack(F: Fit): Partial<Layers> {
  const { cx, cy, rx, ry } = F, x0 = cx + rx * .35, top = cy - ry * .62, g = F.id + 'bp';
  const strap = (s: number) => {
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

function cape(F: Fit): Partial<Layers> {
  const { cx, cy, rx, ry } = F, g = F.id + 'cp';
  // Caught by the wind: it billows out behind one side, rippling at the hem.
  const top = cy - ry * .55, X = (k: number) => f1(cx - rx * k), Y = (k: number) => f1(cy + ry * k);
  const d = `M${f1(cx + rx * .55)},${f1(top)} Q${X(.2)},${f1(top - 6)} ${X(.6)},${f1(top)} C${X(1.35)},${Y(-.5)} ${X(1.75)},${Y(-.1)} ${X(1.72)},${Y(.32)}`
    + ` Q${X(1.55)},${Y(.36)} ${X(1.5)},${Y(.55)} Q${X(1.3)},${Y(.58)} ${X(1.22)},${Y(.8)} Q${X(1)},${Y(.8)} ${X(.9)},${Y(1.02)}`
    + ` L${f1(cx + rx * .85)},${Y(1.02)} Q${f1(cx + rx * 1.12)},${Y(.4)} ${f1(cx + rx * .55)},${f1(top)}Z`;
  return {
    defs: `<linearGradient id="${g}" x1="1" x2="0" y1="0" y2="1"><stop offset="0" stop-color="#ff6b72"/><stop offset=".55" stop-color="#e5484d"/><stop offset="1" stop-color="#9c1f2b"/></linearGradient>`,
    radius: rx * 1.8,
    back: `<g class="sway"><path d="${d}" fill="url(#${g})"/>`
      + `<path d="M${X(.75)},${Y(-.3)} Q${X(1.3)},${Y(-.1)} ${X(1.45)},${Y(.35)}M${X(.7)},${Y(0)} Q${X(1.05)},${Y(.3)} ${X(1.1)},${Y(.62)}" stroke="#7d1620" stroke-width="2.2" fill="none" opacity=".45" stroke-linecap="round"/>`
      + `<path d="M${X(1.65)},${Y(.05)} Q${X(1.7)},${Y(.2)} ${X(1.68)},${Y(.3)}" stroke="#ffb0b4" stroke-width="2" fill="none" opacity=".6" stroke-linecap="round"/></g>`,
  };
}

function wings(F: Fit, kind: 'bat' | 'fairy' | 'feather'): Partial<Layers> {
  const { cx, cy, rx, ry } = F, flap = F.still ? '' : 'flap ';
  const side = (s: number) => {
    const sx = cx + s * rx * .55, sy = cy - ry * .3, X = (d: number) => f1(cx + s * (rx + d));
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
    for (const [i, len, tone] of [[0, 52, '#e9e6ff'], [1, 40, '#f6f4ff'], [2, 28, '#ffffff']] as [number, number, string][]) {
      const y0 = cy - ry * (.5 - i * .14);
      let d = `M${f1(sx)},${f1(sy + i * 4)} Q${X(len * .5)},${f1(y0 - 30 + i * 8)} ${X(len)},${f1(y0 - 14 + i * 6)}`;
      for (let k = 0; k < 4; k++) d += ` Q${X(len - k * len / 4 - 2)},${f1(y0 + 6 + i * 4)} ${X(len - (k + 1) * len / 4)},${f1(y0 - 2 + i * 6 + k * 3)}`;
      rows += `<path d="${d} L${f1(sx)},${f1(sy + 12 + i * 4)}Z" fill="${tone}" stroke="#c9c0ff" stroke-width="1"/>`;
    }
    return `<g class="${flap}${s < 0 ? 'l' : 'r'}">${rows}</g>`;
  };
  return { radius: rx + 56, back: side(-1) + side(1) };
}

function jetpack(F: Fit): Partial<Layers> {
  const { cx, cy, ry } = F, g = F.id + 'jp', flick = F.still ? '' : ' class="flick"';
  const tank = (s: number) => {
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

// A circular orbit viewed at an angle slows at the sides and sweeps
// across the face. At 96 segments the chord error is below 0.06 SVG units.
// Cache the three paths, shared by all avatars regardless of seed or size.
const paths = new Map<string, { transform: string }[]>();
export function orbitFrames(rx: number, ry: number) {
  const key = rx + ':' + ry;
  let frames = paths.get(key);
  if (!frames) {
    frames = Array.from({ length: 97 }, (_, i) => {
      const a = (i % 96) * Math.PI / 48;
      return { transform: `translate(${rx * Math.cos(a)}px, ${ry * Math.sin(a)}px)` };
    });
    paths.set(key, frames);
  }
  return frames;
}

/** Things circling the Orien: half behind it, half in front, the same
 *  moving copy clipped twice. `make` draws one at 0,0. */
function orbit(F: Fit, key: string, count: number, R: number, r: number, oy: number, seconds: number, make: (i: number) => string): Partial<Layers> {
  const { cx } = F, back = F.id + key + 'b', front = F.id + key + 'f';
  const ring = Array.from({ length: count }, (_, i) => {
    const at = i / count, a = at * Math.PI * 2;
    const start = `translate(${f1(Math.cos(a) * R)} ${f1(Math.sin(a) * r)})`;
    const motion = F.still ? '' : ` data-orbit="${R} ${r} ${seconds} ${at}"`;
    return `<g transform="translate(${cx} ${oy})"><g transform="${start}"${motion}>${make(i)}</g></g>`;
  }).join('');
  return {
    radius: R + 13,
    defs: `<clipPath id="${back}"><rect x="-60" y="-60" width="320" height="${oy + 60}"/></clipPath><clipPath id="${front}"><rect x="-60" y="${oy}" width="320" height="300"/></clipPath>`,
    back: `<g clip-path="url(#${back})">${ring}</g>`,
    front: `<g clip-path="url(#${front})">${ring}</g>`,
  };
}

function sparkles(F: Fit): Partial<Layers> {
  const { cx, cy } = F;
  return {
    radius: 98, top: cy - 96,
    over: [[-80, -30, 9, 0], [76, -48, 7, .4], [84, 24, 10, .8], [-72, 40, 7, 1.2], [-34, -84, 6, .6], [44, -86, 8, 1]]
      .map(([x, y, s, d]) => `<path class="tw" style="animation-delay:${d}s" d="${star4(cx + x!, cy + y!, s!)}" fill="#fff8d6"/>`).join(''),
  };
}

function notes(F: Fit): Partial<Layers> {
  const { cx, cy } = F, tones = ['#fff3c4', '#ffb3e1', '#8ff0ff', '#d3c4ff'];
  const note = (x: number, y: number, i: number, two: boolean) => {
    const c = tones[i % tones.length]!;
    const one = (hx: number) => `<ellipse cx="${hx}" cy="${y}" rx="4.6" ry="3.4" transform="rotate(-22 ${hx} ${y})" fill="${c}"/><path d="M${hx + 3.8},${y - 1} V${y - 17}" stroke="${c}" stroke-width="1.8"/>`;
    return two ? `${one(x)}${one(x + 11)}<path d="M${x + 3.8},${y - 17} L${x + 14.8},${y - 19} V${y - 15} L${x + 3.8},${y - 13}Z" fill="${c}"/>`
      : `${one(x)}<path d="M${x + 3.8},${y - 17} q6,3 5,10 q-1,-5 -5,-6Z" fill="${c}"/>`;
  };
  return {
    radius: 104, top: cy - 96,
    over: [[-84, -10, 0], [70, -54, 1.1], [80, 18, 2.2], [-60, -66, 3.3]].map(([x, y, d], i) =>
      `<g class="drift" style="animation-delay:${d}s">${note(cx + x!, cy + y!, i, i % 2 === 1)}</g>`).join(''),
  };
}

function hearts(F: Fit): Partial<Layers> {
  return orbit(F, 'h', 3, 90, 22, F.cy - 4, 7, i => `<path d="${heart(0, 0, 9)}" fill="${['#ff7aa8', '#ff9ec4', '#ff5f95'][i]}"/><circle cx="-3.4" cy="-4" r="2" fill="#fff" opacity=".7"/>`);
}

function moon(F: Fit): Partial<Layers> {
  return orbit(F, 'm', 1, 94, 26, F.cy - F.ry * .45, 11, () =>
    `<circle r="11" fill="#f4f1d0"/><circle cx="-3.5" cy="-3" r="3" fill="#d8d3a8"/><circle cx="3.8" cy="3.6" r="2" fill="#d8d3a8"/><circle cx="4" cy="-4.4" r="1.3" fill="#d8d3a8"/>`);
}

function blocks(F: Fit): Partial<Layers> {
  const tones: [string, string, string][] = [['#ffe2a8', '#ffc46b', '#e09b3a'], ['#ffd0ea', '#ff9ad5', '#d9659f'], ['#ddd4ff', '#b9a8ff', '#8a77e0'], ['#c9fbff', '#8ff0ff', '#4fbcd0']];
  const cube = (i: number) => {
    const [t, l, r] = tones[i]!, s = 8;
    return `<path d="M0,${-s} L${s},${-s / 2} L0,0 L${-s},${-s / 2}Z" fill="${t}"/><path d="M${-s},${-s / 2} L0,0 L0,${s} L${-s},${s / 2}Z" fill="${l}"/><path d="M${s},${-s / 2} L0,0 L0,${s} L${s},${s / 2}Z" fill="${r}"/>`;
  };
  const o = orbit(F, 'k', 4, 92, 20, F.cy + 4, 9, cube);
  // The chain they came down: a faint ring of links behind and in front.
  const R = 92, r = 20, oy = F.cy + 4, cx = F.cx;
  const ring = (sweep: 0 | 1) => `<path d="M${cx + R},${oy} A${R} ${r} 0 0 ${sweep} ${cx - R},${oy}" stroke="#ffffff" stroke-width="1.2" stroke-dasharray="5 4" fill="none" opacity=".35"/>`;
  return { ...o, back: ring(0) + o.back, front: ring(1) + o.front };
}

/** Every piece by its shop id. */
export const PIECES: Record<string, Piece> = {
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
};

/** The Orien outfits are shown on when there's none of your own to dress. */
export const SAMPLE_ORIEN = 13;

export const isOutfitSlot = (slot: string): slot is OutfitSlot => (OUTFIT_SLOTS as readonly string[]).includes(slot);

/** Only the outfit's slots from a look, or nothing when none are worn. */
export function outfitOf(look: Record<string, string | null | undefined> | null | undefined): Outfit | null {
  if (!look) return null;
  const out: Outfit = {};
  for (const slot of OUTFIT_SLOTS) {
    const id = look[slot];
    if (id && PIECES[id]?.slot === slot) out[slot] = id;
  }
  return Object.keys(out).length ? out : null;
}

/** Draw all five slots at every size. The orbit passes behind the wings
 *  on its far side and in front of the glasses and hat on its near side. */
export function dress(outfit: Outfit | null | undefined, F: Fit): Layers {
  const out: Layers = { defs: '', radius: 0, back: '', front: '', over: '', top: Infinity };
  if (!outfit) return out;
  const order: OutfitSlot[] = ['back', 'neck', 'face', 'hat', 'aura'];
  for (const slot of order) {
    const id = outfit[slot], piece = id ? PIECES[id] : undefined;
    if (!piece || piece.slot !== slot) continue;
    const drawn = piece.draw(F);
    out.defs += drawn.defs ?? '';
    out.radius = Math.max(out.radius, drawn.radius ?? 0);
    out.back = (drawn.back ?? '') + out.back;
    out.front += drawn.front ?? '';
    out.over += drawn.over ?? '';
    if (drawn.top != null) out.top = Math.min(out.top, drawn.top);
  }
  return out;
}
