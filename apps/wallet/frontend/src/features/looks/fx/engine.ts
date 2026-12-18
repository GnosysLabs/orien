// Profile effects from the Rays shop, drawn on a canvas.
//
// Every effect on the page shares one animation loop. An effect draws only
// while its canvas is on screen, and holds one still frame for people who turn
// motion down. The loop watches its own cost: when a slow computer (or one
// that's mining) can't keep up, every effect drops to half the frame rate
// until things are calm again.
//
// An effect is a plain object (see Fx). It draws in CSS pixels: the canvas is
// already scaled for the screen, and cleared before each frame.

export type Box = {
  /** Size of the canvas, in CSS pixels. */
  w: number; h: number;
  /** Device pixels per CSS pixel the canvas is drawn at. */
  dpr: number;
  /** 1 on a profile; less in small places (shop tiles, the Orienverse). Scale counts by it. */
  dense: number;
  /** Motion is turned down: draw one still frame. */
  still: boolean;
};

export type Fx<S = any> = {
  /** Build the effect for a box. Called again whenever the box changes size.
   *  `rand` is seeded, so a profile looks the same on every screen. */
  setup(box: Box, rand: () => number): S;
  /** Move things on by `dt` seconds (time `t`). Optional: effects drawn
   *  straight from the time need none. */
  update?(state: S, box: Box, t: number, dt: number): void;
  /** Paint one frame at time `t` seconds. */
  draw(ctx: CanvasRenderingContext2D, state: S, box: Box, t: number): void;
  /** Seconds to run before the first frame, so it opens mid-flow. Default 4. */
  warm?: number;
  /** Most frames a second it needs. Slow, soft effects look the same at 30. Default 60. */
  fps?: number;
};

// --- Sprites ------------------------------------------------------------------
// Soft dots, flares and the like are painted once into a small canvas and then
// copied, which is far cheaper than drawing gradients and glows every frame.
//
// The Mac's web engine can throw away a canvas's pixels behind our back (a
// hidden window short of memory, or its graphics helper restarting): see the
// data rain fix. So each sprite carries a marker pixel in its top-right
// corner. Every few seconds, and when the window comes back, the markers are
// read and lost sprites are painted again on their next use. Effects must ask
// for a sprite by its key each frame (a Map lookup) and never keep one.
// The marker sits two columns past the picture, with an empty column between,
// so a sprite stretched wide never smears the marker into view. Draw from the
// picture only: its width is image.width - GAP (stamp does this).
export const GAP = 2;
const sprites = new Map<string, HTMLCanvasElement>();
export function sprite(key: string, w: number, h: number, paint: (ctx: CanvasRenderingContext2D, w: number, h: number) => void) {
  let found = sprites.get(key);
  if (found) return found;
  found = document.createElement('canvas');
  found.width = Math.max(2, Math.ceil(w)) + GAP; found.height = Math.max(2, Math.ceil(h));
  const ctx = found.getContext('2d');
  if (ctx) {
    ctx.save(); paint(ctx, found.width - GAP, found.height); ctx.restore();
    ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
    ctx.clearRect(found.width - GAP, 0, GAP, found.height);
    ctx.fillStyle = '#fff'; ctx.fillRect(found.width - 1, 0, 1, 1);
  }
  sprites.set(key, found);
  return found;
}
/** Draw sprite `image` centred on x, y at `size` CSS pixels wide (height kept in proportion). */
export function stamp(ctx: CanvasRenderingContext2D, image: HTMLCanvasElement, x: number, y: number, size: number, alpha = 1) {
  if (alpha <= .003 || size <= .05) return;
  const w = image.width - GAP, h = image.height, s = size / w;
  ctx.globalAlpha = Math.min(1, alpha);
  ctx.drawImage(image, 0, 0, w, h, x - w * s / 2, y - h * s / 2, w * s, h * s);
}

let audited = 0;
function audit(force = false) {
  const now = performance.now();
  if (!force && now - audited < 2000) return;
  audited = now;
  for (const [key, image] of sprites) {
    let mark = 0;
    try { mark = image.getContext('2d')?.getImageData(image.width - 1, 0, 1, 1).data[3] ?? 0; } catch { /* Lost too. */ }
    if (mark !== 255) sprites.delete(key);
  }
}

