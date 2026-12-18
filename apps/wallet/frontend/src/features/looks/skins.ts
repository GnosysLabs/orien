// Skins for the lucky wheel and red envelopes, bought in the Rays shop's
// Skins tab. The shop knows them as items in the `wheel` and `envelope`
// slots (looks.ts); this file holds how each one is painted. An id this app
// doesn't know paints the classic wheel and the plain red envelope, so a
// newer catalogue never breaks an older app.
//
// The wheel shows the spinner's skin: the spin dialog shows yours, and the
// chat's wins card shows each winner's. An envelope keeps the skin it was
// sent in (the Market writes it on the envelope as `skin`).

/** One slice of the wheel: its light and deep shade, and the colour of its words. */
export type Slice = [light: string, deep: string, ink: string];

export type WheelSkin = {
  key: string;
  /** The five everyday slices, in turn; the last prize always takes `jackpot`. */
  slices: Slice[];
  jackpot: Slice;
  /** The thin lines between slices. */
  divider: string;
  /** The rim: its light, middle and dark, and the dark ring behind it. */
  rim: [string, string, string];
  rimBack: string;
  bulb: string;
  /** The hub: light, middle and dark; its edge, its core, and the word on it. */
  hub: [string, string, string];
  hubEdge: string;
  hubCore: string;
  hubInk: string;
  /** The soft light behind the wheel, and the pointer's colour. */
  glow: string;
  pointer: string;
  /** neon: glowing lines and words. stars: still specks on the slices.
   *  twinkle: specks that slowly brighten and fade. glint: a sheen that
   *  glides over the disc and back. */
  fx?: 'neon' | 'stars' | 'twinkle' | 'glint';
  /** The small wheel's six flat colours, when not each slice's light shade
   *  (and the jackpot's deep one). */
  mini?: string[];
};

const GOLD: [string, string, string] = ['#fff3c4', '#f2c94c', '#9c6512'];
const HUB_GOLD: [string, string, string] = ['#fff6d0', '#f2c94c', '#9c6512'];
const SILVER: [string, string, string] = ['#ffffff', '#c9d3dc', '#6d7a8a'];

/** The wheel as it always was. */
export const CLASSIC_WHEEL: WheelSkin = {
  key: 'classic',
  slices: [['#ffe27a', '#e0a325', '#3a2604'], ['#ff6b74', '#b81f2c', '#fff'], ['#7fb0ff', '#2b5fd9', '#fff'], ['#6fe0a6', '#1f9a5c', '#08341d'], ['#c79bff', '#7a3fe0', '#fff']],
  jackpot: ['#3a2a12', '#0d0904', '#ffd75e'],
  divider: '#f7d774', rim: GOLD, rimBack: '#2a1d06', bulb: '#fff6d0',
  hub: HUB_GOLD, hubEdge: '#7a4f0e', hubCore: '#1b1407', hubInk: '#f2c94c', glow: '#f2c94c', pointer: '#ff7a1a',
  mini: ['#f2c94c', '#e8404a', '#4f8cff', '#3fbf7f', '#a66bff', '#0d0904'],
};

