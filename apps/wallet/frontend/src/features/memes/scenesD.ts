import type { Template } from './meme.ts';

// Four comic strips with no words at all, so they are funny in every language:
// one more block, free heating, do not touch, snack time.

/** Steady "random" numbers, so a scene looks the same every time it is drawn. */
const dice = (seed: number) => () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const n = Math.round;
type Stop = [at: number, color: string, opacity?: number];
const stops = (list: Stop[]) => list.map(([at, color, o]) => `<stop offset="${at}" stop-color="${color}"${o === undefined ? '' : ` stop-opacity="${o}"`}/>`).join('');
/** A gradient from top to bottom (or left to right). */
const fade = (id: string, list: Stop[], across = false) => `<linearGradient id="${id}"${across ? '' : ' x2="0" y2="1"'}>${stops(list)}</linearGradient>`;
const ball = (id: string, list: Stop[], cx = 0.5, cy = 0.5, r = 0.5) => `<radialGradient id="${id}" cx="${cx}" cy="${cy}" r="${r}">${stops(list)}</radialGradient>`;
/** A soft light (or shadow) that melts away at its edge. */
const glow = (id: string, color: string, o = 0.9) => ball(id, [[0, color, o], [0.5, color, o * 0.42], [1, color, 0]]);
const oval = (x: number, y: number, rx: number, ry: number, fill: string, more = '') => `<ellipse cx="${n(x)}" cy="${n(y)}" rx="${n(rx)}" ry="${n(ry)}" fill="${fill}"${more && ' ' + more}/>`;
const box = (x: number, y: number, w: number, h: number, r: number, fill: string, more = '') => `<rect${x ? ` x="${n(x)}"` : ''}${y ? ` y="${n(y)}"` : ''} width="${n(w)}" height="${n(h)}"${r ? ` rx="${r}"` : ''} fill="${fill}"${more && ' ' + more}/>`;
const path = (d: string, fill: string, more = '') => `<path d="${d}" fill="${fill}"${more && ' ' + more}/>`;
const line = (d: string, color: string, width: number, more = '') => `<path d="${d}" fill="none" stroke="${color}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round"${more && ' ' + more}/>`;
const times = (count: number, draw: (i: number) => string) => Array.from({ length: count }, (_, i) => draw(i)).join('');
/** Many round dots of one size and colour, as a single path. */
const dots = (count: number, at: (i: number) => [number, number], size: number, color: string, more = '') => line(times(count, i => { const [x, y] = at(i); return `M${n(x)} ${n(y)}h0`; }), color, size, more);
/** Rays from a point, as thin wedges. `wide` is the lit part of each. */
const rays = (x: number, y: number, r: number, count: number, wide: number, color: string, more = '') => path(times(count, i => {
  const at = (k: number) => { const a = (k / count) * Math.PI * 2 - Math.PI / 2; return `${n(x + r * Math.cos(a))} ${n(y + r * Math.sin(a))}`; };
  return `M${x} ${y}L${at(i)} ${at(i + wide)}Z`;
}), color, more);
/** A star with any number of points; soft corners come from a stroke. */
const star = (x: number, y: number, r: number, points = 5, inner = 0.55, turn = 0) => 'M' + Array.from({ length: points * 2 }, (_, i) => {
  const a = turn + (i * Math.PI) / points - Math.PI / 2, q = i % 2 ? r * inner : r;
  return `${n(x + q * Math.cos(a))} ${n(y + q * Math.sin(a))}`;
}).join('L') + 'Z';
const spark = (x: number, y: number, r: number, fill = '#fff', o = 1) => path(star(x, y, r, 4, 0.24), fill, `opacity="${o}"`);
const use = (id: string, x: number, y: number, more = '', size = 1, turn = 0) => `<use href="#${id}" transform="translate(${n(x)} ${n(y)})${turn ? ` rotate(${turn})` : ''}${size === 1 ? '' : ` scale(${size})`}"${more && ' ' + more}/>`;
/** A strip panel: everything inside is drawn from its own 0 0 and cut to its round corners. */
const panel = (clip: string, x: number, y: number, inside: string) => `<g transform="translate(${x} ${y})"><g clip-path="url(#${clip})">${inside}</g></g>`;
const cut = (id: string, w: number, h: number) => `<clipPath id="${id}"><rect width="${w}" height="${h}" rx="34"/></clipPath>`;
const rim = (x: number, y: number, w: number, h: number, color: string) => box(x + 2, y + 2, w - 4, h - 4, 32, 'none', `stroke="${color}" stroke-width="4" opacity=".55"`);
/** A cooling fan, about 40 round. Its blades take the `color` it is used with. */
const fan = (id: string) => `<g id="${id}"><circle r="40" fill="#0b0a20"/><circle r="36" fill="currentColor" opacity=".28"/><path id="${id}b" d="M0 0C-4-14 2-30 16-32C26-22 18-6 0 0Z" fill="currentColor"/>${times(4, i => `<use href="#${id}b" transform="rotate(${i * 72 + 72})"/>`)}<circle r="37" fill="none" stroke="currentColor" stroke-width="4" opacity=".8"/><circle r="9" fill="#17153a"/><circle cx="-3" cy="-3" r="3" fill="#fff" opacity=".6"/></g>`;
/** The four places of a two by two strip. */
const FOUR = [[16, 16], [508, 16], [16, 508], [508, 508]] as const;
const four = (id: string, draw: (i: number) => string) => times(4, i => panel(id + 'c', FOUR[i]![0], FOUR[i]![1], draw(i)));
const S = 476;

