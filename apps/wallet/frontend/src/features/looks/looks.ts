// The Rays shop's art. The server knows only item ids, slots and prices;
// everything drawn lives here. An id this app doesn't know draws nothing,
// so a newer catalog never breaks an older app. Styles: looks.css, loaded with base.css.
import type { Look, Slot } from '../../services/community.ts';

export type Item = {
  id: string; slot: Slot; label: string; group: string; price: number;
  /** Name: a colour or a gradient (CSS), moving when shimmer. */
  color?: string; gradient?: string; shimmer?: boolean;
  /** Frame and bubble: the drawing and its colour. */
  art?: string; tone?: string;
  /** Star sign. */
  sign?: string; dates?: string;
};

const solid = (key: string, label: string, color: string): Item =>
  ({ id: 'name-' + key, slot: 'name', label, group: 'Solid', price: 60, color });
const blend = (key: string, label: string, ...stops: string[]): Item =>
  ({ id: 'name-' + key, slot: 'name', label, group: 'Gradient', price: 150, gradient: `linear-gradient(90deg,${stops.join(',')})` });
const shimmer = (key: string, label: string, ...stops: string[]): Item =>
  ({ id: 'name-' + key, slot: 'name', label, group: 'Shimmer', price: 400, gradient: `linear-gradient(90deg,${stops.join(',')})`, shimmer: true });
const frame = (key: string, label: string, art: string, tone: string, group: string, price: number): Item =>
  ({ id: 'frame-' + key, slot: 'frame', label, art, tone, group, price });
const bubble = (key: string, label: string, art: string, tone: string, group: string, price: number): Item =>
  ({ id: 'bubble-' + key, slot: 'bubble', label, art, tone, group, price });
const FIRE = '#ffab6b', EARTH = '#b9e07a', AIR = '#aab4ff', WATER = '#5fe3dc';
const sign = (key: string, label: string, tone: string, dates: string): Item =>
  ({ id: 'sign-' + key, slot: 'emblem', label, sign: key, tone, dates, group: 'Star signs', price: 100 });

