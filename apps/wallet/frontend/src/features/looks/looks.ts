// The Rays shop's art. The server knows only item ids, slots and prices;
// everything drawn lives here. An id this app doesn't know draws nothing,
// so a newer catalog never breaks an older app. Styles: looks.css, loaded with base.css.
import type { Look, Slot } from '../../services/community.ts';
import { track, untrack } from './fit.ts';
import type { SendEffect } from './sendEffects.ts';

export type Item = {
  id: string; slot: Slot; label: string; group: string; price: number;
  /** Name: a colour or a gradient (CSS), moving when shimmer, or a moving effect. */
  color?: string; gradient?: string; shimmer?: boolean; fx?: string;
  /** Font: the family, and how much to grow or shrink it to sit with the others. */
  font?: string; scale?: number;
  /** Frame and bubble: the drawing and its colours. A shaped frame replaces the round face. */
  art?: string; tone?: string; tone2?: string; shaped?: boolean;
  /** A frame whose art (ears, hats, wings, tails) reaches well past the face: up to 44% of its size. */
  reach?: boolean;
  /** Emblem: the drawing, and the dates of a star sign (month, day, month, day). */
  glyph?: string; dates?: [number, number, number, number];
  /** Profile effect. */
  effect?: string;
  /** An Orien's outfit piece: its drawing in pets/outfits.ts, by the same id. */
  outfit?: string;
  /** Send effect: played across a chat when a message lands (sendEffects.ts). Kept, never worn. */
  send?: SendEffect;
  /** A lucky wheel or red envelope skin: its paint in skins.ts, by this key. */
  skin?: string;
  /** A sticker pack: whose stickers it unlocks (pets/stickers.ts). Kept for good and sent in chats, never worn. */
  stickers?: 'orien';
};

const solid = (key: string, label: string, color: string): Item =>
  ({ id: 'name-' + key, slot: 'name', label, group: 'Solid', price: 60, color });
const blend = (key: string, label: string, ...stops: string[]): Item =>
  ({ id: 'name-' + key, slot: 'name', label, group: 'Gradient', price: 150, gradient: `linear-gradient(90deg,${stops.join(',')})` });
const shimmer = (key: string, label: string, ...stops: string[]): Item =>
  ({ id: 'name-' + key, slot: 'name', label, group: 'Shimmer', price: 400, gradient: `linear-gradient(90deg,${stops.join(',')})`, shimmer: true });
// Metal: a polished gradient with a glint that passes over it.
const metal = (key: string, label: string, ...stops: string[]): Item =>
  ({ id: 'name-' + key, slot: 'name', label, group: 'Metal', price: 300, fx: 'metal',
    gradient: `linear-gradient(105deg,#fff0 42%,#fffe 50%,#fff0 58%),linear-gradient(180deg,${stops.join(',')})` });
const neon = (key: string, label: string, color: string): Item =>
  ({ id: 'name-' + key, slot: 'name', label, group: 'Neon', price: 500, color, fx: 'neon' });
const living = (key: string, label: string, fx: string, gradient?: string, color?: string): Item =>
  ({ id: 'name-' + key, slot: 'name', label, group: 'Animated', price: 600, fx, gradient, color });
const font = (key: string, label: string, group: string, family: string, scale = 1): Item =>
  ({ id: 'font-' + key, slot: 'font', label, group, price: 200, font: `"Orien ${family}"`, scale });
const size = (key: string, label: string, scale: number, price: number): Item =>
  ({ id: 'size-' + key, slot: 'size', label, group: 'Size', price, scale });
const frame = (key: string, label: string, art: string, tone: string, group: string, price: number, shaped = false): Item =>
  ({ id: 'frame-' + key, slot: 'frame', label, art, tone, group, price, shaped });
// Character frames (frames.css): their art is named like the item.
const character = (key: string, label: string, tone: string, group: string, price: number): Item =>
  ({ ...frame(key, label, key, tone, group, price), reach: true });
const ring = (key: string, label: string, tone: string) => frame(key, label, 'ring', tone, 'Ring', 80);
const duo = (key: string, label: string, tone: string) => frame(key, label, 'ring', tone, 'Gradient ring', 120);
const shape = (key: string, label: string, art: string, tone: string) => frame(key, label, art, tone, 'Angular', 150, true);
const bubble = (key: string, label: string, art: string, tone: string, group: string, price: number, tone2?: string): Item =>
  ({ id: 'bubble-' + key, slot: 'bubble', label, art, tone, tone2, group, price });
const FIRE = '#ffab6b', EARTH = '#b9e07a', AIR = '#aab4ff', WATER = '#5fe3dc';
const sign = (key: string, label: string, tone: string, dates: Item['dates']): Item =>
  ({ id: 'sign-' + key, slot: 'emblem', label, glyph: key, tone, dates, group: 'Star signs', price: 100 });
