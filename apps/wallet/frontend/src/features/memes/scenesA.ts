import type { Template } from './meme.ts';

// Four meme scenes: a two-row "this, not that", a rig on fire, the group chat
// at 3 AM and a speech from the podium.

type Stop = [at: number, color: string, opacity?: number];
const stops = (list: Stop[]) => list.map(([at, color, opacity]) =>
  `<stop offset="${at}" stop-color="${color}"${opacity === undefined ? '' : ` stop-opacity="${opacity}"`}/>`).join('');
/** A straight gradient, top to bottom unless told otherwise. */
const line = (id: string, list: Stop[], dir = '0 0 0 1') => {
  const [x1, y1, x2, y2] = dir.split(' ');
  return `<linearGradient id="${id}" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}">${stops(list)}</linearGradient>`;
};
const round = (id: string, list: Stop[], at = '.5 .5 .5') => {
  const [cx, cy, r] = at.split(' ');
  return `<radialGradient id="${id}" cx="${cx}" cy="${cy}" r="${r}">${stops(list)}</radialGradient>`;
};
const blur = (id: string, by: number) => `<filter id="${id}" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="${by}"/></filter>`;
const box = (x: number, y: number, w: number, h: number, fill: string, r = 0, more = '') =>
  `<rect x="${x}" y="${y}" width="${w}" height="${h}"${r ? ` rx="${r}"` : ''} fill="${fill}" ${more}/>`;
const oval = (cx: number, cy: number, rx: number, ry: number, fill: string, more = '') =>
  `<ellipse cx="${cx}" cy="${cy}" rx="${rx}" ry="${ry}" fill="${fill}" ${more}/>`;
const path = (d: string, fill: string, more = '') => `<path d="${d}" fill="${fill}" ${more}/>`;
const stroke = (d: string, color: string, width: number, more = '') =>
  `<path d="${d}" fill="none" stroke="${color}" stroke-width="${width}" stroke-linecap="round" ${more}/>`;
const loop = (n: number, draw: (i: number) => string) => Array.from({ length: n }, (_, i) => draw(i)).join('');
/** A steady scatter: the same place for the same number, every time. */
const dice = (i: number, salt = 1) => { const v = Math.sin(i * 127.1 + salt * 311.7) * 43758.5453; return v - Math.floor(v); };
/** Shorter markup: long decimals cut to one place, no space between tags. */
const tidy = (draw: (id: string) => string) => (id: string) => draw(id)
  .replace(/-?\d*\.\d{3,}(e-?\d+)?/g, n => String(Math.round(Number(n) * 10) / 10)).replace(/>\s+</g, '><').replace(/ +\/>/g, '/>');
const spark = (x: number, y: number, r: number, fill: string, more = '') =>
  path(`M${x} ${y - r}Q${x + r * .16} ${y - r * .16} ${x + r} ${y}Q${x + r * .16} ${y + r * .16} ${x} ${y + r}Q${x - r * .16} ${y + r * .16} ${x - r} ${y}Q${x - r * .16} ${y - r * .16} ${x} ${y - r}Z`, fill, more);

