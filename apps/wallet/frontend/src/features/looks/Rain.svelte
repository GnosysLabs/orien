<script lang="ts" module>
  // Data rain, for the Rays shop bubble and profile effect. The glyphs sit in
  // lanes, and each lane has its own depth (size, brightness and pace), its own
  // row offset and its own drops, so lanes never line up into rows. A drop
  // steps down one glyph at a time with a bright head; the glyphs it leaves
  // fade out behind it, and keep changing while they're lit.
  const GLYPHS = '0123456789ABCDEFHKLMNPRTXZΣΔΩΨΞЖЯФ=+*<>|:¦'.split('');
  const COUNT = GLYPHS.length * 2; // each glyph, then the same glyph mirrored
  const DEPTHS = [
    { size: .7, light: .42, pace: .62, odds: .34 }, // far away: small, dim and slow
    { size: .85, light: .7, pace: .84, odds: .36 },
    { size: 1, light: 1, pace: 1.08, odds: .3 },    // close: large, bright and quick
  ];
  // Trail, just behind the head, and the head itself.
  const TRAIL = 0, NEAR = 1, HEAD = 2;
  const INKS = ['#3ddc97', '#b5ffd6', '#f2fff7'];

  // Each size of glyph is drawn once into a sheet, then copied from it: far
  // cheaper than drawing text, and its glow, every frame.
  const sheets = new Map<number, { image: HTMLCanvasElement; box: number }>();
  function sheet(px: number) {
    let found = sheets.get(px);
    if (found) return found;
    const box = Math.ceil(px * 2), image = document.createElement('canvas');
    image.width = box * COUNT; image.height = box * INKS.length;
    const ctx = image.getContext('2d')!;
    ctx.font = `600 ${px}px ui-monospace, Menlo, Consolas, monospace`;
    ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    INKS.forEach((ink, row) => {
      ctx.fillStyle = ink;
      ctx.shadowColor = row === HEAD ? '#7dffb9' : 'transparent';
      ctx.shadowBlur = row === HEAD ? px * .8 : 0;
      for (let g = 0; g < COUNT; g++) {
        ctx.save();
        ctx.translate(g * box + box / 2, row * box + box / 2);
        if (g >= GLYPHS.length) ctx.scale(-1, 1);
        ctx.fillText(GLYPHS[g % GLYPHS.length]!, 0, 0);
        ctx.restore();
      }
    });
    found = { image, box };
    sheets.set(px, found);
    return found;
  }

  // One animation loop drives every rain on screen.
  const running = new Set<(now: number) => void>();
  let loop = 0;
  function tick(now: number) {
    running.forEach(draw => draw(now));
    loop = running.size ? requestAnimationFrame(tick) : 0;
  }
  function start(draw: (now: number) => void) {
    running.add(draw);
    if (!loop) loop = requestAnimationFrame(tick);
  }
</script>

