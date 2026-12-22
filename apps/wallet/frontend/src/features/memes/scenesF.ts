import type { Template } from './meme.ts';

// Two meme scenes: a wave far too big for one sandcastle, and awake in bed at 3 AM.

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

const bigWave: Template = {
  id: 'big-wave', name: 'Big wave', w: 1000, h: 900,
  back: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    // Foam: a run of round puffs, each with its own shade underneath.
    const foam = (name: string, puffs: number[][]) => {
      const d = puffs.map(p => p.map(Math.round)).map(([x, y, r]) => `M${x! - r!} ${y}a${r} ${r} 0 1 0 ${r! * 2} 0a${r} ${r} 0 1 0-${r! * 2} 0`).join('');
      return `<defs><path id="${id}${name}" d="${d}"/></defs><use href="#${id}${name}" y="13" fill="#8fdcec"/><use href="#${id}${name}" fill="${u('fo')}"/>`;
    };
    const lip = [[476, 14, 40], [410, 20, 46], [340, 34, 48], [270, 56, 50], [204, 90, 50], [146, 134, 48], [102, 186, 44], [74, 240, 38], [62, 292, 30], [70, 334, 21], [128, 232, 28], [168, 186, 26], [104, 290, 20]];
    const base = Array.from({ length: 17 }, (_, i) => [286 + i * 46, 628 - Math.sin(i * .9) * 10 - i * 1.5, 27 + dice(i, 3) * 20]);
    return `<defs>${blur(id + 'b', 12)}${line(id + 'sky', [[0, '#ff9f7a'], [.45, '#ffd08a'], [1, '#fff1c0']])}${round(id + 'sun', [[0, '#fffdf0'], [.24, '#fff6c8'], [.3, '#ffe680', .7], [1, '#ffd56a', 0]])}
      ${line(id + 'sea', [[0, '#2fc0cc'], [1, '#12909e']])}${line(id + 'sand', [[0, '#e9b56a'], [.3, '#ffd98c'], [1, '#f0ae58']])}
      ${line(id + 'w', [[0, '#25c9cf'], [.45, '#0ea3b8'], [1, '#04688e']], '.2 0 .6 1')}${line(id + 'in', [[0, '#0a7f9c'], [.6, '#0a5a80'], [1, '#0b7f9a']])}
      ${line(id + 'edge', [[0, '#a8fff0', .95], [1, '#5af0e0', 0]], '0 0 1 0')}${line(id + 'fo', [[0, '#ffffff'], [1, '#d9f6fb']])}
      <clipPath id="${id}c"><path d="M1010 650H250C400 610 456 500 440 380C424 262 330 190 226 196C150 202 96 250 74 330C30 240 80 130 190 74C300 20 460 -20 1010 -20Z"/></clipPath></defs>
      ${box(0, 0, 1000, 660, u('sky'))}${oval(170, 470, 330, 330, u('sun'))}
      ${path('M0 560H1000V680H0Z', u('sea'))}${stroke('M0 562H420', '#d6fff4', 5, 'opacity=".8"')}${stroke('M70 582H250M20 600H120M190 606H330', '#fff6c8', 7, 'opacity=".7"')}
      ${path('M150 650C330 640 400 520 372 400C352 304 290 246 216 244C150 246 112 282 80 344L60 300L240 120L700 200V660Z', u('in'))}
      ${loop(4, i => stroke(`M${230 + i * 44} 640C${350 + i * 20} ${590 - i * 6} ${402 + i * 6} 500 ${380 + i * 12} ${392 - i * 6}C${364 + i * 8} ${310 - i * 14} 300 ${250 - i * 10} 220 ${240 - i * 9}C${160 - i * 4} ${240 - i * 7} ${120 - i * 5} ${276 - i * 5} 84 330`, '#3fd8dc', 6, 'opacity=".35"'))}
      <g clip-path="${u('c')}">${box(0, -20, 1010, 680, u('w'))}
        ${[['#b8fff0', 54, .28], ['#dcfff6', 16, .85]].map(([c, w, o]) => stroke('M250 650C400 610 456 500 440 380C424 262 330 190 226 196C150 202 96 250 74 330', String(c), Number(w), `opacity="${o}"`)).join('')}
        ${loop(5, i => stroke(`M${430 + i * 120} 660C${520 + i * 124} 560 ${536 + i * 126} 420 ${500 + i * 124} ${300 - i * 10}C${466 + i * 116} ${180 - i * 14} ${380 + i * 100} ${110 - i * 14} ${250 + i * 90} ${110 - i * 22}`, i % 2 ? '#045a80' : '#8ff6ee', i % 2 ? 16 : 9, `opacity="${i % 2 ? .16 : .3}"`))}
        ${path('M1010 660V470C880 560 700 560 480 610L420 660Z', '#023f66', `opacity=".35" filter="${u('b')}"`)}
        ${path('M190 74C300 20 460-20 1010-20V60C700 40 420 70 260 170C180 190 120 230 74 330C30 240 80 130 190 74Z', '#dffff8', 'opacity=".28"')}</g>
      ${foam('lp', lip)}
      ${[9, 15, 22].map((w, k) => stroke(loop(4, i => { const a = dice(i + k * 4, 2); return `M${Math.round(20 + a * 330)} ${Math.round(300 + dice(i + k * 4, 6) * 110 - a * 60)}h0`; }), '#fff', w, 'opacity=".9"')).join('')}
      ${path('M0 648Q240 628 500 652T1000 640V900H0Z', u('sand'))}${path('M250 652Q420 700 640 676T1000 700V630H250Z', '#8a6a5a', 'opacity=".45"')}
      ${foam('bs', base)}
      ${path('M0 760Q300 716 560 780T1000 770V900H0Z', '#ffe6a6', 'opacity=".5"')}
      ${stroke(loop(26, i => `M${Math.round(dice(i, 11) * 1000)} ${Math.round(700 + dice(i, 12) * 190)}h0`), '#c9853e', 6, 'opacity=".5"')}
      ${oval(190, 806, 140, 18, '#8a4a2a', `opacity=".55" filter="${u('b')}"`)}`;
  }),
  front: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    const tower = (x: number, y: number, w: number, h: number) => box(x, y, w, h, u('cs')) + path(loop(3, i => `M${x - 5 + i * (w + 10) * .375} ${y - 14}h${(w + 10) * .25}v18h-${(w + 10) * .25}Z`), '#ffd486') + box(x - 5, y, w + 10, 10, '#ffdf9c', 3);
    return `<defs>${line(id + 'cs', [[0, '#ffd486'], [.5, '#eeb05a'], [1, '#c27a38']], '0 0 1 0')}${line(id + 'pl', [[0, '#f3c488'], [1, '#c98648']])}${line(id + 'po', [[0, '#7a4524'], [.5, '#b8733e'], [1, '#6a3a20']], '0 0 1 0')}${line(id + 'bk', [[0, '#ff7a6a'], [.5, '#f0404e'], [1, '#b01e44']], '0 0 1 0')}</defs>
      ${oval(410, 806, 100, 16, '#8a4a2a', `opacity=".5" filter="${u('b')}"`)}
      ${tower(382, 676, 56, 100)}${tower(336, 724, 44, 80)}${tower(440, 724, 44, 80)}${box(366, 752, 90, 54, u('cs'))}${path(loop(4, i => `M${368 + i * 24} 742h14v14h-14Z`), '#ffd486')}
      ${path('M394 806V784A16 16 0 0 1 426 784V806Z', '#7a4020')}${oval(410, 706, 7, 10, '#8a4a22')}
      ${stroke('M410 662V612', '#7a4524', 6)}${path('M412 612Q436 604 460 620Q436 626 412 640Z', '#ff4a5e')}${path('M318 810Q410 782 502 810Q410 824 318 810Z', '#f3bd6c')}
      ${box(600, 780, 34, 104, u('po'), 8)}${box(848, 780, 34, 104, u('po'), 8)}${path('M576 888Q616 858 660 888ZM824 888Q864 858 908 888Z', '#f3bd6c')}
      ${path('M516 668L978 660L984 850L522 858Z', '#5a2c1a', `opacity=".5" filter="${u('b')}"`)}
      ${path('M514 654Q514 642 526 642L966 636Q978 636 978 648L984 742H510Z', u('pl'))}${path('M508 746H982L976 830Q976 842 964 842L530 846Q518 846 518 834Z', u('pl'))}
      ${stroke('M524 648L966 642M518 752H972', '#ffe6bc', 6, 'opacity=".9"')}${stroke('M512 744H982', '#7a4524', 5, 'opacity=".6"')}
      ${stroke('M540 690Q600 682 640 692M850 716Q910 708 950 718M544 800Q600 808 650 798M860 792Q910 784 946 794', '#a5642e', 4, 'opacity=".4"')}
      ${[[534, 664], [958, 658], [536, 826], [956, 822]].map(([x, y]) => `<circle cx="${x}" cy="${y}" r="7" fill="#7a4524"/>`).join('')}
      ${stroke('M40 800Q70 730 106 796', '#ffe0d0', 7)}${path('M30 800H116L104 868Q73 880 42 868Z', u('bk'))}${oval(73, 800, 43, 11, '#ffd07a')}${path('M34 800Q74 770 112 800Z', '#f6bd66')}${stroke('M46 826L52 858', '#ffc0b0', 6, 'opacity=".8"')}
      <g transform="translate(8 0) rotate(20 286 800)">${stroke('M286 730V800', '#ffb52a', 13)}${stroke('M270 728H302', '#ffcf4a', 14)}${path('M264 796H308V834Q308 862 286 868Q264 862 264 834Z', '#28b4e0')}${stroke('M274 806V836', '#c0f2ff', 6, 'opacity=".8"')}</g>${path('M240 872Q278 836 324 868Q284 884 240 872Z', '#f3bd6c')}`;
  }),
  cast: [{ x: 14, y: 530, size: 330, mood: 'happy' }],
  text: [
    { x: 456, y: 120, w: 524, h: 350, hint: 'What is coming', align: 'middle', max: 104 },
    { x: 538, y: 662, w: 418, h: 162, hint: 'What I built', look: 'sign', color: '#4a2412', align: 'middle', max: 70 },
  ],
  ideas: [
    ['The electricity bill', 'My plans this month'],
    ['412 unread messages', 'My quiet morning'],
    ['Summer heat', 'My cooling setup'],
    ['A surprise restart', 'My 99 day streak'],
    ['One loose cable', 'My perfect setup'],
    ['My Orien, hungry', 'My last Rays'],
  ],
};