const emblem = (prefix: string, key: string, label: string, tone: string, group: string, price: number): Item =>
  ({ id: prefix + '-' + key, slot: 'emblem', label, glyph: key, tone, group, price });
const effect = (key: string, label: string, group: string, price: number): Item =>
  ({ id: 'effect-' + key, slot: 'effect', label, effect: key, group, price });
// Send effects: bought once and kept, then picked for a message as it is sent.
const sending = (key: SendEffect, label: string): Item =>
  ({ id: 'send-' + key, slot: 'send', label, group: 'Send effects', price: 150, send: key });
// Outfits for an Orien (the AI pet), drawn on it by pets/outfits.ts.
const wears = (slot: 'hat' | 'face' | 'neck' | 'back' | 'aura', key: string, label: string, group: string, price: number): Item =>
  ({ id: slot + '-' + key, slot, label, group, price, outfit: slot + '-' + key });
// Skins for the lucky wheel you spin and the red envelopes you send (skins.ts).
const wheel = (key: string, label: string, group: string, price: number): Item =>
  ({ id: 'wheel-' + key, slot: 'wheel', label, group, price, skin: key });
const envelope = (key: string, label: string, group: string, price: number): Item =>
  ({ id: 'envelope-' + key, slot: 'envelope', label, group, price, skin: key });