export const wheelSkins: Record<string, WheelSkin> = {
  pastel: {
    key: 'pastel',
    slices: [['#fff1b8', '#f5cf6b', '#5a4210'], ['#ffd0dc', '#f59ab2', '#5a1a2c'], ['#cfe4ff', '#8ab8f5', '#16325c'], ['#c9f5e0', '#7ed9b0', '#0f4630'], ['#e6d6ff', '#b79af5', '#33205c']],
    jackpot: ['#5b4a7a', '#2c2140', '#fff1b8'],
    divider: '#ffffff', rim: ['#ffffff', '#e6e9f2', '#b9c0cf'], rimBack: '#3a3550', bulb: '#ffffff',
    hub: ['#ffffff', '#e6e9f2', '#9aa3b8'], hubEdge: '#6b7186', hubCore: '#2c2140', hubInk: '#e6d6ff', glow: '#f5b8d0', pointer: '#ff8fb1',
  },
  jade: {
    key: 'jade',
    slices: [['#c8f7d8', '#5fcf8f', '#073a1f'], ['#7fe0b8', '#1f9a6c', '#fff'], ['#e9f5c9', '#a9d46a', '#22340a'], ['#5fd0c0', '#127a6c', '#fff'], ['#b5ead1', '#3fa77a', '#062e1b']],
    jackpot: ['#0f3a2a', '#04170f', '#ffd75e'],
    divider: '#f7d774', rim: GOLD, rimBack: '#06231a', bulb: '#fff6d0',
    hub: HUB_GOLD, hubEdge: '#7a4f0e', hubCore: '#04170f', hubInk: '#f2c94c', glow: '#3fdc97', pointer: '#ff5b4a',
  },
  midnight: {
    key: 'midnight',
    slices: [['#4a5fa8', '#1b2550', '#e6ecff'], ['#2a3a73', '#121a3d', '#cfe0ff'], ['#5a6fc0', '#232f66', '#fff'], ['#33447f', '#161f47', '#bff3ff'], ['#5a4fa0', '#28205c', '#e6d6ff']],
    jackpot: ['#e6ecff', '#9aa8cf', '#121a3d'],
    divider: '#cfd8ee', rim: SILVER, rimBack: '#0b1030', bulb: '#e6ecff',
    hub: SILVER, hubEdge: '#4a5568', hubCore: '#0b1030', hubInk: '#cfe0ff', glow: '#7c9bff', pointer: '#ffd166', fx: 'stars',
  },
  neon: {
    key: 'neon',
    slices: [['#3a1440', '#12051a', '#ff6fb5'], ['#0f3440', '#04121a', '#6ff6ff'], ['#2e3d0f', '#0f1604', '#d4ff6b'], ['#3d2608', '#120a02', '#ffbd50'], ['#251a4d', '#0a0618', '#a3adff']],
    jackpot: ['#ff6fb5', '#7a1450', '#fff'],
    divider: '#6ff6ff', rim: ['#ffd6f0', '#ff6fb5', '#7a1450'], rimBack: '#12051a', bulb: '#6ff6ff',
    hub: ['#e0fdff', '#6ff6ff', '#0f6b7a'], hubEdge: '#0f6b7a', hubCore: '#0a0618', hubInk: '#6ff6ff', glow: '#ff6fb5', pointer: '#6ff6ff', fx: 'neon',
  },
  chrome: {
    key: 'chrome',
    slices: [['#f4f7fa', '#b9c4cf', '#2b333c'], ['#9aa7b5', '#58636f', '#fff'], ['#e3e8ee', '#a5b0bb', '#2b333c'], ['#7d8a96', '#3f4852', '#fff'], ['#cfd6de', '#8c98a4', '#1f262d']],
    jackpot: ['#2b333c', '#0e1216', '#ffffff'],
    divider: '#ffffff', rim: ['#ffffff', '#c9d3dc', '#5d6a76'], rimBack: '#1a1f24', bulb: '#ffffff',
    hub: ['#ffffff', '#c9d3dc', '#5d6a76'], hubEdge: '#3f4852', hubCore: '#0e1216', hubInk: '#e8ecef', glow: '#c9d3dc', pointer: '#ff6f91', fx: 'glint',
  },
  galaxy: {
    key: 'galaxy',
    slices: [['#8a7dff', '#3a1f8f', '#fff'], ['#ff7ad9', '#7a1f74', '#fff'], ['#3fd6ff', '#1a3f8f', '#fff'], ['#a36bff', '#3b1668', '#fff'], ['#6f7bff', '#1f2470', '#fff']],
    jackpot: ['#fff6d0', '#ffb347', '#2a1240'],
    divider: '#e6d6ff', rim: ['#f1e6ff', '#a36bff', '#3b1668'], rimBack: '#120a26', bulb: '#ffffff',
    hub: ['#ffffff', '#c9b5ff', '#5a3fb0'], hubEdge: '#3b1668', hubCore: '#120a26', hubInk: '#e6d6ff', glow: '#a36bff', pointer: '#ffd166', fx: 'twinkle',
  },
};

/** A wheel skin by its item id (`wheel-jade`) or key (`jade`); the classic wheel otherwise. */
export function wheelSkin(id?: string | null): WheelSkin {
  const key = id?.startsWith('wheel-') ? id.slice(6) : id;
  return (key && Object.prototype.hasOwnProperty.call(wheelSkins, key) ? wheelSkins[key] : undefined) ?? CLASSIC_WHEEL;
}

/** The colours of slice `i` of `n`: the last is always the jackpot. */
export function slice(skin: WheelSkin, i: number, n: number): Slice {
  return i === n - 1 ? skin.jackpot : skin.slices[i % skin.slices.length]!;
}

/** Where the specks of `stars` and `twinkle` sit, as [x, y, radius] in a
 *  wheel of radius 100 centred on 0. Fixed, so every wheel matches. */
export const SPECKS: [number, number, number][] = [
  [-12, -82, 1.4], [22, -64, 1], [48, -70, 1.6], [70, -38, 1.1], [84, -8, 1.5], [60, 18, 1], [78, 44, 1.3],
  [44, 66, 1.6], [16, 86, 1.1], [-14, 64, 1.4], [-42, 78, 1], [-66, 52, 1.5], [-84, 18, 1.1], [-62, -6, 1.6],
  [-80, -42, 1.2], [-52, -64, 1], [-30, -42, 1.3], [32, -30, 1.2], [36, 38, 1.1], [-34, 30, 1.2],
];