export const items: Item[] = [
  solid('ember', 'Ember', '#ff9f5a'), solid('sunrise', 'Sunrise', '#ffd166'), solid('mint', 'Mint', '#69efab'),
  solid('lagoon', 'Lagoon', '#44e0d8'), solid('sky', 'Sky', '#7cc7ff'), solid('iris', 'Iris', '#a3adff'),
  solid('orchid', 'Orchid', '#d9a1ff'), solid('rose', 'Rose', '#ff94bd'), solid('coral', 'Coral', '#ff8170'),
  solid('pearl', 'Pearl', '#f4f7ea'), solid('sage', 'Sage', '#b9d99a'), solid('sand', 'Sand', '#e8cf9e'),
  blend('dawn', 'Dawn', '#ffbd50', '#ff6f91'), blend('lagoon-glass', 'Lagoon glass', '#44e0d8', '#7cc7ff'),
  blend('grove', 'Grove', '#c6fa61', '#53eca6'), blend('dusk', 'Dusk', '#a3adff', '#ff94bd'),
  blend('solar', 'Solar', '#ffe16b', '#ff8a3d'), blend('glacier', 'Glacier', '#effcff', '#7fd3ff'),
  blend('bloom', 'Bloom', '#ff9ad5', '#ffd27a'), blend('nebula', 'Nebula', '#8a7dff', '#3fd6ff', '#d9a1ff'),
  shimmer('aurora', 'Aurora', '#53eca6', '#44e0d8', '#a3adff', '#d9a1ff', '#53eca6'),
  shimmer('ember-shimmer', 'Ember shimmer', '#ffd166', '#ff8a3d', '#ff4f6d', '#ff8a3d', '#ffd166'),
  shimmer('prism', 'Prism', '#ff6f91', '#ffbd50', '#c6fa61', '#44e0d8', '#a3adff', '#ff6f91'),

  frame('sunlight', 'Sunlight ring', 'ring', '#ffbd50', 'Ring', 80), frame('mint', 'Mint ring', 'ring', '#69efab', 'Ring', 80),
  frame('iris', 'Iris ring', 'ring', '#a3adff', 'Ring', 80), frame('rose', 'Rose ring', 'ring', '#ff94bd', 'Ring', 80),
  frame('hexagon', 'Hexagon', 'hex', 'linear-gradient(135deg,#ffbd50,#ff6f91)', 'Angular', 150),
  frame('notched', 'Notched', 'notch', 'linear-gradient(135deg,#c6fa61,#44e0d8)', 'Angular', 150),
  frame('orbit', 'Orbiting ray', 'orbit', '#ffbd50', 'Glow', 250), frame('flare', 'Solar flare', 'flare', '#ffbd50', 'Glow', 250),
  frame('eclipse', 'Eclipse', 'eclipse', '#ffd27a', 'Animated', 400), frame('prism', 'Prism spin', 'prism', '#fff', 'Animated', 400),

  bubble('grove', 'Grove tint', 'tint', '#8bd450', 'Tint', 100), bubble('lagoon', 'Lagoon tint', 'tint', '#44e0d8', 'Tint', 100),
  bubble('ember', 'Ember tint', 'tint', '#ff8a3d', 'Tint', 100), bubble('iris', 'Iris tint', 'tint', '#8f9bff', 'Tint', 100),
  bubble('edge', 'Edge-lit', 'edge', '#c6fa61', 'Edge and pattern', 200), bubble('halo', 'Halo', 'edge', '#ff94bd', 'Edge and pattern', 200),
  bubble('graph', 'Graph paper', 'graph', '#c6fa61', 'Edge and pattern', 200), bubble('lines', 'Ray lines', 'lines', '#ffbd50', 'Edge and pattern', 200),
  bubble('sweep', 'Light sweep', 'sweep', '#c6fa61', 'Light sweep', 400), bubble('sunrise', 'Sunrise sweep', 'sweep', '#ffbd50', 'Light sweep', 400),

  sign('aries', 'Aries', FIRE, '21 Mar to 19 Apr'), sign('taurus', 'Taurus', EARTH, '20 Apr to 20 May'),
  sign('gemini', 'Gemini', AIR, '21 May to 20 Jun'), sign('cancer', 'Cancer', WATER, '21 Jun to 22 Jul'),
  sign('leo', 'Leo', FIRE, '23 Jul to 22 Aug'), sign('virgo', 'Virgo', EARTH, '23 Aug to 22 Sep'),
  sign('libra', 'Libra', AIR, '23 Sep to 22 Oct'), sign('scorpio', 'Scorpio', WATER, '23 Oct to 21 Nov'),
  sign('sagittarius', 'Sagittarius', FIRE, '22 Nov to 21 Dec'), sign('capricorn', 'Capricorn', EARTH, '22 Dec to 19 Jan'),
  sign('aquarius', 'Aquarius', AIR, '20 Jan to 18 Feb'), sign('pisces', 'Pisces', WATER, '19 Feb to 20 Mar'),
];
export const byId = new Map(items.map(item => [item.id, item]));
export const slots: { slot: Slot; label: string }[] = [
  { slot: 'name', label: 'Names' }, { slot: 'frame', label: 'Frames' },
  { slot: 'bubble', label: 'Bubbles' }, { slot: 'emblem', label: 'Star signs' },
];
export const slotName: Record<Slot, string> = { name: 'Name colour', frame: 'Frame', bubble: 'Bubble', emblem: 'Star sign' };

const known = (id: string | null | undefined, slot: Slot) => {
  const item = id ? byId.get(id) : undefined;
  return item?.slot === slot ? item : undefined;
};

/** Paints a name: `use:named={look?.name}` on the element holding it. */
export function named(node: HTMLElement, id: string | null | undefined) {
  function paint(id: string | null | undefined) {
    const item = known(id, 'name');
    node.classList.toggle('look-name', !!item);
    node.classList.toggle('look-shimmer', !!item?.shimmer);
    node.classList.toggle('look-gradient', !!item?.gradient);
    // Inline, so the page's own name colours never win over a bought one.
    const style = node.style;
    style.color = item ? (item.gradient ? 'transparent' : item.color!) : '';
    style.backgroundImage = item?.gradient ?? '';
    style.backgroundClip = style.webkitBackgroundClip = item?.gradient ? 'text' : '';
    style.textShadow = item?.gradient ? 'none' : '';
  }
  paint(id);
  return { update: paint, destroy: () => paint(null) };
}

/** The frame drawn around an avatar, if any. */
export const frameOf = (look?: Look | null) => known(look?.frame, 'frame');
/** The skin of someone's chat bubbles: classes and style for the bubble. */
export function bubbleOf(look?: Look | null) {
  const item = known(look?.bubble, 'bubble');
  return item ? { class: 'look-bubble look-' + item.art, style: '--look-tone:' + item.tone } : undefined;
}
export const emblemOf = (look?: Look | null) => known(look?.emblem, 'emblem');

/** One look over another: `on` wins where it says anything, null takes a slot off. */
export function wear(base: Look | null | undefined, on: Partial<Record<Slot, string | null>>): Look {
  const look: Look = { ...(base ?? {}) };
  for (const [slot, id] of Object.entries(on) as [Slot, string | null | undefined][]) if (id !== undefined) look[slot] = id;
  return look;
}
