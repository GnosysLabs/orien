import type { Template } from './meme.ts';

// Four scenes for the meme maker: two doors, levelling up, rainy window, evil plan.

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

const twoDoors: Template = {
  id: 'two-doors', name: 'Two doors', w: 1000, h: 1000,
  back: id => {
    const door = (cx: number, k: string, light: string, rim: string) => {
      const arch = (w: number, top: number) => `M${cx - w} 762V${top + w}a${w} ${w} 0 0 1 ${2 * w} 0V762Z`;
      const inner = cx < 500 ? 1 : -1;
      return oval(cx, 520, 330, 400, `url(#${id}h${k})`)
        + path(arch(172, 252), `url(#${id}brass)`) + path(arch(158, 266), '#0a2a2c') + path(arch(151, 273), light)
        + path(arch(137, 290), `url(#${id}d${k})`)
        + line(`M${cx - 131} 752V427a131 131 0 0 1 262 0`, rim, 5, 'opacity=".75"')
        + times(2, i => box(cx - 104 + i * 110, 574, 98, 150, 20, '#000', 'opacity=".2"') + box(cx - 104 + i * 110, 579, 98, 150, 20, rim, 'opacity=".26"'))
        + `<circle cx="${cx}" cy="446" r="86" fill="#000" opacity=".22"/><circle cx="${cx}" cy="442" r="82" fill="url(#${id}brass)"/><circle cx="${cx}" cy="442" r="66" fill="url(#${id}w${k})"/>`
        + path(`M${cx - 46} 424q14-32 46-36`, 'none', 'stroke="#fff" stroke-width="10" stroke-linecap="round" opacity=".8"')
        + oval(cx + inner * 112, 566, 17, 17, '#000', 'opacity=".25"') + `<circle cx="${cx + inner * 112}" cy="560" r="17" fill="url(#${id}knob)"/>`
        // The plate over the door, on two chains.
        + line(`M${cx - 130} 30V80M${cx + 130} 30V80`, '#e9b65c', 7) + box(cx - 186, 78, 372, 166, 30, '#031a1c', 'opacity=".45"')
        + box(cx - 186, 66, 372, 166, 30, `url(#${id}d${k})`) + box(cx - 186, 66, 372, 166, 30, 'none', `stroke="${rim}" stroke-width="4" opacity=".7"`)
        + box(cx - 170, 82, 340, 134, 18, `url(#${id}paper)`);
    };
    const r = dice(77);
    return `<defs>${fade(id + 'wall', [[0, '#083c3d'], [0.45, '#13776a'], [1, '#0a4a48']])}${fade(id + 'floor', [[0, '#0d4a4a'], [1, '#04191f']])}${fade(id + 'brass', [[0, '#ffe7a6'], [0.5, '#d99a3d'], [1, '#8f5722']])}${fade(id + 'paper', [[0, '#fffdf4'], [1, '#f6e3bd']])}`
      + fade(id + 'dA', [[0, '#ff8a5c'], [0.5, '#f0443f'], [1, '#a3133f']]) + fade(id + 'dB', [[0, '#5fd4ff'], [0.5, '#2583f2'], [1, '#2a37ae']])
      + ball(id + 'hA', [[0, '#ff7a45', 0.85], [0.55, '#ff5a3c', 0.3], [1, '#ff5a3c', 0]]) + ball(id + 'hB', [[0, '#4cc8ff', 0.85], [0.55, '#3aa0ff', 0.3], [1, '#3aa0ff', 0]])
      + ball(id + 'wA', [[0, '#fffbe0'], [0.6, '#ffd36b'], [1, '#ff9440']]) + ball(id + 'wB', [[0, '#f4ffff'], [0.6, '#9cf0ff'], [1, '#46b6ff']])
      + fade(id + 'sA', [[0, '#ffc27a', 0.95], [1, '#ff4b3a', 0]]) + fade(id + 'sB', [[0, '#b5f6ff', 0.95], [1, '#2f7bff', 0]])
      + ball(id + 'knob', [[0, '#fff6cf'], [0.5, '#f0b64f'], [1, '#8f5722']], 0.35, 0.3, 0.7) + ball(id + 'sh', [[0, '#01090d', 0.8], [0.6, '#01090d', 0.5], [1, '#01090d', 0]]) + '</defs>'
      + box(0, 0, 1000, 1000, 0, `url(#${id}wall)`) + path('M76 320H950', 'none', 'stroke="#fff" stroke-width="540" stroke-dasharray="26 34" opacity=".035"')
      + path('M0 0H1000L945 36H55Z', '#052a2d') + path('M0 0L55 36V762L0 834Z', '#062f33') + path('M1000 0L945 36V762L1000 834Z', '#062f33') + box(55, 34, 890, 10, 5, '#e9b65c', 'opacity=".8"')
      // Low panelling between the doors.
      + box(55, 596, 890, 166, 0, '#083f40') + box(55, 588, 890, 14, 7, '#2ba08b') + box(424, 626, 152, 108, 16, '#0d5753') + box(55, 744, 890, 18, 0, '#052c30')
      + path('M55 762H945L1000 834V1000H0V834Z', `url(#${id}floor)`) + line(times(9, i => `M${100 + i * 100} 762L${-460 + i * 240} 1000`) + 'M30 794H970M0 852H1000', '#3ab7a0', 3, 'opacity=".13"')
      + door(240, 'A', '#fff0b8', '#ffc38f') + door(760, 'B', '#d8fdff', '#a5ecff')
      + path('M90 762H390L590 1000H-70Z', `url(#${id}sA)`) + path('M610 762H910L1070 1000H410Z', `url(#${id}sB)`)
      + oval(500, 832, 190, 32, `url(#${id}sh)`)
      + [['#ffe7b0', 9, .5], ['#c9fbff', 7, .6], ['#fff', 5, .7]].map(([c, q, o]) => dots(8, () => [60 + r() * 880, 270 + r() * 500], q as number, c as string, `opacity="${o}"`)).join('');
  },
  // The doors' light catches each side of the Orien.
  front: id => `<defs>${ball(id + 'fA', [[0, '#ff6a3a', 0.42], [1, '#ff6a3a', 0]])}${ball(id + 'fB', [[0, '#3aa8ff', 0.42], [1, '#3aa8ff', 0]])}</defs>${oval(352, 710, 110, 150, `url(#${id}fA)`)}${oval(648, 710, 110, 150, `url(#${id}fB)`)}`,
  cast: [{ x: 262, y: 428, size: 476, mood: 'wow' }],
  text: [
    { x: 82, y: 90, w: 316, h: 118, hint: 'Sensible choice', look: 'sign', color: '#8d1836', max: 52 },
    { x: 602, y: 90, w: 316, h: 118, hint: 'Other choice', look: 'sign', color: '#1c3a97', max: 52 },
    { x: 40, y: 842, w: 920, h: 144, hint: 'Me every night', align: 'bottom', max: 84 },
  ],
  ideas: [
    ['Go to sleep', 'One more share', 'Me at 3am'],
    ['Quieter fans', 'More fans', 'I have learned nothing'],
    ['Feed my Orien', 'Check my shares', 'It can hear me choosing'],
    ['Read the guide', 'Ask the group chat', 'Page one was right there'],
    ['Leave it running', 'Touch the settings', 'It was working fine'],
    ['Keep the streak', 'Go on holiday', 'Packing the rig as hand luggage'],
  ],
};

const ROW = 271, CELL = 259;
const levelUp: Template = {
  id: 'level-up', name: 'Levelling up', w: 1000, h: 1100,
  back: id => {
    const r = dice(4021), mid = 741;
    const stars = (y: number, count: number) => [4, 7].map(q => dots(count, () => [505 + r() * 472, y + 8 + r() * 215], q, '#fff', 'opacity=".8"')).join('');
    const rows = [
      // A grey day: drizzle, a cobweb and a flat cushion.
      (y: number) => box(496, y, 490, CELL, 0, `url(#${id}b0)`) + box(496, y + 196, 490, 70, 0, '#6d7178') + box(496, y + 190, 490, 9, 0, '#a2a6ab')
        + box(520, y + 34, 96, 108, 12, '#73777e') + box(529, y + 43, 78, 90, 6, '#a9adb3') + line(`M568 ${y + 43}v90M529 ${y + 88}h78`, '#73777e', 7)
        + line(`M986 ${y + 74}q-34-14-46-34t-34-40M986 ${y + 40}q-20-6-26-18t-18-22M986 ${y}l-66 58`, '#d3d6da', 3, 'opacity=".55"')
        + box(884, y + 132, 72, 66, 8, '#7e8289') + box(884, y + 132, 72, 17, 8, '#979ba1') + box(912, y + 132, 16, 32, 0, '#b0b3b7')
        + oval(mid, y + 238, 158, 21, '#3f4349', 'opacity=".45"') + oval(mid, y + 230, 146, 23, '#868a93') + oval(mid, y + 224, 138, 18, '#a3a7af'),
      // Sunrise over a meadow.
      (y: number) => box(496, y, 490, CELL, 0, `url(#${id}b1)`) + rays(mid, y + 134, 420, 14, 0.42, '#fff3b0', 'opacity=".3"') + `<circle cx="${mid}" cy="${y + 130}" r="150" fill="url(#${id}sun)"/>`
        + times(2, i => `<g transform="translate(${i ? 884 : 520} ${y + (i ? 66 : 48)})" fill="#fff" opacity=".85"><rect y="14" width="88" height="24" rx="12"/><circle cx="34" cy="16" r="18"/><circle cx="56" cy="18" r="14"/></g>`)
        + path(`M496 ${y + 186}q110-56 240-18t250-20V${y + CELL}H496Z`, '#5fc07a') + path(`M496 ${y + 214}q140-34 260-10t230-14V${y + CELL}H496Z`, `url(#${id}grass)`)
        + ['#fff', '#ff7fa0', '#ffe27a'].map((c, k) => dots(6, i => [510 + k * 22 + (i % 3) * 62 + (i > 2 ? 290 : 0), y + 222 + r() * 26], 10, c)).join('') + oval(mid, y + 244, 96, 11, '#1f6a4a', 'opacity=".5"'),
      // A wide awake night: aurora and floating crystals.
      (y: number) => box(496, y, 490, CELL, 0, `url(#${id}b2)`) + rays(mid, y + 140, 420, 18, 0.35, '#6df3ff', 'opacity=".2"') + `<circle cx="${mid}" cy="${y + 130}" r="180" fill="url(#${id}ice)"/>`
        + line(`M480 ${y + 92}q90-80 200-34t330-46`, '#4dffc9', 26, 'opacity=".28"') + line(`M480 ${y + 124}q110-70 220-30t310-50`, '#d06bff', 18, 'opacity=".4"') + stars(y, 12)
        + [[540, 150, 1], [592, 84, 0.6], [936, 146, 1.05], [886, 74, 0.65]].map(([x, top, s]) => `<g transform="translate(${x} ${y + top!}) scale(${s})"><path d="M0-46L24-8 0 50-24-8Z" fill="#2fc3ff"/><path d="M0-46L24-8 0 4Z" fill="#d6fbff"/><path d="M0-46L-24-8 0 4Z" fill="#83e6ff"/><path d="M0 4L24-8 0 50Z" fill="#6a63ff"/></g>`).join('')
        + oval(mid, y + 236, 146, 18, '#1a1062', 'opacity=".7"') + oval(mid, y + 230, 136, 18, '#6d5bff') + oval(mid, y + 226, 128, 14, '#8ff2ff'),
      // Everything at once: a blazing sky with planets and a lotus of light.
      (y: number) => box(496, y, 490, CELL, 0, `url(#${id}b3)`) + rays(mid, y + 122, 440, 26, 0.45, '#fff', 'opacity=".32"') + rays(mid, y + 122, 440, 13, 0.2, '#ffe14f', 'opacity=".7"')
        + `<circle cx="${mid}" cy="${y + 122}" r="190" fill="url(#${id}blaze)"/>` + [132, 164, 200].map((q, i) => `<circle cx="${mid}" cy="${y + 122}" r="${q}" fill="none" stroke="${['#fff', '#ffe98a', '#ff9be8'][i]}" stroke-width="${5 - i}" stroke-dasharray="${60 + i * 50} ${18 + i * 14}" opacity=".8"/>`).join('')
        + `<circle cx="548" cy="${y + 62}" r="30" fill="url(#${id}p1)"/>` + line(`M506 ${y + 76}q46 8 84-28`, '#fff0b8', 7, 'opacity=".9"') + `<circle cx="944" cy="${y + 178}" r="22" fill="url(#${id}p2)"/>`
        + stars(y, 9) + spark(930, y + 58, 26) + spark(562, y + 172, 20) + spark(604, y + 34, 12) + spark(886, y + 110, 12)
        + [-108, -58, 58, 108, 0].map(d => `<path d="M${mid + d * 0.5} ${y + 256}q${d - 34}-30 ${d * 1.1}-58q${34 - d * 0.1} 28 ${-d * 1.1} 58Z" fill="url(#${id}petal)"/>`).join('') + oval(mid, y + 246, 130, 13, '#fff3b5'),
    ];
    return `<defs>${fade(id + 'b0', [[0, '#8f939a'], [1, '#b9bcc0']])}${fade(id + 'b1', [[0, '#ff9a55'], [0.6, '#ffd873'], [1, '#fff0b0']])}${fade(id + 'b2', [[0, '#160f5e'], [0.6, '#3730c4'], [1, '#7a3be0']])}${ball(id + 'b3', [[0, '#fff'], [0.3, '#ffd84a'], [0.55, '#ff5a7a'], [0.8, '#b21fd0'], [1, '#4a10a0']], 0.5, 0.47, 0.62)}`
      + ball(id + 'sun', [[0, '#fffef0'], [0.5, '#fff3a8', 0.95], [0.62, '#ffd24f', 0.55], [1, '#ffd24f', 0]]) + fade(id + 'grass', [[0, '#3fa968'], [1, '#1e7a57']]) + ball(id + 'ice', [[0, '#c9fbff', 0.9], [0.5, '#4aa8ff', 0.45], [1, '#4aa8ff', 0]])
      + ball(id + 'blaze', [[0, '#fff'], [0.55, '#fff6c0', 0.9], [1, '#ffd84a', 0]]) + ball(id + 'p1', [[0, '#d5fff4'], [0.6, '#22c8c0'], [1, '#0b6f9c']], 0.35, 0.3, 0.75) + ball(id + 'p2', [[0, '#fff'], [0.5, '#ff9bd6'], [1, '#c22a9a']], 0.35, 0.3, 0.75) + fade(id + 'petal', [[0, '#fff'], [1, '#ffb52e']])
      + times(4, i => fade(`${id}c${i}`, [[0, ['#eceded', '#fffaf0', '#f3f4ff', '#fffdf2'][i]!], [1, ['#d3d5d8', '#ffe6bb', '#d9dcff', '#ffdf9a'][i]!]])) + fade(id + 'bar', [[0, '#ffcf33'], [0.5, '#ff5a8a'], [1, '#7a5cff']])
      + times(4, i => `<clipPath id="${id}k${i}"><rect x="496" y="${14 + i * ROW}" width="490" height="${CELL}" rx="30"/></clipPath>`) + '</defs>' + box(0, 0, 1000, 1100, 0, '#241a4d')
      + rows.map((draw, i) => {
        const y = 14 + i * ROW, full = 46 + i * 58;
        return box(14, y, 470, CELL, 30, `url(#${id}c${i})`) + box(17, y + 3, 464, CELL - 6, 27, 'none', 'stroke="#fff" stroke-width="5" opacity=".7"')
          // The meter on the left fills a little more on every row.
          + box(36, y + 18, 18, 223, 9, '#241a4d', 'opacity=".16"') + box(36, y + 241 - full, 18, full, 9, i ? `url(#${id}bar)` : '#8b8f97')
          + `<g clip-path="url(#${id}k${i})">${draw(y)}</g>`;
      }).join('');
  },
  cast: [
    { x: 611, y: 14 + 6, size: 260, mood: 'sleepy' }, { x: 603, y: 14 + ROW + 2, size: 272, mood: 'happy' },
    { x: 603, y: 14 + 2 * ROW - 2, size: 272, mood: 'cool' }, { x: 599, y: 14 + 3 * ROW - 4, size: 280, mood: 'love' },
  ],
  text: [0, 1, 2, 3].map(i => ({ x: 72, y: 32 + i * ROW, w: 394, h: 223, hint: ['Beginner', 'Getting there', 'Pretty good', 'Enlightened'][i]!, look: 'sign' as const, color: ['#474b55', '#6b3410', '#2b2390', '#7a1270'][i]!, max: 56 })),
  ideas: [
    ['Mining for a day', 'Mining for a week', 'Mining on a streak', 'Mining because my Orien looked hungry'],
    ['Checking once a day', 'Checking every hour', 'Checking every share', 'Dreaming in checkpoints'],
    ['Reading the guide', 'Asking the group chat', 'Answering in the group chat', 'Becoming the guide'],
    ['One fan', 'Two fans', 'Six fans', 'The rig is the central heating'],
    ['Going to bed at 11', 'One more share', 'It is 3am', 'Good morning, validators'],
    ['Opening the bill', 'Hiding the bill', 'Framing the bill', 'The bill has its own Orien'],
  ],
};

const rainyWindow: Template = {
  id: 'rainy-window', name: 'Rainy window', w: 1000, h: 900,
  back: id => {
    const r = dice(909);
    const glow = ['#ffc05a', '#ff8f5a', '#ffe3a0', '#ff7a8a', '#8fd8ff'];
    // The town's lights, out of focus, and their streaks on the lake.
    const lights = glow.map((c, k) => [15, 30].map(q => {
      const spots = Array.from({ length: 5 }, () => [n(100 + r() * 800), n(492 + r() * 70)] as [number, number]);
      return dots(5, i => spots[i]!, q, c, `opacity="${q > 20 ? 0.6 : 0.9}"`) + (k < 4 ? line(spots.map(([x]) => `M${x} 604v${n(18 + r() * 50)}`).join(''), c, q * 0.6, 'opacity=".4"') : '');
    }).join('')).join('');
    // Beads of water: a shaded rim, a pale belly and a glint.
    let batch = 0;
    const beads = (spots: [number, number][], q: number) => {
      const key = `${id}q${batch++}`, coat = (dx: number, dy: number, size: number, color: string, o: number) => `<use href="#${key}" x="${n(q * dx)}" y="${n(q * dy)}" stroke="${color}" stroke-width="${n(size * q)}" opacity="${o}"/>`;
      return `<g stroke-linecap="round"><defs><path id="${key}" d="${spots.map(([x, y]) => `M${n(x)} ${n(y)}h0`).join('')}"/></defs>${coat(0, 0, 1, '#17356f', 0.6)}${coat(0, 0.12, 0.72, '#a9d0ff', 0.8)}${coat(-0.17, -0.2, 0.26, '#fff', 1)}</g>`;
    };
    const spray = (count: number) => Array.from({ length: count }, () => [100 + r() * 800, 20 + r() * 630] as [number, number]);
    const runs = [150, 238, 530, 572, 664, 712, 838, 876].map(x => [x, n(300 + r() * 230)] as [number, number]);
    const curtain = `${path('M-10-10H150Q138 260 108 420T126 706H-10Z', `url(#${id}cloth)`)}${[28, 66, 104].map((f, i) => line(`M${f} 0Q${f - 4} 260 ${f - 14 - i * 6} 420T${f - 2} 700`, i % 2 ? '#ff9a86' : '#3a1038', 12, 'opacity=".3"')).join('')}`;
    return `<defs>${fade(id + 'sky', [[0, '#10224f'], [0.4, '#28549c'], [0.72, '#7f8ecb'], [1, '#f0a892']])}${fade(id + 'lake', [[0, '#4d6fae'], [1, '#132a58']])}${fade(id + 'cloth', [[0, '#5b1f4a'], [0.5, '#a63d5c'], [1, '#e2705f']], true)}${fade(id + 'wood', [[0, '#ffc98a'], [0.35, '#d98a55'], [1, '#a8583f']])}${fade(id + 'frame', [[0, '#3a4a86'], [1, '#6f6fae']])}`
      + ball(id + 'lamp', [[0, '#ffe9b0', 0.95], [0.25, '#ffc565', 0.5], [1, '#ffb040', 0]]) + ball(id + 'cush', [[0, '#ffd27a'], [0.6, '#ee9a3f'], [1, '#b8592c']], 0.4, 0.15, 0.85) + fade(id + 'mug', [[0, '#fff6e6'], [0.45, '#ff8b6b'], [1, '#b23a4d']], true) + ball(id + 'sh', [[0, '#2b0f2c', 0.75], [1, '#2b0f2c', 0]])
      + fade(id + 'wall', [[0, '#4a2349'], [1, '#26133a']]) + `<linearGradient id="${id}run" gradientUnits="userSpaceOnUse" x1="0" y1="220" x2="0" y2="520"><stop stop-color="#e4f1ff" stop-opacity="0"/><stop offset="1" stop-color="#e4f1ff" stop-opacity=".55"/></linearGradient><filter id="${id}soft" x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="4"/></filter></defs>`
      + box(0, 0, 1000, 900, 0, `url(#${id}sky)`)
      + `<g filter="url(#${id}soft)">${[[150, 90, 210], [430, 60, 150], [760, 120, 230]].map(([x, y, w]) => oval(x!, y!, w!, 46, '#0d1c45', 'opacity=".5"')).join('')}${path('M0 470L150 330 240 400 380 262 520 410 640 318 760 420 880 300 1000 410V600H0Z', '#5d74b8')}${path('M380 262L432 318 398 330 366 316 340 302ZM880 300L922 338 892 346 852 332Z', '#c9d3f5', 'opacity=".8"')}${path('M0 500L120 440 300 490 470 420 640 486 820 420 1000 480V610H0Z', '#2f4a8c')}${path('M0 590V520q60-30 130-8t150-4 160 6 180-14 180 12 200-8V590Z', '#152a5c')}${box(0, 584, 1000, 130, 0, `url(#${id}lake)`)}${lights}</g>`
      // Rain in the air, then beads and trails on the glass.
      + line(times(24, () => { const x = n(110 + r() * 800), y = n(r() * 600); return `M${x} ${y}l-10 ${n(34 + r() * 40)}`; }), '#cfe4ff', 2.5, 'opacity=".28"')
      + `<circle cx="786" cy="330" r="150" fill="url(#${id}lamp)" opacity=".5"/>`
      + line(runs.map(([x, y]) => `M${x} ${y}q5-50 0-90t2-${n(y * 0.25)}`).join(''), `url(#${id}run)`, 9) + beads(spray(34), 9) + beads(spray(20), 15) + beads(runs, 22)
      // The frame, curtains and sill.
      + box(604, -10, 30, 700, 0, `url(#${id}frame)`) + box(604, -10, 8, 700, 0, '#a9b2ea', 'opacity=".7"') + box(80, 196, 840, 24, 0, `url(#${id}frame)`) + box(80, 196, 840, 6, 0, '#a9b2ea', 'opacity=".7"')
      + `<g id="${id}cur">${curtain}</g><use href="#${id}cur" transform="matrix(-1 0 0 1 1000 0)"/>`
      + box(0, 780, 1000, 120, 0, `url(#${id}wall)`) + box(0, 660, 1000, 100, 0, `url(#${id}wood)`) + box(0, 660, 1000, 7, 0, '#ffe2b0', 'opacity=".8"') + box(0, 752, 1000, 32, 0, '#7a3540') + box(0, 752, 1000, 6, 0, '#ffb27a', 'opacity=".7"')
      + oval(312, 738, 290, 26, `url(#${id}sh)`) + path('M66 700q-8-44 40-46 206-22 412 0 48 2 40 46-4 40-52 38-194 14-388 0-48 2-52-38Z', `url(#${id}cush)`) + line('M76 704q236 26 472 0', '#fff0b8', 5, 'opacity=".55" stroke-dasharray="14 12"') + oval(312, 680, 170, 22, '#8a3a24', 'opacity=".45"')
      // Two books and a hot mug.
      + oval(756, 738, 160, 18, `url(#${id}sh)`) + box(640, 704, 232, 32, 9, '#2f8f8a') + box(652, 710, 220, 20, 4, '#fff0d2') + box(640, 704, 40, 32, 9, '#2f8f8a') + box(660, 676, 196, 30, 9, '#4d63c9') + box(660, 676, 196, 8, 4, '#9fb2ff', 'opacity=".7"')
      + line('M826 582q52-6 48 32t-58 34', '#c9475a', 19) + path('M688 548H828V636Q828 678 786 678H730Q688 678 688 636Z', `url(#${id}mug)`) + oval(758, 548, 70, 17, '#fff0dc') + oval(758, 550, 58, 11, '#6b2f2a') + path('M758 640q-30-20-22-37 10-13 22 2 12-15 22-2 8 17-22 37Z', '#fff3e0', 'opacity=".9"')
      + [[732, 0], [764, -34], [790, 6]].map(([x, d]) => line(`M${x} ${528 + d! * 0.3}q-22-30 0-60t0-62`, '#fff', 13, 'opacity=".34"')).join('');
  },
  // A knitted blanket tucked round the feet.
  front: id => `<defs>${fade(id + 'knit', [[0, '#8fd6d0'], [1, '#2f7f92']])}</defs>${path('M112 726Q100 676 168 668q60 24 144 24t144-24q68 8 56 58 6 34-24 36H136q-30-2-24-36Z', `url(#${id}knit)`)}${line('M130 700q182 36 364 0M126 730q186 28 372 0', '#e4fffa', 6, 'stroke-dasharray="3 15" opacity=".8"')}${line(times(17, i => `M${144 + i * 21} 762v14`), '#5fb3b5', 7)}`,
  cast: [{ x: 50, y: 258, size: 524, mood: 'sad' }],
  text: [
    { x: 40, y: 18, w: 920, h: 168, hint: 'When your streak', align: 'top' },
    { x: 40, y: 744, w: 920, h: 144, hint: 'ends at day 99', align: 'bottom', max: 96 },
  ],
  ideas: [
    ['Missed my streak', 'by four minutes'],
    ['One more share', 'said six hours ago'],
    ['The electricity bill', 'has arrived'],
    ['Someone unplugged the rig', 'to charge a phone'],
    ['My best share all week', 'was in the group chat'],
    ['Went on holiday', 'I miss the fan noise'],
  ],
};

const evilPlan: Template = {
  id: 'evil-plan', name: 'Evil plan', w: 1000, h: 900,
  back: id => {
    const r = dice(66);
    const bolt = (d: string, w: number) => line(d, '#b06bff', w * 3.2, 'opacity=".4"') + line(d, '#e9c8ff', w * 1.5) + line(d, '#fff', w * 0.7);
    return `<defs>${fade(id + 'wall', [[0, '#2a0f55'], [0.6, '#5a2399'], [1, '#2b0d52']])}${ball(id + 'sky', [[0, '#f3b8ff'], [0.35, '#b659f0'], [0.75, '#5b23b5'], [1, '#260c63']], 0.72, 0.4, 0.75)}${fade(id + 'ring', [[0, '#b79bf0'], [0.5, '#5f3fa8'], [1, '#2a1361']])}${ball(id + 'goo', [[0, '#f2ffb0'], [0.5, '#7dea3d'], [1, '#149a5b']], 0.5, 0.7, 0.75)}${ball(id + 'gg', [[0, '#8dff4f', 0.55], [1, '#8dff4f', 0]])}${ball(id + 'orb', [[0, '#fff'], [0.45, '#c9a6ff'], [1, '#6a35c9']], 0.35, 0.3, 0.75)}`
      + fade(id + 'metal', [[0, '#3a1d78'], [0.35, '#b49af0'], [1, '#2b1260']], true) + `<clipPath id="${id}pane"><circle cx="470" cy="345" r="292"/></clipPath></defs>`
      + box(0, 0, 1000, 900, 0, `url(#${id}wall)`) + times(5, i => line(`M${i * 230 + 40} 0V640`, '#1c0840', 8, 'opacity=".45"') + line(`M${i * 230 + 47} 0V640`, '#b07bff', 3, 'opacity=".25"')) + dots(10, i => [i % 2 ? 982 : 18, 40 + i * 60], 12, '#a884ec', 'opacity=".6"')
      // The round window and its storm.
      + `<circle cx="470" cy="352" r="330" fill="#150536" opacity=".55"/><circle cx="470" cy="345" r="322" fill="url(#${id}ring)"/><circle cx="470" cy="345" r="298" fill="#1a0745"/><g clip-path="url(#${id}pane)">${box(170, 40, 600, 620, 0, `url(#${id}sky)`)}`
      + [[230, 110, 130], [400, 80, 150], [590, 110, 150], [720, 170, 110], [200, 200, 80]].map(([x, y, w]) => oval(x!, y!, w!, 62, '#2a0f6b', 'opacity=".85"') + oval(x! + 10, y! + 34, w! * 0.8 | 0, 26, '#8a45d8', 'opacity=".5"')).join('')
      + bolt('M668 168L622 262 672 276 610 380 656 392 588 520M672 276L724 344 706 366', 8) + bolt('M262 220L236 290 268 304 222 392', 5)
      + path('M160 640V566q70-60 150-40t150 10 150-16 160 40V640Z', '#1f0a55') + line(times(26, () => `M${n(190 + r() * 570)} ${n(90 + r() * 440)}l-16 48`), '#e9d0ff', 3, 'opacity=".35"') + '</g>'
      + `<circle cx="470" cy="345" r="310" fill="none" stroke="#d9c6ff" stroke-width="14" stroke-linecap="round" pathLength="12" stroke-dasharray="0 1"/>`
      // A coil on the left, a bubbling tank on the right.
      + box(72, 300, 30, 340, 8, `url(#${id}metal)`) + times(8, i => box(42, 336 + i * 32, 90, 18, 9, `url(#${id}metal)`)) + `<circle cx="87" cy="262" r="52" fill="url(#${id}orb)"/>` + bolt('M132 236L164 210 170 238 206 204', 4) + bolt('M50 224L26 196 30 176 4 152', 4)
      + `<circle cx="892" cy="420" r="230" fill="url(#${id}gg)"/>` + box(822, 254, 140, 390, 58, '#1b0b46') + box(832, 264, 120, 370, 50, `url(#${id}goo)`) + box(832, 264, 120, 74, 40, '#3f2a8a', 'opacity=".85"') + oval(892, 332, 60, 13, '#e6ffa0')
      + [9, 16, 24].map(q => dots(4, i => [858 + r() * 70, 366 + i * 58 + r() * 40], q, '#f6ffd0', 'opacity=".7"')).join('') + box(848, 290, 13, 280, 7, '#fff', 'opacity=".55"') + box(808, 232, 168, 40, 16, `url(#${id}metal)`)
      + line('M892 232V170Q892 130 930 130H1000', '#1c0840', 26) + line('M892 228V170Q892 130 930 130H1000', '#8f6bdc', 12);
  },
  // The desk hides the feet, and the button lights everything red.
  front: id => `<defs>${fade(id + 'top', [[0, '#8f63e6'], [1, '#4a2496']])}${fade(id + 'face', [[0, '#3a1a80'], [1, '#1a0843']])}${ball(id + 'btn', [[0, '#ffd9c9'], [0.18, '#ff6a5a'], [0.6, '#f0122e'], [1, '#8f0030']], 0.36, 0.2, 0.85)}${ball(id + 'red', [[0, '#ff2a45', 0.75], [0.5, '#ff2a45', 0.25], [1, '#ff2a45', 0]])}${fade(id + 'rim', [[0, '#f2ecff'], [0.5, '#a58fd6'], [1, '#4b3590']])}${ball(id + 'scr', [[0, '#c9ffb0'], [1, '#1d9a5a']], 0.5, 0.5, 0.8)}</defs>`
    + path('M60 606H940L1000 726H0Z', `url(#${id}top)`) + line('M62 606H938', '#d9bfff', 6) + box(0, 722, 1000, 178, 0, `url(#${id}face)`) + box(0, 718, 1000, 12, 0, '#c39bff')
    + oval(750, 640, 330, 200, `url(#${id}red)`)
    // Screen, dials and levers.
    + path('M40 520h176q16 0 16 16l-8 104H32L24 536q0-16 16-16Z', '#1a0843') + path('M46 536h164l-6 86H52Z', `url(#${id}scr)`) + line('M60 588l26-4 16-30 20 52 18-34 16 16h36', '#f4ffd8', 6) + box(92, 640, 72, 14, 7, '#2a1361')
    + times(3, i => oval(290 + i * 70, 668, 25, 16, '#1f0a4d') + oval(290 + i * 70, 660, 25, 16, ['#ffd24a', '#5ff0d0', '#ff8ad8'][i]!) + oval(284 + i * 70, 655, 9, 4, '#fff', 'opacity=".8"')) + times(8, i => box(60 + i * 58, 696, 34, 11, 5, i % 3 ? '#7dff9a' : '#ffd24a', 'opacity=".9"'))
    // The button.
    + oval(752, 690, 206, 48, '#12042f', 'opacity=".6"') + oval(752, 672, 194, 50, '#2a1a10') + `<ellipse cx="752" cy="672" rx="180" ry="41" fill="none" stroke="#ffcf2e" stroke-width="17" pathLength="20" stroke-dasharray=".5 .5"/>`
    + path('M592 640v22q0 38 160 38t160-38v-22Z', `url(#${id}rim)`) + oval(752, 640, 160, 38, '#efe6ff') + oval(752, 640, 142, 31, '#5a0024')
    + path('M616 640V566q0-62 136-62t136 62v74q0 30-136 30t-136-30Z', `url(#${id}btn)`) + oval(716, 536, 66, 17, '#fff', 'opacity=".6" transform="rotate(-6 716 536)"') + line('M868 560q8 40 2 82', '#ff9aa8', 7, 'opacity=".6"')
    + oval(560, 540, 120, 110, `url(#${id}red)`, 'opacity=".55"'),
  cast: [{ x: 112, y: 182, size: 530, mood: 'angry' }],
  text: [
    { x: 40, y: 16, w: 920, h: 160, hint: 'Nobody suspects', align: 'top', max: 96 },
    { x: 40, y: 738, w: 920, h: 150, hint: 'the big red button', align: 'bottom', max: 96 },
  ],
  ideas: [
    ['They said get some sleep', 'I added another rig'],
    ['Tonight I press restart', 'on a working miner'],
    ['First the spare socket', 'then the whole kitchen'],
    ['They muted my fans', 'I bought louder fans'],
    ['One Orien in the house', 'soon there will be three'],
    ['Phase one: free snacks', 'phase two: group chat admin'],
  ],
};

export const scenes: Template[] = [twoDoors, levelUp, rainyWindow, evilPlan];
