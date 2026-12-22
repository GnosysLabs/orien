import type { Template } from './meme.ts';

// Two scenes for the meme maker where the words are the joke: breaking news, the trap.

/** Steady "random" numbers, so a scene looks the same every time it is drawn. */
const dice = (seed: number) => () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const n = Math.round;
type Stop = [at: number, color: string, opacity?: number];
const stops = (list: Stop[]) => list.map(([at, color, o]) => `<stop offset="${at}" stop-color="${color}"${o === undefined ? '' : ` stop-opacity="${o}"`}/>`).join('');
/** A gradient from top to bottom (or left to right). */
const fade = (id: string, list: Stop[], across = false) => `<linearGradient id="${id}"${across ? '' : ' x2="0" y2="1"'}>${stops(list)}</linearGradient>`;
/** A round gradient, lit from cx cy. */
const ball = (id: string, list: Stop[], cx = 0.5, cy = 0.5, r = 0.5) => `<radialGradient id="${id}"${cx === 0.5 ? '' : ` cx="${cx}"`}${cy === 0.5 ? '' : ` cy="${cy}"`}${r === 0.5 ? '' : ` r="${r}"`}>${stops(list)}</radialGradient>`;
const oval = (x: number, y: number, rx: number, ry: number, fill: string, more = '') => `<ellipse cx="${n(x)}" cy="${n(y)}" rx="${rx}" ry="${ry}" fill="${fill}" ${more}/>`;
const box = (x: number, y: number, w: number, h: number, r: number, fill: string, more = '') => `<rect${x ? ` x="${n(x)}"` : ''}${y ? ` y="${n(y)}"` : ''} width="${w}" height="${h}"${r ? ` rx="${r}"` : ''} fill="${fill}" ${more}/>`;
const path = (d: string, fill: string, more = '') => `<path d="${d}" fill="${fill}" ${more}/>`;
const line = (d: string, color: string, width: number, more = '') => `<path d="${d}" fill="none" stroke="${color}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" ${more}/>`;
const times = (count: number, draw: (i: number) => string) => Array.from({ length: count }, (_, i) => draw(i)).join('');
/** Rays from a point: one fat circle with gaps in it. `wide` is the lit part. */
const rays = (x: number, y: number, r: number, count: number, wide: number, color: string, more = '') => `<circle cx="${n(x)}" cy="${n(y)}" r="${r / 2}" fill="none" stroke="${color}" stroke-width="${r}" pathLength="${count}" stroke-dasharray="${wide} ${(1 - wide).toFixed(2)}" ${more}/>`;
/** Many round dots of one size and colour, as a single path. */
const dots = (count: number, at: (i: number) => [number, number], size: number, color: string, more = '') => line(times(count, i => { const [x, y] = at(i); return `M${n(x)} ${n(y)}h0`; }), color, size, more);
/** A four-pointed sparkle. */
const spark = (x: number, y: number, r: number, fill = '#fff', o = 1) => path(`M${n(x)} ${n(y - r)}q${n(r * 0.14)} ${n(r * 0.86)} ${n(r)} ${n(r)}q${n(-r * 0.86)} ${n(r * 0.14)} ${n(-r)} ${n(r)}q${n(-r * 0.14)} ${n(-r * 0.86)} ${n(-r)} ${n(-r)}q${n(r * 0.86)} ${n(-r * 0.14)} ${n(r)} ${n(-r)}Z`, fill, `opacity="${o}"`);

/** Land on the studio's map wall, as ovals: x, y, rx, ry. */
const LAND = [[150, 150, 120, 62], [215, 262, 52, 34], [262, 372, 58, 84], [492, 132, 74, 48], [520, 290, 78, 104], [740, 140, 190, 74], [800, 262, 86, 50], [880, 392, 66, 42]];