const nopeYep: Template = {
  id: 'nope-yep', name: 'Nope / Yep', w: 1000, h: 1000,
  back: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    const paper = (y: number, tint: string, tape: string, edge: string) =>
      box(508, y + 14, 474, 462, '#2a1c3a', 30, `opacity=".28" filter="${u('b')}"`) + box(504, y, 482, 474, u(tint), 30)
      + box(507, y + 3, 476, 468, 'none', 28, 'stroke="#fff" stroke-width="4" opacity=".8"')
      + path(`M986 ${y + 404}V${y + 444}Q986 ${y + 474} 956 ${y + 474}H916Z`, edge, 'opacity=".5"')
      + path(`M986 ${y + 404}L916 ${y + 474}Q930 ${y + 440} 920 ${y + 414}Q952 ${y + 420} 986 ${y + 404}Z`, '#fff')
      + `<g transform="rotate(-4 745 ${y + 6})">${box(680, y - 12, 130, 36, tape, 5, 'opacity=".9"')}${box(680, y - 12, 130, 12, '#fff', 5, 'opacity=".3"')}</g>`;
    const cloud = `<g transform="translate(250 92) scale(1.24 1)">${oval(0, 18, 152, 40, '#120a2c', `opacity=".5" filter="${u('b')}"`)}
      ${path('M-140 26A44 44 0 0 1-104-36A62 62 0 0 1 4-62A56 56 0 0 1 100-34A40 40 0 0 1 138 26Q120 44 0 42Q-124 44-140 26Z', u('cl'))}
      ${stroke('M-100-30A60 60 0 0 1 2-56A54 54 0 0 1 96-28', '#c8c0ff', 6, 'opacity=".55"')}${path('M-120 26Q-60 4-10 22Q60 2 122 24Q80 40 0 40Q-90 42-120 26Z', '#231746', 'opacity=".5"')}</g>`;
    return `<defs>${line(id + 'bg', [[0, '#4b3a78'], [.5, '#8a5a74'], [1, '#e08a2c']])}${blur(id + 'b', 10)}
      <clipPath id="${id}t">${box(14, 14, 474, 474, '#000', 30)}</clipPath><clipPath id="${id}y">${box(14, 512, 474, 474, '#000', 30)}</clipPath>
      ${line(id + 'w1', [[0, '#2a2466'], [1, '#6a2f74']])}${line(id + 'w2', [[0, '#3b2f86'], [1, '#a03c6e']])}${line(id + 'fl', [[0, '#5b2358'], [1, '#2b123c']])}
      ${line(id + 'cl', [[0, '#8f86d8'], [.55, '#5a4aa4'], [1, '#392a74']])}${round(id + 'red', [[0, '#ff4a5e', .85], [.6, '#ff3a5e', .28], [1, '#ff3a5e', 0]])}
      ${round(id + 'gold', [[0, '#fff6b0'], [.38, '#ffd23c'], [.75, '#ff9d1c'], [1, '#e8650e']], '.5 .42 .72')}${line(id + 'beam', [[0, '#fffbe0', .95], [1, '#fff2a0', .1]])}
      ${line(id + 'st', [[0, '#ff8a3a'], [.5, '#e24a4a'], [1, '#9c2456']])}${round(id + 'top', [[0, '#fffbe2'], [.6, '#ffe07a'], [1, '#ffb52e']])}
      ${line(id + 'p1', [[0, '#fbf9ff'], [1, '#e6e2f6']])}${line(id + 'p2', [[0, '#fffdf3'], [1, '#ffefc4']])}</defs>
      ${box(0, 0, 1000, 1000, u('bg'))}
      <g clip-path="${u('t')}">${box(0, 0, 330, 420, u('w1'))}${box(330, 0, 170, 420, u('w2'))}${path('M0 418L330 372L500 408V500H0Z', u('fl'))}
        ${stroke('M330 0V372', '#7d6ad0', 5, 'opacity=".5"')}${stroke('M0 414L330 368L500 404', '#c25a92', 10, 'opacity=".55"')}
        ${loop(4, i => stroke(`M${40 + i * 80} 0V${412 - i * 11}`, '#8b7ae0', 3, 'opacity=".12"'))}${oval(250, 330, 250, 230, u('red'))}
        ${stroke('M430 40l-16 44l22 26l-20 40l14 30', '#2a1550', 5, 'opacity=".55" stroke-linejoin="round"')}
        ${loop(16, i => { const x = (i % 2 ? 44 : 372) + dice(i, 9) * 84, y = 130 + i * 15; return stroke(`M${x} ${y}l-5 26`, '#a9c4ff', 5, 'opacity=".6"'); })}${cloud}
        ${oval(250, 452, 150, 24, '#180a28', `opacity=".6" filter="${u('b')}"`)}${oval(250, 456, 170, 16, '#8fb0ff', 'opacity=".22"')}</g>
      <g clip-path="${u('y')}">${box(0, 500, 500, 500, u('gold'))}
        ${loop(9, i => { const a = -Math.PI + (i + .5) * Math.PI / 4.5, b = a + .32; return path(`M250 730L${250 + 520 * Math.cos(a)} ${730 + 520 * Math.sin(a)}L${250 + 520 * Math.cos(b)} ${730 + 520 * Math.sin(b)}Z`, '#fff3a4', 'opacity=".34"'); })}
        ${path('M190 500H310L430 936H70Z', u('beam'), 'opacity=".8"')}
        ${path('M44 926V966Q44 1010 250 1010T456 966V926Z', u('st'))}${oval(250, 926, 206, 40, '#fff0a0')}${oval(250, 926, 194, 33, u('top'))}
        ${loop(9, i => { const t = -1 + i / 4; return `<circle cx="${250 + 196 * t}" cy="${948 + 34 * Math.sqrt(1.05 - t * t)}" r="8" fill="#fff6c0"/>`; })}
        ${oval(250, 930, 118, 20, '#8a3a10', `opacity=".55" filter="${u('b')}"`)}
        ${loop(18, i => { const x = 26 + dice(i, 3) * 440, y = 526 + dice(i, 5) * 300; return x > 130 && x < 370 && y > 580 ? '' : box(x, y, 18, 10, ['#ff5a7a', '#29b6d8', '#fff', '#8a5af0'][i % 4]!, 4, `transform="rotate(${dice(i, 7) * 180} ${x} ${y})"`); })}
        ${spark(76, 640, 34, '#fff')}${spark(430, 690, 40, '#fff')}${spark(404, 566, 22, '#fff')}</g>
      ${box(16, 16, 470, 470, 'none', 28, 'stroke="#c9b6ff" stroke-width="4" opacity=".5"')}${box(16, 514, 470, 470, 'none', 28, 'stroke="#fff6c8" stroke-width="4" opacity=".8"')}
      ${paper(14, 'p1', '#ff6b81', '#b9aee0')}${paper(512, 'p2', '#ffb42e', '#f0c060')}`;
  }),
  cast: [{ x: 38, y: 82, size: 424, mood: 'angry' }, { x: 38, y: 562, size: 424, mood: 'cool' }],
  text: [
    { x: 540, y: 56, w: 410, h: 380, hint: 'The sensible thing', look: 'sign', color: '#33254f', align: 'middle', max: 76 },
    { x: 540, y: 554, w: 410, h: 380, hint: 'What I do instead', look: 'sign', color: '#5a2c10', align: 'middle', max: 76 },
  ],
  ideas: [
    ['Going to bed at a normal hour', 'Just one more checkpoint'],
    ['Reading the electricity bill', 'Calling it a heating bill'],
    ['Cleaning the dust off the fans', 'Buying one more fan'],
    ['Making myself dinner', 'Feeding my Orien first'],
    ['Checking the rig once a day', 'Checking it once a minute'],
    ['Explaining checkpoints at a party', 'Explaining them again, slower'],
  ],
};