// Noon, sunset, night, sunrise: wall, sky, hills, window frame.
const DAY = [
  { wall: ['#ffe9b8', '#f5b877'], sky: ['#1f8dff', '#7fd0ff', '#d6f7ff'], hill: '#4fc071', far: '#8fe0a0', frame: '#fffaf0' },
  { wall: ['#f5824f', '#a8325c'], sky: ['#7b2a94', '#ff5d55', '#ffc24d'], hill: '#6b1f5c', far: '#b23a68', frame: '#ffd0a0' },
  { wall: ['#262c70', '#11133a'], sky: ['#050826', '#17246f', '#3b4fb8'], hill: '#0b1244', far: '#1c2a78', frame: '#5a68c4' },
  { wall: ['#ffcfd8', '#d987b4'], sky: ['#7cc4ff', '#ffc4cf', '#fff1a6'], hill: '#5fa58f', far: '#a9cdb0', frame: '#fff3f0' },
] as const;
const MUGS = ['#ff5f6d', '#22c7b8', '#ffb52e', '#4f8dff'];
const PILE: [number, number][][] = [
  [[296, 446]],
  [[296, 446], [366, 450], [44, 448]],
  [[290, 446], [358, 450], [426, 446], [324, 394], [40, 448], [40, 394]],
  [[290, 450], [358, 454], [426, 450], [324, 398], [392, 398], [358, 344], [36, 450], [36, 396], [36, 342]],
];
const oneMoreBlock: Template = {
  id: 'one-more-block', name: 'One more block', w: 1000, h: 1000,
  back: id => {
    const r = dice(91), u = (k: string) => `url(#${id}${k})`;
    const sky = [
      oval(318, 92, 130, 130, u('sun')) + rays(318, 92, 92, 12, 0.35, '#fff6c0', 'opacity=".8"') + `<circle cx="318" cy="92" r="44" fill="#ffe14d"/><circle cx="306" cy="80" r="26" fill="#fff8c4" opacity=".8"/>`
        + [[92, 92, 1], [420, 150, .7]].map(([x, y, s]) => path('M-44 18a18 18 0 0 1 8-34a28 28 0 0 1 52-4a22 22 0 0 1 24 38Z', '#fff', `transform="translate(${x} ${y}) scale(${s})" opacity=".95"`)).join(''),
      oval(304, 176, 220, 170, u('sun')) + `<circle cx="304" cy="176" r="66" fill="#fff0a0"/><circle cx="304" cy="176" r="54" fill="#ffd23f"/>` + line('M40 96H150M110 122H220M360 84H440', '#ffb08a', 11, 'opacity=".7"'),
      dots(20, () => [34 + r() * 410, 36 + r() * 150], 5, '#dfe6ff') + spark(92, 74, 15) + spark(420, 62, 12) + spark(214, 60, 10)
        + oval(326, 104, 130, 130, u('moon')) + `<circle cx="326" cy="104" r="50" fill="#fff3c4"/><circle cx="342" cy="92" r="10" fill="#e6cf8f" opacity=".7"/><circle cx="312" cy="118" r="14" fill="#e6cf8f" opacity=".6"/><circle cx="318" cy="82" r="6" fill="#e6cf8f" opacity=".6"/>`,
      rays(304, 196, 330, 18, 0.45, '#fff', 'opacity=".42"') + oval(304, 196, 170, 150, u('sun')) + `<circle cx="304" cy="196" r="56" fill="#ffe466"/><circle cx="304" cy="196" r="44" fill="#fffbd0" opacity=".8"/>`
        + line('M84 74q12-14 22 0q12-14 22 0M150 108q8-10 16 0q8-10 16 0', '#a0587c', 5),
    ];
    return `<defs>${cut(id + 'c', S, S)}<clipPath id="${id}w"><rect x="26" y="26" width="424" height="244" rx="20"/></clipPath>${DAY.map((d, i) => fade(id + 'a' + i, [[0, d.wall[0]], [1, d.wall[1]]]) + fade(id + 's' + i, [[0, d.sky[0]], [0.55, d.sky[1]], [1, d.sky[2]]])).join('')}${glow(id + 'sun', '#fff2a0')}${glow(id + 'moon', '#b9c6ff', 0.8)}${fade(id + 'bg', [[0, '#3a2a94'], [1, '#1b1150']])}${fade(id + 'dk', [[0, '#d98a4e'], [1, '#a3552f']])}${glow(id + 'sh', '#1c0726', 0.8)}</defs>`
      + box(0, 0, 1000, 1000, 0, u('bg'))
      + four(id, i => { const d = DAY[i]!;
        return box(0, 0, S, S, 0, u('a' + i)) + box(12, 18, 452, 270, 30, '#1c0726', 'opacity=".2"') + box(12, 12, 452, 270, 30, d.frame)
          + `<g clip-path="${u('w')}">${box(26, 26, 424, 244, 0, u('s' + i))}${sky[i]}${path('M0 226Q90 178 200 214T476 196V290H0Z', d.far)}${path('M0 250Q140 206 270 240T476 228V290H0Z', d.hill)}${path('M60 0H150L30 290H-60Z', '#fff', 'opacity=".12"')}</g>`
          + box(194, 20, 12, 254, 0, d.frame) + box(0, 272, S, 20, 8, d.frame) + box(0, 290, S, 9, 0, '#1c0726', 'opacity=".2"')
          // Asleep, the Orien is on the desk rather than behind it.
          + (i === 3 ? box(0, 368, S, 78, 0, u('dk')) + oval(160, 420, 150, 24, u('sh')) : '');
      });
  },
  front: id => {
    const u = (k: string) => `url(#${id}${k})`;
    const cube = path('M71 24L99 39L71 54L43 39Z', '#fff0a0') + path('M43 39L71 54V84L43 69Z', '#ffc02e') + path('M99 39L71 54V84L99 69Z', '#e88a12');
    return `<defs>${fade(id + 'd', [[0, '#d98a4e'], [1, '#a3552f']])}${fade(id + 'e', [[0, '#8a4327'], [1, '#5a2420']])}${fade(id + 'k', [[0, '#5b4fb8'], [1, '#231c5c']])}${fade(id + 'n', [[0, '#5ff2ff'], [1, '#1673e8']])}${glow(id + 'g', '#53e6ff', 0.75)}${fade(id + 'm', [[0, '#fff', 0.35], [0.35, '#fff', 0], [1, '#20062e', 0.4]], true)}${fan(id + 'f')}
<g id="${id}mug"><path d="M24-42c22-6 24 28-2 28" fill="none" stroke="currentColor" stroke-width="9"/><path d="M-27-52H27V-12Q27 0 14 0H-14Q-27 0-27-12Z" fill="currentColor"/><path d="M-27-52H27V-12Q27 0 14 0H-14Q-27 0-27-12Z" fill="${u('m')}"/><ellipse cy="-52" rx="27" ry="8" fill="#fff4e6"/><ellipse cy="-51" rx="22" ry="5.500" fill="#4a2018"/></g>
<g id="${id}rig">${box(12, 180, 24, 14, 4, '#17123f') + box(106, 180, 24, 14, 4, '#17123f') + box(0, 0, 142, 186, 20, u('k')) + box(3, 3, 136, 180, 18, 'none', 'stroke="#a99cff" stroke-width="3" opacity=".6"') + box(12, 12, 118, 88, 12, '#0c0a2c') + box(17, 17, 108, 78, 9, u('n')) + cube + path('M24 20H60L34 92H20Z', '#fff', 'opacity=".25"') + use(id + 'f', 40, 138, 'color="#45f0d0"', 0.7) + use(id + 'f', 102, 138, 'color="#45f0d0"', 0.7) + dots(4, k => [50 + k * 14, 175], 6, '#8dff9a')}</g></defs>`
      + four(id, i => (i === 3 ? '' : box(0, 368, S, 78, 0, u('d'))) + box(0, 446, S, 40, 0, u('e')) + box(0, 366, S, 4, 0, '#ffd9a0', `opacity="${i === 3 ? 0 : .6}"`) + box(0, 444, S, 6, 0, '#ffc58a', 'opacity=".7"')
        + (i === 2 ? oval(392, 262, 250, 210, u('g')) : '') + oval(392, 392, 90, 13, '#2a0a20', 'opacity=".35"') + use(id + 'rig', 321, 198)
        // One mug for each good reason to stay up.
        + PILE[i]!.map(([x, y], k) => (y > 440 ? oval(x, y + 1, 34, 7, '#2a0a20', 'opacity=".35"') : '') + use(id + 'mug', x, y, `color="${MUGS[(k + i) % 4]}"`)).join('')
        + (i === 0 ? line('M286 380q-12-14 0-26t0-26M306 380q-12-14 0-26t0-26', '#fff', 6, 'opacity=".75"') : '')
        + (i === 2 ? box(0, 0, S, S, 0, '#0a0c40', 'opacity=".1"') : '')
        + (i === 3 ? oval(112, 458, 46, 8, '#4a2018') + oval(172, 460, 34, 7, '#2a0a20', 'opacity=".35"') + use(id + 'mug', 196, 436, `color="${MUGS[1]}"`, 1, -86) : ''))
      + FOUR.map(([x, y], i) => rim(x, y, S, S, ['#fff', '#ffd9a0', '#8f9cff', '#fff'][i]!)).join('');
  },
  cast: [
    { x: -14, y: 86, size: 372, mood: 'happy' }, { x: 478, y: 86, size: 372, mood: 'cool' },
    { x: -14, y: 578, size: 372, mood: 'wow' }, { x: 484, y: 614, size: 372, mood: 'sleepy', turn: -11 },
  ],
  text: [], ideas: [],
};