const news: Template = {
  id: 'breaking-news', name: 'Breaking news', w: 1000, h: 900,
  back: id => {
    // Each row of the map is one dashed line, so hundreds of dots stay small.
    const rows = times(18, j => { const y = 60 + j * 23; return LAND.map(([a, b, c, d]) => { const t = 1 - ((y - b!) / d!) ** 2; if (t <= 0) return ''; const w = c! * Math.sqrt(t), from = Math.ceil((a! - w) / 23), to = Math.floor((a! + w) / 23); return to < from ? '' : `M${from * 23} ${y}h${(to - from) * 23 + 1}`; }).join(''); });
    const fan = (x: number, y: number) => `<circle cx="${x}" cy="${y}" r="27" fill="#0b1030"/><circle cx="${x}" cy="${y}" r="24" fill="none" stroke="#ff8a4c" stroke-width="4"/>`
      + times(5, i => `<ellipse cx="${x}" cy="${y - 12}" rx="6" ry="11" fill="#ffb066" transform="rotate(${i * 72 + 20} ${x} ${y})"/>`) + `<circle cx="${x}" cy="${y}" r="5" fill="#fff0cf"/>`;
    const puff = (x: number, y: number, r: number) => `<circle cx="${x}" cy="${y}" r="${r}" fill="url(#${id}puff)"/>`;
    return `<defs>${fade(id + 'wall', [[0, '#0a1a5e'], [0.5, '#1c4fc4'], [1, '#0c1f6b']])}${ball(id + 'glow', [[0, '#6fd6ff', 0.85], [0.5, '#3a8bff', 0.35], [1, '#3a8bff', 0]])}`
      + fade(id + 'red', [[0, '#ff6a6a'], [0.45, '#e3203f'], [1, '#7c0a35']]) + fade(id + 'cool', [[0, '#c9f6ff'], [0.5, '#4fb4ff'], [1, '#2450d8']])
      + ball(id + 'rglow', [[0, '#ff3b55', 0.75], [1, '#ff3b55', 0]]) + fade(id + 'frame', [[0, '#ffffff'], [0.5, '#a9c6f5'], [1, '#5873c9']])
      + ball(id + 'scr', [[0, '#ff9a4d'], [0.5, '#c8353f'], [1, '#4a1150']], 0.5, 0.85, 0.95) + fade(id + 'rig', [[0, '#5b68b8'], [1, '#1c2258']])
      + ball(id + 'puff', [[0, '#f3efff'], [0.6, '#b9b2d8'], [1, '#7a719f']], 0.35, 0.28, 0.8)
      + `<clipPath id="${id}c"><rect x="622" y="112" width="312" height="262" rx="20"/></clipPath></defs>`
      + box(0, 0, 1000, 900, 0, `url(#${id}wall)`) + oval(350, 330, 430, 370, `url(#${id}glow)`)
      // The map wall: a faint grid of curves and lit dots.
      + line('M0 120Q500 70 1000 120M0 240Q500 205 1000 240M0 360Q500 345 1000 360M170 0Q120 250 170 520M390 0Q370 250 390 520M610 0Q630 250 610 520M830 0Q880 250 830 520', '#8fd0ff', 2, 'opacity=".28"')
      + line(rows, '#8fe6ff', 13, 'stroke-dasharray="0 23" opacity=".62"') + dots(6, i => [[138, 198], [506, 129], [575, 336], [598, 152], [230, 382], [529, 267]][i] as [number, number], 15, '#fff')
      // Light panels at the sides and along the ceiling.
      + oval(0, 300, 230, 380, `url(#${id}rglow)`) + oval(1000, 300, 230, 380, `url(#${id}rglow)`)
      + [[0, 1], [1000, -1]].map(([x, s]) => path(`M${x} 0h${s! * 74}l${s! * -22} 560h${s! * -52}Z`, `url(#${id}red)`) + path(`M${x! + s! * 82} 0h${s! * 13}l${s! * -22} 560h${s! * -13}Z`, `url(#${id}cool)`)).join('')
      + path('M0 0H1000L930 30Q500 62 70 30Z', '#071245') + line('M96 34Q500 66 904 34', '#bff1ff', 7)
      + path('M470 44l-90 430h180Z', '#bfeaff', 'opacity=".07"')
      // The picture beside the anchor: a rig having a bad day.
      + line('M690 60V110M866 60V110', '#0a1548', 12) + box(604, 104, 352, 302, 34, '#050c35', 'opacity=".45"') + box(604, 94, 352, 298, 34, `url(#${id}frame)`) + box(614, 104, 332, 278, 27, '#0a1244')
      + `<g clip-path="url(#${id}c)">${box(622, 112, 312, 262, 0, `url(#${id}scr)`)}${rays(778, 300, 330, 14, 0.5, '#ffd08a', 'opacity=".16"')}${box(622, 340, 312, 40, 0, '#350c3f')}`
      + oval(778, 344, 118, 12, '#12041f', 'opacity=".6"') + box(698, 214, 160, 130, 16, `url(#${id}rig)`) + box(698, 214, 160, 130, 16, 'none', 'stroke="#ffb27a" stroke-width="4" opacity=".8"') + fan(740, 262) + fan(816, 262)
      + dots(6, i => [730 + i * 19, 318], 10, '#ffd34d') + puff(820, 142, 34) + puff(728, 150, 32) + puff(774, 134, 42) + puff(746, 194, 27) + puff(806, 192, 30) + puff(777, 202, 24)
      + path('M872 176l-22 34h15l-9 28 28-38h-16l11-24Z', '#ffe45c') + path('M684 178l18 30h-14l6 26-24-34h15l-8-22Z', '#ffe45c') + `</g>` + path('M640 112h120l-90 262h-48V130q0-18 18-18Z', '#fff', 'opacity=".09"');
  },
  front: id => {
    const sheet = (x: number, y: number, a: number) => `<g transform="translate(${x} ${y}) rotate(${a})">${path('M-66 0L-44-24H66L52 0Z', '#0a0f3d', 'opacity=".4" transform="translate(5 7)"')}${path('M-66 0L-44-24H66L52 0Z', '#fdfdff')}${line('M-34-16H48M-42-8H30', '#a9b8e6', 3)}</g>`;
    return `<defs>${fade(id + 'top', [[0, '#8fd9ff'], [0.5, '#3a78ea'], [1, '#1c3fae']])}${fade(id + 'desk', [[0, '#2d5be0'], [0.35, '#152c8f'], [1, '#080f45']])}${fade(id + 'sheen', [[0, '#fff', 0], [0.3, '#fff', 0.5], [0.5, '#fff', 0.1], [0.72, '#fff', 0.35], [1, '#fff', 0]], true)}`
      + fade(id + 'white', [[0, '#ffffff'], [0.75, '#f3f6ff'], [1, '#cfd9f3']]) + fade(id + 'bar', [[0, '#e0213f'], [0.5, '#b30f35'], [1, '#7d0730']]) + ball(id + 'bulb', [[0, '#ffe3dc'], [0.35, '#ff4d55'], [1, '#b8002e']], 0.36, 0.3, 0.75) + ball(id + 'bg', [[0, '#ff2f48', 0.8], [1, '#ff2f48', 0]])
      + ball(id + 'mic', [[0, '#9fb0e8'], [0.6, '#38437f'], [1, '#141a42']], 0.35, 0.3, 0.75) + '</defs>'
      // The desk, bulging towards us, with the Orien sat behind it.
      + path('M-10 462Q500 498 1010 462V516Q500 570-10 516Z', `url(#${id}top)`) + path('M-10 462Q500 498 1010 462V474Q500 510-10 474Z', '#fff', 'opacity=".35"')
      + oval(346, 500, 210, 15, '#7b5cf0', 'opacity=".45"')
      + path('M-10 514Q500 568 1010 514V900H-10Z', `url(#${id}desk)`) + line('M-10 516Q500 570 1010 516', '#d8f7ff', 7) + line('M-10 548Q500 602 1010 548', '#ff3d58', 9) + path('M-10 520Q500 574 1010 520V620H-10Z', `url(#${id}sheen)`, 'opacity=".5"')
      + sheet(640, 520, -2) + sheet(662, 512, 3)
      // A mug and a microphone.
      + oval(832, 512, 58, 9, '#0a1a66', 'opacity=".5"') + line('M862 462q34-4 30 20t-34 18', '#ff5a6c', 12) + path('M792 440h74v52q0 20-20 20h-34q-20 0-20-20Z', `url(#${id}bar)`) + oval(829, 440, 37, 9, '#ff9aa0') + oval(829, 441, 29, 6, '#4a1020') + line('M804 458v34', '#fff', 7, 'opacity=".45"')
      + oval(132, 514, 50, 10, '#101a56') + line('M132 510Q120 452 168 420', '#1a2258', 11) + line('M129 506Q118 454 164 420', '#7f93e0', 3) + `<g transform="rotate(48 180 408)">${box(156, 372, 48, 72, 24, `url(#${id}mic)`)}${line('M158 414h44', '#ff5a6c', 7)}${line('M166 390h28M164 402h32', '#c7d3ff', 3, 'opacity=".55"')}</g>`
      // The live light.
      + `<circle cx="150" cy="122" r="92" fill="url(#${id}bg)"/><circle cx="150" cy="122" r="46" fill="#071245"/><circle cx="150" cy="122" r="46" fill="none" stroke="#fff" stroke-width="6"/><circle cx="150" cy="122" r="33" fill="url(#${id}bulb)"/>` + oval(139, 108, 11, 7, '#fff', 'opacity=".85" transform="rotate(-30 139 108)"')
      // The words: a white bar over a red one.
      + path('M24 606H984V886H24Z', '#040a30', 'opacity=".5"') + path('M44 768H976L960 876H44Z', `url(#${id}bar)`) + path('M44 768H976L975 776H44Z', '#ff8c93', 'opacity=".7"')
      + path('M16 590H988L972 764H16Z', `url(#${id}white)`) + box(16, 590, 28, 286, 0, `url(#${id}bar)`) + box(16, 590, 28, 286, 0, '#ff5a6c', 'opacity=".55"') + path('M0 890H1000V900H0Z', '#59c6ff');
  },
  cast: [{ x: 72, y: 60, size: 540, mood: 'wow' }],
  text: [
    { x: 64, y: 600, w: 892, h: 154, hint: 'The big news', look: 'sign', color: '#101a4d', max: 92 },
    { x: 64, y: 780, w: 884, h: 88, hint: 'The small print', look: 'sign', color: '#fff4e6', max: 58 },
  ],
  ideas: [
    ['Local rig makes strange noise', 'Owner turns the music up'],
    ['Miner goes to bed on time', 'Neighbours are worried'],
    ['Fan stops for four seconds', 'Entire group chat awake'],
    ['Orien demands a second dinner', 'Denies everything'],
    ['Streak saved with a minute left', 'Witnesses heard screaming'],
    ['Miner explains checkpoints at dinner', 'Guests leave early'],
  ],
};

const trap: Template = {
  id: 'the-trap', name: 'The trap', w: 1000, h: 900,
  back: id => {
    const r = dice(912);
    const tree = (x: number, y: number, s: number, k: string) => `<g transform="translate(${x} ${y}) scale(${s})">${path('M-24 0Q-12-90-20-190H20Q12-90 26 0Z', `url(#${id}bark)`)}${[[-78, -210, 84], [76, -216, 88], [0, -300, 104], [-6, -196, 78]].map(([a, b, c]) => `<circle cx="${a}" cy="${b}" r="${c}" fill="url(#${id}${k})"/>`).join('')}</g>`;
    const bush = (x: number, y: number, s: number) => [[-70, 0, 52], [70, 4, 50], [0, -24, 70]].map(([a, b, c]) => `<circle cx="${n(x + a! * s)}" cy="${n(y + b! * s)}" r="${n(c! * s)}" fill="url(#${id}leaf)"/>`).join('');
    // The crate is drawn flat, its lower right corner at 0 0, then tipped up.
    const crate = path('M-430 0V-206H0V0Z', `url(#${id}wood)`) + times(3, i => box(-430, -156 + i * 52, 430, 6, 0, '#7a3a14', 'opacity=".55"') + box(-430, -150 + i * 52, 430, 4, 0, '#ffdf9c', 'opacity=".5"'))
      + path('M-394-20L-62-186H-20V-168L-352 0H-394Z', '#6b2f10', 'opacity=".35" transform="translate(4 8)"') + path('M-394-20L-62-186H-20V-168L-352 0H-394Z', `url(#${id}plank)`)
      + [-436, -40].map(x => box(x, -212, 46, 216, 8, `url(#${id}plank)`) + dots(4, i => [x + 23, -194 + i * 60], 11, '#7a3a14')).join('')
      + box(-442, -218, 450, 26, 9, `url(#${id}plank)`) + box(-438, -217, 440, 7, 4, '#fff2c4', 'opacity=".8"') + box(-442, -14, 450, 22, 9, `url(#${id}plank)`);
    return `<defs>${fade(id + 'sky', [[0, '#7fdcf5'], [0.55, '#e9fbc9'], [1, '#fff3b0']])}${ball(id + 'sun', [[0, '#fffbe0', 0.95], [0.4, '#fff3a6', 0.5], [1, '#fff3a6', 0]])}${fade(id + 'grass', [[0, '#b9ea5a'], [0.4, '#5fbf46'], [1, '#14663e']])}`
      + ball(id + 'far', [[0, '#d8f59a'], [1, '#7fcf80']], 0.35, 0.25, 0.8) + ball(id + 'leaf', [[0, '#b6ee5e'], [0.55, '#3fae4c'], [1, '#15784a']], 0.35, 0.22, 0.85) + fade(id + 'bark', [[0, '#7b4a2c'], [0.4, '#b97842'], [1, '#5e3524']], true)
      + fade(id + 'wood', [[0, '#eba650'], [1, '#b3652a']]) + fade(id + 'plank', [[0, '#ffcf7d'], [0.6, '#e2984a'], [1, '#b8692c']]) + fade(id + 'board', [[0, '#fff6d8'], [1, '#f6d89a']])
      + ball(id + 'gold', [[0, '#fffbd0'], [0.3, '#ffe562', 0.85], [1, '#ffe562', 0]]) + fade(id + 'gift', [[0, '#ff86b8'], [1, '#d81e74']]) + fade(id + 'bow', [[0, '#fff6b0'], [1, '#ffb521']]) + ball(id + 'sh', [[0, '#0b3b2c', 0.75], [0.6, '#0b3b2c', 0.4], [1, '#0b3b2c', 0]]) + fade(id + 'path', [[0, '#fff0b4'], [1, '#e3c468']]) + '</defs>'
      + box(0, 0, 1000, 900, 0, `url(#${id}sky)`) + times(9, i => `<circle cx="${i * 126}" cy="${330 + (i * 53) % 60}" r="${100 + (i * 31) % 40}" fill="url(#${id}far)" opacity=".85"/>`)
      + oval(300, 120, 420, 380, `url(#${id}sun)`) + tree(20, 540, 1.25, 'leaf') + tree(985, 520, 1.1, 'leaf') + tree(470, 500, 0.62, 'far')
      + bush(230, 510, 0.8) + bush(560, 500, 0.75) + bush(960, 520, 1)
      + times(4, i => path(`M${230 + i * 60} -20l${-190 + i * 150} 640h120l${80 - i * 160}-640Z`, '#fffbd6', 'opacity=".16"'))
      + path('M0 520Q260 470 520 500T1000 505V900H0Z', `url(#${id}grass)`)
      // A worn path, straight into it.
      + path('M-10 640Q340 590 640 640Q860 660 900 700Q700 740 460 728Q200 716-10 760Z', `url(#${id}path)`, 'opacity=".9"')
      + [['#fff', 9], ['#ffd6ec', 10], ['#ffe45c', 8]].map(([c, q]) => dots(9, () => [r() * 1000, 535 + r() * 80], q as number, c as string)).join('')
      + line(times(9, () => { const x = r() * 980, y = 545 + r() * 90; return `M${n(x)} ${n(y)}l-6-16m6 16l1-20m-1 20l8-14`; }), '#2f9145', 4, 'opacity=".7"')
      // The sign, its posts going down behind the crate.
      + [590, 860].map(x => box(x, 240, 34, 330, 8, `url(#${id}bark)`)).join('')
      + box(510, 38, 466, 246, 30, '#0b3b2c', 'opacity=".3"') + box(506, 24, 466, 246, 30, `url(#${id}plank)`) + box(506, 24, 466, 246, 30, 'none', 'stroke="#ffe7ad" stroke-width="4" opacity=".8"') + box(522, 40, 434, 214, 20, `url(#${id}board)`) + line('M540 108q120 8 400 0M540 184q220-8 400 2', '#e0b66c', 3, 'opacity=".4"')
      + dots(4, i => [i % 2 ? 958 : 520, i < 2 ? 38 : 256], 13, '#8a4a1e')
      // Under the crate: shade, then the glow of the prize.
      + oval(730, 700, 260, 34, `url(#${id}sh)`) + path('M528 478L900 692H620Z', '#3a1b12', 'opacity=".55"') + oval(640, 630, 190, 170, `url(#${id}gold)`)
      + `<g transform="translate(900 692) rotate(30)">${crate}</g>`
      + oval(645, 625, 170, 150, `url(#${id}gold)`, 'opacity=".8"') + oval(645, 698, 100, 13, '#5a3310', 'opacity=".5"')
      + `<g transform="translate(645 698) scale(1.18) translate(-645 -698)">` + box(588, 612, 114, 86, 12, `url(#${id}gift)`) + box(580, 594, 130, 32, 10, '#ff9cc8') + box(632, 594, 26, 104, 0, `url(#${id}bow)`) + path('M645 594q-62-2-54-34t54 34q62-2 54-34t-54 34Z', `url(#${id}bow)`) + `<circle cx="645" cy="592" r="11" fill="#fff3a0"/>` + line('M602 640v40', '#fff', 7, 'opacity=".5"') + '</g>'
      + spark(738, 660, 22) + spark(590, 540, 18)
      // The stick and its string.
      + line('M551 700L536 492', '#5e3018', 20) + line('M548 698L533 492', '#d99450', 11) + line('M550 676Q640 756 780 728T1010 742', '#7a4a20', 9, 'opacity=".35"') + line('M548 672Q640 748 780 720T1010 734', '#fff1cf', 6) + line('M538 668l20 10M538 678l20-10', '#fff1cf', 6)
      + oval(268, 678, 180, 24, `url(#${id}sh)`);
  },
  front: id => `<defs>${ball(id + 'lit', [[0, '#ffe562', 0.5], [1, '#ffe562', 0]])}${fade(id + 'dark', [[0, '#0f5a3a', 0], [0.4, '#0f5a3a', 0.75], [1, '#07392c']])}</defs>` + oval(432, 590, 80, 140, `url(#${id}lit)`)
    // Its sparkle drifts over to the Orien.
    + spark(508, 610, 20, '#fff8c0') + spark(478, 548, 15, '#fff8c0') + spark(520, 676, 12, '#fff8c0')
    + box(0, 716, 1000, 184, 0, `url(#${id}dark)`),
  cast: [{ x: -4, y: 196, size: 544, mood: 'love', flip: true, turn: 5 }],
  text: [
    { x: 538, y: 48, w: 402, h: 198, hint: 'The bait', look: 'sign', color: '#5a2412', max: 88 },
    { x: 40, y: 748, w: 920, h: 138, hint: 'Me, every time', align: 'bottom', max: 92 },
  ],
  ideas: [
    ['One more rig', 'Me, who said never again'],
    ['A better fan curve', 'Me, with a working rig'],
    ['One look at the group chat', 'Me, going to bed early'],
    ['New hat in the Rays shop', 'Me, saving my Rays'],
    ['Cheap used power supply', 'Me, learning nothing'],
    ['Untested settings', 'Me, on every rig at once'],
  ],
};

export const scenes: Template[] = [news, trap];
