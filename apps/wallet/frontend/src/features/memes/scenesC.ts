import type { Template } from './meme.ts';

// Four scenes: a poster burst, a split picture, a sofa talk and a rocket trip.

const stops = (colors: string) => colors.split(' ').map((c, i, all) => `<stop offset="${+(i / (all.length - 1)).toFixed(2)}" stop-color="${c}"/>`).join('');
const down = (id: string, colors: string, x2 = 0, y2 = 1) => `<linearGradient id="${id}" x2="${x2}" y2="${y2}">${stops(colors)}</linearGradient>`;
const glow = (id: string, colors: string, cx = 0.5, cy = 0.5, r = 0.5) => `<radialGradient id="${id}" cx="${cx}" cy="${cy}" r="${r}">${stops(colors)}</radialGradient>`;
const C = (x: number, y: number, r: number, fill: string, more = '') => `<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}" ${more}/>`;
const E = (x: number, y: number, rx: number, ry: number, fill: string, more = '') => `<ellipse cx="${x}" cy="${y}" rx="${rx}" ry="${ry}" fill="${fill}" ${more}/>`;
const R = (x: number, y: number, w: number, h: number, r: number, fill: string, more = '') => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${fill}" ${more}/>`;
const P = (d: string, fill: string, more = '') => `<path d="${d}" fill="${fill}" ${more}/>`;
const L = (d: string, color: string, width: number, more = '') => `<path d="${d}" fill="none" stroke="${color}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" ${more}/>`;
const G = (inner: string, more: string) => `<g ${more}>${inner}</g>`;
const times = (n: number, draw: (i: number) => string) => Array.from({ length: n }, (_, i) => draw(i)).join('');
/** The same scattered number for the same place every time. */
const spot = (i: number, salt: number) => { const v = Math.sin(i * 127.1 + salt * 311.7) * 43758.5453; return v - Math.floor(v); };
const at = (cx: number, cy: number, r: number, turn: number) => `${Math.round(cx + Math.cos(turn) * r)} ${Math.round(cy + Math.sin(turn) * r)}`;
const spark = (x: number, y: number, r: number, fill: string) => P(`M${x} ${y - r}Q${x} ${y} ${x + r} ${y}Q${x} ${y} ${x} ${y + r}Q${x} ${y} ${x - r} ${y}Q${x} ${y} ${x} ${y - r}Z`, fill);