const TALL = 768;
const freeHeating: Template = {
  id: 'free-heating', name: 'Free heating', w: 1000, h: 800,
  back: id => {
    const r = dice(7), u = (k: string) => `url(#${id}${k})`;
    const thermo = (x: number, y: number, level: number, color: string) => box(x - 17, y, 34, 160, 17, '#fff') + box(x - 6, y + 14, 12, 118, 6, '#c9d3e6') + box(x - 6, y + 132 - level, 12, level + 6, 6, color) + `<circle cx="${x}" cy="${y + 150}" r="24" fill="#fff"/><circle cx="${x}" cy="${y + 150}" r="17" fill="${color}"/><circle cx="${x - 5}" cy="${y + 145}" r="5" fill="#fff" opacity=".7"/>` + line(times(4, k => `M${x + 9} ${y + 32 + k * 26}h5`), '#7d8bb0', 3);
    const cold = box(0, 0, S, TALL, 0, u('ice')) + line(times(7, k => `M0 ${70 + k * 78}H476`), '#fff', 4, 'opacity=".13"')
      // The window lets the blizzard in.
      + box(92, 116, 292, 262, 26, '#0b2a63', 'opacity=".3"') + box(92, 106, 292, 262, 26, '#e6f6ff') + box(108, 122, 260, 230, 14, u('storm')) + path('M108 330Q170 270 240 312T368 290V352H108Z', '#dff3ff')
      + path('M176 306L204 226L232 306ZM290 300L312 240L334 300Z', '#3d74b8')
      + dots(26, () => [116 + r() * 244, 128 + r() * 190], 8, '#fff', 'opacity=".9"') + box(231, 118, 14, 238, 0, '#e6f6ff') + box(104, 226, 268, 14, 0, '#e6f6ff')
      + path('M76 372Q80 340 128 346Q170 326 220 344Q290 326 340 346Q398 338 400 372Q400 384 388 384H88Q76 384 76 372Z', '#fff') + path('M88 384h36l-14 50l-14-40ZM150 384h34l-16 78l-14-66ZM226 384h28l-13 44ZM300 384h36l-17 92l-15-76ZM352 384h30l-14 46Z', u('icicle'))
      + thermo(434, 176, 10, '#3b8dff')
      + path('M0 566Q120 540 238 558T476 548V768H0Z', '#a9dcfb') + path('M0 620Q150 580 300 612T476 600V768H0Z', '#d9f1ff')
      + oval(238, 706, 180, 34, u('blue'));
    const bricks = times(9, k => `M0 ${40 + k * 58}H476`) + times(45, k => { const row = Math.floor(k / 5); return `M${(k % 5) * 108 + (row % 2 ? 54 : 0)} ${40 + row * 58}v-58`; });
    const hot = box(0, 0, S, TALL, 0, u('wall')) + line(bricks, '#5c1226', 6, 'opacity=".38"') + oval(224, 380, 380, 340, u('fire'))
      // The rig sits where the logs would be.
      + '<g transform="translate(0 -62)">' + path('M34 214H414V630H34Z', '#a9452d') + box(12, 172, 424, 46, 14, u('wood')) + box(20, 176, 408, 7, 3, '#ffe0a0', 'opacity=".8"') + path('M64 630V300Q64 240 124 240H324Q384 240 384 300V630Z', '#2a0714') + path('M64 630V300Q64 240 124 240H324Q384 240 384 300V630Z', u('hearth'))
      + times(5, k => { const x = 128 + k * 48, h = [74, 104, 84, 110, 70][k]!; return path(`M${x - 30} 350C${x - 34} ${350 - h * .4} ${x - 6} ${350 - h * .5} ${x} ${350 - h}C${x + 8} ${350 - h * .6} ${x + 36} ${350 - h * .4} ${x + 30} 350Z`, u('flame')) + path(`M${x - 14} 350C${x - 16} ${350 - h * .3} ${x} ${350 - h * .35} ${x + 2} ${350 - h * .6}C${x + 6} ${350 - h * .3} ${x + 18} ${350 - h * .2} ${x + 14} 350Z`, '#fff3a8'); })
      + box(92, 334, 264, 206, 20, u('case')) + box(95, 337, 258, 200, 18, 'none', 'stroke="#ffb25c" stroke-width="4" opacity=".9"') + times(6, k => use(id + 'f', 140 + (k % 3) * 84, 386 + Math.floor(k / 3) * 88, 'color="#ff8a1f"', 0.95)) + oval(224, 430, 190, 150, u('fire')) + '</g>'
      + line('M0 30Q120 104 238 44T476 40', '#4a0f22', 5) + [[40, 52], [96, 70], [156, 68], [216, 54], [276, 34], [340, 28], [404, 30], [452, 36]].map(([x, y], k) => oval(x!, y! + 14, 26, 26, u('fire')) + `<circle cx="${x}" cy="${y! + 14}" r="11" fill="${['#ffe37a', '#ff9ab0', '#8ff0d8'][k % 3]}"/>`).join('')
      + thermo(446, 236, 112, '#ff3d3d')
      + path('M0 560H476V768H0Z', u('floor')) + line('M0 612H476M0 682H476M120 560v52M330 612v70M90 682v86M400 560v52', '#5a1a1c', 4, 'opacity=".5"')
      + oval(230, 688, 226, 70, '#3c0a18', 'opacity=".4"') + oval(230, 680, 222, 68, '#fff0d8') + oval(230, 680, 200, 58, '#e5395a') + oval(230, 680, 168, 46, '#ffc65c') + oval(230, 680, 142, 36, '#c9264f') + oval(200, 700, 140, 22, '#3c0a18', 'opacity=".45"');
    return `<defs>${cut(id + 'c', S, TALL)}${fan(id + 'f')}${fade(id + 'bg', [[0, '#1d3f8f'], [0.45, '#241a4e'], [0.55, '#4a1030'], [1, '#7a1c2a']], true)}${fade(id + 'ice', [[0, '#2f6fc4'], [0.6, '#74b8ec'], [1, '#bfe6fb']])}${fade(id + 'storm', [[0, '#153c80'], [1, '#6fb0e6']])}${fade(id + 'icicle', [[0, '#fff'], [1, '#8fd4ff']])}${glow(id + 'blue', '#1c5296', 0.85)}${fade(id + 'wall', [[0, '#8f2436'], [1, '#c5452f']])}${glow(id + 'fire', '#ffab3d', 0.75)}${fade(id + 'wood', [[0, '#d98238'], [1, '#8a3f1e']])}${glow(id + 'hearth', '#ff7a1c', 0.95)}${fade(id + 'flame', [[0, '#ff4a1c'], [1, '#ffb52e']])}${fade(id + 'case', [[0, '#6b1a24'], [1, '#2c0818']])}${fade(id + 'floor', [[0, '#b04a26'], [1, '#6a1f1f']])}</defs>`
      + box(0, 0, 1000, 800, 0, u('bg')) + panel(id + 'c', 16, 16, cold) + panel(id + 'c', 508, 16, hot);
  },
  front: id => {
    const r = dice(55), u = (k: string) => `url(#${id}${k})`;
    const hang = [[0, 96], [52, 60], [96, 132], [146, 52], [190, 78], [330, 58], [372, 118], [424, 72]].map(([x, h]) => `M${x} 20h54l-27 ${h}Z`).join('');
    const cold = path(hang, u('ic'), 'opacity=".95"') + path('M0 0H476V34Q440 52 400 32T310 34T220 32T130 36T50 32T0 38Z', '#fff')
      // It has sat still so long that the snow has settled round it.
      + path('M40 768Q40 690 120 690Q160 664 214 686Q270 664 318 688Q420 676 440 768Z', '#c4e8fd') + path('M0 768V716Q60 694 128 716Q230 690 320 718Q400 694 476 712V768Z', '#fff')
      + dots(22, () => [r() * 476, 60 + r() * 660], 11, '#fff', 'opacity=".92"') + dots(9, () => [r() * 476, 60 + r() * 640], 19, '#fff', 'opacity=".75"') + oval(238, 480, 330, 380, u('chill'));
    const hot = oval(250, 480, 190, 90, u('warm')) + oval(400, 724, 58, 13, '#3c0a18', 'opacity=".5"')
      + line('M432 640c44-8 40 58-6 54', '#24b8b0', 15) + path('M356 616H440V690Q440 722 412 722H384Q356 722 356 690Z', u('cup')) + oval(398, 616, 42, 13, '#e9fffb') + oval(398, 617, 35, 9, '#6b2c1c')
      + box(376, 598, 24, 20, 7, '#fff') + box(400, 602, 22, 18, 7, '#ffe3ea') + path('M398 690l-15-15a9.500 9.500 0 0 1 15-12a9.500 9.500 0 0 1 15 12Z', '#fff') + line('M384 584q-14-16 0-32t0-34M412 584q-14-16 0-32t0-34', '#fff', 7, 'opacity=".7"')
      + dots(12, () => [40 + r() * 400, 130 + r() * 400], 6, '#ffe08a', 'opacity=".9"');
    return `<defs>${fade(id + 'ic', [[0, '#fff'], [1, '#7cc8fb']])}${glow(id + 'chill', '#4a9cf0', 0.24)}${glow(id + 'warm', '#ff9a3d', 0.28)}${fade(id + 'cup', [[0, '#5ff0dc'], [0.5, '#24b8b0'], [1, '#0f7c86']], true)}</defs>`
      + panel(id + 'c', 16, 16, cold) + panel(id + 'c', 508, 16, hot) + rim(16, 16, S, TALL, '#e4f6ff') + rim(508, 16, S, TALL, '#ffcf8a');
  },
  cast: [{ x: 36, y: 360, size: 436, mood: 'sad', who: 1 }, { x: 494, y: 392, size: 392, mood: 'love' }],
  text: [], ideas: [],
};

