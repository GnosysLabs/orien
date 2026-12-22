import type { Template } from './meme.ts';
import { scenes as a } from './scenesA.ts';
import { scenes as b } from './scenesB.ts';
import { scenes as c } from './scenesC.ts';
import { scenes as d } from './scenesD.ts';

const all = [...a, ...b, ...c, ...d];
const order = ['nope-yep', 'rig-on-fire', 'one-more-block', 'the-talk', 'two-doors', 'do-not-touch', 'group-chat-3am', 'level-up',
  'free-heating', 'evil-plan', 'moon-launch', 'snack-time', 'big-speech', 'expectation-reality', 'rainy-window', 'just-me'];
/** Every template, in the picker's order. Those without words need no translation at all. */
export const templates: Template[] = [...all].sort((x, y) => order.indexOf(x.id) - order.indexOf(y.id));
export const template = (id: string) => templates.find(t => t.id === id) ?? templates[0]!;
