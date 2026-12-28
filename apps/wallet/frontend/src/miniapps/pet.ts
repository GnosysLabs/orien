// What draws an Orien inside a mini app: `window.orien.pet.show` and
// `.canvas`. Built into one plain script (`pnpm build:app-pet`, kept at
// apps/wallet/src/miniapps/orien-pet.js) that the wallet puts in the page of
// every app with the "pet" permission. It draws with the wallet's own code,
// so new outfits and shapes reach apps with the wallet that has them.
// Run the build again after changing anything it imports: a test checks.
import css from 'virtual:orien-css';
import { drawOrien, evoOf, evoReach, type Mood, type Stage } from '../features/pets/orien.ts';
import { orbitFrames, OUTFIT_SLOTS, PIECES, type Outfit } from '../features/pets/outfits.ts';

/** An Orien as `get` gives it. Only the seed is needed to draw one. */
export type AppPet = { seed: number; stage?: string; evo?: number; outfit?: Record<string, string | null> | null; name?: string };
export type AppMood = 'happy' | 'hungry' | 'asleep';
export type AppView = 'whole' | 'face';
type Options = { size?: number; mood?: AppMood; view?: AppView; label?: string };

const STAGES = ['Visitor', 'Local', 'Regular', 'Legend'];
const MOODS: Record<AppMood, Mood> = { happy: 'fed', hungry: 'hungry', asleep: 'asleep' };
const has = (object: object, key: string) => Object.prototype.hasOwnProperty.call(object, key);

/** Checked, as an app may draw an Orien another player's app sent it: only
 *  known words ever reach the markup. */
function checked(pet: AppPet) {
  if (!pet || !Number.isSafeInteger(pet.seed)) throw new Error('This needs an Orien, as orien.pet.get() gives it.');
  const outfit: Outfit = {};
  for (const slot of OUTFIT_SLOTS) {
    const id = pet.outfit?.[slot];
    if (typeof id === 'string' && has(PIECES, id) && PIECES[id]!.slot === slot) outfit[slot] = id;
  }
  return { seed: pet.seed, stage: (STAGES.includes(pet.stage!) ? pet.stage : 'Regular') as Stage, evo: evoOf(pet.evo), outfit };
}
function moodOf(mood: AppMood = 'happy') {
  if (!has(MOODS, mood)) throw new Error('mood is "happy", "hungry" or "asleep".');
  return MOODS[mood];
}
function sizeOf(size = 160) {
  if (!Number.isFinite(size) || size < 8 || size > 2048) throw new Error('size is a number of pixels, 8 to 2048.');
  return size;
}
function faceOnly(view: AppView = 'whole') {
  if (view !== 'whole' && view !== 'face') throw new Error('view is "whole" or "face".');
  return view === 'face';
}

/** The markup, square, with everything it wears inside the frame. */
export function markup(pet: AppPet, options: Options & { eat?: boolean; still?: boolean } = {}) {
  const { seed, ...look } = checked(pet), close = faceOnly(options.view);
  return drawOrien(seed, { ...look, mood: moodOf(options.mood), close, portrait: !close, eat: options.eat, still: options.still });
}

/** Puts the Orien in `host`, alive: it bobs, blinks and breathes. */
export function show(host: Element, pet: AppPet, options: Options = {}) {
  if (!(host instanceof Element)) throw new Error('show needs an element to put the Orien in.');
  const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
  let now = { pet, options }, eating = false;
  // In a shadow of its own: the app's styles and the Orien's never meet.
  const box = document.createElement('span'), root = box.attachShadow({ mode: 'open' });
  const style = document.createElement('style'), creature = document.createElement('span');
  box.style.cssText = 'display:inline-block;line-height:0;vertical-align:bottom';
  style.textContent = css;
  root.append(style, creature);

  const draw = (next: typeof now) => {
    const svg = markup(next.pet, { ...next.options, eat: eating, still: calm }), size = sizeOf(next.options.size);
    now = next;
    creature.className = 'creature' + (faceOnly(next.options.view) ? ' close' : '') + (calm ? ' still' : '');
    creature.style.width = creature.style.height = size + 'px';
    creature.innerHTML = svg;
    const label = next.options.label ?? next.pet.name;
    if (label) { box.setAttribute('role', 'img'); box.setAttribute('aria-label', String(label)); }
    else { box.removeAttribute('role'); box.removeAttribute('aria-label'); }
    if (calm) return;
    // What circles it keeps its place when it's drawn again.
    for (const node of creature.querySelectorAll<SVGGElement>('[data-orbit]')) {
      const [rx, ry, seconds, phase] = node.dataset.orbit!.split(' ').map(Number) as [number, number, number, number];
      node.animate(orbitFrames(rx, ry), { duration: seconds * 1000, iterations: Infinity }).startTime = -phase * seconds * 1000;
    }
  };
  draw(now);
  host.append(box);

  let blinking = 0, hopping = 0, chewing = 0;
  const blink = () => {
    blinking = window.setTimeout(() => {
      creature.classList.add('blink');
      blinking = window.setTimeout(() => { creature.classList.remove('blink'); blink(); }, 140);
    }, 2400 + Math.random() * 3200);
  };
  if (!calm) blink();
  return Object.freeze({
    /** Changes how it's shown, or which Orien it is. */
    update(options: Options & { pet?: AppPet } = {}) {
      const { pet = now.pet, ...rest } = options;
      draw({ pet, options: { ...now.options, ...rest } });
    },
    /** One hop. */
    hop() {
      clearTimeout(hopping);
      creature.classList.remove('hop');
      void creature.offsetWidth;
      creature.classList.add('hop');
      hopping = window.setTimeout(() => creature.classList.remove('hop'), 700);
    },
    /** Eats for two seconds. */
    eat() {
      clearTimeout(chewing);
      eating = true;
      draw(now);
      chewing = window.setTimeout(() => { eating = false; draw(now); }, 2080);
    },
    remove() {
      for (const timer of [blinking, hopping, chewing]) clearTimeout(timer);
      box.remove();
    },
  });
}

/** A still picture for a game engine or a canvas: square, see-through, and
 *  the Orien standing on its bottom edge. */
export async function canvas(pet: AppPet, options: Options = {}) {
  const size = Math.round(sizeOf(options.size ?? 256));
  const svg = markup(pet, { ...options, still: true })
    // Down to the ground, and as wide as an evolved tail (a page lets it
    // reach past the frame; a picture would cut it off).
    .replace(/viewBox="\S+ \S+ (\S+) \S+"/, (frame, width) => {
      if (faceOnly(options.view)) return frame;
      const side = Math.max(Number(width), 2 * evoReach(pet.seed, evoOf(pet.evo)));
      return `viewBox="${100 - side / 2} ${201 - side} ${side} ${side}"`;
    })
    .replace('<svg ', `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" font-family="sans-serif" `);
  const image = new Image();
  image.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
  await image.decode();
  const out = document.createElement('canvas');
  out.width = out.height = size;
  out.getContext('2d')!.drawImage(image, 0, 0, size, size);
  return out;
}