const doNotTouch: Template = {
  id: 'do-not-touch', name: 'Do not touch', w: 1000, h: 1000,
  back: id => {
    const u = (k: string) => `url(#${id}${k})`;
    const rig = (x: number, y: number, color: string, size = 1) => use(id + 'rig', x, y, `color="${color}"`, size);
    const floor = (color: string) => box(0, 372, S, 104, 0, color) + box(0, 368, S, 8, 0, '#fff', 'opacity=".18"');
    const tidy = 'M300 384C300 430 380 410 380 440S440 470 476 452M350 384C350 414 420 404 476 418';
    const draw = [
      box(0, 0, S, S, 0, u('w0')) + rays(356, 230, 420, 16, 0.5, '#fff', 'opacity=".1"') + oval(357, 236, 230, 250, u('ok')) + floor('#0b6b62') + oval(357, 392, 130, 18, u('sh')) + rig(262, 92, '#5dff9b') + line(tidy, '#063c44', 11) + line(tidy, '#36d6b0', 4)
        + oval(140, 402, 140, 22, u('sh')) + spark(238, 66, 20) + spark(448, 60, 15) + spark(40, 90, 14),
      box(0, 0, S, S, 0, u('w1')) + rays(300, 262, 460, 20, 0.45, '#fff', 'opacity=".13"') + box(0, 418, S, 60, 0, '#157a86') + oval(130, 432, 150, 22, u('sh')) + rig(338, -70, '#5dff9b', 1.75),
      box(0, 0, S, S, 0, u('w2')) + rays(316, 270, 460, 14, 0.4, '#ffd23f', 'opacity=".28"') + oval(316, 270, 270, 250, u('bang')) + floor('#3a1038') + oval(357, 392, 130, 18, u('sh')) + rig(262, 92, '#4c4568') + oval(140, 402, 140, 22, u('sh')),
      box(0, 0, S, S, 0, u('w3')) + floor('#0b0f2a') + rig(262, 92, '#2b2c50') + box(262, 92, 190, 290, 22, '#070a22', 'opacity=".5"') + oval(286, 310, 330, 300, u('lamp')) + oval(286, 418, 260, 46, u('lamp')) + oval(140, 414, 140, 20, u('sh'))
        + line('M340 92q-24-22 0-44t-4-46M396 92q20-20 0-40t6-40', '#7f86b8', 9, 'opacity=".35"'),
    ];
    return `<defs>${cut(id + 'c', S, S)}${fan(id + 'f')}${fade(id + 'bg', [[0, '#083a3c'], [1, '#0a0f2c']])}${fade(id + 'w0', [[0, '#17b89a'], [1, '#0b7f86']])}${fade(id + 'w1', [[0, '#5fdcf0'], [1, '#2296c4']])}${fade(id + 'w2', [[0, '#8a1f5a'], [1, '#3a0f45']])}${fade(id + 'w3', [[0, '#0b0f30'], [1, '#141a44']])}${glow(id + 'ok', '#b6ffcf', 0.7)}${glow(id + 'bang', '#ff9d2e', 0.95)}${glow(id + 'lamp', '#ff9d3a', 0.75)}${glow(id + 'sh', '#040818', 0.85)}${fade(id + 'k', [[0, '#4a5488'], [1, '#1a1d44']])}
<g id="${id}rig">${box(18, 284, 34, 14, 5, '#0b0d28') + box(138, 284, 34, 14, 5, '#0b0d28') + box(0, 0, 190, 288, 22, u('k')) + box(3, 3, 184, 282, 20, 'none', 'stroke="#a8b6ff" stroke-width="3" opacity=".5"') + times(4, i => use(id + 'f', 52 + (i % 2) * 86, 54 + Math.floor(i / 2) * 88, '', 0.98)) + box(14, 194, 162, 30, 15, '#0b0a20') + dots(6, i => [32 + i * 25, 209], 15, 'currentColor') + times(3, i => box(20 + i * 53, 238, 44, 34, 8, '#0b0a20') + box(27 + i * 53, 249, 30, 9, 4, 'currentColor', 'opacity=".75"'))}</g></defs>`
      + box(0, 0, 1000, 1000, 0, u('bg')) + four(id, i => draw[i]!);
  },
  front: id => {
    const u = (k: string) => `url(#${id}${k})`;
    const cable = (d: string) => line(d, '#7a1230', 24) + line(d, '#ff4d6d', 17) + line(d, '#ffb0bd', 4, 'opacity=".8" transform="translate(-2 -4)"');
    const plug = `<g id="${id}pl">${box(26, -13, 26, 7, 3, '#ffe9a8') + box(26, 7, 26, 7, 3, '#ffe9a8') + box(-34, -25, 64, 50, 14, u('p')) + line('M-14-12v24M2-12v24', '#8a1734', 5, 'opacity=".6"')}</g>`;
    const puff = (x: number, y: number, r: number) => `<circle cx="${x}" cy="${y}" r="${r}" fill="${u('s')}"/>`;
    const draw = [
      '',
      // The one cable that was perfectly fine.
      oval(304, 264, 120, 120, u('y')) + box(332, 220, 40, 88, 14, '#141637') + box(340, 236, 12, 14, 4, '#000') + box(340, 278, 12, 14, 4, '#000') + cable('M150 476C200 380 210 460 236 380S216 264 262 264') + use(id + 'pl', 284, 264, '', 1, -5)
        + line('M268 208l-14-24M304 200V172M340 206l12-22M268 320l-12 22M304 330v26', '#fff27a', 9),
      cable('M476 452C400 470 330 460 300 420S262 380 244 408') + use(id + 'pl', 236, 430, '', 0.9, 118)
        + [[356, 84, 50], [306, 66, 40], [410, 58, 46], [360, 34, 44], [440, 100, 32], [268, 96, 28]].map(([x, y, r]) => puff(x!, y!, r!)).join('')
        + path(star(300, 300, 84, 9, 0.5, 0.2), '#ff7a1c') + path(star(300, 300, 62, 9, 0.5, 0.5), '#ffe14d') + path(star(300, 300, 32, 8, 0.6), '#fff')
        + line('M392 250l26-20l-4 24l28-18M372 352l30 4l-10 16l32 6M238 232l-10-28l20 8l-6-30', '#fff27a', 8) + dots(9, i => [300 + 128 * Math.cos(i * .7), 300 + 112 * Math.sin(i * .7)], 11, '#ffd23f'),
      oval(250, 330, 130, 150, u('l')) + cable('M476 424C440 420 440 446 416 444') + use(id + 'pl', 394, 442, '', 0.8, 184)
        // One candle for the whole room.
        + oval(286, 440, 62, 13, '#04061a', 'opacity=".6"') + oval(286, 430, 54, 14, '#c98a3a') + oval(286, 425, 54, 13, '#ffd27a') + box(264, 322, 44, 106, 10, u('w')) + path('M264 336Q264 318 286 318T308 336V362Q302 372 297 360Q291 346 284 356V372Q276 384 272 368Q264 372 264 356Z', '#fffbe6') + line('M286 320v-12', '#5a2a1a', 5)
        + oval(286, 270, 90, 100, u('l')) + path('M286 226C308 258 312 272 308 288Q302 310 286 310T264 288C260 272 276 258 286 226Z', '#ff9d2e') + path('M286 254C298 272 300 280 297 290Q294 304 286 304T275 290C272 280 280 270 286 254Z', '#fff6c0'),
    ];
    return `<defs>${plug}${fade(id + 'p', [[0, '#ff8fa3'], [0.5, '#f23d63'], [1, '#a81a42']])}${glow(id + 'y', '#fff27a', 0.95)}${ball(id + 's', [[0, '#d8cfe6'], [0.6, '#9d8fb8'], [1, '#6d5f90']], 0.4, 0.3, 0.75)}${glow(id + 'l', '#ffb44a', 0.5)}${fade(id + 'w', [[0, '#fff3cf'], [1, '#e8a45c']])}</defs>`
      + four(id, i => draw[i]!) + FOUR.map(([x, y], i) => rim(x, y, S, S, ['#b6ffe0', '#d6fbff', '#ffb27a', '#5a68b8'][i]!)).join('');
  },
  cast: [
    { x: -26, y: 100, size: 356, mood: 'cool' }, { x: 484, y: 144, size: 342, mood: 'happy', turn: 13, flip: true },
    { x: -26, y: 592, size: 356, mood: 'wow' }, { x: 470, y: 604, size: 348, mood: 'sad' },
  ],
  text: [], ideas: [],
};