<script lang="ts">
  // cell: the height of a close glyph, in pixels. under: drawn behind words, so
  // a little softer.
  let { cell = 13, under = false }: { cell?: number; under?: boolean } = $props();

  type Drop = { at: number; speed: number; span: number; wait: number };
  type Lane = {
    x: number; top: number; size: number; light: number; pace: number; rows: number;
    sheet: { image: HTMLCanvasElement; box: number };
    glyph: Uint8Array; lit: Float64Array; span: Float64Array; drops: Drop[];
  };

  function rain(canvas: HTMLCanvasElement, { cell, under }: { cell: number; under: boolean }) {
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    const random = Math.random, pick = () => Math.floor(random() * COUNT);
    let ratio = 1, lanes: Lane[] = [], clock = 0, last = 0, shown = false;

    // A drop starts again above the top after a pause, at a new pace and
    // length. Most trails are short; a few run long.
    function again(drop: Drop, pace: number, first = false) {
      drop.speed = (under ? 5 + random() * 9 : 6 + random() * 13) * pace;
      const length = under ? 3 + random() * random() * 13 : 4 + random() * random() * 22;
      drop.span = length / drop.speed;
      drop.at = first ? -random() * 12 : -1 - random() * 4;
      drop.wait = random() * (under ? .6 : 1.4);
    }

    function size() {
      const box = canvas.getBoundingClientRect();
      ratio = Math.min(2, devicePixelRatio || 1);
      canvas.width = Math.round(box.width * ratio); canvas.height = Math.round(box.height * ratio);
      const pitch = cell * .8;
      lanes = Array.from({ length: Math.ceil(box.width / pitch) + 1 }, (_, i) => {
        let roll = random(), depth = DEPTHS[0]!;
        for (const option of DEPTHS) { depth = option; if ((roll -= option.odds) < 0) break; }
        const size = cell * depth.size, rows = Math.ceil(box.height / size) + 1;
        const lane: Lane = {
          x: (i + .5 + (random() - .5) * .4) * pitch, top: -random() * size, size, rows,
          light: depth.light * (under ? .85 : 1), pace: depth.pace,
          sheet: sheet(Math.max(6, Math.round(size * .84 * ratio))),
          glyph: Uint8Array.from({ length: rows }, pick),
          lit: new Float64Array(rows).fill(-1e9), span: new Float64Array(rows).fill(1),
          drops: Array.from({ length: rows > 9 ? 2 : 1 }, () => ({ at: 0, speed: 0, span: 0, wait: 0 })),
        };
        lane.drops.forEach(drop => again(drop, depth.pace, true));
        return lane;
      });
      // Start mid-fall, not on an empty box.
      for (let k = 0; k < 90; k++) step(1 / 30);
      paint();
    }

    function step(dt: number) {
      clock += dt;
      for (const lane of lanes) {
        for (const drop of lane.drops) {
          if (drop.wait > 0) { drop.wait -= dt; continue; }
          const from = Math.floor(drop.at);
          drop.at += drop.speed * dt;
          // Every glyph the head steps onto lights up, changed.
          for (let row = from + 1; row <= Math.floor(drop.at); row++) {
            if (row < 0 || row >= lane.rows) continue;
            lane.lit[row] = clock; lane.span[row] = drop.span; lane.glyph[row] = pick();
          }
          if (drop.at - drop.span * drop.speed > lane.rows) again(drop, lane.pace);
        }
        // Lit glyphs keep changing, each about once a second.
        for (let n = lane.rows * dt; n > 0; n--) {
          if (random() < Math.min(1, n)) lane.glyph[Math.floor(random() * lane.rows)] = pick();
        }
      }
    }

    function paint() {
      ctx!.clearRect(0, 0, canvas.width, canvas.height);
      for (const lane of lanes) {
        const { image, box } = lane.sheet, x = Math.round(lane.x * ratio - box / 2);
        const heads = lane.drops.filter(drop => drop.wait <= 0).map(drop => Math.floor(drop.at));
        for (let row = 0; row < lane.rows; row++) {
          const age = clock - lane.lit[row]!, span = lane.span[row]!;
          if (age >= span) continue;
          const fade = 1 - age / span, head = heads.includes(row);
          const ink = head ? HEAD : fade > .8 ? NEAR : TRAIL;
          ctx!.globalAlpha = lane.light * (head ? 1 : fade ** 1.6);
          const y = Math.round((lane.top + (row + .5) * lane.size) * ratio - box / 2);
          ctx!.drawImage(image, lane.glyph[row]! * box, ink * box, box, box, x, y, box, box);
        }
      }
      ctx!.globalAlpha = 1;
    }

    function draw(now: number) {
      const dt = (now - last) / 1000;
      if (dt < 1 / 32) return;
      last = now;
      step(Math.min(dt, .1));
      paint();
    }

    // Drawn only while on screen; held still for people who turn motion down.
    const resize = new ResizeObserver(size);
    const seen = new IntersectionObserver(([entry]) => {
      shown = !!entry?.isIntersecting;
      if (shown && !still) { last = performance.now(); start(draw); } else running.delete(draw);
    });
    resize.observe(canvas); seen.observe(canvas);
    return { destroy() { running.delete(draw); resize.disconnect(); seen.disconnect(); } };
  }
</script>

<canvas class:under use:rain={{ cell, under }} aria-hidden="true"></canvas>

<style>
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; border-radius: inherit; opacity: .9; }
  .under { z-index: -1; opacity: 1; }
</style>
