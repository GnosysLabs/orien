// Names are never cut off. A name that doesn't fit the room it has gets a
// smaller font until all of it shows: a bought larger size gives way first,
// so the name stays as large as the room allows, then the name goes below
// the page's own size, down to a size that still reads (see `least`). Only
// past that does the old ellipsis come back, as a last resort.
//
// A name is any element holding only the name's text: `named` (looks.ts)
// tracks every name it paints, and Wallet 1.x tracks its names through
// v1-addons.ts. The size a name wants is `data-fit` (in em of its parent);
// `data-fit-size` is the part of it that a bought larger size added.

/** The smallest a name goes: this share of its font's normal size, but never
 *  under MIN_PX (as a plain font would draw it). Usernames are at most 20
 *  letters, which fit even narrow rows at these sizes. */
const FLOOR = .4, MIN_PX = 8;
/** Room left after the last letter of a name that had to shrink, in px, so
 *  rounding never brings the ellipsis back. */
const SPARE = 1;
/** How far up from the name to look for the box that crops it. */
const REACH = 4;

type Box = { left: number; right: number };
const tracked = new Set<HTMLElement>();
const waiting = new Set<HTMLElement>();
let scheduled = false;
let resizes: ResizeObserver | undefined;
/** Elements watched for size changes, and the names inside each. */
const watched = new Map<Element, Set<HTMLElement>>();
const watching = new Map<HTMLElement, Element[]>();

const want = (node: HTMLElement) => Number(node.dataset.fit) || 1;
/** The smallest size for a name, in em of its parent. Measured from the
 *  font's normal size, never from a size someone paid for; a name font's
 *  own scale keeps it as readable as a plain font at MIN_PX. */
function least(node: HTMLElement) {
  const font = want(node) / (Number(node.dataset.fitSize) || 1);
  const around = parseFloat(getComputedStyle(node.parentElement ?? node).fontSize) || 13;
  return Math.max(FLOOR, MIN_PX / around) * font;
}
/** Names that have been on the page, so one taken off without `untrack` can be let go. */
const shown = new WeakSet<HTMLElement>();
const em = (scale: number) => Math.abs(scale - 1) < 1e-4 ? '' : +scale.toFixed(4) + 'em';

/** Fit this name now and whenever its room changes, until `untrack`. */
export function track(node: HTMLElement) {
  if (typeof window === 'undefined') return;
  tracked.add(node);
  waiting.add(node);
  if (!scheduled) {
    scheduled = true;
    // After the code that drew it has finished, before the screen paints.
    queueMicrotask(() => { scheduled = false; fitAll([...waiting]); });
  }
}

export function untrack(node: HTMLElement) {
  tracked.delete(node);
  waiting.delete(node);
  unwatch(node);
}

/** The box that would crop this name: itself or a close holder that hides overflow. */
function cropper(node: HTMLElement): HTMLElement | undefined {
  let el: HTMLElement | null = node;
  for (let i = 0; el && i < REACH; i++, el = el.parentElement) {
    const overflow = getComputedStyle(el).overflowX;
    if (overflow !== 'visible') return el;
  }
  return undefined;
}

/** Where text may go inside a box: its content edges, on screen. */
function room(box: HTMLElement): Box {
  const rect = box.getBoundingClientRect(), style = getComputedStyle(box);
  return {
    left: rect.left + parseFloat(style.borderLeftWidth) + parseFloat(style.paddingLeft),
    right: rect.right - parseFloat(style.borderRightWidth) - parseFloat(style.paddingRight),
  };
}

/** How far the name's letters, and anything sitting after them on their line
 *  inside the same box (a star sign), run past the box's edges. */
