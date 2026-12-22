import type { Meme, Template } from './meme.ts';
import { scenes as a } from './scenesA.ts';
import { scenes as b } from './scenesB.ts';
import { scenes as c } from './scenesC.ts';
import { scenes as d } from './scenesD.ts';
import { scenes as e } from './scenesE.ts';
import { scenes as g } from './scenesF.ts';

const all = [...a, ...b, ...c, ...d, ...e, ...g];
const order = ['breaking-news', 'nope-yep', 'the-trap', 'rig-on-fire', 'big-wave', 'the-talk', 'two-doors', 'group-chat-3am', 'free-heating',
  'level-up', 'evil-plan', 'moon-launch', 'big-speech', 'expectation-reality', 'rainy-window', 'just-me'];
/** Every template, in the picker's order. Each has places for words, so no two memes need be the same. */
export const templates: Template[] = [...all].sort((x, y) => order.indexOf(x.id) - order.indexOf(y.id));
export const template = (id: string) => templates.find(t => t.id === id) ?? templates[0]!;
/** Whether this app can draw it. A scene from a newer app shows its captions as plain words instead. */
export const drawable = (meme?: Meme | null): meme is Meme =>
  !!meme?.actors?.length && templates.some(t => t.id === meme.template && t.text.length === meme.words.length);