const rigOnFire: Template = {
  id: 'rig-on-fire', name: 'Rig on fire', w: 1000, h: 900,
  back: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    const flame = (x: number, y: number, h: number, lean = 0) => {
      const f = (s: number, fill: string) => { const w = h * .3 * s, t = h * s; return path(`M${x} ${y}C${x - w * 1.5} ${y} ${x - w * 1.3} ${y - t * .45} ${x - w * .3 + lean * .4} ${y - t * .62}C${x - w * .1 + lean * .5} ${y - t * .8} ${x + lean * .8} ${y - t * .88} ${x + lean} ${y - t}C${x + w * .9 + lean} ${y - t * .7} ${x + w * 1.7} ${y} ${x} ${y}Z`, fill); };
      return f(1, u('f1')) + f(.68, '#ffb52a') + f(.38, '#fff3b0');
    };
    const fan = `<g id="${id}fan">
      <circle r="52" fill="#2a0c10"/><circle r="46" fill="${u('hot')}"/>${path(loop(5, k => { const a = k * 1.2566, at = (x: number, y: number) => `${Math.round(x * Math.cos(a) - y * Math.sin(a))} ${Math.round(x * Math.sin(a) + y * Math.cos(a))}`; return `M${at(0, -8)}C${at(22, -16)} ${at(34, -34)} ${at(18, -43)}C${at(2, -46)} ${at(-10, -28)} ${at(0, -8)}Z`; }), '#7a1512')}
      <circle r="12" fill="#ffd27a"/><circle r="49" fill="none" stroke="#ff8a4a" stroke-width="4" opacity=".8"/></g>`;
    return `<defs>${fan}${blur(id + 'b', 16)}${line(id + 'wall', [[0, '#0b2a30'], [1, '#14484a']])}${line(id + 'floor', [[0, '#4a2a26'], [1, '#152024']])}
      ${round(id + 'glow', [[0, '#ff7a2a', .95], [.35, '#ff4a1e', .55], [1, '#ff3a1e', 0]])}${round(id + 'hot', [[0, '#fff0a0'], [.45, '#ff8a2a'], [1, '#d62a1a']])}
      ${line(id + 'f1', [[0, '#ff8a1e'], [.6, '#ff4a1e'], [1, '#d81e22']])}${line(id + 'fr', [[0, '#6a3230'], [1, '#2c1418']])}${line(id + 'wood', [[0, '#c98046'], [1, '#6e3a28']])}
      ${line(id + 'pil', [[0, '#fff6e6'], [1, '#c4b0b8']])}${round(id + 'sm', [[0, '#a8827a', .9], [1, '#6a6468', 0]])}</defs>
      ${box(0, 0, 1000, 660, u('wall'))}${path(loop(9, i => `M0 ${i * 74}h1000v5H0Z`), '#05181c', 'opacity=".5"')}${path(loop(9, i => `M0 ${i * 74 + 5}h1000v3H0Z`), '#3a7a78', 'opacity=".35"')}
      ${path('M0 640H1000V900H0Z', u('floor'))}${box(0, 632, 1000, 12, '#071a1e', 0, 'opacity=".6"')}
      <g opacity=".85">${box(40, 214, 300, 14, '#2f6a66', 5)}${box(62, 150, 54, 64, '#c2703a', 8)}${box(126, 168, 74, 46, '#3a8a8a', 8)}${box(212, 140, 40, 74, '#d8a03e', 10)}${box(222, 126, 20, 18, '#8a5a2a', 5)}${oval(296, 192, 28, 22, '#1c4a4c')}</g>
      ${oval(735, 440, 480, 440, u('glow'))}${oval(735, 706, 330, 60, u('glow'))}
      ${[[640, 250, 90], [720, 180, 120], [830, 130, 140], [700, 70, 150], [900, 40, 150]].map(([x, y, r]) => oval(x!, y!, r!, r! * .8, u('sm'))).join('')}
      ${flame(600, 372, 130, -14)}${flame(850, 370, 160, 22)}${flame(700, 366, 200, 12)}${flame(925, 376, 96, 12)}${flame(780, 376, 110, -14)}
      ${oval(745, 690, 250, 24, '#14080a', `opacity=".7" filter="${u('b')}"`)}
      ${box(556, 640, 26, 56, '#3c1c1e', 8)}${box(912, 640, 26, 56, '#3c1c1e', 8)}
      ${box(536, 358, 424, 296, u('fr'), 26)}${box(554, 376, 388, 260, '#1c080c', 18)}
      ${loop(6, i => `<use href="#${id}fan" transform="translate(${622 + (i % 3) * 126} ${444 + Math.floor(i / 3) * 122}) rotate(${i * 23})"/>`)}${box(544, 362, 408, 8, '#ffb070', 4, 'opacity=".9"')}
      ${loop(3, i => stroke(`M${590 + i * 130} 648q26 40 60 0`, '#ff9a5a', 6, 'opacity=".5"'))}
      ${flame(962, 700, 104, -8)}${stroke(loop(8, i => `M${500 + dice(i) * 480} ${200 + dice(i, 4) * 170}h0`), '#ffd27a', 14)}${stroke(loop(8, i => `M${500 + dice(i, 6) * 480} ${190 + dice(i, 8) * 170}h0`), '#ffb04a', 8)}
      ${oval(300, 866, 340, 40, '#0a0c10', `opacity=".6" filter="${u('b')}"`)}
      ${path('M28 860V452Q28 372 108 372Q296 300 484 372Q564 372 564 452V860Z', u('wood'))}${path('M58 860V470Q58 404 120 404Q296 338 472 404Q534 404 534 470V860Z', '#5a2c26')}
      ${stroke('M108 376Q296 304 484 376Q560 376 562 452V560', '#ffb878', 7, 'opacity=".8"')}
      ${path('M96 640Q64 500 124 476Q296 440 468 476Q528 500 496 640Z', u('pil'))}${stroke('M466 482Q520 506 494 600', '#ffb47a', 9, 'opacity=".75"')}
      ${oval(296, 590, 150, 60, '#6a4a5a', `opacity=".45" filter="${u('b')}"`)}`;
  }),
  front: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    return `<defs>${line(id + 'q', [[0, '#3aa9a4'], [1, '#125058']])}${line(id + 'fold', [[0, '#fff4de'], [1, '#d8bfae']])}${line(id + 'side', [[0, '#ff7a3a', 0], [1, '#ff7a3a', .6]], '0 0 1 0')}
      <clipPath id="${id}qc"><path d="M10 900V690Q14 634 90 630Q296 606 502 630Q580 634 584 690L596 900Z"/></clipPath></defs>
      <g clip-path="${u('qc')}">${box(0, 590, 620, 310, u('q'))}${loop(24, i => { const x = (i % 6) * 100 + 2, y = 640 + Math.floor(i / 6) * 92; return (i + Math.floor(i / 6)) % 2 ? box(x, y, 96, 88, ['#f2a03c', '#e8645a', '#f6d08a'][i % 3]!, 14, 'opacity=".5"') : ''; })}
        ${loop(5, i => stroke(`M${100 + i * 100} 680Q${90 + i * 104} 790 ${98 + i * 101} 900`, '#0c3c44', 6, 'opacity=".25"'))}
        ${path('M190 690Q296 640 402 690Q380 860 296 880Q212 860 190 690Z', '#fff', 'opacity=".1"')}${box(330, 590, 270, 310, u('side'))}</g>
      ${path('M10 712Q-6 640 84 628Q296 598 508 628Q600 640 584 712Q560 694 500 688Q296 660 94 688Q34 694 10 712Z', u('fold'))}
      ${stroke('M40 652Q90 634 296 622T510 638', '#fff', 6, 'opacity=".8"')}${stroke('M500 634Q580 644 580 694', '#ff9a5a', 7, 'opacity=".8"')}`;
  }),
  cast: [{ x: 62, y: 240, size: 468, mood: 'sleepy' }],
  text: [
    { x: 30, y: 18, w: 940, h: 160, hint: 'Me, sleeping fine', align: 'top', max: 88 },
    { x: 30, y: 722, w: 940, h: 160, hint: 'The rig right now', align: 'bottom', max: 88 },
  ],
  ideas: [
    ['It is probably fine', 'It has made that noise before'],
    ['Rig: 94 degrees', 'Me: finally, a warm garage'],
    ['Sleeping like a validator', 'That missed the last checkpoint'],
    ['I will check the fans', 'First thing tomorrow'],
    ['Who needs a heater', 'When you mine ORN'],
    ['Smoke alarm: beep', 'Me: must be a new share'],
  ],
};