function spill(node: HTMLElement, box: HTMLElement) {
  const range = document.createRange();
  range.selectNodeContents(node);
  const text = range.getBoundingClientRect();
  if (!text.width) return { over: 0, width: 0 };
  const edge = room(box);
  let left = text.left, right = text.right;
  if (box !== node) {
    for (let next = node.nextElementSibling; next; next = next.nextElementSibling) {
      const rect = next.getBoundingClientRect();
      if (!rect.width || rect.top >= text.bottom || rect.bottom <= text.top) continue;
      left = Math.min(left, rect.left); right = Math.max(right, rect.right);
    }
  }
  let over = Math.max(right - edge.right, edge.left - left);
  // A box that crops only the name also says so itself, in whole pixels.
  if (box === node) over = Math.max(over, node.scrollWidth - node.clientWidth);
  return { over, width: text.width };
}

function fitAll(nodes: HTMLElement[]) {
  waiting.clear();
  // Wallet 1.x replaces whole lists without telling anyone: drop names that left.
  for (const node of tracked) if (!node.isConnected && shown.has(node)) untrack(node);
  const live = nodes.filter(node => node.isConnected && tracked.has(node));
  for (const node of live) shown.add(node);
  if (!live.length) return;
  // Every name back at the size it wants, and no ellipsis while measuring:
  // with the ellipsis drawn, some engines report only the letters left showing.
  const jobs = live.map(node => ({ node, box: cropper(node), scale: want(node), least: least(node) }));
  for (const job of jobs) job.node.style.fontSize = em(job.scale);
  const clipped = new Map<HTMLElement, string>();
  for (const { box } of jobs) if (box && !clipped.has(box)) { clipped.set(box, box.style.textOverflow); box.style.textOverflow = 'clip'; }
  // Measure everything, then change everything, so the page lays out once a round.
  let todo = jobs.filter(job => job.box);
  for (let round = 0; round < 3 && todo.length; round++) {
    const changes: [typeof todo[number], number][] = [];
    for (const job of todo) {
      const { over, width } = spill(job.node, job.box!);
      if (over <= 0.01 || !width) continue;
      // A box that is only as wide as its name reports a hair over from
      // rounding alone: give that back as it is, so a name that fits never creeps.
      const room = width - over - (over > .5 ? SPARE : over);
      const next = Math.max(job.least, job.scale * Math.max(0, room) / width);
      if (next < job.scale - 1e-4) changes.push([job, next]);
    }
    for (const [job, next] of changes) { job.scale = next; job.node.style.fontSize = em(next); }
    todo = changes.map(([job]) => job);
  }
  for (const [box, value] of clipped) box.style.textOverflow = value;
  for (const job of jobs) watch(job.node, job.box);
}

/** Fit again when the room changes: watch the cropping box and the two
 *  boxes holding it, which is where a window or panel resize shows. */
function watch(node: HTMLElement, box: HTMLElement | undefined) {
  if (typeof ResizeObserver === 'undefined') return;
  resizes ??= new ResizeObserver(entries => {
    const again = new Set<HTMLElement>();
    for (const entry of entries) {
      for (const name of watched.get(entry.target) ?? []) {
        if (name.isConnected && tracked.has(name)) again.add(name);
        else untrack(name);
      }
    }
    if (again.size) fitAll([...again]);
  });
  const targets: Element[] = [];
  for (let el: HTMLElement | null = box ?? node.parentElement, i = 0; el && i < 3; el = el.parentElement, i++) targets.push(el);
  const before = watching.get(node) ?? [];
  if (before.length === targets.length && before.every((el, i) => el === targets[i])) return;
  unwatch(node);
  watching.set(node, targets);
  for (const el of targets) {
    let names = watched.get(el);
    if (!names) { names = new Set(); watched.set(el, names); resizes.observe(el); }
    names.add(node);
  }
}

function unwatch(node: HTMLElement) {
  for (const el of watching.get(node) ?? []) {
    const names = watched.get(el);
    names?.delete(node);
    if (names && !names.size) { watched.delete(el); resizes?.unobserve(el); }
  }
  watching.delete(node);
}

/** Fit every name again: the words around them changed size. */
export function refit() { for (const node of tracked) track(node); }

// A name font arriving changes how wide every name is.
if (typeof document !== 'undefined' && document.fonts) {
  document.fonts.addEventListener?.('loadingdone', refit);
}
