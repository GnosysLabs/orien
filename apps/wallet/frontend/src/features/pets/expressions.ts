// Sticker faces: the eyes, mouth and props an Orien shows in each sticker
// mood, drawn by orien.ts over the creature its seed draws. Each face fits
// the creature's own eyes (one big eye, two, or two of different sizes)
// and its outfit stays on. Props sit beside the head, clear of ears and
// hats, inside the reach every mood shares, so one Orien's stickers are
// all framed alike.

import type { StickerMood } from './stickers.ts';

/** The creature, as a face sees it (viewBox units of drawOrien). */
export type Face = {
  cx: number; cy: number; rx: number; ry: number; ty: number; fy: number;
  /** Its coat, accent and glow colours. */
  b: string; a: string; gl: string;
  /** How its eyes are drawn, and a Visitor's bigger eyes. */
  eyes: string; little: boolean;
  /** It wears a face piece: Cool keeps it on instead of shades. */
  masked: boolean;
  /** A prefix that keeps this drawing's ids apart from others on the page. */
  id: string;
  /** Half the body's width at height y. */
  span: (y: number) => number;
  /** Reduced motion: no moving parts. */
  still: boolean;
};

/** What a mood draws: on the skin, as cheeks, eyes and mouth, in front of
 *  the face, and over the scene. `arm` replaces the left arm; `motion` is
 *  the body's motion class. */
export type Expression = {
  defs: string; skin: string; cheeks: string; eyes: string; mouth: string; front: string; over: string; arm: string; motion: string;
};

/** How far props reach: above the top of the head, and from its centre. */
export const REACH = { top: 40, side: 89 };