const f = (n: number) => String(Math.round(n * 100) / 100);
const at = (deg: number, r: number) => [Math.sin(deg * Math.PI / 180) * r, -Math.cos(deg * Math.PI / 180) * r] as const;

/**
 * A small wheel in a skin, as SVG markup, for chat cards, buttons and the
 * shop: six flat slices, the rim, and the hub. With `lights`, the rim's
 * bulbs; with `pointer`, the pointer on top (the 1.x composer button).
 * Flat colours only, so any number can share a page.
 */
export function miniWheel(skin: WheelSkin = CLASSIC_WHEEL, { lights = false, pointer = false, label = '' }: { lights?: boolean; pointer?: boolean; label?: string } = {}) {
  const n = 6, step = 360 / n;
  const slices = Array.from({ length: n }, (_, i) => {
    const [x1, y1] = at(i * step, 40), [x2, y2] = at((i + 1) * step, 40);
    const [light, deep] = slice(skin, i, n);
    const fill = skin.mini?.[i] ?? (i === n - 1 ? deep : light);
    return `<path d="M0 0L${f(x1)} ${f(y1)}A40 40 0 0 1 ${f(x2)} ${f(y2)}Z" fill="${fill}"/>`;
  }).join('');
  const specks = skin.fx === 'stars' || skin.fx === 'twinkle'
    ? SPECKS.filter((_, i) => i % 2 === 0).map(([x, y, r]) => `<circle cx="${f(x * .4)}" cy="${f(y * .4)}" r="${f(r * .7)}" fill="#fff" opacity=".85"/>`).join('') : '';
  const bulbs = lights ? Array.from({ length: 8 }, (_, i) => { const [x, y] = at(i * 45, 45.5); return `<circle cx="${f(x)}" cy="${f(y)}" r="2.6" fill="${skin.bulb}"/>`; }).join('') : '';
  const neon = skin.fx === 'neon' ? Array.from({ length: n }, (_, i) => { const [x, y] = at(i * step, 40); return `<path d="M0 0L${f(x)} ${f(y)}" stroke="${skin.divider}" stroke-width="1.6"/>`; }).join('') : '';
  const tip = pointer ? `<path d="M-7 -53h14l-7 14z" fill="${skin.pointer}" stroke="#fff" stroke-width="2" stroke-linejoin="round"/>` : '';
  const title = label ? `<title>${label.replace(/[<>&"]/g, '')}</title>` : '';
  return `<svg class="wh-mini" viewBox="-52 -52 104 104" ${label ? 'role="img"' : 'aria-hidden="true"'} data-skin="${skin.key}">${title}<circle r="49" fill="${skin.rimBack}"/>`
    + `<circle r="45.5" fill="none" stroke="${skin.rim[1]}" stroke-width="7"/>${slices}${neon}${specks}`
    + `<circle r="40" fill="none" stroke="${skin.divider}" stroke-width="1.5"/>${bulbs}`
    + `<circle r="9" fill="${skin.hub[1]}" stroke="${skin.hubEdge}" stroke-width="${pointer ? 2 : 1.5}"/>${pointer ? `<circle r="4" fill="${skin.hubCore}"/>` : ''}${tip}</svg>`;
}

export type EnvelopeSkin = {
  key: string;
  /** The paper: its light, middle and dark, and the warm light on it. */
  paper: [string, string, string];
  glow: string;
  /** The flap: its light and deep shade, and the shadow under it. */
  flap: [string, string];
  shade: string;
  /** The fine line along the flap's edge, and the lines at the bottom. */
  edge: string;
  line: string;
  /** The seal: four stops of its metal, and the mark on it. */
  seal: [string, string, string, string];
  sealInk: string;
  /** The amount and the words under it. */
  ink: string;
  soft: string;
  /** foil: a sheen that glides over and back. aurora: soft light that
   *  drifts. stars: specks that slowly brighten and fade. */
  fx?: 'foil' | 'aurora' | 'stars';
};

/** The red envelope as it always was (Envelope.svelte and EnvelopeArt.svelte
 *  keep these as their fallbacks). */
export const CLASSIC_ENVELOPE: EnvelopeSkin = {
  key: 'classic',
  paper: ['#ca191e', '#b71024', '#990d1a'], glow: '#e6382d', flap: ['#e2402f', '#c81d26'], shade: '#580614',
  edge: '#ffd894', line: '#ffd891', seal: ['#fff1bc', '#e1a13b', '#fff1ad', '#cc761e'], sealInk: '#8a3414',
  ink: '#fff1c8', soft: '#ffdca0',
};