export const items: Item[] = [
  solid('ember', 'Ember', '#ff9f5a'), solid('sunrise', 'Sunrise', '#ffd166'), solid('mint', 'Mint', '#69efab'),
  solid('lagoon', 'Lagoon', '#44e0d8'), solid('sky', 'Sky', '#7cc7ff'), solid('iris', 'Iris', '#a3adff'),
  solid('orchid', 'Orchid', '#d9a1ff'), solid('rose', 'Rose', '#ff94bd'), solid('coral', 'Coral', '#ff8170'),
  solid('pearl', 'Pearl', '#f4f7ea'), solid('sage', 'Sage', '#b9d99a'), solid('sand', 'Sand', '#e8cf9e'),
  solid('lime', 'Lime', '#c6fa61'), solid('gold', 'Gold', '#ffd84d'), solid('peach', 'Peach', '#ffb38a'),
  solid('lilac', 'Lilac', '#c4b5ff'), solid('ice', 'Ice', '#bff3ff'), solid('cherry', 'Cherry', '#ff5f7e'),
  solid('jade', 'Jade', '#3ddc97'), solid('cobalt', 'Cobalt', '#6f9bff'),
  blend('dawn', 'Dawn', '#ffbd50', '#ff6f91'), blend('lagoon-glass', 'Lagoon glass', '#44e0d8', '#7cc7ff'),
  blend('grove', 'Grove', '#c6fa61', '#53eca6'), blend('dusk', 'Dusk', '#a3adff', '#ff94bd'),
  blend('solar', 'Solar', '#ffe16b', '#ff8a3d'), blend('glacier', 'Glacier', '#effcff', '#7fd3ff'),
  blend('bloom', 'Bloom', '#ff9ad5', '#ffd27a'), blend('nebula', 'Nebula', '#8a7dff', '#3fd6ff', '#d9a1ff'),
  blend('sunset', 'Sunset', '#ffbd50', '#ff6f91', '#a36bff'), blend('tropic', 'Tropic', '#ffe16b', '#44e0d8'),
  blend('candy', 'Candy', '#ff94bd', '#a3adff'), blend('citrus', 'Citrus', '#c6fa61', '#ffd166'),
  blend('deep-sea', 'Deep sea', '#3fd6ff', '#6f7bff'), blend('peach-fizz', 'Peach fizz', '#ffb38a', '#ff94bd'),
  blend('mojito', 'Mojito', '#effcff', '#69efab'), blend('twilight', 'Twilight', '#ff94bd', '#8a7dff', '#3fd6ff'),
  metal('gold-leaf', 'Gold leaf', '#fff3c4', '#ffd166', '#c98a1b', '#ffe7a0'),
  metal('chrome', 'Chrome', '#ffffff', '#c9d3dc', '#7d8a96', '#eef3f7'),
  metal('rose-gold', 'Rose gold', '#ffe3dc', '#f4a99a', '#b86b62', '#ffd2c7'),
  metal('copper', 'Copper', '#ffd6b0', '#e48a4c', '#9a4a20', '#ffc08f'),
  shimmer('aurora', 'Aurora', '#53eca6', '#44e0d8', '#a3adff', '#d9a1ff', '#53eca6'),
  shimmer('ember-shimmer', 'Ember shimmer', '#ffd166', '#ff8a3d', '#ff4f6d', '#ff8a3d', '#ffd166'),
  shimmer('prism', 'Prism', '#ff6f91', '#ffbd50', '#c6fa61', '#44e0d8', '#a3adff', '#ff6f91'),
  shimmer('ocean', 'Ocean shimmer', '#3fd6ff', '#6f7bff', '#44e0d8', '#effcff', '#3fd6ff'),
  shimmer('candy-shimmer', 'Candy shimmer', '#ff94bd', '#ffd27a', '#a3adff', '#ff94bd'),
  shimmer('toxic', 'Toxic shimmer', '#c6fa61', '#3ddc97', '#effcff', '#c6fa61'),
  neon('neon-pink', 'Neon pink', '#ff6fb5'), neon('neon-lime', 'Neon lime', '#d4ff6b'), neon('neon-cyan', 'Neon cyan', '#6ff6ff'),
  living('glitch', 'Glitch', 'glitch', undefined, '#f4f7ea'),
  living('inferno', 'Inferno', 'inferno', 'linear-gradient(0deg,#ff3d3d,#ff8a3d,#ffd166,#fff6cf,#ffd166,#ff8a3d,#ff3d3d)'),
  living('plasma', 'Plasma', 'plasma', 'linear-gradient(90deg,#ff4fd8,#8a7dff,#3fd6ff,#8a7dff,#ff4fd8)'),
  living('holo', 'Holo', 'holo', 'linear-gradient(115deg,#ffd6f5,#c9f7ff,#e3ffc9,#fff0c2,#e8d6ff,#ffd6f5)'),
  living('starlight', 'Starlight', 'starlight', 'linear-gradient(105deg,#fff0 40%,#fff 50%,#fff0 60%),linear-gradient(90deg,#ffe7a8,#fff8e1,#cfe0ff,#ffe7a8)'),

  font('orbitron', 'Orbitron', 'Tech', 'Orbitron', .9), font('audiowide', 'Audiowide', 'Tech', 'Audiowide', .95),
  font('michroma', 'Michroma', 'Tech', 'Michroma', .82), font('unbounded', 'Unbounded', 'Tech', 'Unbounded', .88),
  font('arcade', 'Arcade', 'Retro', 'Press Start', .66), font('terminal', 'Terminal', 'Retro', 'VT323', 1.3),
  font('bungee', 'Bungee', 'Retro', 'Bungee', .86), font('righteous', 'Righteous', 'Retro', 'Righteous', 1.02),
  font('mono', 'Space mono', 'Retro', 'Space Mono', .95),
  font('pacifico', 'Pacifico', 'Hand', 'Pacifico', .95), font('caveat', 'Caveat', 'Hand', 'Caveat', 1.3),
  font('graffiti', 'Graffiti', 'Hand', 'Sedgwick', 1.18),
  font('playfair', 'Playfair', 'Classic', 'Playfair', 1.08), font('cinzel', 'Cinzel', 'Classic', 'Cinzel', .98),
  font('fraktur', 'Fraktur', 'Classic', 'Fraktur', 1.16), font('glitch', 'Glitch type', 'Classic', 'Rubik Glitch', .98),
  size('larger', 'Larger name', 1.15, 200), size('largest', 'Largest name', 1.3, 500),

  ring('sunlight', 'Sunlight ring', '#ffbd50'), ring('mint', 'Mint ring', '#69efab'),
  ring('iris', 'Iris ring', '#a3adff'), ring('rose', 'Rose ring', '#ff94bd'),
  ring('sky', 'Sky ring', '#7cc7ff'), ring('coral', 'Coral ring', '#ff8170'), ring('lime', 'Lime ring', '#c6fa61'),
  ring('gold', 'Gold ring', 'linear-gradient(160deg,#fff3c4,#ffd166 30%,#b97b16 65%,#ffe7a0)'),
  ring('pearl', 'Pearl ring', 'linear-gradient(160deg,#fff,#e6e9f2 40%,#b9c0cf 70%,#fff)'), ring('orchid', 'Orchid ring', '#d9a1ff'),
  duo('dawn', 'Dawn ring', 'linear-gradient(135deg,#ffbd50,#ff6f91)'), duo('lagoon', 'Lagoon ring', 'linear-gradient(135deg,#44e0d8,#7cc7ff)'),
  duo('dusk', 'Dusk ring', 'linear-gradient(135deg,#a3adff,#ff94bd)'), duo('grove', 'Grove ring', 'linear-gradient(135deg,#c6fa61,#53eca6)'),
  duo('day-night', 'Day and night', 'conic-gradient(#ffd166 0 50%,#6f7bff 0)'), duo('mint-iris', 'Mint and iris', 'conic-gradient(from 90deg,#69efab 0 50%,#a3adff 0)'),
  frame('bezel', 'Bezel', 'bezel', '#e8ecef', 'Technical', 150), frame('segments', 'Segments', 'segments', '#c6fa61', 'Technical', 150),
  frame('crosshair', 'Crosshair', 'crosshair', '#ff8170', 'Technical', 150),
  shape('hexagon', 'Hexagon', 'hex', 'linear-gradient(135deg,#ffbd50,#ff6f91)'),
  shape('notched', 'Notched', 'notch', 'linear-gradient(135deg,#c6fa61,#44e0d8)'),
  shape('octagon', 'Octagon', 'octagon', 'linear-gradient(135deg,#7cc7ff,#a3adff)'),
  shape('diamond', 'Diamond', 'diamond', 'linear-gradient(135deg,#effcff,#44e0d8)'),
  shape('shield', 'Shield', 'shield', 'linear-gradient(180deg,#ffe16b,#ff8a3d)'),
  shape('seal', 'Seal', 'seal', 'linear-gradient(135deg,#ff94bd,#d9a1ff)'),
  frame('orbit', 'Orbiting ray', 'orbit', '#ffbd50', 'Glow', 250), frame('flare', 'Solar flare', 'flare', '#ffbd50', 'Glow', 250),
  frame('aurora', 'Aurora halo', 'aurora', '#53eca6', 'Glow', 250), frame('frost', 'Frost crown', 'frost', '#bff3ff', 'Glow', 250),
  frame('neon', 'Neon tube', 'neon', '#ff6fb5', 'Glow', 250), frame('toxic', 'Toxic', 'toxic', '#c6fa61', 'Glow', 250),
  frame('eclipse', 'Eclipse', 'eclipse', '#ffd27a', 'Animated', 400), frame('prism', 'Prism spin', 'prism', '#fff', 'Animated', 400),
  frame('binary', 'Binary stars', 'binary', '#bff3ff', 'Animated', 400), frame('pulsar', 'Pulsar', 'pulsar', '#7cc7ff', 'Animated', 400),
  frame('ringed', 'Ringed planet', 'ringed', '#ffd27a', 'Animated', 400), frame('halo', 'Halo', 'halo', '#ffe7a0', 'Animated', 400),
  frame('glitch', 'Glitch ring', 'glitch', '#f4f7ea', 'Animated', 400),
  frame('hex-prism', 'Hex prism', 'hexprism', '#fff', 'Animated', 400, true),
  // Characters: drawn in frames.css, art sitting on and around the head.
  character('bear', 'Bear ears', '#a8704a', 'Ears and horns', 250), character('cat', 'Cat ears', '#ff9fc0', 'Ears and horns', 300),
  character('bunny', 'Bunny ears', '#ffc2d6', 'Ears and horns', 300), character('fox', 'Fox ears', '#ff8a3d', 'Ears and horns', 300),
  character('alien', 'Antennae', '#6dff9c', 'Ears and horns', 300), character('antlers', 'Antlers', '#e8d6b0', 'Ears and horns', 350),
  character('unicorn', 'Unicorn', '#d9c2ff', 'Ears and horns', 400),
  character('headphones', 'Headphones', '#5ff0e0', 'Headwear', 250), character('santa', 'Santa hat', '#e8323c', 'Headwear', 300),
  character('flowers', 'Flower crown', '#ffa8c5', 'Headwear', 300), character('laurel', 'Laurel wreath', '#ffd166', 'Headwear', 300),
  character('ninja', 'Ninja band', '#3a4a8a', 'Headwear', 300), character('witch', 'Witch hat', '#8a5cff', 'Headwear', 400),
  character('crown', 'Royal crown', '#ffd166', 'Headwear', 500),
  character('fairy', 'Fairy wings', '#d9a1ff', 'Wings', 400), character('bat', 'Bat wings', '#9a6bff', 'Wings', 400),
  character('angel', 'Angel', '#ffe7a8', 'Wings', 500),
  character('devil', 'Devil', '#ff3a1a', 'Mythic', 500), character('serpent', 'Ouroboros', '#2fd897', 'Mythic', 600),
  character('storm', 'Storm', '#6fb8ff', 'Mythic', 600),
  frame('black-hole', 'Black hole', 'blackhole', '#ffb347', 'Legendary', 800), frame('galaxy', 'Galaxy', 'galaxy', '#a36bff', 'Legendary', 800),
  frame('inferno', 'Inferno', 'inferno', '#ff8a3d', 'Legendary', 800), character('dragon', 'Dragon', '#2fe39a', 'Legendary', 800),
  character('phoenix', 'Phoenix', '#ff8a1f', 'Legendary', 800), frame('supernova', 'Supernova', 'supernova', '#fff', 'Legendary', 1000),

  bubble('grove', 'Grove tint', 'tint', '#8bd450', 'Tint', 100), bubble('lagoon', 'Lagoon tint', 'tint', '#44e0d8', 'Tint', 100),
  bubble('ember', 'Ember tint', 'tint', '#ff8a3d', 'Tint', 100), bubble('iris', 'Iris tint', 'tint', '#8f9bff', 'Tint', 100),
  bubble('rose', 'Rose tint', 'tint', '#ff6fa5', 'Tint', 100), bubble('sky', 'Sky tint', 'tint', '#4fb2ff', 'Tint', 100),
  bubble('gold', 'Gold tint', 'tint', '#ffc53d', 'Tint', 100), bubble('orchid', 'Orchid tint', 'tint', '#c77dff', 'Tint', 100),
  bubble('coral', 'Coral tint', 'tint', '#ff6a55', 'Tint', 100), bubble('slate', 'Slate tint', 'tint', '#9aa7b8', 'Tint', 100),
  bubble('dawn', 'Dawn', 'duo', '#ffbd50', 'Gradient', 150, '#ff6f91'), bubble('lagoon-glass', 'Lagoon glass', 'duo', '#44e0d8', 'Gradient', 150, '#6f9bff'),
  bubble('dusk', 'Dusk', 'duo', '#a3adff', 'Gradient', 150, '#ff94bd'), bubble('grove-glow', 'Grove glow', 'duo', '#c6fa61', 'Gradient', 150, '#44e0d8'),
  bubble('sunset', 'Sunset', 'duo', '#ff8a3d', 'Gradient', 150, '#a36bff'), bubble('mint-ice', 'Mint ice', 'duo', '#69efab', 'Gradient', 150, '#bff3ff'),
  bubble('edge', 'Edge-lit', 'edge', '#c6fa61', 'Edge and pattern', 200), bubble('halo', 'Halo', 'edge', '#ff94bd', 'Edge and pattern', 200),
  bubble('graph', 'Graph paper', 'graph', '#c6fa61', 'Edge and pattern', 200), bubble('lines', 'Ray lines', 'lines', '#ffbd50', 'Edge and pattern', 200),
  bubble('dots', 'Dots', 'dots', '#7cc7ff', 'Edge and pattern', 200), bubble('scanlines', 'Scanlines', 'scan', '#69efab', 'Edge and pattern', 200),
  bubble('zigzag', 'Zigzag', 'zigzag', '#ff94bd', 'Edge and pattern', 200), bubble('starfield', 'Starfield', 'stars', '#fff', 'Edge and pattern', 200),
  bubble('checker', 'Checker', 'checker', '#a3adff', 'Edge and pattern', 200),
  bubble('sweep', 'Light sweep', 'sweep', '#c6fa61', 'Animated', 400), bubble('sunrise', 'Sunrise sweep', 'sweep', '#ffbd50', 'Animated', 400),
  bubble('aurora', 'Aurora', 'borealis', '#53eca6', 'Animated', 400), bubble('neon', 'Neon edge', 'neonedge', '#ff6fb5', 'Animated', 400),
  bubble('rainbow', 'Rainbow edge', 'rainbow', '#fff', 'Animated', 400), bubble('twinkle', 'Twinkle', 'twinkle', '#fff', 'Animated', 400),
  bubble('data-rain', 'Data rain', 'rain', '#69efab', 'Animated', 400), bubble('lava', 'Lava', 'lava', '#ff6a2b', 'Animated', 400),
  bubble('galaxy', 'Galaxy', 'deepsky', '#a36bff', 'Legendary', 800), bubble('holo', 'Holo foil', 'holo', '#fff', 'Legendary', 800),
  bubble('gold-leaf', 'Gold leaf', 'goldleaf', '#ffd166', 'Legendary', 800),

  sign('aries', 'Aries', FIRE, [3, 21, 4, 19]), sign('taurus', 'Taurus', EARTH, [4, 20, 5, 20]),
  sign('gemini', 'Gemini', AIR, [5, 21, 6, 20]), sign('cancer', 'Cancer', WATER, [6, 21, 7, 22]),
  sign('leo', 'Leo', FIRE, [7, 23, 8, 22]), sign('virgo', 'Virgo', EARTH, [8, 23, 9, 22]),
  sign('libra', 'Libra', AIR, [9, 23, 10, 22]), sign('scorpio', 'Scorpio', WATER, [10, 23, 11, 21]),
  sign('sagittarius', 'Sagittarius', FIRE, [11, 22, 12, 21]), sign('capricorn', 'Capricorn', EARTH, [12, 22, 1, 19]),
  sign('aquarius', 'Aquarius', AIR, [1, 20, 2, 18]), sign('pisces', 'Pisces', WATER, [2, 19, 3, 20]),
  emblem('planet', 'sun', 'Sun', '#ffd166', 'Planets', 100), emblem('planet', 'moon', 'Moon', '#e6ecff', 'Planets', 100),
  emblem('planet', 'mercury', 'Mercury', '#c9d3dc', 'Planets', 100), emblem('planet', 'venus', 'Venus', '#ff94bd', 'Planets', 100),
  emblem('planet', 'mars', 'Mars', '#ff8170', 'Planets', 100), emblem('planet', 'jupiter', 'Jupiter', '#ffb38a', 'Planets', 100),
  emblem('planet', 'saturn', 'Saturn', '#e8cf9e', 'Planets', 100), emblem('planet', 'uranus', 'Uranus', '#7ff0e6', 'Planets', 100),
  emblem('planet', 'neptune', 'Neptune', '#7c9bff', 'Planets', 100), emblem('planet', 'pluto', 'Pluto', '#c4b5ff', 'Planets', 100),
  emblem('element', 'fire', 'Fire', FIRE, 'Elements', 80), emblem('element', 'water', 'Water', WATER, 'Elements', 80),
  emblem('element', 'air', 'Air', AIR, 'Elements', 80), emblem('element', 'earth', 'Earth', EARTH, 'Elements', 80),
  emblem('solid', 'tetrahedron', 'Tetrahedron', '#ffbd50', 'Sacred geometry', 150), emblem('solid', 'cube', 'Cube', '#c6fa61', 'Sacred geometry', 150),
  emblem('solid', 'octahedron', 'Octahedron', '#7cc7ff', 'Sacred geometry', 150), emblem('solid', 'dodecahedron', 'Dodecahedron', '#d9a1ff', 'Sacred geometry', 150),
  emblem('solid', 'icosahedron', 'Icosahedron', '#44e0d8', 'Sacred geometry', 150), emblem('solid', 'merkaba', 'Merkaba', '#ffd27a', 'Sacred geometry', 150),
  emblem('living', 'orbit', 'Orbit', '#7cc7ff', 'Animated', 300), emblem('living', 'pulsar', 'Pulsar', '#bff3ff', 'Animated', 300),
  emblem('living', 'comet', 'Comet', '#ffd27a', 'Animated', 300), emblem('living', 'eclipse', 'Eclipse', '#ffe7a8', 'Animated', 300),

  // Profile effects: drawn on a canvas by features/looks/fx (data rain by Rain.svelte).
  effect('snowfall', 'Snowfall', 'Drift', 300), effect('confetti', 'Confetti', 'Drift', 300), effect('petals', 'Petals', 'Drift', 300),
  effect('leaves', 'Autumn', 'Drift', 300), effect('bubbles', 'Bubbles', 'Drift', 350),
  effect('fireflies', 'Fireflies', 'Sparks', 400), effect('embers', 'Embers', 'Sparks', 400),
  effect('starfall', 'Starfall', 'Sparks', 400), effect('data-rain', 'Data rain', 'Sparks', 400),
  effect('gold-dust', 'Gold dust', 'Sparks', 400), effect('diamond-dust', 'Diamond dust', 'Sparks', 450),
  effect('wisps', 'Spirit wisps', 'Sparks', 450), effect('fireworks', 'Fireworks', 'Sparks', 500),
  effect('aurora', 'Aurora', 'Light', 500), effect('sunbeams', 'Sunbeams', 'Light', 500), effect('ray-shower', 'Ray shower', 'Light', 500),
  effect('caustics', 'Lagoon light', 'Light', 500), effect('nebula', 'Nebula', 'Light', 600), effect('neon-horizon', 'Neon horizon', 'Light', 600),
  effect('storm', 'Thunderstorm', 'Elements', 600), effect('hellfire', 'Hellfire', 'Elements', 600),
  effect('warp', 'Warp speed', 'Legendary', 800), effect('constellations', 'Constellations', 'Legendary', 800),
  effect('galaxy', 'Galaxy', 'Legendary', 900), effect('black-hole', 'Black hole', 'Legendary', 1000),

  sending('confetti', 'Confetti'), sending('starfall', 'Starfall'), sending('supernova', 'Supernova'),

  wears('hat', 'party', 'Party hat', 'Everyday', 80), wears('hat', 'beanie', 'Knit beanie', 'Everyday', 120),
  wears('hat', 'flowers', 'Flower crown', 'Dressy', 200), wears('hat', 'crown', 'Little crown', 'Dressy', 400),
  wears('hat', 'wizard', 'Wizard hat', 'Magic', 250), wears('hat', 'halo', 'Halo', 'Magic', 300),
  wears('face', 'glasses', 'Round glasses', 'Everyday', 100), wears('face', 'mask', 'Hero mask', 'Everyday', 120),
  wears('face', 'shades', 'Night shades', 'Everyday', 150), wears('face', 'stars', 'Star glasses', 'Dressy', 180),
  wears('face', 'monocle', 'Monocle', 'Dressy', 200), wears('face', 'visor', 'Future visor', 'Magic', 250),
  wears('neck', 'bow', 'Bow tie', 'Everyday', 80), wears('neck', 'scarf', 'Cozy scarf', 'Everyday', 100),
  wears('neck', 'bell', 'Bell collar', 'Everyday', 120), wears('neck', 'pearls', 'Pearls', 'Dressy', 200),
  wears('neck', 'pendant', 'Star pendant', 'Dressy', 250), wears('neck', 'medal', 'Miner’s medal', 'Dressy', 300),
  wears('back', 'backpack', 'Tourist backpack', 'Everyday', 150), wears('back', 'cape', 'Hero cape', 'Everyday', 300),
  wears('back', 'bat', 'Bat wings', 'Magic', 350), wears('back', 'fairy', 'Fairy wings', 'Magic', 400),
  wears('back', 'jetpack', 'Jetpack', 'Magic', 450), wears('back', 'feathers', 'Feather wings', 'Magic', 500),
  wears('aura', 'notes', 'Music notes', 'Everyday', 250), wears('aura', 'hearts', 'Orbiting hearts', 'Everyday', 250),
  wears('aura', 'sparkles', 'Sparkles', 'Magic', 300), wears('aura', 'moon', 'Pet moon', 'Magic', 350),
  wears('aura', 'blocks', 'Chain blocks', 'Magic', 400),

  wheel('pastel', 'Pastel', 'Colour', 200), wheel('jade', 'Jade', 'Colour', 200), wheel('midnight', 'Midnight', 'Colour', 250),
  wheel('neon', 'Neon', 'Glow', 300), wheel('chrome', 'Chrome', 'Metal', 400), wheel('galaxy', 'Galaxy', 'Legendary', 500),
  envelope('jade', 'Jade', 'Colour', 200), envelope('midnight', 'Midnight', 'Colour', 200), envelope('sakura', 'Sakura', 'Colour', 250),
  envelope('aurora', 'Aurora', 'Glow', 300), envelope('gold', 'Gold foil', 'Metal', 400), envelope('galaxy', 'Galaxy', 'Legendary', 500),
  { id: 'stickers-orien', slot: 'stickers', label: 'Orien sticker pack', group: 'Sticker packs', price: 300, stickers: 'orien' },
];
export const byId = new Map(items.map(item => [item.id, item]));
/** The shop's tabs: names gather colour, font and size. */
export const tabs: { label: string; slots: Slot[] }[] = [
  { label: 'Names', slots: ['name', 'font', 'size'] }, { label: 'Frames', slots: ['frame'] },
  { label: 'Bubbles', slots: ['bubble'] }, { label: 'Emblems', slots: ['emblem'] }, { label: 'Effects', slots: ['effect'] },
  { label: 'Send effects', slots: ['send'] },
  { label: 'Outfits', slots: ['hat', 'face', 'neck', 'back', 'aura'] },
  { label: 'Skins', slots: ['wheel', 'envelope'] },
  { label: 'Stickers', slots: ['stickers'] },
];
export const slots: Slot[] = tabs.flatMap(tab => tab.slots);
export const slotName: Record<Slot, string> = {
  name: 'Name colour', font: 'Name font', size: 'Name size', frame: 'Frame', bubble: 'Bubble', emblem: 'Emblem', effect: 'Profile effect',
  send: 'Send effect', hat: 'Hat', face: 'Face', neck: 'Neck', back: 'Back', aura: 'Aura',
  wheel: 'Lucky wheel', envelope: 'Red envelope', stickers: 'Stickers',
};
/** Send effects and sticker packs are kept, not worn: nothing is put on or taken off in their slot. */
export const kept = (slot: Slot) => slot === 'send' || slot === 'stickers';
/** Whether what sells in a slot is worn: never tried on, put on or taken off when it isn't. */
export const wearable = (slot: Slot) => !kept(slot);
/** Every word above that people read. Each language pack has them all
 *  (src/locales/looks); the shop shows them through display().lookName. */