// ---- Just my Orien ----
const burst = (r1: number, r2: number, n: number, cy: number) => 'M' + Array.from({ length: n * 2 }, (_, i) => at(500, cy, i % 2 ? r2 : r1 + (i % 4 ? 34 : 0), (i * Math.PI) / n - 1.57)).join('L') + 'Z';
const halftone = () => {
  const rows: string[] = Array(7).fill('');
  for (let y = 0; y <= 1000; y += 32) for (let x = (y / 32) % 2 ? 32 : 0; x <= 1000; x += 64) {
    const far = (Math.abs(x - 500) + Math.abs(y - 500)) / 1000;
    const size = Math.floor((far - 0.56) * 17);
    if (size >= 0) rows[Math.min(6, size)] += `M${x} ${y}h0`;
  }
  return rows.map((d, i) => L(d, '#a80f4d', 8 + i * 6, 'opacity=".5"')).join('');
};
const justMe: Template = {
  id: 'just-me', name: 'Just my Orien', w: 1000, h: 1000,
  back: id => `<defs>${glow(id + 'bg', '#ff9a62 #ff5a55 #e62a56 #c0174f', 0.5, 0.52, 0.72)}
<radialGradient id="${id}ray" gradientUnits="userSpaceOnUse" cx="500" cy="520" r="740">${stops('#fff6b8 #ffe05a #ffb925 #ff8a2a')}</radialGradient>
${glow(id + 'pop', '#ffffff #fff7cf #ffe88a')}${glow(id + 'halo', '#ffffff #ffffffaa #ffffff00')}${down(id + 'pod', '#ff7d6b #d81f55 #8f0d47')}${down(id + 'top', '#ffd76a #ff9f3a')}${glow(id + 'sh', '#7a0a3acc #7a0a3a66 #7a0a3a00')}</defs>
${R(0, 0, 1000, 1000, 0, `url(#${id}bg)`)}
${P(times(14, i => { const a = (i * Math.PI) / 7 - 1.68; return `M500 520L${at(500, 520, 900, a)}L${at(500, 520, 900, a + 0.225)}Z`; }), `url(#${id}ray)`)}
${halftone()}
${P(burst(405, 335, 15, 520), '#8f0d47', 'transform="translate(14 20)" opacity=".45" stroke="#8f0d47" stroke-width="26" stroke-linejoin="round"')}
${P(burst(405, 335, 15, 520), '#fff', 'stroke="#fff" stroke-width="26" stroke-linejoin="round"')}
${P(burst(372, 312, 15, 520), `url(#${id}pop)`, 'stroke="#ffd23f" stroke-width="12" stroke-linejoin="round"')}
${C(500, 520, 330, `url(#${id}halo)`)}
${P('M90 822V1000H910V822Z', `url(#${id}pod)`)}${E(500, 822, 410, 74, `url(#${id}top)`)}${L('M92 814A410 74 0 0 1 908 814', '#fff3b0', 5, 'opacity=".8"')}
${E(500, 822, 330, 48, `url(#${id}sh)`)}`,
  front: () => times(22, i => {
    const side = i % 2 ? 1 : -1, x = Math.round(500 + side * (345 + spot(i, 1) * 140)), y = Math.round(200 + spot(i, 2) * 600);
    const color = ['#fff', '#23c9c4', '#ffe14d', '#7a3cf0', '#ff4f8b'][i % 5]!;
    const turn = `transform="rotate(${Math.round(spot(i, 3) * 180)} ${x} ${y})"`;
    return i % 3 ? R(x - 13, y - 7, 30, 14, 5, color, turn) : L(`M${x - 18} ${y}q9 -16 18 0t18 0`, color, 9, turn);
  }) + spark(150, 330, 46, '#fff') + spark(868, 268, 58, '#fff') + spark(880, 700, 34, '#fff'),
  cast: [{ x: 45, y: 62, size: 910, mood: 'happy' }],
  text: [{ x: 40, y: 20, w: 920, h: 165, hint: 'me after one block' }, { x: 40, y: 815, w: 920, h: 165, hint: 'zero regrets', align: 'bottom' }],
  ideas: [
    ['Found one share', 'Told the whole group chat'],
    ['Day 1 of my streak', 'Basically a veteran'],
    ['Woke up at 3am', 'Just to hear the fans'],
    ['Nobody:', 'Me: my validator says hi'],
    ['The electricity bill came', 'I am choosing joy'],
    ['Fed my Orien', 'Forgot my own lunch'],
  ],
};

// ---- Expectation / Reality ----
const cable = (id: string, d: string, color: string, light: string, w = 17) => `<defs><path id="${id}" d="${d}"/></defs><g fill="none" stroke-linecap="round"><use href="#${id}" stroke="#080b16" stroke-width="${w + 5}" opacity=".55" y="7"/><use href="#${id}" stroke="${color}" stroke-width="${w}"/><use href="#${id}" stroke="${light}" stroke-width="4" opacity=".75" y="-4"/></g>`;
const fan = (x: number, y: number, r: number) => C(x, y, r, '#0c1120') + C(x, y, r * 0.52, 'none', `stroke="#53617f" stroke-width="${r * 0.66}" stroke-dasharray="${(r * 0.36).toFixed(1)} ${(r * 0.2934).toFixed(1)}"`) + C(x, y, r * 0.24, '#8492b3') + `<circle cx="${x}" cy="${y}" r="${r}" fill="none" stroke="#6a7899" stroke-width="5"/>`;
const FROND = 'M0 0C50 -62 140 -62 206 8C186 2 176 6 166 16C158 0 146 -2 132 8C122 -8 108 -10 96 0C84 -14 66 -14 54 -4C38 -14 18 -10 0 0Z';
const frond = (id: string, turn: number, size: number, fill: string) => `<use href="#${id}fr" fill="${fill}" transform="translate(420 130) rotate(${turn}) scale(${size})"/>`;
const expectation: Template = {
  id: 'expectation-reality', name: 'Expectation / Reality', w: 1000, h: 800,
  back: id => `<defs><path id="${id}fr" d="${FROND}"/><clipPath id="${id}l"><path d="M0 0H522L478 800H0Z"/></clipPath><clipPath id="${id}r"><path d="M522 0H1000V800H478Z"/></clipPath>
${down(id + 'sky', '#ff9f2e #ffc648 #ffe88f #fff6cf')}${glow(id + 'sun', '#ffffff #fff6c2 #ffe37a88 #ffe37a00')}${down(id + 'sea', '#13a9b8 #25cfc6 #9cf0dc')}${down(id + 'sand', '#ffe9b4 #ffd283 #eda04e')}${down(id + 'leaf', '#8bd84a #1f9a58 #0d6e55', 1, 1)}${down(id + 'bark', '#8a4a2a #d58a4c #9a552e', 1, 0)}${glow(id + 'ring', '#ff8fb4 #ff5d92 #e2306f', 0.4, 0.2, 0.8)}
${down(id + 'wall', '#2c3448 #465068 #2a3145')}${down(id + 'floor', '#39435a #1b2032')}${glow(id + 'lamp', '#ffe9a0cc #ffd97044 #ffd97000')}${down(id + 'pane', '#8fa6bf #5f7794')}${down(id + 'rig', '#5b6885 #2c3550')}${glow(id + 'dim', '#05081000 #05081033 #050810b0', 0.45, 0.5, 0.75)}${glow(id + 'sh', '#00000099 #00000055 #00000000')}</defs>
<g clip-path="url(#${id}l)">${R(0, 0, 530, 420, 0, `url(#${id}sky)`)}${C(110, 150, 210, `url(#${id}sun)`)}${C(110, 150, 62, '#fffbe6')}
${G(E(300, 116, 62, 18, '#fff') + E(270, 100, 32, 24, '#fff') + E(310, 92, 36, 30, '#fff'), 'opacity=".85"')}
${R(0, 330, 530, 140, 0, `url(#${id}sea)`)}${L(times(12, i => `M${Math.round(spot(i, 5) * 400)} ${346 + i * 7}h${34 + Math.round(spot(i, 6) * 60)}`), '#fff', 5, 'opacity=".5"')}
${P('M0 296Q50 256 104 292T170 332H0Z', '#2fa27a')}${P('M0 296Q50 256 104 292', 'none', 'stroke="#7fdc92" stroke-width="7"')}
${P('M0 450Q130 412 270 440T530 424V800H0Z', '#fffdf0')}${P('M0 464Q130 426 270 454T530 438V800H0Z', `url(#${id}sand)`)}
${P('M430 520C462 400 440 260 412 128L434 124C478 260 496 400 478 524Z', `url(#${id}bark)`)}${L(times(8, i => `M${Math.round(424 + i * 3.6 - (i > 5 ? (i - 5) * 6 : 0))} ${172 + i * 42}q16 10 30 2`), '#7a3f25', 5, 'opacity=".45"')}
${frond(id, -160, 0.95, '#0d7a58')}${frond(id, -28, 0.8, '#0d7a58')}${frond(id, -196, 1.05, `url(#${id}leaf)`)}${frond(id, -122, 0.8, `url(#${id}leaf)`)}${frond(id, -226, 0.9, `url(#${id}leaf)`)}${frond(id, 30, 0.8, `url(#${id}leaf)`)}${C(408, 146, 17, '#8a4a2a')}${C(434, 150, 15, '#a55d35')}
${E(238, 640, 215, 44, '#a85a2455')}${E(238, 584, 197, 66, `url(#${id}ring)`)}${E(238, 592, 150, 40, '#a81f55')}</g>
<g clip-path="url(#${id}r)">${R(470, 0, 530, 560, 0, `url(#${id}wall)`)}${L(times(5, i => `M470 ${100 + i * 84}H1000`) + times(20, i => `M${540 + (i % 4) * 124 + (Math.floor(i / 4) % 2) * 62} ${16 + Math.floor(i / 4) * 84}v84`), '#1d2436', 7, 'opacity=".45"')}${L(times(9, i => `M${560 + spot(i, 21) * 380 | 0} ${36 + (i % 5) * 84}h56`), '#8493b8', 6, 'opacity=".28"')}
${R(811, 83, 146, 102, 11, `url(#${id}pane)`, 'stroke="#1c2233" stroke-width="10"')}${L(times(9, i => `M${832 + i * 14} ${98 + Math.round(spot(i, 8) * 44)}l-7 26`), '#e4f0ff', 4, 'opacity=".75"')}${R(880, 86, 8, 96, 2, '#1c2233')}
${L('M480 40H1000', '#1a2030', 34)}${L('M480 38H1000', '#7b4b3a', 26)}${L('M480 31H1000', '#c98563', 5, 'opacity=".7"')}${R(752, 16, 28, 46, 8, '#98604a')}
${L('M640 52V130', '#141926', 6)}${C(640, 176, 170, `url(#${id}lamp)`)}${R(626, 122, 28, 26, 7, '#20283a')}${E(640, 166, 23, 27, '#ffe59a')}
${R(470, 500, 530, 300, 0, `url(#${id}floor)`)}${R(470, 494, 530, 12, 0, '#151a2a')}
${R(838, 262, 180, 262, 16, `url(#${id}rig)`)}${L('M850 266H1000', '#93a3c6', 5, 'opacity=".7"')}<g id="${id}fan">${fan(912, 338, 52)}</g><use href="#${id}fan" y="118"/>${C(982, 290, 8, '#ff4d5e')}${C(982, 290, 20, '#ff4d5e', 'opacity=".25"')}${C(982, 408, 8, '#ff4d5e')}
${cable(id + 'c1', 'M850 330C770 300 800 440 700 400S560 330 540 470S500 560 470 540', '#8c4a3a', '#e79a78')}${cable(id + 'c2', 'M850 460C780 440 790 560 880 566S980 600 1010 570', '#3a6a78', '#83c5cf')}
${E(746, 642, 205, 36, '#7d98bb55')}${E(746, 638, 160, 24, `url(#${id}sh)`)}${L('M640 650q50 16 110 12M800 660q40 0 70 -10', '#c9dcf5', 4, 'opacity=".5"')}</g>`,
  front: id => `<g clip-path="url(#${id}l)">${P('M42 582C42 672 434 672 434 582C434 620 330 634 238 634S42 620 42 582Z', `url(#${id}ring)`)}${P('M42 584C38 694 438 694 434 584C420 628 330 640 238 640S56 628 42 584Z', `url(#${id}ring)`)}${P('M98 624l54 11l-8 28l-62 -16ZM212 640h52v29h-52ZM326 634l52 -11l16 23l-62 17Z', '#fff6ea')}${L('M54 606C80 634 160 646 236 647', '#ffd0de', 7, 'opacity=".9"')}
${E(446, 676, 46, 12, '#a85a2466')}${L('M452 600L478 520', '#ff5d92', 8)}${C(446, 636, 40, '#7a4325')}${E(446, 606, 32, 11, '#fff8ea')}${L('M414 630q4 -14 12 -20', '#c98a58', 6)}${P('M396 584Q420 540 462 570Z', '#ffcf3a')}${L('M429 566L440 604', '#8a4a2a', 4)}</g>
<g clip-path="url(#${id}r)">${cable(id + 'c3', 'M1010 640C900 600 880 690 760 640S590 590 560 660S500 700 470 676', '#6a4a8c', '#b999e0', 20)}${cable(id + 'c4', 'M560 600C600 690 700 640 780 676S900 640 1010 690', '#a8632e', '#f2b473', 18)}${L('M760 66v16M870 210v0M560 220v18M820 330v20M590 420v16', '#bcd6f5', 6, 'opacity=".8"')}${R(470, 0, 530, 800, 0, `url(#${id}dim)`)}</g>
${L('M522 -10L478 810', '#1a1420', 22, 'opacity=".25"')}${L('M522 -10L478 810', '#fffaf0', 13)}`,
  cast: [{ x: 13, y: 238, size: 450, mood: 'cool' }, { x: 516, y: 250, size: 450, mood: 'sad' }],
  text: [{ x: 14, y: 672, w: 450, h: 118, hint: 'the plan', max: 70 }, { x: 504, y: 672, w: 482, h: 118, hint: 'the basement', max: 70 }],
  ideas: [
    ['Mining in my head', 'Mining in my basement'],
    ['One tidy rig', 'Where does this cable go'],
    ['Working from anywhere', 'Anywhere near the breaker'],
    ['Set it and forget it', 'Day 9 of one loose fan'],
    ['Quiet weekend', 'Checkpoint 4 will not sync'],
    ['Warm all winter', 'Warm all July too'],
  ],
};

// ---- The talk ----
const bubble = (x: number, tail: string, fill: string) => {
  const shape = `M${x + 60} 36H${x + 390}Q${x + 450} 36 ${x + 450} 96V290Q${x + 450} 350 ${x + 390} 350${tail}H${x + 60}Q${x} 350 ${x} 290V96Q${x} 36 ${x + 60} 36Z`;
  return P(shape, '#1c6b5f', 'opacity=".22" transform="translate(6 14)"') + P(shape, fill) + L(`M${x + 22} 100Q${x + 24} 58 ${x + 66} 56H${x + 370}`, '#fff', 7);
};
const mug = (x: number, y: number, fill: string) => E(x, y + 76, 58, 12, '#6b2a1e55') + `<path d="M${x + 38} ${y + 18}q38 -2 32 24t-38 20" fill="none" stroke="${fill}" stroke-width="12"/>` + P(`M${x - 44} ${y}H${x + 44}L${x + 36} ${y + 62}Q${x + 34} ${y + 76} ${x + 18} ${y + 76}H${x - 18}Q${x - 34} ${y + 76} ${x - 36} ${y + 62}Z`, fill) + P(`M${x - 44} ${y}H${x - 18}L${x - 16} ${y + 76}H${x - 18}Q${x - 34} ${y + 76} ${x - 36} ${y + 62}Z`, '#fff', 'opacity=".28"') + E(x, y, 44, 12, '#fff3e4') + E(x, y + 2, 35, 8, '#6d3a24') + L(`M${x - 10} ${y - 22}q-12 -14 0 -28t0 -28M${x + 14} ${y - 24}q-10 -12 0 -24`, '#fff', 6, 'opacity=".65"');
const theTalk: Template = {
  id: 'the-talk', name: 'The talk', w: 1000, h: 900,
  back: id => `<defs>${down(id + 'wall', '#7fdcc0 #a9ecd2 #d2f7e2')}${down(id + 'b1', '#ffffff #f1fbff')}${down(id + 'b2', '#ffffff #fff1ea')}${down(id + 'sofa', '#ff8f9c #f05278 #b92a62')}${down(id + 'arm', '#ffa3aa #ec4d76 #a62159')}${down(id + 'cush', '#ffe07a #ffb43c')}${down(id + 'cush2', '#9a7cf2 #6242c9')}${down(id + 'pot', '#ffffff #cfe0ea', 1, 0)}${down(id + 'wood', '#ffc98a #e88f4c #b45f35')}${glow(id + 'sh', '#6b103fbb #6b103f55 #6b103f00')}</defs>
${R(0, 0, 1000, 900, 0, `url(#${id}wall)`)}${times(9, i => R(20 + i * 116, 0, 52, 760, 0, '#fff', 'opacity=".16"'))}
${R(0, 730, 1000, 170, 0, '#f3c08a')}${R(0, 722, 1000, 16, 0, '#fffdf4')}
${times(7, i => P('M0 0C-34 -50 -30 -130 0 -176C30 -130 34 -50 0 0Z', i % 2 ? '#1d9a6c' : '#3cc07c', `transform="translate(${i % 2 ? 954 : 950} 600) rotate(${i * 24 - 72})"`))}
${L('M56 760V420', '#c98a4a', 12)}${P('M8 440L30 352H84L106 440Z', '#ffd978')}${E(57, 440, 49, 9, '#fff6cf')}
${P('M92 860V560Q92 456 196 456H804Q908 456 908 560V860Z', `url(#${id}sofa)`)}${L('M112 540Q124 474 200 472H800Q876 474 888 540', '#ffc6c8', 8, 'opacity=".8"')}${L('M500 480V760', '#a62159', 7, 'opacity=".4"')}${L('M508 484V760', '#ffb0b8', 4, 'opacity=".5"')}
${R(420, 560, 160, 160, 34, `url(#${id}cush)`, 'transform="rotate(12 500 640)"')}${L('M444 578q50 -22 104 0', '#fff6c8', 7, 'opacity=".8" transform="rotate(12 500 640)"')}
${R(92, 740, 816, 130, 40, '#d23a6b')}${L('M130 748H870', '#ff9fae', 8, 'opacity=".8"')}${E(282, 776, 150, 26, `url(#${id}sh)`)}${E(718, 776, 150, 26, `url(#${id}sh)`)}
${bubble(34, 'H330L286 424Q276 432 272 420L262 350', `url(#${id}b1)`)}${bubble(516, 'H738L728 420Q724 432 714 424L670 350', `url(#${id}b2)`)}`,
  front: id => `${R(24, 590, 128, 290, 60, `url(#${id}arm)`)}${L('M46 660Q48 612 90 612', '#ffd0d0', 9, 'opacity=".85"')}${R(848, 590, 128, 290, 60, `url(#${id}arm)`)}${L('M870 660Q872 612 914 612', '#ffd0d0', 9, 'opacity=".85"')}
${E(500, 862, 440, 70, '#7a2a3a44')}${P('M90 846V900H910V846Z', '#9a4a2c')}${E(500, 842, 412, 52, `url(#${id}wood)`)}${L('M96 832A412 52 0 0 1 904 832', '#fff0cf', 6, 'opacity=".85"')}
${mug(330, 756, '#23b8b0')}${mug(672, 756, '#7a58e0')}${E(500, 836, 86, 18, '#fff')}${E(500, 832, 66, 11, '#d6e6ee')}${times(4, i => G(C(468 + i * 21, 820 - (i % 2) * 12, 20, '#d98a45') + C(462 + i * 21, 814 - (i % 2) * 12, 4, '#6d3a24') + C(474 + i * 21, 822 - (i % 2) * 12, 4, '#6d3a24'), ''))}`,
  cast: [{ x: 80, y: 392, size: 430, mood: 'haha' }, { x: 486, y: 392, size: 430, mood: 'angry', who: 1, flip: true }],
  text: [
    { x: 64, y: 66, w: 390, h: 254, hint: 'one more rig', look: 'sign', color: '#17324d', max: 64, align: 'middle' },
    { x: 546, y: 66, w: 390, h: 254, hint: 'we talked about this', look: 'sign', color: '#a3203f', max: 64, align: 'middle' },
  ],
  ideas: [
    ['It is only one more rig', 'That is what you said four rigs ago'],
    ['The fans help me sleep', 'The street can hear them'],
    ['I will stop after one more block', 'It is 3am'],
    ['The bill is a rounding error', 'It came in a box'],
    ['I named the validator', 'You forgot my birthday'],
    ['My streak is on day 200', 'Our plants are on day zero'],
  ],
};

// ---- Moon launch ----
const puffs = (id: string, list: number[][]) => list.map(([x, y, r]) => C(x!, y!, r!, `url(#${id}puff)`)).join('');
const moonLaunch: Template = {
  id: 'moon-launch', name: 'Moon launch', w: 1000, h: 1000,
  back: id => `<defs>${down(id + 'sky', '#1b1560 #2f2a9c #1f6fae #22b8ae #8ff0cf')}${glow(id + 'moon', '#fffdf0 #ffeec2 #f3c98f #c98f86', 0.36, 0.34, 0.72)}${glow(id + 'halo', '#fff3c8bb #fff3c844 #fff3c800')}${down(id + 'crat', '#c9947f #f7d9a8', 1, 1)}${glow(id + 'puff', '#ffffff #fff6ef #ffd9cf #b9a5dd', 0.38, 0.3, 0.75)}${down(id + 'body', '#ffffff #fff3ea #f3c9c4 #b98fb8')}${down(id + 'red', '#ff9a6a #ff4f58 #b81d55')}${glow(id + 'glass', '#d9fbff #49c6e8 #17639f', 0.35, 0.3, 0.8)}${down(id + 'fire', '#ff4a4f #ff8a2a #ffc93a #fff3a0', 1, 0)}${down(id + 'hill', '#3fc98e #137a72 #0c4a60')}</defs>
${R(0, 0, 1000, 1000, 0, `url(#${id}sky)`)}${P('M-20 520C200 380 420 420 640 250S900 60 1020 40V190C860 230 760 330 620 420S260 520 -20 700Z', '#8a7bff', 'opacity=".16"')}
${L(times(46, i => `M${Math.round(spot(i, 11) * 1000)} ${Math.round(spot(i, 12) * 600)}h0`), '#fff', 5, 'opacity=".8"')}${L(times(16, i => `M${Math.round(spot(i, 13) * 1000)} ${Math.round(spot(i, 14) * 560)}h0`), '#ffe9a8', 10)}${spark(110, 300, 30, '#fff')}${spark(480, 216, 22, '#fff')}${spark(60, 560, 18, '#fff')}
${C(850, 326, 330, `url(#${id}halo)`)}${C(850, 326, 196, `url(#${id}moon)`)}${[[782, 250, 40], [896, 222, 26], [930, 338, 46], [818, 412, 32], [736, 346, 19], [896, 456, 22], [856, 316, 13]].map(([x, y, r]) => E(x!, y!, r!, r! * 0.86, `url(#${id}crat)`) + L(`M${x! - r! * 0.8} ${y! + r! * 0.5}Q${x} ${y! + r! * 1.12} ${x! + r! * 0.8} ${y! + r! * 0.5}`, '#fff8dc', 4, 'opacity=".8"')).join('')}
${P('M560 1000Q640 800 850 806Q960 808 1000 840V1000Z', `url(#${id}hill)`)}${L('M622 890Q700 806 850 808Q950 810 998 840', '#a8f5c4', 6, 'opacity=".7"')}${E(866, 822, 56, 10, '#06304a88')}
${puffs(id, [[30, 850, 90], [230, 890, 80], [120, 920, 100]])}`,
  front: id => `<g transform="translate(410 604) rotate(-34)">
${P('M-250 -62C-380 -70 -420 -20 -500 6C-420 26 -380 74 -250 66Z', `url(#${id}fire)`)}${P('M-250 -34C-330 -36 -360 -8 -400 4C-360 16 -330 38 -250 36Z', '#fffbe0')}
${P('M-120 -80C-190 -170 -270 -180 -320 -160C-280 -110 -270 -80 -240 -40Z', `url(#${id}red)`)}
${R(-272, -58, 46, 120, 16, '#6a4a94')}${P('M-240 -76C-120 -124 90 -122 200 -76Q270 -42 300 2Q270 46 200 80C90 126 -120 128 -240 80Q-256 2 -240 -76Z', `url(#${id}body)`)}
${P('M190 -80Q268 -44 300 2Q268 48 190 84Q214 2 190 -80Z', `url(#${id}red)`)}${P('M-186 -92Q-160 2 -186 96L-140 106Q-114 2 -140 -104Z', `url(#${id}red)`)}
${C(66, 14, 50, '#8c5f9e')}${C(66, 10, 48, '#ffcf4a')}${C(66, 10, 35, `url(#${id}glass)`)}${L('M44 2Q50 -14 66 -16', '#fff', 7)}
${P('M-130 60C-170 120 -250 170 -330 160C-300 110 -280 70 -240 40C-200 30 -150 36 -130 60Z', `url(#${id}red)`)}${L('M-216 -70C-100 -104 80 -104 182 -68', '#fff', 8, 'opacity=".95"')}${times(5, i => C(-80 + i * 22, 62 - Math.abs(i - 2), 5, '#b98fb8'))}</g>
${puffs(id, [[20, 970, 110], [350, 930, 70], [160, 960, 100], [270, 980, 84], [440, 985, 58], [520, 1000, 44]])}`,
  cast: [{ x: 130, y: 124, size: 460, mood: 'wow', turn: -12 }, { x: 778, y: 652, size: 176, mood: 'sad', who: 1 }],
  text: [{ x: 30, y: 16, w: 940, h: 150, hint: 'one share later' }, { x: 30, y: 836, w: 940, h: 150, hint: 'forgot the snacks', align: 'bottom' }],
  ideas: [
    ['Got one Rays point', 'Already packing'],
    ['Be right back', 'Checking on one more block'],
    ['The fans hit full speed', 'So did the house'],
    ['I said I had a cooling plan', 'Space is very cold'],
    ['Left the group chat for 5 minutes', '412 unread messages'],
    ['New rig, day one', 'Who is feeding my Orien'],
  ],
};

export const scenes: Template[] = [justMe, expectation, theTalk, moonLaunch];