export const envelopeSkins: Record<string, EnvelopeSkin> = {
  jade: {
    key: 'jade', paper: ['#14a56b', '#0f8a5a', '#0a6a45'], glow: '#2fc489', flap: ['#1fb276', '#0e8a58'], shade: '#03301e',
    edge: '#ffd894', line: '#ffd891', seal: ['#fff1bc', '#e1a13b', '#fff1ad', '#cc761e'], sealInk: '#6b3a10', ink: '#f3ffe9', soft: '#d8f5c0',
  },
  midnight: {
    key: 'midnight', paper: ['#22357a', '#1b2a63', '#101a45'], glow: '#3a54b0', flap: ['#2f46a0', '#1d2f78'], shade: '#050a26',
    edge: '#cfd8ee', line: '#cfd8ee', seal: ['#ffffff', '#b9c4cf', '#f4f7fa', '#7d8a96'], sealInk: '#1b2a63', ink: '#eef2ff', soft: '#c9d4ff',
  },
  sakura: {
    key: 'sakura', paper: ['#f48fb1', '#ea7aa0', '#d9577f'], glow: '#ffb3c9', flap: ['#ff9dbb', '#ec6f97'], shade: '#7a1d3d',
    edge: '#fff0f5', line: '#fff0f5', seal: ['#ffffff', '#ffd0dc', '#fff5f8', '#f59ab2'], sealInk: '#a8325a', ink: '#fff8fb', soft: '#ffe6ee',
  },
  aurora: {
    key: 'aurora', paper: ['#0f5a5e', '#0d3b4a', '#0b2a3a'], glow: '#53eca6', flap: ['#1a7a72', '#0f5560'], shade: '#03161c',
    edge: '#bff3ff', line: '#7ff0e6', seal: ['#effcff', '#44e0d8', '#e3fff8', '#1f9a8c'], sealInk: '#0b3a40', ink: '#effcff', soft: '#bff3e6', fx: 'aurora',
  },
  gold: {
    key: 'gold', paper: ['#ffd56b', '#e8b53a', '#b9801c'], glow: '#fff0b0', flap: ['#ffe08a', '#d9a12d'], shade: '#5c3a06',
    edge: '#fff6d0', line: '#fff3c4', seal: ['#ff8a7a', '#c81d26', '#ff6b6b', '#8a0e18'], sealInk: '#ffe7a0', ink: '#4a2a02', soft: '#6b4208', fx: 'foil',
  },
  galaxy: {
    key: 'galaxy', paper: ['#3b1a7a', '#2a1260', '#120a30'], glow: '#8a5cff', flap: ['#4a2a9a', '#2a1668'], shade: '#06021a',
    edge: '#e6d6ff', line: '#c9b5ff', seal: ['#ffffff', '#c9b5ff', '#f1e6ff', '#7a5cd0'], sealInk: '#2a1260', ink: '#f5efff', soft: '#d9c9ff', fx: 'stars',
  },
};

/** An envelope skin by its item id (`envelope-jade`) or key; the plain red one otherwise. */
export function envelopeSkin(id?: string | null): EnvelopeSkin {
  const key = id?.startsWith('envelope-') ? id.slice(9) : id;
  return (key && Object.prototype.hasOwnProperty.call(envelopeSkins, key) ? envelopeSkins[key] : undefined) ?? CLASSIC_ENVELOPE;
}

/**
 * How an envelope in a skin is painted: CSS custom properties for its root,
 * and a class for its moving effect. The plain red envelope gives nothing,
 * so it keeps the exact colours its stylesheet falls back to. Variables:
 * --env-paper-1..3, --env-glow, --env-flap-1/2, --env-shade, --env-edge,
 * --env-line, --env-seal-1..4, --env-seal-ink, --env-ink, --env-soft.
 */
export function envelopeLook(id?: string | null): { key: string; class: string; style: string } {
  const skin = envelopeSkin(id);
  if (skin.key === 'classic') return { key: 'classic', class: '', style: '' };
  const vars: [string, string][] = [
    ['paper-1', skin.paper[0]], ['paper-2', skin.paper[1]], ['paper-3', skin.paper[2]], ['glow', skin.glow],
    ['flap-1', skin.flap[0]], ['flap-2', skin.flap[1]], ['shade', skin.shade], ['edge', skin.edge], ['line', skin.line],
    ['seal-1', skin.seal[0]], ['seal-2', skin.seal[1]], ['seal-3', skin.seal[2]], ['seal-4', skin.seal[3]],
    ['seal-ink', skin.sealInk], ['ink', skin.ink], ['soft', skin.soft],
  ];
  return { key: skin.key, class: 'env-skin env-skin-' + skin.key + (skin.fx ? ' env-fx-' + skin.fx : ''), style: vars.map(([k, v]) => `--env-${k}:${v}`).join(';') };
}