const INK = '#1c1628';
const f1 = (n: number) => n.toFixed(1);
function mix(from: string, to: string, k: number) {
  const parts = (x: string) => [1, 3, 5].map(i => parseInt(x.slice(i, i + 2), 16));
  const a = parts(from), b = parts(to);
  return '#' + a.map((v, i) => Math.round(v + (b[i]! - v) * k).toString(16).padStart(2, '0')).join('');
}
/** How light a colour is, 0 to 1. */
function light(color: string) {
  const [r, g, b] = [1, 3, 5].map(i => {
    const c = parseInt(color.slice(i, i + 2), 16) / 255;
    return c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return .2126 * r + .7152 * g + .0722 * b;
}
const star4 = (x: number, y: number, s: number) =>
  `M${f1(x)},${f1(y - s)}Q${f1(x + s * .18)},${f1(y - s * .18)} ${f1(x + s)},${f1(y)}Q${f1(x + s * .18)},${f1(y + s * .18)} ${f1(x)},${f1(y + s)}Q${f1(x - s * .18)},${f1(y + s * .18)} ${f1(x - s)},${f1(y)}Q${f1(x - s * .18)},${f1(y - s * .18)} ${f1(x)},${f1(y - s)}Z`;
const heart = (x: number, y: number, s: number) =>
  `M${f1(x)},${f1(y + s * .9)}C${f1(x - s * 1.6)},${f1(y - s * .1)} ${f1(x - s * .9)},${f1(y - s * 1.3)} ${f1(x)},${f1(y - s * .45)}C${f1(x + s * .9)},${f1(y - s * 1.3)} ${f1(x + s * 1.6)},${f1(y - s * .1)} ${f1(x)},${f1(y + s * .9)}Z`;
/** A teardrop, pointed at the top, its round end `r` wide. */
const drop = (x: number, y: number, r: number) =>
  `M${f1(x)},${f1(y - 1.9 * r)}C${f1(x + .4 * r)},${f1(y - 1.1 * r)} ${f1(x + r)},${f1(y - .5 * r)} ${f1(x + r)},${f1(y + .2 * r)}A${f1(r)} ${f1(r)} 0 0 1 ${f1(x - r)},${f1(y + .2 * r)}C${f1(x - r)},${f1(y - .5 * r)} ${f1(x - .4 * r)},${f1(y - 1.1 * r)} ${f1(x)},${f1(y - 1.9 * r)}Z`;
const line = (d: string, color: string, width: number, extra = '') =>
  `<path d="${d}" stroke="${color}" stroke-width="${width}" fill="none" stroke-linecap="round" stroke-linejoin="round"${extra}/>`;

/** One eye: where it is, how big (1 is a usual eye) and its side (-1 left, 1 right, 0 the one big eye). */
type Eye = { x: number; y: number; k: number; s: -1 | 0 | 1 };
function eyesOf(F: Face): Eye[] {
  const k = F.little ? 1.15 : 1, ey = F.fy - 4;
  if (F.eyes === 'cyclops') return [{ x: F.cx, y: ey - 2, k: 1.35 * k, s: 0 }];
  if (F.eyes === 'mismatch') return [{ x: F.cx - 21, y: ey, k: 1.12 * k, s: -1 }, { x: F.cx + 21, y: ey + 1, k: .7 * k, s: 1 }];
  return [{ x: F.cx - 21, y: ey, k, s: -1 }, { x: F.cx + 21, y: ey, k, s: 1 }];
}

/** Draw `body` clipped to `shape`, with the shape's white behind it. */
function lidded(F: Face, key: string, shape: string, body: string) {
  const id = F.id + key;
  return { defs: `<clipPath id="${id}"><path d="${shape}"/></clipPath>`, eye: `<path d="${shape}" fill="#fff"/><g clip-path="url(#${id})">${body}</g>` };
}
const ellipse = (x: number, y: number, w: number, h: number) =>
  `M${f1(x - w)},${f1(y)}A${f1(w)} ${f1(h)} 0 1 1 ${f1(x + w)},${f1(y)}A${f1(w)} ${f1(h)} 0 1 1 ${f1(x - w)},${f1(y)}Z`;

/** Everything one mood draws on this creature. */
export function express(mood: StickerMood, F: Face): Expression {
  const { cx, fy, ty, id } = F, eyes = eyesOf(F), iris = mix(F.a, '#000000', .15);
  // Lines on a dark coat (the cosmic one) are drawn light so the face reads.
  const ink = light(F.b) < .08 ? '#f3efff' : INK;
  const mx = cx, my = fy + 15;
  const move = (name: string, delay = 0) => F.still ? '' : ` class="${name}"${delay ? ` style="animation-delay:${-delay}s"` : ''}`;
  const out: Expression = { defs: '', skin: '', cheeks: blush(F, .5), eyes: '', mouth: '', front: '', over: '', arm: '', motion: F.still ? '' : ' sk-' + mood };
  const eyeLayer = (draw: (e: Eye, i: number) => string) => { out.eyes = `<g class="eyes">${eyes.map(draw).join('')}</g>`; };
  // An open mouth `w` wide each side and `h` deep, with its tongue.
  const open = (w: number, h: number, top: number, y = my) => {
    const t = y - 3;
    return `<path d="M${f1(mx - w)},${f1(t)}Q${f1(mx)},${f1(t + top)} ${f1(mx + w)},${f1(t)}C${f1(mx + w * .92)},${f1(t + h * .75)} ${f1(mx + w * .42)},${f1(t + h)} ${f1(mx)},${f1(t + h)}C${f1(mx - w * .42)},${f1(t + h)} ${f1(mx - w * .92)},${f1(t + h * .75)} ${f1(mx - w)},${f1(t)}Z" fill="${INK}"${ink === INK ? '' : ` stroke="${ink}" stroke-width="1.6"`}/>`
      + `<path d="M${f1(mx - w * .55)},${f1(t + h * .72)}Q${f1(mx)},${f1(t + h * .42)} ${f1(mx + w * .55)},${f1(t + h * .72)}C${f1(mx + w * .4)},${f1(t + h * .96)} ${f1(mx - w * .4)},${f1(t + h * .96)} ${f1(mx - w * .55)},${f1(t + h * .72)}Z" fill="#ff7d92"/>`;
  };
  // Props beside the head: left (-1) or right (1), `away` from its centre and `up` above its top.
  const side = (s: number, away: number, up: number) => [cx + s * away, ty - up] as const;

  switch (mood) {
    case 'happy': {
      // Shining eyes smiling from below, a big open smile, waving hello.
      eyeLayer((e, i) => {
        const { x, y } = e, k = e.k * 1.08, w = 13 * k, h = 14 * k, low = 5 * k, half = w * Math.sqrt(1 - (low / h) ** 2);
        const shape = `M${f1(x - half)},${f1(y + low)}A${f1(w)} ${f1(h)} 0 1 1 ${f1(x + half)},${f1(y + low)}Q${f1(x)},${f1(y - k)} ${f1(x - half)},${f1(y + low)}Z`;
        const eye = lidded(F, 'e' + i, shape, `<circle cx="${f1(x)}" cy="${f1(y - k)}" r="${f1(10 * k)}" fill="${iris}"/><circle cx="${f1(x)}" cy="${f1(y - k)}" r="${f1(6 * k)}" fill="${INK}"/>`
          + `<circle cx="${f1(x - 3.6 * k)}" cy="${f1(y - 5.4 * k)}" r="${f1(3.8 * k)}" fill="#fff"/><circle cx="${f1(x + 4 * k)}" cy="${f1(y + 1.2 * k)}" r="${f1(1.7 * k)}" fill="#fff" opacity=".9"/>`);
        out.defs += eye.defs;
        return eye.eye + `<path d="${star4(x + 4.6 * k, y - 6.4 * k, 2.8 * k)}" fill="#fff"/>`
          + line(`M${f1(x - half)},${f1(y + low)}Q${f1(x)},${f1(y - k)} ${f1(x + half)},${f1(y + low)}`, ink, 2.4);
      });
      out.mouth = open(12, 15, 3);
      out.cheeks = blush(F, .6);
      out.over = [[-1, 58, 26, 8.5, '#ffd34d', 0], [1, 58, 30, 7, '#fff', .5], [1, 80, -6, 6, '#ffd34d', 1]]
        .map(([s, o, u, size, color, d]) => { const [x, y] = side(s as number, o as number, u as number); return `<path${move('sk-tw', d as number)} d="${star4(x, y, size as number)}" fill="${color}" stroke="${INK}" stroke-width="1.2" stroke-opacity=".45"/>`; }).join('');
      out.arm = wave(F, move);
      break;
    }
    case 'love': {
      // Hearts for eyes, pink to the ears, hearts floating up around it.
      eyeLayer(({ x, y, k }) => `<g${move('sk-beat')}><path d="${heart(x, y + .6 * k, 10.5 * k)}" fill="#ff3d7f" stroke="#c2185b" stroke-width="1.4" stroke-linejoin="round"/>`
        + `<ellipse cx="${f1(x - 4.4 * k)}" cy="${f1(y - 3.6 * k)}" rx="${f1(2.8 * k)}" ry="${f1(1.9 * k)}" fill="#fff" opacity=".85" transform="rotate(-35 ${f1(x - 4.4 * k)} ${f1(y - 3.6 * k)})"/></g>`);
      out.mouth = open(7.5, 10, 2);
      out.cheeks = blush(F, .75, '#ff5f95', 1.25) + [-1, 1].map(s => [-4, 0, 4].map(d => line(`M${f1(cx + s * 33 + d + 1.5)},${f1(fy + 7)} L${f1(cx + s * 33 + d - 1.5)},${f1(fy + 13)}`, '#e0306e', 1.5, ' opacity=".7"')).join('')).join('');
      out.over = [[1, 64, 4, 10, '#ff4f8b', 0], [1, 50, 30, 7, '#ff8fb8', .6], [-1, 66, 10, 8.5, '#ff6f9f', 1.1], [-1, 80, -18, 5.5, '#ffb3cf', .3]]
        .map(([s, o, u, size, color, d]) => {
          const [x, y] = side(s as number, o as number, u as number);
          return `<g${move('sk-float', d as number)}><path d="${heart(x, y, size as number)}" fill="${color}" stroke="#c2185b" stroke-width="1.2" stroke-opacity=".6"/><circle cx="${f1(x - (size as number) * .4)}" cy="${f1(y - (size as number) * .35)}" r="${f1((size as number) * .2)}" fill="#fff" opacity=".7"/></g>`;
        }).join('');
      break;
    }
    case 'haha': {
      // Squeezed shut ><, mouth wide open, tears of joy, ha ha.
      const chevron = (x: number, y: number, size: number, dir: number, k: number) =>
        line(`M${f1(x - dir * size * .8)},${f1(y - size)} L${f1(x + dir * size * .8)},${f1(y)} L${f1(x - dir * size * .8)},${f1(y + size)}`, ink, +(3 + 1.3 * k).toFixed(1));
      eyeLayer(({ x, y, k, s }) => s ? chevron(x, y, 7.5 * k, -s, k) : chevron(x - 9, y, 7.5, 1, 1.15) + chevron(x + 9, y, 7.5, -1, 1.15));
      out.mouth = open(14, 19, 2.5, my - 1);
      out.cheeks = blush(F, .62);
      // A tear streaming out from each outer corner.
      const tears = eyes.flatMap(({ x, y, k, s }) => s ? [{ x: x + s * 9 * k, y: y + 3, s }] : [{ x: x - 15, y: y + 4, s: -1 }, { x: x + 15, y: y + 4, s: 1 }]);
      out.front = tears.map(({ x, y, s }, i) => `<g${move('sk-fling', i * .2)}>${line(`M${f1(x)},${f1(y)} Q${f1(x + s * 10)},${f1(y - 7)} ${f1(x + s * 16)},${f1(y + 4)}`, '#5cc6ff', 4.2, ' opacity=".9"')}`
        + `<path d="${drop(x + s * 17, y + 11, 3.6)}" fill="#8fd8ff" stroke="#3aa6e0" stroke-width="1"/><circle cx="${f1(x + s * 17 - 1.2)}" cy="${f1(y + 11)}" r="1" fill="#fff"/></g>`).join('');
      out.over = haha(...side(-1, 70, 6), -14, move('sk-pop')) + haha(...side(1, 66, 24), 12, move('sk-pop', .25));
      break;
    }
    case 'sad': {
      // Big wet eyes under worried brows, a tear running down, a wobbly
      // frown, a gloom over its head and a little rain cloud.
      let brows = '';
      eyeLayer((e, i) => {
        const { x, y, k, s } = e, w = 12.5 * k, h = 13.5 * k;
        // The lid falls away to the outer corner (to both sides on one big eye).
        const lid = s ? `M${f1(x + s * 15 * k)},${f1(y - 4 * k)} L${f1(x - s * 15 * k)},${f1(y - 11 * k)}` : `M${f1(x - 15 * k)},${f1(y - 3 * k)} Q${f1(x)},${f1(y - 18 * k)} ${f1(x + 15 * k)},${f1(y - 3 * k)}`;
        const clip = `${lid} L${f1(x - (s || -1) * 15 * k)},${f1(y + 16 * k)} L${f1(x + (s || -1) * 15 * k)},${f1(y + 16 * k)}Z`;
        const eye = lidded(F, 'e' + i, ellipse(x, y, w, h), `<circle cx="${f1(x)}" cy="${f1(y + 2 * k)}" r="${f1(10 * k)}" fill="${iris}"/><circle cx="${f1(x)}" cy="${f1(y + 2 * k)}" r="${f1(6.6 * k)}" fill="${INK}"/>`
          + `<circle cx="${f1(x - 3.4 * k)}" cy="${f1(y - 1.5 * k)}" r="${f1(3.9 * k)}" fill="#fff"/><circle cx="${f1(x + 3.8 * k)}" cy="${f1(y + 5 * k)}" r="${f1(2 * k)}" fill="#fff"/>`
          + `<path d="M${f1(x - 12 * k)},${f1(y + 5 * k)}Q${f1(x)},${f1(y + 17 * k)} ${f1(x + 12 * k)},${f1(y + 5 * k)}Q${f1(x)},${f1(y + 10 * k)} ${f1(x - 12 * k)},${f1(y + 5 * k)}Z" fill="#8fd8ff" opacity=".9"/>`);
        // The eye shows only below its lid: the coat covers the rest.
        const shut = F.id + 'l' + i;
        out.defs += eye.defs + `<clipPath id="${shut}"><path d="${clip}"/></clipPath>`;
        brows += s ? line(`M${f1(x + s * 11 * k)},${f1(y - 15 * k)} Q${f1(x - s * 1 * k)},${f1(y - 16 * k)} ${f1(x - s * 9 * k)},${f1(y - 22 * k)}`, ink, 3.2)
          : line(`M${f1(x - 15 * k)},${f1(y - 16 * k)} Q${f1(x)},${f1(y - 29 * k)} ${f1(x + 15 * k)},${f1(y - 16 * k)}`, ink, 3.4);
        return `<g clip-path="url(#${shut})">${eye.eye}</g>` + line(lid, ink, 2.4);
      });
      out.eyes += brows;
      out.mouth = line(`M${f1(mx - 10)},${f1(my + 6)}Q${f1(mx - 7)},${f1(my - 1)} ${f1(mx - 3)},${f1(my + 1.5)}Q${f1(mx + 1)},${f1(my + 3.5)} ${f1(mx + 4)},${f1(my)}Q${f1(mx + 7)},${f1(my - 1.5)} ${f1(mx + 10)},${f1(my + 6)}`, ink, 3);
      out.cheeks = blush(F, .3);
      // A tear running down from the outer corner of each eye.
      const tears = eyes.flatMap(({ x, y, k, s }) => s ? [{ x: x + s * 6 * k, y: y + 11 * k, s }] : [{ x: x - 9 * k, y: y + 10 * k, s: -1 }, { x: x + 9 * k, y: y + 10 * k, s: 1 }]);
      out.front = tears.map(({ x, y, s }, i) => line(`M${f1(x)},${f1(y)} Q${f1(x + s * 2)},${f1(y + 8)} ${f1(x + s * 1.5)},${f1(y + 14)}`, '#6fcfff', 4.4, ' opacity=".85"')
        + `<path${move('sk-drip', i * .5)} d="${drop(x + s * 1.5, y + 20, 3.6)}" fill="#8fd8ff" stroke="#3aa6e0" stroke-width="1"/>`).join('');
      out.defs += `<linearGradient id="${id}gl" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#5368ff" stop-opacity=".55"/><stop offset="1" stop-color="#5368ff" stop-opacity="0"/></linearGradient>`;
      out.skin = `<rect x="${f1(cx - F.rx - 12)}" y="${f1(ty - 12)}" width="${f1(2 * F.rx + 24)}" height="${f1(fy - ty - 8)}" fill="url(#${id}gl)"/>`;
      const [x, y] = side(1, 62, 26);
      const rain = [-8, 0, 8].map((d, i) => `<path d="${drop(x + d, y + 15 + (i % 2) * 6, 2.4)}" fill="#6fcfff"/>`).join('');
      out.over = `<g${move('sk-float', .4)}>${rain}<path d="M${f1(x - 17)},${f1(y + 6)}a6 6 0 0 1 2.5,-11.4a8.5 8.5 0 0 1 15.5,-4.4a7 7 0 0 1 12.5,4.6a5.6 5.6 0 0 1 3.5,11.2Z" fill="#c9d3e8" stroke="#7f8bab" stroke-width="1.4" stroke-linejoin="round"/>`
        + `<path d="M${f1(x - 10)},${f1(y - 4)}a5 5 0 0 1 6,-4" stroke="#fff" stroke-width="2" fill="none" stroke-linecap="round" opacity=".8"/></g>`;
      break;
    }
    case 'angry': {
      // Grumpy: brows down in a V, eyes narrowed, teeth gritted, red in the
      // face, a vein popping and steam puffing out.
      let brows = '';
      eyeLayer((e, i) => {
        const { x, y, k, s } = e, w = 12.5 * k, h = 12.5 * k;
        const lid = s ? `M${f1(x + s * 15 * k)},${f1(y - 11 * k)} L${f1(x - s * 15 * k)},${f1(y - 2 * k)}` : `M${f1(x - 16 * k)},${f1(y - 12 * k)} L${f1(x)},${f1(y - 2 * k)} L${f1(x + 16 * k)},${f1(y - 12 * k)}`;
        const clip = `${lid} L${f1(x - (s || -1) * 16 * k)},${f1(y + 16 * k)} L${f1(x + (s || -1) * 16 * k)},${f1(y + 16 * k)}Z`;
        const px = x - s * 1.5 * k;
        const eye = lidded(F, 'e' + i, ellipse(x, y, w, h), `<circle cx="${f1(px)}" cy="${f1(y + 2.5 * k)}" r="${f1(6.2 * k)}" fill="${INK}"/><circle cx="${f1(px - 2 * k)}" cy="${f1(y + .5 * k)}" r="${f1(1.8 * k)}" fill="#fff"/>`);
        const shut = F.id + 'l' + i;
        out.defs += eye.defs + `<clipPath id="${shut}"><path d="${clip}"/></clipPath>`;
        brows += s ? line(`M${f1(x + s * 14 * k)},${f1(y - 17 * k)} L${f1(x - s * 11 * k)},${f1(y - 7 * k)}`, ink, 4.2)
          : line(`M${f1(x - 18 * k)},${f1(y - 19 * k)} L${f1(x)},${f1(y - 8 * k)} L${f1(x + 18 * k)},${f1(y - 19 * k)}`, ink, 4.4);
        return `<g clip-path="url(#${shut})">${eye.eye}</g>` + line(lid, ink, 2.6);
      });
      out.eyes += brows;
      const t = my - 2;
      out.mouth = `<rect x="${f1(mx - 12)}" y="${f1(t)}" width="24" height="10" rx="4" fill="#fff" stroke="${ink}" stroke-width="2.6"/>`
        + `<path d="M${f1(mx - 11)},${f1(t + 5)} H${f1(mx + 11)}M${f1(mx - 6)},${f1(t + .5)} V${f1(t + 9.5)}M${f1(mx)},${f1(t + .5)} V${f1(t + 9.5)}M${f1(mx + 6)},${f1(t + .5)} V${f1(t + 9.5)}" stroke="${ink}" stroke-width="1.5"/>`;
      out.cheeks = blush(F, .55, '#ff4545');
      out.defs += `<linearGradient id="${id}gl" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ff2d2d" stop-opacity=".5"/><stop offset="1" stop-color="#ff2d2d" stop-opacity="0"/></linearGradient>`;
      out.skin = `<rect x="${f1(cx - F.rx - 12)}" y="${f1(ty - 12)}" width="${f1(2 * F.rx + 24)}" height="${f1(fy - ty - 4)}" fill="url(#${id}gl)"/>`;
      // The vein, on the head's edge where the hat won't cover it.
      const vy = fy - 22, vx = cx + Math.min(F.span(vy) * .72, 40);
      out.front = `<g${move('sk-beat')}>${vein(vx, vy, 6.5)}</g>`;
      out.over = [-1, 1].map(s => {
        const [x, y] = side(s, 60, 4);
        return `<g${move('sk-puff', s > 0 ? .3 : 0)}>${puff(x, y, s)}</g>`;
      }).join('');
      break;
    }
    case 'wow': {
      // Eyes wide with tiny pupils, brows up, mouth a round O, and a "!".
      let brows = '';
      eyeLayer(({ x, y, k }) => {
        brows += line(`M${f1(x - 10 * k)},${f1(y - 21 * k)} Q${f1(x)},${f1(y - 28 * k)} ${f1(x + 10 * k)},${f1(y - 21 * k)}`, ink, 3.2);
        return `<ellipse cx="${f1(x)}" cy="${f1(y)}" rx="${f1(13 * k)}" ry="${f1(15 * k)}" fill="#fff" stroke="${ink}" stroke-width="1.6"/>`
          + `<circle cx="${f1(x)}" cy="${f1(y + k)}" r="${f1(4.2 * k)}" fill="${INK}"/><circle cx="${f1(x - 1.5 * k)}" cy="${f1(y - .6 * k)}" r="${f1(1.4 * k)}" fill="#fff"/>`;
      });
      out.eyes += brows;
      out.mouth = `<ellipse cx="${f1(mx)}" cy="${f1(my + 4)}" rx="7" ry="9" fill="${INK}"${ink === INK ? '' : ` stroke="${ink}" stroke-width="1.6"`}/><ellipse cx="${f1(mx)}" cy="${f1(my + 9.5)}" rx="4" ry="2.5" fill="#ff7d92"/>`;
      out.cheeks = blush(F, .45);
      const [x, y] = side(1, 64, 22);
      out.over = `<g${move('sk-pop')}><g transform="rotate(14 ${f1(x)} ${f1(y)})"><path d="M${f1(x - 5)},${f1(y - 16)} H${f1(x + 5)} L${f1(x + 3)},${f1(y + 6)} H${f1(x - 3)}Z" fill="#ffd34d" stroke="${INK}" stroke-width="2" stroke-linejoin="round"/>`
        + `<circle cx="${f1(x)}" cy="${f1(y + 13)}" r="4.2" fill="#ffd34d" stroke="${INK}" stroke-width="2"/></g></g>`
        + [195, 215, 235].map(deg => {
          const a = deg * Math.PI / 180, hy = ty + 28, ray = (r: number) => `${f1(cx + Math.cos(a) * r)},${f1(hy + Math.sin(a) * r)}`;
          return line(`M${ray(64)} L${ray(78)}`, INK, 5.6) + line(`M${ray(64)} L${ray(78)}`, '#ffd34d', 2.8);
        }).join('');
      break;
    }
    case 'sleepy': {
      // Eyes shut, mouth a little open, a bubble and Zzz.
      eyeLayer(({ x, y, k }) => line(`M${f1(x - 9 * k)},${f1(y)} Q${f1(x)},${f1(y + 7 * k)} ${f1(x + 9 * k)},${f1(y)}`, ink, 3.4));
      out.mouth = `<ellipse cx="${f1(mx)}" cy="${f1(my + 2)}" rx="3.4" ry="4" fill="${INK}"${ink === INK ? '' : ` stroke="${ink}" stroke-width="1.4"`}/>`;
      out.cheeks = blush(F, .38);
      out.front = `<g${move('sk-bubble')}><circle cx="${f1(mx + 12)}" cy="${f1(my - 4)}" r="8.5" fill="#e6f8ff" fill-opacity=".6" stroke="#5cbcf5" stroke-width="1.8"/><path d="M${f1(mx + 7.5)},${f1(my - 6.5)}a5 5 0 0 1 4.5,-3.5" stroke="#fff" stroke-width="2" fill="none" stroke-linecap="round"/></g>`;
      out.over = [[46, -2, 8, 0], [60, 12, 11, .5], [76, 28, 14, 1]].map(([o, u, size, d]) => {
        const [x, y] = side(1, o!, u!), h = size! / 2;
        const z = `M${f1(x - h)},${f1(y - h)} H${f1(x + h)} L${f1(x - h)},${f1(y + h)} H${f1(x + h)}`;
        return `<g${move('sk-float', d)}>${line(z, INK, 5.2)}${line(z, '#c9c6ff', 2.6)}</g>`;
      }).join('');
      break;
    }
    case 'cool': {
      // A smirk. Shades with a glint, or with a face piece on: a wink.
      if (F.masked) {
        eyeLayer(({ x, y, k, s }, i) => {
          if (s < 0) return line(`M${f1(x - 9 * k)},${f1(y + 2)} Q${f1(x)},${f1(y - 7 * k)} ${f1(x + 9 * k)},${f1(y + 2)}`, ink, 3.6);
          const w = 12 * k, h = 12.5 * k;
          const shape = `M${f1(x - w)},${f1(y - 3 * k)} H${f1(x + w)} A${f1(w)} ${f1(h)} 0 0 1 ${f1(x - w)},${f1(y - 3 * k)}Z`;
          const eye = lidded(F, 'e' + i, shape, `<circle cx="${f1(x + 1.5 * k)}" cy="${f1(y + 2 * k)}" r="${f1(7 * k)}" fill="${INK}"/><circle cx="${f1(x - .5 * k)}" cy="${f1(y)}" r="${f1(2 * k)}" fill="#fff"/>`);
          out.defs += eye.defs;
          return eye.eye + line(`M${f1(x - w - 1)},${f1(y - 3 * k)} H${f1(x + w + 1)}`, ink, 3);
        });
      } else {
        const ey = eyes[0]!.y - (F.eyes === 'cyclops' ? -2 : 0), dark = `url(#${id}sh)`;
        const lens = (from: number, to: number) => {
          const dir = to > from ? 1 : -1;
          return `M${f1(from)},${f1(ey - 10)} H${f1(to)} Q${f1(to + dir)},${f1(ey + 11)} ${f1((from + to) / 2 + dir * 3)},${f1(ey + 12)} Q${f1(from - dir * 2)},${f1(ey + 12)} ${f1(from)},${f1(ey - 10)}Z`;
        };
        const one = F.eyes === 'cyclops', w = one ? 31 : 39;
        const pair = one ? lens(cx - 31, cx + 31) : lens(cx - 39, cx - 5) + lens(cx + 39, cx + 5);
        out.defs += `<linearGradient id="${id}sh" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3b3160"/><stop offset=".55" stop-color="#15111f"/><stop offset="1" stop-color="#0b0912"/></linearGradient>`;
        const shine = (one ? [cx - 18] : [cx - 30, cx + 14]).map(x => line(`M${f1(x)},${f1(ey + 6)} L${f1(x + 10)},${f1(ey - 5)}`, '#fff', 2.6, ' opacity=".55"')).join('');
        out.eyes = `<g class="eyes"><path d="${pair}" fill="${dark}" stroke="#0b0912" stroke-width="1.5" stroke-linejoin="round"/>`
          + `<rect x="${f1(cx - w - 2)}" y="${f1(ey - 13)}" width="${f1(2 * w + 4)}" height="5" rx="2.5" fill="#0b0912"/>${shine}</g>`;
        out.front = `<path${move('sk-tw')} d="${star4(cx + w - 6, ey - 8, 6)}" fill="#fff"/>`;
      }
      out.mouth = line(`M${f1(mx - 10)},${f1(my + 1)} Q${f1(mx + 1)},${f1(my + 7)} ${f1(mx + 11)},${f1(my - 3)}`, ink, 3.2) + line(`M${f1(mx + 9)},${f1(my - 5)} L${f1(mx + 13)},${f1(my - 1)}`, ink, 2.4);
      out.cheeks = blush(F, .32);
      const [x, y] = side(-1, 64, 14);
      out.over = `<path${move('sk-tw', .6)} d="${star4(x, y, 8)}" fill="#ffd34d" stroke="${INK}" stroke-width="1.2" stroke-opacity=".35"/>`;
      break;
    }
  }
  return out;
}

/** Cheeks: pink at `opacity`, or another colour and size. */
function blush(F: Face, opacity: number, color = '#ff7fa6', size = 1) {
  return [-1, 1].map(s => `<ellipse cx="${F.cx + s * 33}" cy="${F.fy + 10}" rx="${f1(8 * size)}" ry="${f1(5 * size)}" fill="${color}" opacity="${opacity}"/>`).join('');
}

/** The left arm raised in a wave, with two lines showing it move. */
function wave(F: Face, move: (name: string, delay?: number) => string) {
  const sy = F.cy - F.ry * .18, sx = F.cx - F.span(sy) + 5, dk = mix(F.b, '#000000', .2);
  const px = sx - 9, py = sy - 12;
  const motion = move('sk-wave');
  return `<g${motion}${motion ? ` style="transform-origin:${f1(sx)}px ${f1(sy)}px"` : ''}><ellipse cx="${f1(px)}" cy="${f1(py)}" rx="9" ry="14" transform="rotate(-36 ${f1(px)} ${f1(py)})" fill="${dk}"/>`
    + line(`M${f1(px - 15)},${f1(py - 19)} q2,-7 9,-9M${f1(px - 11)},${f1(py - 27)} q3,-5 9,-6`, dk, 2.4, ' opacity=".8"') + '</g>';
}

/** "HA" in bold letters at x, y, turned `turn` degrees. */
function haha(x: number, y: number, turn: number, motion: string) {
  const H = `M${f1(x - 9)},${f1(y - 6)} V${f1(y + 6)}M${f1(x - 2)},${f1(y - 6)} V${f1(y + 6)}M${f1(x - 9)},${f1(y)} H${f1(x - 2)}`;
  const A = `M${f1(x + 1.5)},${f1(y + 6)} L${f1(x + 5.5)},${f1(y - 6)} L${f1(x + 9.5)},${f1(y + 6)}M${f1(x + 3)},${f1(y + 2)} H${f1(x + 8)}`;
  return `<g${motion}><g transform="rotate(${turn} ${f1(x)} ${f1(y)})">${line(H + A, INK, 5.6)}${line(H + A, '#ffd34d', 2.8)}</g></g>`;
}

/** The anger mark: four bulging red arcs around a point. */
function vein(x: number, y: number, s: number) {
  const arcs = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([a, b]) => {
    const ox = x + a! * s * .35, oy = y + b! * s * .35;
    return `M${f1(ox + a! * s * .75)},${f1(oy)} Q${f1(ox)},${f1(oy)} ${f1(ox)},${f1(oy + b! * s * .75)}`;
  }).join('');
  return line(arcs, '#fff', 5.4, ' opacity=".7"') + line(arcs, '#ff2d3c', 3);
}

/** A puff of steam blowing up and out to side `s`: one cloud, outlined
 *  around the whole of it. */
function puff(x: number, y: number, s: number) {
  const blobs = [[-3, 5, 7.5], [6, -2, 8], [15, -10, 6], [21, -17, 4]]
    .map(([dx, dy, r]) => `<circle cx="${f1(x + s * dx!)}" cy="${f1(y + dy!)}" r="${r}"/>`).join('');
  return `<g fill="#9aa0b8" stroke="#9aa0b8" stroke-width="3">${blobs}</g><g fill="#f7f7fc">${blobs}</g>`
    + `<path d="M${f1(x + s * 1)},${f1(y - 5)}a6 6 0 0 1 ${s * 6},-3.5" stroke="#fff" stroke-width="2" fill="none" stroke-linecap="round"/>`
    + `<circle cx="${f1(x + s * 9)}" cy="${f1(y + 2)}" r="3" fill="#dfe2ee"/>`;
}

/** A sticker's white cut-out edge: the whole scene again in white, 3 units
 *  wider all round, behind it. Its parts move with the scene's, so the edge
 *  follows every motion, and it costs far less than an SVG filter would. */
export function cutOut(scene: string) {
  const edge = scene.replace(/ (fill|stroke)="(?!none")[^"]*"/g, ' $1="#fff"')
    .replace(/ stroke-width="([\d.]+)"/g, (_, width: string) => ` stroke-width="${f1(+width + 6)}"`)
    .replace(/ (?:fill-|stroke-)?opacity="[^"]*"/g, '');
  return `<g fill="#fff" stroke="#fff" stroke-width="6" stroke-linejoin="round" stroke-linecap="round">${edge}</g>`;
}