const bigSpeech: Template = {
  id: 'big-speech', name: 'Big speech', w: 1000, h: 900,
  back: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    const drape = (dir: number) => `<g transform="${dir < 0 ? 'translate(1000 0) scale(-1 1)' : ''}">${path('M0 0H300C296 230 240 420 128 512C176 600 190 690 186 790H0Z', u('cu'))}
      ${loop(5, i => path(`M${20 + i * 56} 0H${46 + i * 58}C${44 + i * 52} 240 ${36 + i * 36} 420 ${22 + i * 21} 512C${8 + i * 34} 420 ${18 + i * 50} 230 ${20 + i * 56} 0Z`, i % 2 ? '#ff7a6a' : '#5a0a26', `opacity="${i % 2 ? .4 : .38}"`))}
      ${loop(4, i => path(`M${14 + i * 30} 530Q${20 + i * 44} 650 ${14 + i * 48} 790H${36 + i * 48}Q${38 + i * 44} 650 ${26 + i * 30} 530Z`, i % 2 ? '#ff7a6a' : '#5a0a26', 'opacity=".36"'))}
      ${path('M-10 488Q80 526 140 494Q152 512 138 534Q70 566-10 530Z', u('go'))}${stroke('M0 500Q80 532 136 502', '#fff2b0', 5, 'opacity=".8"')}</g>`;
    return `<defs>${blur(id + 'b', 12)}${round(id + 'bg', [[0, '#ffe9a0'], [.4, '#f79a3e'], [1, '#8a2a3a']], '.5 .4 .62')}${line(id + 'cu', [[0, '#a3142e'], [.55, '#d92c3c'], [1, '#8a1030']])}
      ${line(id + 'go', [[0, '#ffe38a'], [1, '#d88a1e']])}${line(id + 'bm', [[0, '#fffbe0', .85], [1, '#fff0b0', 0]])}${line(id + 'fl', [[0, '#e8a050'], [1, '#8a4426']])}${line(id + 'pit', [[0, '#4a1432'], [1, '#1e0a22']])}</defs>
      ${box(0, 0, 1000, 900, u('bg'))}${loop(11, i => stroke(`M${i * 100} 160V640`, '#b0482a', 3, 'opacity=".18"'))}
      ${path('M250 -10H330L700 700H330Z', u('bm'), 'opacity=".75"')}${path('M670 -10H750L670 700H300Z', u('bm'), 'opacity=".75"')}
      ${path('M0 640Q500 600 1000 640V800H0Z', u('fl'))}${loop(9, i => stroke(`M${500 + (i - 4) * 90} 620L${500 + (i - 4) * 150} 790`, '#6e3018', 4, 'opacity=".35"'))}${oval(500, 690, 340, 60, '#fff0b0', 'opacity=".5"')}
      ${drape(1)}${drape(-1)}
      ${loop(5, i => path(`M${i * 200 - 6} -10H${i * 200 + 206}V44Q${i * 200 + 100} 118 ${i * 200 - 6} 44Z`, u('cu')) + stroke(`M${i * 200} 48Q${i * 200 + 100} 118 ${i * 200 + 200} 48`, '#ffcf5a', 10))}
      ${path('M0 772Q500 726 1000 772V900H0Z', u('pit'))}${stroke('M0 772Q500 726 1000 772', '#ffcf7a', 12)}
      ${loop(8, i => { const x = 30 + i * 134, y = 794 - 34 * (1 - ((x - 500) / 500) ** 2); return oval(x, y, 26, 14, '#ffe9a0') + oval(x, y - 4, 50, 28, '#ffd87a', 'opacity=".25"'); })}
      ${oval(108, 886, 100, 18, '#0a0412', `opacity=".7" filter="${u('b')}"`)}${oval(892, 886, 100, 18, '#0a0412', `opacity=".7" filter="${u('b')}"`)}`;
  }),
  front: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    return `<defs>${line(id + 'w', [[0, '#c9763a'], [1, '#6e321e']])}${line(id + 'w2', [[0, '#f0a45a'], [1, '#b8622e']])}${line(id + 'pa', [[0, '#fffdf2'], [1, '#fbe6bc']])}</defs>
      ${path('M232 500H768L744 910H256Z', u('w'))}${loop(5, i => stroke(`M${290 + i * 105} 510L${298 + i * 101} 900`, '#5a2414', 4, 'opacity=".28"'))}
      ${path('M196 470Q196 450 216 450H784Q804 450 804 470V492Q804 512 784 512H216Q196 512 196 492Z', u('w2'))}${stroke('M214 458H786', '#ffe0a4', 7, 'opacity=".9"')}${box(236, 512, 528, 18, '#3c140e', 0, 'opacity=".4"')}
      ${path('M212 548L788 540L782 838L222 846Z', '#2e0e12', `opacity=".55" filter="${u('b')}"`)}
      ${path('M206 540Q206 526 220 526L780 526Q794 526 794 540L788 820Q788 834 774 834L226 834Q212 834 212 820Z', u('pa'))}${stroke('M222 532H778', '#fff', 6)}
      <circle cx="240" cy="556" r="12" fill="#e8504a"/><circle cx="236" cy="552" r="4" fill="#ffd0c8"/><circle cx="760" cy="556" r="12" fill="#e8504a"/><circle cx="756" cy="552" r="4" fill="#ffd0c8"/>
      ${stroke('M716 456Q738 400 690 392', '#4a2a3a', 10)}<g transform="translate(50 20) rotate(-58 634 366)">${box(612, 336, 44, 62, '#5a3a4c', 22)}${box(612, 336, 44, 36, '#b8a0b0', 20)}${stroke('M620 350H648M620 360H648', '#6a5066', 3)}</g>`;
  }),
  cast: [
    { x: 286, y: 102, size: 428, mood: 'happy' },
    { x: -18, y: 650, size: 246, mood: 'haha', who: 1 }, { x: 762, y: 650, size: 246, mood: 'love', who: 2, flip: true },
  ],
  text: [
    { x: 30, y: 14, w: 940, h: 150, hint: 'Listen up, miners', align: 'top', max: 88 },
    { x: 236, y: 574, w: 528, h: 244, hint: 'My big announcement', look: 'sign', color: '#4a1a22', align: 'middle', max: 76 },
  ],
  ideas: [
    ['I have an announcement', 'The fans are supposed to sound like that'],
    ['Hear me out', 'We name every checkpoint'],
    ['Thank you all for coming', 'My streak is now 7 days'],
    ['My speech to the family', 'It is not noise. It is mining.'],
    ['Vote for me', 'Snacks for every Orien, every day'],
    ['First item on the agenda', 'Who fed my Orien at 3am?'],
  ],
};

export const scenes: Template[] = [nopeYep, rigOnFire, bigSpeech];