export const lookWords = [...new Set([
  'All', ...tabs.map(tab => tab.label), ...Object.values(slotName), ...items.flatMap(item => [item.group, item.label]),
])];

/** A star sign's dates, written the way the language writes a day of the year. */
export function signDates(item: Item, language: string, format: (key: '{0} to {1}', ...values: string[]) => string) {
  if (!item.dates) return '';
  const [m1, d1, m2, d2] = item.dates;
  // English keeps the day first, as the shop always wrote it.
  const day = new Intl.DateTimeFormat(language === 'en' ? 'en-GB' : language, { month: 'short', day: 'numeric', timeZone: 'UTC' });
  return format('{0} to {1}', day.format(Date.UTC(2001, m1 - 1, d1)), day.format(Date.UTC(2001, m2 - 1, d2)));
}

const known = (id: string | null | undefined, slot: Slot) => {
  const item = id ? byId.get(id) : undefined;
  return item?.slot === slot ? item : undefined;
};

/** Paints a name in its colour, font and size: `use:named={person.look}` on an
 *  inline element holding only the name. Its size is set relative to its parent,
 *  and it shrinks to fit when the name wouldn't show whole (fit.ts). */
export function named(node: HTMLElement, look: Look | null | undefined) {
  paintName(node, look);
  track(node);
  return {
    update(look: Look | null | undefined) { paintName(node, look); track(node); },
    destroy() { untrack(node); paintName(node, null); },
  };
}