// --- The loop -----------------------------------------------------------------
type Runner = { frame: (now: number, slow: number) => void; repaint: () => void };
const running = new Set<Runner>();
const all = new Set<Runner>();
let loop = 0, slow = 1, cost = 0, calm = 0;
function tick(now: number) {
  loop = requestAnimationFrame(tick);
  audit();
  const began = performance.now();
  // One effect that fails must never stop the others.
  running.forEach(runner => { try { runner.frame(now, slow); } catch { /* Tried again next frame. */ } });
  // Rolling cost of a frame's drawing. Over 7 ms: half speed. Back under 3 ms
  // for a few seconds: full speed again.
  cost = cost * .95 + (performance.now() - began) * .05;
  if (slow === 1 && cost > 7) { slow = 2; calm = 0; }
  else if (slow === 2) { calm = cost < 3 ? calm + 1 : 0; if (calm > 240) slow = 1; }
  if (!running.size) { cancelAnimationFrame(loop); loop = 0; }
}
if (typeof document !== 'undefined') {
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState !== 'visible') return;
    audit(true);
    all.forEach(runner => { try { runner.repaint(); } catch { /* Next frame. */ } });
  });
}

// Every effect starts from the same seed, so it's the same on every screen.
export function seeded(seed = 0x5eed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Run `fx` on `canvas`, filling it. Returns a function that stops it for good. */
export function run(canvas: HTMLCanvasElement, fx: Fx, { dense = 1 } = {}) {
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  let box: Box = { w: 0, h: 0, dpr: 1, dense, still };
  let state: any, t = 0, last = 0, owed = 0, shown = false;
  const step = 1 / (fx.fps ?? 60);

  function size() {
    const rect = canvas.getBoundingClientRect();
    const w = Math.round(rect.width), h = Math.round(rect.height);
    if (!w || !h) return;
    // Sharp on a phone, but a big profile on a big screen is capped near a
    // million pixels: the light and glow are soft anyway.
    const dpr = Math.min(2, typeof devicePixelRatio === 'number' ? devicePixelRatio || 1 : 1, Math.sqrt(1_000_000 / (w * h)));
    if (state && w === box.w && h === box.h && dpr === box.dpr) return;
    box = { w, h, dpr, dense, still };
    canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
    state = fx.setup(box, seeded());
    t = 0;
    const warm = fx.warm ?? 4;
    if (fx.update) for (let k = 0; k < warm * 30; k++) fx.update(state, box, (t += 1 / 30), 1 / 30);
    else t = warm;
    paint();
  }

  function paint() {
    if (!state) return;
    // Asked for each time, so a canvas that couldn't draw at first still can later.
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.setTransform(box.dpr, 0, 0, box.dpr, 0, 0);
    fx.draw(ctx, state, box, t);
    ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
  }

  const runner: Runner = {
    frame(now, slowBy) {
      let dt = (now - last) / 1000;
      last = now;
      if (!state || dt <= 0) return;
      // Back from a pause (hidden, scrolled away): carry on, don't fast-forward.
      dt = Math.min(dt, .1);
      owed += dt;
      const need = step * slowBy * .9;
      if (owed < need) return;
      const move = Math.min(owed, .1);
      owed = 0;
      fx.update?.(state, box, (t += move), move);
      if (!fx.update) t += move;
      paint();
    },
    repaint: paint,
  };

  const resize = new ResizeObserver(size);
  const seen = new IntersectionObserver(([entry]) => {
    shown = !!entry?.isIntersecting;
    if (shown && !still) {
      last = performance.now();
      running.add(runner);
      if (!loop) loop = requestAnimationFrame(tick);
    } else running.delete(runner);
  });
  resize.observe(canvas); seen.observe(canvas);
  all.add(runner);
  return () => { running.delete(runner); all.delete(runner); resize.disconnect(); seen.disconnect(); };
}
