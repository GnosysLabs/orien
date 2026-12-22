import type { Template } from './meme.ts';

// Free heating: a freezing room beside one with a rig in the fireplace, with a
// label under each.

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
const use = (id: string, x: number, y: number, more = '', size = 1, turn = 0) => `<use href="#${id}" transform="translate(${n(x)} ${n(y)})${turn ? ` rotate(${turn})` : ''}${size === 1 ? '' : ` scale(${size})`}"${more && ' ' + more}/>`;
/** A strip panel: everything inside is drawn from its own 0 0 and cut to its round corners. */
const panel = (clip: string, x: number, y: number, inside: string) => `<g transform="translate(${x} ${y})"><g clip-path="url(#${clip})">${inside}</g></g>`;
const cut = (id: string, w: number, h: number) => `<clipPath id="${id}"><rect width="${w}" height="${h}" rx="34"/></clipPath>`;
const rim = (x: number, y: number, w: number, h: number, color: string) => box(x + 2, y + 2, w - 4, h - 4, 32, 'none', `stroke="${color}" stroke-width="4" opacity=".55"`);
/** A cooling fan, about 40 round. Its blades take the `color` it is used with. */
const fan = (id: string) => `<g id="${id}"><circle r="40" fill="#0b0a20"/><circle r="36" fill="currentColor" opacity=".28"/><path id="${id}b" d="M0 0C-4-14 2-30 16-32C26-22 18-6 0 0Z" fill="currentColor"/>${times(4, i => `<use href="#${id}b" transform="rotate(${i * 72 + 72})"/>`)}<circle r="37" fill="none" stroke="currentColor" stroke-width="4" opacity=".8"/><circle r="9" fill="#17153a"/><circle cx="-3" cy="-3" r="3" fill="#fff" opacity=".6"/></g>`;
const S = 476;

const TALL = 768;
const freeHeating: Template = {
  id: 'free-heating', name: 'Free heating', w: 1000, h: 976,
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
    return `<defs>${fade(id + 'la', [[0, '#ffffff'], [1, '#cfeaff']])}${fade(id + 'lb', [[0, '#fff9ec'], [1, '#ffdca3']])}${cut(id + 'c', S, TALL)}${fan(id + 'f')}${fade(id + 'bg', [[0, '#1d3f8f'], [0.45, '#241a4e'], [0.55, '#4a1030'], [1, '#7a1c2a']], true)}${fade(id + 'ice', [[0, '#2f6fc4'], [0.6, '#74b8ec'], [1, '#bfe6fb']])}${fade(id + 'storm', [[0, '#153c80'], [1, '#6fb0e6']])}${fade(id + 'icicle', [[0, '#fff'], [1, '#8fd4ff']])}${glow(id + 'blue', '#1c5296', 0.85)}${fade(id + 'wall', [[0, '#8f2436'], [1, '#c5452f']])}${glow(id + 'fire', '#ffab3d', 0.75)}${fade(id + 'wood', [[0, '#d98238'], [1, '#8a3f1e']])}${glow(id + 'hearth', '#ff7a1c', 0.95)}${fade(id + 'flame', [[0, '#ff4a1c'], [1, '#ffb52e']])}${fade(id + 'case', [[0, '#6b1a24'], [1, '#2c0818']])}${fade(id + 'floor', [[0, '#b04a26'], [1, '#6a1f1f']])}</defs>`
      + box(0, 0, 1000, 976, 0, u('bg')) + panel(id + 'c', 16, 16, cold) + panel(id + 'c', 508, 16, hot)
      // A label under each room, for the words.
      + box(16, 800, S, 160, 34, u('la')) + box(508, 800, S, 160, 34, u('lb')) + box(18, 802, S - 4, 156, 32, 'none', 'stroke="#fff" stroke-width="4" opacity=".8"') + box(510, 802, S - 4, 156, 32, 'none', 'stroke="#fff" stroke-width="4" opacity=".8"');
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
  text: [
    { x: 40, y: 812, w: 428, h: 136, look: 'sign', color: '#123a75', hint: 'Them', max: 76 },
    { x: 532, y: 812, w: 428, h: 136, look: 'sign', color: '#6b1a1f', hint: 'Me', max: 76 },
  ],
  ideas: [
    ['Paying for heating', 'Paying for mining'],
    ['Normal people in winter', 'Me and six rigs'],
    ['Before my first rig', 'After my first rig'],
    ['The living room', 'The room with the rig'],
    ['Rig off for cleaning', 'Rig back on'],
    ['Everyone: two jumpers on', 'Me: window open'],
  ],
};

export const scenes: Template[] = [freeHeating];