/** The colour, font and size of a name, without fitting it to its room:
 *  for names written out as HTML, which fit.ts tracks once they are on the page. */
export function paintName(node: HTMLElement, look: Look | null | undefined) {
  const item = known(look?.name, 'name');
  const type = known(look?.font, 'font');
  const grow = known(look?.size, 'size');
  node.classList.toggle('look-name', !!item);
  node.classList.toggle('look-shimmer', !!item?.shimmer);
  node.classList.toggle('look-gradient', !!item?.gradient);
  for (const name of [...node.classList]) if (name.startsWith('look-fx-') && name !== 'look-fx-' + item?.fx) node.classList.remove(name);
  if (item?.fx) node.classList.add('look-fx-' + item.fx);
  // Inline, so the page's own name colours never win over a bought one.
  const style = node.style;
  style.color = item ? (item.gradient ? 'transparent' : item.color!) : '';
  style.backgroundImage = item?.gradient ?? '';
  style.backgroundClip = style.webkitBackgroundClip = item?.gradient ? 'text' : '';
  style.textShadow = item?.gradient ? 'none' : '';
  if (item?.fx || item?.color) style.setProperty('--look-tone', item.color ?? '');
  else style.removeProperty('--look-tone');
  node.classList.toggle('look-font', !!type);
  style.fontFamily = type ? `${type.font}, system-ui, sans-serif` : '';
  style.letterSpacing = type ? 'normal' : '';
  const scale = (type?.scale ?? 1) * (grow?.scale ?? 1);
  style.fontSize = scale !== 1 ? scale + 'em' : '';
  // What fit.ts reads: the size the name wants, and how much of it was bought.
  node.dataset.fit = String(scale);
  if (grow) node.dataset.fitSize = String(grow.scale);
  else delete node.dataset.fitSize;
}