const HALF = 376;
const snackTime: Template = {
  id: 'snack-time', name: 'Snack time', w: 1000, h: 800,
  back: id => {
    const r = dice(33), u = (k: string) => `url(#${id}${k})`;
    const web = (x: number, y: number, s: number) => `<g transform="translate(${x} ${y}) scale(${s})">${line('M0 0L60 8M0 0L46 42M0 0L8 60M36 5Q32 18 28 26T5 36M54 7Q48 28 42 38T7 54', '#e9d6f5', 3, 'opacity=".7"')}</g>`;
    const left = box(0, 0, S, TALL, 0, u('w0')) + line(times(6, k => `M0 ${60 + k * 100}H476M${40 + k * 80} 0V600`), '#fff', 4, 'opacity=".07"')
      // The cupboard has been checked. Twice.
      + box(300, 96, 156, 196, 16, '#2c1440', 'opacity=".35"') + box(300, 84, 156, 196, 16, '#c77fa6') + box(314, 98, 128, 168, 8, '#3a1a4e') + box(314, 178, 128, 10, 0, '#c77fa6') + web(314, 98, 1) + web(314, 188, .8) + path('M300 84L236 104V296L300 280Z', '#e6a3c0') + path('M288 106L250 118V274L288 262Z', '#d08bb0') + `<circle cx="250" cy="204" r="7" fill="#ffe0a0"/>`
      + box(24, 252, 170, 16, 8, '#c77fa6') + box(24, 264, 170, 8, 4, '#2c1440', 'opacity=".25"') + `<g transform="translate(66 228) rotate(-90)">${box(-22, -26, 44, 86, 14, '#d9f3ff', 'opacity=".45"') + box(-18, -34, 36, 14, 5, '#ffcf6a') + line('M-12-10V40', '#fff', 6, 'opacity=".7"')}</g>`
      + path('M190 128L20 620H456L286 128Z', u('beam')) + line('M238 0V70', '#3a1a4e', 7) + path('M176 128Q180 66 238 66T300 128Z', u('lampshade')) + oval(238, 128, 62, 13, '#fff6c8') + box(0, 560, S, 210, 0, '#5a2c62');
    const top = box(0, 0, S, HALF, 0, u('w1')) + rays(342, 176, 420, 18, 0.45, '#ffd23f', 'opacity=".34"') + oval(342, 176, 250, 220, u('gold')) + dots(16, () => [r() * 476, r() * 270], 6, '#fff', 'opacity=".8"')
      + path('M0 318Q238 296 476 318V376H0Z', '#5b1a8c') + oval(342, 344, 110, 18, u('gold')) + oval(134, 340, 116, 17, u('sh'));
    const low = box(0, 0, S, HALF, 0, u('w2')) + rays(200, 200, 420, 16, 0.5, '#fff', 'opacity=".22"') + oval(200, 200, 230, 210, u('white')) + path('M0 306Q238 288 476 306V376H0Z', '#ef6c2f') + path('M0 306Q238 288 476 306', 'none', 'stroke="#ffd08a" stroke-width="5"') + oval(200, 340, 140, 18, u('sh'));
    return `<defs>${cut(id + 'c', S, TALL)}${cut(id + 'h', S, HALF)}${fade(id + 'bg', [[0, '#4a1258'], [1, '#2a0a3e']])}${fade(id + 'w0', [[0, '#7d4a86'], [1, '#b56a94']])}${fade(id + 'w1', [[0, '#7a22d8'], [1, '#d836b8']])}${fade(id + 'w2', [[0, '#ffd84a'], [1, '#ffa02e']])}${fade(id + 'beam', [[0, '#fff3b8', 0.75], [1, '#fff3b8', 0.05]])}${fade(id + 'lampshade', [[0, '#ff9a6a'], [1, '#e84a72']])}${glow(id + 'gold', '#fff08a', 0.95)}${glow(id + 'white', '#fffbe0', 0.9)}${glow(id + 'sh', '#3a0a3c', 0.8)}</defs>`
      + box(0, 0, 1000, 800, 0, u('bg')) + panel(id + 'c', 16, 16, left) + panel(id + 'h', 508, 16, top) + panel(id + 'h', 508, 408, low);
  },
  front: id => {
    const r = dice(808), u = (k: string) => `url(#${id}${k})`;
    const snack = (x: number, y: number, size = 1, turn = 0) => use(id + 'st', x, y, '', size, turn);
    const bowl = (x: number, y: number, size: number, turn = 0, full = '') => `<g transform="translate(${x} ${y}) rotate(${turn}) scale(${size})">${oval(0, 0, 100, 25, '#d6fff6') + oval(0, 2, 88, 19, u('in')) + full + path('M-100 0A100 25 0 0 0 100 0C98 58 64 86 44 88H-44C-64 86-98 58-100 0Z', u('bo')) + path('M-100 0A100 25 0 0 0 100 0', 'none', 'stroke="#d6fff6" stroke-width="7"') + path(star(0, 56, 19), '#fff3b0', 'stroke="#fff3b0" stroke-width="6" stroke-linejoin="round"') + line('M-80 34Q-72 58-56 70', '#fff', 7, 'opacity=".55"')}</g>`;
    const crumbs = (count: number, at: () => [number, number]) => dots(count, at, 9, '#c9681a') + dots(count, at, 7, '#ffe27a') + dots(count >> 1, at, 13, '#ffb52e');
    const heap = [[-58, -6], [58, -6], [-20, -8], [22, -8], [-40, -32], [40, -32], [0, -36], [-18, -60], [22, -60]].map(([x, y], k) => snack(x!, y!, 1, k * 37)).join('');
    const left = path('M0 592H476V768H0Z', u('ta')) + box(0, 590, S, 8, 0, '#ffd0c0', 'opacity=".8"') + oval(238, 742, 140, 16, '#3a0a3c', 'opacity=".45"') + oval(238, 684, 210, 70, u('g')) + bowl(238, 646, 1.12) + dots(1, () => [258, 652], 9, '#ffb52e');
    const top = oval(342, 170, 180, 150, u('g')) + bowl(342, 176, 0.98, -7, heap) + [[256, 74, 16], [446, 88, 20], [440, 270, 14], [264, 286, 12]].map(([x, y, q]) => spark(x!, y!, q!)).join('') + line('M290 296q52 18 104 0M312 318q30 10 60 0', '#fff6b0', 7, 'opacity=".85"') + snack(262, 128, .7, 20) + snack(430, 186 - 50, .7, -30);
    const low = oval(402, 338, 74, 12, '#7a1f10', 'opacity=".45"') + bowl(382, 280, 0.72, -62) + crumbs(16, () => [16 + r() * 444, 322 + r() * 44]) + dots(3, k => [[174, 292], [222, 296], [212, 284]][k] as [number, number], 9, '#ffb52e') + snack(60, 334, .62, 40) + path(star(286, 352, 17), '#ffd23f', 'stroke="#ffd23f" stroke-width="6" stroke-linejoin="round"') + `<circle cx="298" cy="342" r="13" fill="#ef6c2f"/>`;
    return `<defs>${fade(id + 'bo', [[0, '#4ff0d6'], [1, '#0c8f9c']])}${fade(id + 'in', [[0, '#075a6c'], [1, '#1fb0ae']])}${fade(id + 'ta', [[0, '#e88a86'], [1, '#a84a72']])}${glow(id + 'g', '#fff3b0', 0.5)}${ball(id + 'y', [[0, '#fff6b8'], [0.5, '#ffd23f'], [1, '#ff9a1c']], 0.4, 0.3, 0.8)}<g id="${id}st">${path(star(0, 0, 25), '#e87a12', 'stroke="#e87a12" stroke-width="13" stroke-linejoin="round"') + path(star(0, -2, 24), u('y'), 'stroke="#ffd23f" stroke-width="8" stroke-linejoin="round"')}</g></defs>`
      + panel(id + 'c', 16, 16, left) + panel(id + 'h', 508, 16, top) + panel(id + 'h', 508, 408, low) + rim(16, 16, S, TALL, '#f0b0d8') + rim(508, 16, S, HALF, '#ffe08a') + rim(508, 408, S, HALF, '#fff');
  },
  cast: [{ x: 36, y: 256, size: 436, mood: 'sad' }, { x: 490, y: 94, size: 306, mood: 'wow' }, { x: 544, y: 470, size: 326, mood: 'love' }],
  text: [], ideas: [],
};

export const scenes: Template[] = [oneMoreBlock, freeHeating, doNotTouch, snackTime];
