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
    ['Going to bed at a normal hour', 'Just one more block'],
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

const groupChat: Template = {
  id: 'group-chat-3am', name: '3 AM', w: 1000, h: 900,
  back: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    return `<defs>${blur(id + 'b', 14)}${line(id + 'wall', [[0, '#0d1546'], [1, '#26388c']])}${line(id + 'sky', [[0, '#1c2f8e'], [1, '#6a7be0']])}
      ${round(id + 'moon', [[0, '#fffef0'], [.7, '#fff0b8'], [1, '#ffd98a']], '.4 .35 .7')}${round(id + 'halo', [[0, '#cfe0ff', .65], [1, '#8fb0ff', 0]])}
      ${line(id + 'm', [[0, '#5c6fd6'], [.5, '#34429c'], [1, '#1b2462']])}${round(id + 'in', [[0, '#a8f4ff'], [.4, '#3f9fd8'], [1, '#16205c']], '.5 .85 .8')}
      ${round(id + 'ck', [[0, '#eafff4'], [1, '#6ff0c0']])}${round(id + 'cg', [[0, '#5affc0', .6], [1, '#5affc0', 0]])}${line(id + 'tb', [[0, '#4a4a9c'], [1, '#1c1d52']])}
      <clipPath id="${id}w">${box(706, 208, 236, 270, '#000', 22)}</clipPath></defs>
      ${box(0, 0, 1000, 900, u('wall'))}${path(loop(34, i => { const c = i % 7, r = Math.floor(i / 7); return `M${70 + c * 145 + (r % 2) * 70} ${51 + r * 120}l3 6l6 3l-6 3l-3 6l-3-6l-6-3l6-3Z`; }), '#7f95f0', 'opacity=".25"')}
      ${oval(824, 330, 260, 250, u('halo'), 'opacity=".55"')}${box(690, 192, 268, 302, '#101a50', 32)}${box(690, 192, 268, 302, 'none', 32, 'stroke="#7f92ea" stroke-width="5" opacity=".55"')}
      <g clip-path="${u('w')}">${box(706, 208, 236, 270, u('sky'))}${oval(850, 300, 130, 130, u('halo'))}<circle cx="850" cy="300" r="56" fill="${u('moon')}"/>
        ${oval(834, 288, 11, 9, '#f0cf88', 'opacity=".6"')}${oval(866, 318, 15, 12, '#f0cf88', 'opacity=".6"')}${oval(868, 280, 7, 6, '#f0cf88', 'opacity=".6"')}
        ${[[738, 246, 9], [768, 330, 7], [752, 398, 10], [908, 232, 8], [916, 396, 8]].map(([x, y, r]) => spark(x!, y!, r!, '#fff')).join('')}
        ${path('M700 450Q740 408 790 436Q830 404 880 440Q920 420 950 446V480H700Z', '#9fb0f6', 'opacity=".75"')}</g>
      ${box(818, 208, 11, 270, '#1a2564')}${box(706, 340, 236, 11, '#1a2564')}${box(676, 480, 296, 22, '#4656b4', 11)}${box(684, 482, 280, 6, '#b4c4ff', 3, 'opacity=".7"')}
      ${box(24, 596, 222, 310, u('tb'), 22)}${box(14, 582, 242, 26, '#6a6cc8', 13)}${box(24, 584, 222, 6, '#b8ffe0', 3, 'opacity=".6"')}${box(48, 640, 174, 84, '#2a2b6c', 14)}<circle cx="135" cy="682" r="10" fill="#a4a8f0"/>
      ${oval(135, 476, 190, 180, u('cg'))}${box(82, 560, 22, 26, '#2f7a78', 8)}${box(166, 560, 22, 26, '#2f7a78', 8)}
      <circle cx="92" cy="398" r="24" fill="#3aa694"/><circle cx="178" cy="398" r="24" fill="#3aa694"/><circle cx="135" cy="482" r="92" fill="#1f6a72"/><circle cx="135" cy="482" r="88" fill="none" stroke="#8affd8" stroke-width="5" opacity=".7"/><circle cx="135" cy="482" r="74" fill="${u('ck')}"/>
      ${loop(12, i => `<circle cx="${135 + 60 * Math.sin(i * Math.PI / 6)}" cy="${482 - 60 * Math.cos(i * Math.PI / 6)}" r="${i % 3 ? 3.5 : 6}" fill="#1f6a72"/>`)}
      ${stroke('M135 482V434', '#14454e', 8)}${stroke('M135 482H168', '#14454e', 11)}<circle cx="135" cy="482" r="9" fill="#ff7a8a"/>
      ${path('M-20 900V760Q200 690 500 700T1020 760V900Z', '#141c56')}
      ${path('M150 900C150 760 196 690 214 560C236 330 350 216 500 212C650 216 764 330 786 560C804 690 850 760 850 900Z', u('m'))}
      ${stroke('M218 548C240 334 352 220 500 216C648 220 760 334 782 548', '#b8c8ff', 8, 'opacity=".65"')}
      ${stroke('M330 290Q270 380 250 520', '#141c5a', 12, 'opacity=".3"')}${stroke('M680 300Q734 400 744 540', '#141c5a', 12, 'opacity=".3"')}
      ${path('M276 780C270 420 350 272 500 268C650 272 730 420 724 780Z', u('in'))}${stroke('M282 640C290 400 368 276 500 272C632 276 710 400 718 640', '#c4f6ff', 9, 'opacity=".65"')}`;
  }),
  front: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    const bubble = (x: number, y: number, s: number, fill: string, dir: number) => `<g transform="translate(${x} ${y}) scale(${s})">
      <g transform="scale(${dir} 1)">${path('M-46-34H46Q66-34 66-14V14Q66 34 46 34H-26L-54 54L-48 34Q-66 32-66 14V-14Q-66-34-46-34Z', fill)}${stroke('M-46-26H46', '#fff', 6, 'opacity=".6"')}</g>
      ${loop(3, i => `<circle cx="${-26 + i * 26}" cy="2" r="8" fill="#fff"/>`)}</g>`;
    return `<defs>${round(id + 'lit', [[0, '#c8fbff', .7], [.4, '#7ae6ff', .2], [1, '#5ac8ff', 0]])}${line(id + 'q', [[0, '#6f84ee'], [.3, '#3d4db0'], [1, '#161e5a']])}
      ${line(id + 'ph', [[0, '#3a4580'], [1, '#0e1338']])}</defs>
      ${oval(500, 650, 330, 210, u('lit'))}
      ${path('M120 900C120 780 190 700 268 660C330 636 372 690 500 694C628 690 670 636 732 660C810 700 880 780 880 900Z', u('q'))}
      ${stroke('M268 664C330 640 372 694 500 698C628 694 670 640 732 664', '#d0f8ff', 10, 'opacity=".85"')}
      ${[[260, 710, 210, 900], [350, 726, 330, 900], [650, 726, 670, 900], [740, 710, 790, 900]].map(([a, b, c, d]) => stroke(`M${a} ${b}Q${(a! + c!) / 2 + 14} 800 ${c} ${d}`, '#10174a', 12, 'opacity=".3"')).join('')}
      ${box(436, 596, 128, 140, '#aaf6ff', 26, `opacity=".9" filter="${u('b')}"`)}${box(436, 592, 128, 170, '#d4fbff', 24)}${box(441, 599, 118, 163, u('ph'), 20)}
      ${box(454, 612, 40, 40, '#0a0e2c', 13)}<circle cx="474" cy="632" r="11" fill="#5a78c8"/><circle cx="470" cy="628" r="4" fill="#dff"/>
      ${oval(436, 700, 20, 15, '#5a70dc')}${oval(564, 700, 20, 15, '#5a70dc')}
      ${bubble(306, 238, .92, '#ff6f9c', -1)}${bubble(338, 640, .62, '#29c8b0', -1)}${bubble(664, 634, .7, '#ffa63c', 1)}`;
  }),
  cast: [{ x: 268, y: 244, size: 464, mood: 'wow' }],
  text: [
    { x: 30, y: 18, w: 940, h: 160, hint: 'Going to sleep now', align: 'top', max: 88 },
    { x: 30, y: 730, w: 940, h: 152, hint: 'One new message', align: 'bottom', max: 88 },
  ],
  ideas: [
    ['Said good night at 10', 'Group chat found a new fan curve'],
    ['One quick look at my shares', 'Three hours later'],
    ['The rig went quiet', 'Now I cannot sleep'],
    ['Nobody:', 'Me: is anyone else at checkpoint 41?'],
    ['Almost lost my streak', 'By four minutes'],
    ['147 unread messages', 'All about one fan'],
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

export const scenes: Template[] = [nopeYep, rigOnFire, groupChat, bigSpeech];