/** The frame drawn around an avatar, if any. */
export const frameOf = (look?: Look | null) => known(look?.frame, 'frame');
/** The skin of someone's chat bubbles: classes and style for the bubble. */
export function bubbleOf(look?: Look | null) {
  const item = known(look?.bubble, 'bubble');
  return item ? {
    class: 'look-bubble look-' + item.art, style: '--look-tone:' + item.tone + (item.tone2 ? ';--look-tone2:' + item.tone2 : ''),
    /** Data rain is drawn on a canvas: put <Rain under/> inside the bubble. */
    rain: item.art === 'rain',
  } : undefined;
}
/** Where a message's looks start in their loops, as a CSS delay, so bubbles, frames
 *  and names in a chat don't all blink at once. It comes from the message's id, so it
 *  never changes, and the step is out of time with every loop: neighbours stay apart. */
export const beatOf = (id: number | string) => -((Math.abs(Math.trunc(Number(id))) || 0) % 97 * 19 / 10) + 's';
export const emblemOf = (look?: Look | null) => known(look?.emblem, 'emblem');
export const effectOf = (look?: Look | null) => known(look?.effect, 'effect');
/** A send effect by its shop id ("send-confetti"), as a message carries it. */
export const sendOf = (id?: string | null) => known(id, 'send');
/** The send effects, in the shop's order. */
export const sendItems = items.filter(item => item.slot === 'send');
/** The skin someone's lucky wheel wears, and the one their red envelopes are sent in (skins.ts paints them). */
export const wheelOf = (look?: Look | null) => known(look?.wheel, 'wheel');
export const envelopeOf = (look?: Look | null) => known(look?.envelope, 'envelope');

/** One look over another: `on` wins where it says anything, null takes a slot off.
 *  Only what is worn: a sticker pack never goes on. */
export function wear(base: Look | null | undefined, on: Partial<Record<Slot, string | null>>): Look {
  const look: Look = { ...(base ?? {}) };
  for (const [slot, id] of Object.entries(on) as [Slot, string | null | undefined][]) if (id !== undefined && wearable(slot)) look[slot] = id;
  return look;
}