const threeAm: Template = {
  id: 'group-chat-3am', name: '3 AM', w: 1000, h: 900,
  back: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    return `<defs>${blur(id + 'b', 16)}${line(id + 'wall', [[0, '#070b2a'], [1, '#141f5c']])}${line(id + 'sky', [[0, '#24409e'], [1, '#7f9cf0']])}
      ${round(id + 'moon', [[0, '#ffffff'], [1, '#cfe0ff']], '.4 .35 .7')}${round(id + 'halo', [[0, '#a8c6ff', .6], [1, '#6a90ff', 0]])}
      ${line(id + 'hb', [[0, '#3a4aa8'], [.5, '#26327e'], [1, '#141b50']])}${round(id + 'lit', [[0, '#6ad8ff', .75], [.5, '#3a90e8', .3], [1, '#2a60d0', 0]])}
      ${line(id + 'pil', [[0, '#7c90dc'], [.5, '#a8c4f8'], [1, '#d8f6ff']])}${round(id + 'ck', [[0, '#fffbe0'], [.6, '#ffd98a'], [1, '#ffae48']])}${round(id + 'am', [[0, '#ffb04a', .7], [1, '#ff8a3a', 0]])}
      ${line(id + 'tb', [[0, '#2c2f78'], [1, '#0e1138']])}<clipPath id="${id}w">${box(818, 206, 152, 236, '#000', 16)}</clipPath></defs>
      ${box(0, 0, 1000, 900, u('wall'))}${path(loop(9, i => `M${i * 124 - 4} 0h8v900h-8Z`), '#3a52b8', 'opacity=".12"')}
      ${oval(894, 320, 230, 260, u('halo'), 'opacity=".6"')}${box(802, 190, 184, 268, '#33449c', 26)}
      <g clip-path="${u('w')}">${box(810, 200, 170, 250, u('sky'))}${oval(900, 288, 110, 110, u('halo'))}<circle cx="904" cy="286" r="42" fill="${u('moon')}"/>${oval(892, 276, 9, 7, '#a9c0f0', 'opacity=".7"')}${oval(914, 300, 12, 9, '#a9c0f0', 'opacity=".7"')}
        ${stroke('M838 236h0M850 330h0M948 226h0M952 352h0M836 384h0', '#fff', 7)}${path('M800 430Q830 384 868 408Q900 370 936 402Q960 390 990 420V460H800Z', '#c0d0ff', 'opacity=".6"')}</g>
      ${box(889, 206, 9, 236, '#33449c')}${box(818, 336, 152, 9, '#33449c')}${box(790, 452, 208, 18, '#5468c8', 9)}${box(798, 453, 192, 5, '#c4d4ff', 3, 'opacity=".7"')}
      ${oval(104, 420, 240, 230, u('am'))}
      ${box(-20, 536, 230, 380, u('tb'))}${box(-20, 520, 246, 26, '#4a4ea6', 13)}${box(0, 521, 196, 6, '#ffcf8a', 3, 'opacity=".8"')}${box(16, 566, 164, 74, '#1b1e58', 12)}<circle cx="98" cy="602" r="9" fill="#ffb868"/>
      ${stroke('M66 494L52 522M142 494L156 522', '#a84a3a', 14)}${stroke('M104 346V328', '#a84a3a', 12)}
      <circle cx="62" cy="364" r="25" fill="#ff8a4a"/><circle cx="146" cy="364" r="25" fill="#e8663a"/><circle cx="104" cy="434" r="82" fill="#e0603a"/><circle cx="104" cy="434" r="78" fill="none" stroke="#ffc07a" stroke-width="5" opacity=".8"/><circle cx="104" cy="434" r="65" fill="${u('ck')}"/>
      ${loop(12, i => `<circle cx="${104 + 53 * Math.sin(i * Math.PI / 6)}" cy="${434 - 53 * Math.cos(i * Math.PI / 6)}" r="${i % 3 ? 3 : 6}" fill="#8a3a24"/>`)}
      ${stroke('M104 434V390', '#5a2018', 8)}${stroke('M104 434H136', '#5a2018', 11)}<circle cx="104" cy="434" r="8" fill="#5a2018"/>
      ${path('M212 900V330Q212 262 284 248Q500 176 716 248Q788 262 788 330V900Z', '#0a0e34', `opacity=".7" filter="${u('b')}"`)}
      ${path('M222 900V322Q222 258 290 242Q500 178 710 242Q778 258 778 322V900Z', u('hb'))}${stroke('M226 520V324Q226 262 292 246Q500 182 708 246Q774 262 774 324V520', '#8fa6ff', 7, 'opacity=".7"')}
      ${path('M254 900V336Q254 286 304 272Q500 214 696 272Q746 286 746 336V900Z', '#1b2566', 'opacity=".55"')}
      ${oval(500, 470, 330, 270, u('lit'))}
      ${path('M250 600Q216 440 290 424Q500 384 710 424Q784 440 750 600Z', u('pil'))}${stroke('M292 434Q500 394 708 434', '#dcecff', 7, 'opacity=".6"')}
      ${oval(500, 520, 176, 74, '#2a3c98', `opacity=".5" filter="${u('b')}"`)}`;
  }),
  front: tidy(id => {
    const u = (n: string) => `url(#${id}${n})`;
    return `<defs>${line(id + 'q', [[0, '#3f62d8'], [.4, '#2a3fa4'], [1, '#121a58']])}${line(id + 'fold', [[0, '#e6faff'], [1, '#7fa4ec']])}${round(id + 'up', [[0, '#c4fbff', .85], [.45, '#5ad4ff', .42], [1, '#4ab8ff', 0]])}
      ${line(id + 'scr', [[0, '#ffffff'], [1, '#9af2ff']])}${round(id + 'sh', [[0, '#050a30', 0], [.6, '#050a30', 0], [1, '#050a30', .75]], '.5 .3 .75')}</defs>
      ${oval(500, 610, 290, 230, u('up'))}
      ${path('M-30 910C0 770 84 640 214 590Q360 540 500 540T786 590C916 640 1000 770 1030 910Z', u('q'))}
      ${loop(6, i => stroke(`M${290 + i * 84} 600Q${200 + i * 120} 740 ${110 + i * 156} 900`, '#0d1550', 7, 'opacity=".3"'))}${stroke('M70 740Q500 670 930 740M16 836Q500 770 984 836', '#0d1550', 7, 'opacity=".3"')}
      ${path('M-30 910C0 770 84 640 214 590Q360 540 500 540T786 590C916 640 1000 770 1030 910Z', u('sh'))}
      ${path('M190 640Q168 586 226 566Q360 526 500 526T774 566Q832 586 810 640Q700 590 500 590T190 640Z', u('fold'))}${stroke('M216 584Q360 540 500 540T784 584', '#fff', 7, 'opacity=".85"')}
      ${oval(500, 664, 250, 74, u('up'))}
      ${path('M392 704Q500 736 608 704L600 724Q500 748 400 724Z', '#0a1040', 'opacity=".5"')}
      ${path('M432 618H568Q580 618 583 630L600 700Q602 716 588 716H412Q398 716 400 700L417 630Q420 618 432 618Z', '#0b1036')}${path('M436 625H564Q572 625 574 634L589 694Q591 705 581 705H419Q409 705 411 694L426 634Q428 625 436 625Z', u('scr'))}
      ${box(438, 636, 62, 14, '#4a90ff', 7)}${box(492, 657, 74, 15, '#ff9a4a', 7)}${box(426, 680, 84, 16, '#4a90ff', 8)}`;
  }),
  cast: [{ x: 264, y: 190, size: 472, mood: 'wow' }],
  text: [
    { x: 30, y: 18, w: 940, h: 160, hint: 'Going to sleep now', align: 'top', max: 88 },
    { x: 30, y: 730, w: 940, h: 152, hint: 'One new message', align: 'bottom', max: 88 },
  ],
  ideas: [
    ['Said good night at 10', 'Group chat found a new fan curve'],
    ['One quick look at my shares', 'Three hours later'],
    ['The rig went quiet', 'Now I cannot sleep'],
    ['Nobody:', 'Me: who else is up for the checkpoint?'],
    ['Almost lost my streak', 'By four minutes'],
    ['147 unread messages', 'All about one fan'],
  ],
};

export const scenes: Template[] = [bigWave, threeAm];
