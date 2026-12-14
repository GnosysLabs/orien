<script lang="ts">
  // A profile effect from the Rays shop: light and particles moving over the
  // top of a profile. It fills the nearest positioned box, never takes a
  // click, and holds still for people who turn motion down.
  import type { Item } from './looks.ts';
  let { item, dense = 1 }: { item: Item; dense?: number } = $props();

  // How many pieces each effect draws. The same seeds every time, so a
  // profile looks the same on every screen.
  const counts: Record<string, number> = {
    snowfall: 34, confetti: 28, petals: 16, fireflies: 18, embers: 26, starfall: 22,
    aurora: 3, sunbeams: 10, 'ray-shower': 16, warp: 44,
  };
  // Data rain is drawn on a canvas: columns of glyphs that keep changing,
  // each with a bright head and a trail that fades, falling at its own speed.
  const GLYPHS = '0123456789ABCDEFHKLMNPRTXZΣΔΩΨΞЖЯФ=+*<>|:¦'.split('');
  function rain(canvas: HTMLCanvasElement) {
    const ctx = canvas.getContext('2d');
    if (!ctx || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const cell = 13, pick = () => GLYPHS[Math.floor(Math.random() * GLYPHS.length)]!;
    let width = 0, height = 0, rows = 0, frame = 0, last = 0, shown = true;
    let columns: { y: number; speed: number; length: number; glyphs: string[] }[] = [];
    const drop = (column: { y: number; speed: number; length: number }, start: number) => {
      column.y = start; column.speed = 5 + Math.random() * 14; column.length = 6 + Math.random() * 18;
    };
    function size() {
      const box = canvas.getBoundingClientRect(), ratio = Math.min(2, devicePixelRatio || 1);
      width = box.width; height = box.height;
      canvas.width = Math.round(width * ratio); canvas.height = Math.round(height * ratio);
      ctx!.setTransform(ratio, 0, 0, ratio, 0, 0);
      rows = Math.ceil(height / cell) + 1;
      columns = Array.from({ length: Math.ceil(width / cell) }, () => {
        const column = { y: 0, speed: 0, length: 0, glyphs: Array.from({ length: rows }, pick) };
        drop(column, -Math.random() * rows * 1.4);
        return column;
      });
    }
    function draw(now: number) {
      frame = requestAnimationFrame(draw);
      const step = (now - last) / 1000;
      if (!shown || step < 1 / 30) return;
      last = now;
      ctx!.clearRect(0, 0, width, height);
      ctx!.font = `600 ${cell - 2}px ui-monospace, Menlo, Consolas, monospace`;
      ctx!.textAlign = 'center';
      columns.forEach((column, x) => {
        column.y += column.speed * Math.min(step, .1);
        if (column.y - column.length > rows) drop(column, -Math.random() * rows * .6);
        const head = Math.floor(column.y);
        for (let k = Math.ceil(column.length); k >= 0; k--) {
          const y = head - k;
          if (y < 0 || y >= rows) continue;
          if (Math.random() < .03) column.glyphs[y] = pick();
          const fade = 1 - k / column.length;
          ctx!.shadowBlur = k === 0 ? 8 : 0;
          ctx!.shadowColor = '#a8ffcf';
          ctx!.fillStyle = k === 0 ? '#effff4' : k < 3 ? `rgba(168, 255, 207, ${.9 * fade})` : `rgba(61, 220, 151, ${.85 * fade * fade})`;
          ctx!.fillText(column.glyphs[y]!, x * cell + cell / 2, (y + 1) * cell - 2);
        }
      });
    }
    const resize = new ResizeObserver(size);
    const seen = new IntersectionObserver(([entry]) => { shown = !!entry?.isIntersecting; });
    resize.observe(canvas); seen.observe(canvas);
    size();
    frame = requestAnimationFrame(draw);
    return { destroy() { cancelAnimationFrame(frame); resize.disconnect(); seen.disconnect(); } };
  }

  const random = (n: number) => { const x = Math.sin(n * 127.1 + 311.7) * 43758.5453; return x - Math.floor(x); };
  const pieces = $derived(Array.from({ length: Math.round((counts[item.effect ?? ''] ?? 0) * dense) }, (_, i) => {
    const r = (k: number) => random(i * 7 + k);
    return `--x:${(r(1) * 100).toFixed(1)}%;--y:${(r(2) * 100).toFixed(1)}%;--d:${(-r(3) * 12).toFixed(2)}s;` +
      `--t:${(.6 + r(4) * .8).toFixed(2)};--z:${(.5 + r(5)).toFixed(2)};--r:${(r(6) * 360).toFixed(0)}deg;--h:${Math.floor(r(7) * 6)};--w:${(r(8) * 2 - 1).toFixed(2)}`;
  }));
</script>

<div class="effect {item.effect}" aria-hidden="true">
  {#if item.effect === 'data-rain'}<canvas use:rain></canvas>
  {:else}{#each pieces as style, i (i)}<i {style}></i>{/each}{/if}
</div>

<style>
  .effect { position: absolute; inset: 0; pointer-events: none; overflow: hidden; z-index: 3; border-radius: inherit; container-type: size; }
  i { position: absolute; display: block; left: var(--x); top: var(--y); will-change: transform, opacity; }

  /* Drifting down. */
  .snowfall i { top: -6%; width: calc(4px * var(--z)); height: calc(4px * var(--z)); border-radius: 50%; background: #fff;
    box-shadow: 0 0 6px #ffffffaa; opacity: .85; animation: snow calc(9s * var(--t) + 3s) linear var(--d) infinite; }
  @keyframes snow {
    0% { transform: translate(0, 0); } 25% { transform: translate(calc(14px * var(--w)), 30cqh); }
    50% { transform: translate(calc(-10px * var(--w)), 60cqh); } 100% { transform: translate(calc(12px * var(--w)), 115cqh); }
  }
  .confetti i { top: -8%; width: calc(5px * var(--z)); height: calc(9px * var(--z)); border-radius: 1px;
    background: hsl(calc(var(--h) * 60 + 10) 95% 66%); animation: confetti calc(6s * var(--t) + 2s) linear var(--d) infinite; }
  @keyframes confetti {
    from { transform: translate(0, 0) rotate(var(--r)) rotateX(0); }
    to { transform: translate(calc(30px * var(--w)), 118cqh) rotate(calc(var(--r) + 540deg)) rotateX(1080deg); }
  }
  .petals i { top: -8%; width: calc(9px * var(--z)); height: calc(6px * var(--z)); border-radius: 90% 0 90% 0;
    background: linear-gradient(135deg, #ffd6e8, #ff94bd); opacity: .9; animation: petal calc(10s * var(--t) + 3s) ease-in-out var(--d) infinite; }
  @keyframes petal {
    0% { transform: translate(0, 0) rotate(var(--r)); } 33% { transform: translate(calc(26px * var(--w)), 38cqh) rotate(calc(var(--r) + 120deg)); }
    66% { transform: translate(calc(-18px * var(--w)), 76cqh) rotate(calc(var(--r) + 220deg)); } 100% { transform: translate(calc(20px * var(--w)), 118cqh) rotate(calc(var(--r) + 360deg)); }
  }

  /* Sparks. */
  .fireflies i { width: calc(4px * var(--z)); height: calc(4px * var(--z)); border-radius: 50%; background: #f4ff9a;
    box-shadow: 0 0 6px 2px #d4ff6bcc, 0 0 16px 4px #c6fa6155;
    animation: wander calc(7s * var(--t) + 3s) ease-in-out var(--d) infinite alternate, glowworm calc(2.6s * var(--t) + .8s) ease-in-out var(--d) infinite alternate; }
  @keyframes wander {
    0% { transform: translate(0, 0); } 33% { transform: translate(calc(26px * var(--w)), -14px); }
    66% { transform: translate(calc(-14px * var(--w)), 12px); } 100% { transform: translate(calc(18px * var(--w)), -22px); }
  }
  @keyframes glowworm { from { opacity: .1; } to { opacity: 1; } }
  .embers i { top: auto; bottom: -4%; width: calc(3px * var(--z)); height: calc(3px * var(--z)); border-radius: 50%;
    background: #ffd166; box-shadow: 0 0 6px 2px #ff6a2bcc; animation: ember calc(4s * var(--t) + 1.6s) ease-in var(--d) infinite; }
  @keyframes ember {
    0% { transform: translate(0, 0) scale(1); opacity: 0; } 10% { opacity: 1; }
    50% { transform: translate(calc(16px * var(--w)), -55cqh) scale(.8); }
    100% { transform: translate(calc(-8px * var(--w)), -110cqh) scale(.3); opacity: 0; background: #ff3d3d; }
  }
  .starfall i:nth-child(n + 7) { width: 2px; height: 2px; border-radius: 50%; background: #fff; box-shadow: 0 0 4px #fff;
    animation: glowworm calc(2s * var(--t) + .6s) ease-in-out var(--d) infinite alternate; }
  .starfall i:nth-child(-n + 6) { top: calc(var(--y) * .5 - 10%); left: calc(var(--x) * .8 + 20%); width: calc(90px * var(--z)); height: 2px; border-radius: 2px;
    background: linear-gradient(90deg, #fff, #bff3ffaa 20%, transparent); transform-origin: left center;
    animation: shoot calc(6s * var(--t) + 3s) ease-in var(--d) infinite; }
  @keyframes shoot {
    0% { transform: rotate(-35deg) translateX(0) scaleX(.2); opacity: 0; } 2% { opacity: 1; }
    12% { transform: rotate(-35deg) translateX(-55cqw) scaleX(1); opacity: 0; } 100% { transform: rotate(-35deg) translateX(-55cqw); opacity: 0; }
  }
  .data-rain { background: linear-gradient(180deg, #03140b55, transparent 80%); }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; opacity: .9; }

  /* Light. */
  .aurora { background: linear-gradient(180deg, #0b2a2455, transparent 70%); }
  .aurora i { left: calc(var(--x) * .6 - 20%); top: -10%; width: 70%; height: 95%; filter: blur(3px); mix-blend-mode: screen; transform-origin: top center;
    background: linear-gradient(180deg, #53eca6cc, #44e0d866 45%, transparent 90%);
    -webkit-mask: repeating-linear-gradient(90deg, #000 0 2px, #0006 2px 5px, #000a 5px 7px);
    mask: repeating-linear-gradient(90deg, #000 0 2px, #0006 2px 5px, #000a 5px 7px);
    animation: curtain calc(8s * var(--t) + 5s) ease-in-out var(--d) infinite alternate; }
  .aurora i:nth-child(2) { background: linear-gradient(180deg, #a3adffcc, #d9a1ff55 45%, transparent 85%); }
  .aurora i:nth-child(3) { background: linear-gradient(180deg, #44e0d8bb, #53eca655 50%, transparent 90%); }
  @keyframes curtain {
    0% { transform: translateX(-10%) skewX(-18deg) scaleY(.75); opacity: .45; }
    50% { transform: translateX(8%) skewX(14deg) scaleY(1.05); opacity: 1; }
    100% { transform: translateX(16%) skewX(-8deg) scaleY(.85); opacity: .6; }
  }
  .sunbeams { background: radial-gradient(circle at 92% -10%, #ffe7a855, transparent 55%); }
  .sunbeams::before { content: ''; position: absolute; left: 88%; top: -12%; width: 240%; aspect-ratio: 1; border-radius: 50%; translate: -50% -50%;
    background: repeating-conic-gradient(from 180deg, #fff3c455 0 4deg, transparent 4deg 13deg, #ffd27a33 13deg 16deg, transparent 16deg 26deg);
    -webkit-mask: radial-gradient(closest-side, #000 20%, transparent 100%); mask: radial-gradient(closest-side, #000 20%, transparent 100%);
    animation: sway 9s ease-in-out infinite alternate; }
  @keyframes sway { from { transform: rotate(-8deg); } to { transform: rotate(10deg); } }
  .sunbeams i { width: calc(3px * var(--z)); height: calc(3px * var(--z)); border-radius: 50%; background: #fff3c4; box-shadow: 0 0 5px #ffd27a;
    animation: wander calc(9s * var(--t) + 4s) ease-in-out var(--d) infinite alternate, glowworm calc(3s * var(--t) + 1s) ease-in-out var(--d) infinite alternate; }
  .ray-shower i { top: -10%; width: calc(12px * var(--z)); height: calc(12px * var(--z));
    background: radial-gradient(circle, #fffbe6, #ffe29f 45%, #ffaf48);
    clip-path: polygon(50% 0, 60% 38%, 100% 50%, 60% 62%, 50% 100%, 40% 62%, 0 50%, 40% 38%);
    filter: drop-shadow(0 0 4px #ffd27a); animation: shower calc(7s * var(--t) + 3s) linear var(--d) infinite; }
  .ray-shower i:nth-child(3n) { background: radial-gradient(circle, #fff, hsl(calc(var(--h) * 60) 95% 75%)); }
  @keyframes shower {
    0% { transform: translate(0, 0) rotate(0) scale(.6); } 50% { transform: translate(calc(12px * var(--w)), 55cqh) rotate(180deg) scale(1); }
    100% { transform: translate(calc(-10px * var(--w)), 120cqh) rotate(360deg) scale(.6); }
  }

  /* Legendary: stars stream past as you jump to light speed. */
  .warp { background: radial-gradient(circle at 50% 50%, #a3adff22, transparent 60%); }
  .warp i { left: 50%; top: 50%; width: calc(60px * var(--z)); height: 1.5px; border-radius: 2px; transform-origin: left center;
    background: linear-gradient(90deg, transparent, #bff3ff, #fff); opacity: 0;
    animation: warp calc(1.6s * var(--t) + .4s) cubic-bezier(.55, 0, 1, .45) var(--d) infinite; }
  .warp i:nth-child(4n) { background: linear-gradient(90deg, transparent, #d9a1ff, #fff); }
  @keyframes warp {
    0% { transform: rotate(var(--r)) translateX(10px) scaleX(.1); opacity: 0; }
    15% { opacity: 1; }
    100% { transform: rotate(var(--r)) translateX(max(60cqw, 60cqh)) scaleX(1.6); opacity: 0; }
  }

  @media (prefers-reduced-motion: reduce) { .effect { display: none; } }
</style>
