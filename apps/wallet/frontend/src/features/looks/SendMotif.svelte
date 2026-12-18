<script lang="ts">
  // A send effect drawn still: a burst of confetti, falling stars or a
  // supernova. It fills its box, cropped from the middle, for the shop's
  // cells and the chat's effect picker; the real thing plays across a chat
  // (sendEffects.ts). Nothing here moves, so nothing ever starts over.
  import type { SendEffect } from './sendEffects.ts';

  let { kind }: { kind: SendEffect } = $props();
  const id = $props.id();

  // The same scatter every time: a small fixed sequence instead of Math.random.
  function scatter(seed: number) {
    return () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  }
  const next = scatter(11);
  const tones = ['#ffd166', '#ff6f91', '#69efab', '#7cc7ff', '#c4b5ff', '#ff9f5a'];
  // Confetti thrown up from the bottom middle, fanning out as it goes.
  const confetti = Array.from({ length: 20 }, (_, i) => {
    const angle = -Math.PI / 2 + (next() - .5) * 2.6, reach = 9 + next() * 32;
    return { x: 50 + Math.cos(angle) * reach * 1.5, y: 50 + Math.sin(angle) * reach, turn: Math.round(next() * 180),
      w: 2 + next() * 1.6, h: 3.6 + next() * 2.6, tone: tones[i % tones.length]!, round: i % 5 === 0 };
  });
  // Stars falling to the lower left, each at the head of its trail.
  const falling = [{ x: 62, y: 26, run: 24 }, { x: 36, y: 40, run: 18 }, { x: 82, y: 46, run: 15 }, { x: 22, y: 18, run: 12 }];
  const twinkles = [[12, 50], [48, 12], [90, 16], [70, 54], [30, 56], [8, 30]] as const;
  // Four points, long and thin, like a glint.
  const glint = (x: number, y: number, r: number) =>
    `M${x} ${y - r}L${x + r * .28} ${y - r * .28}L${x + r} ${y}L${x + r * .28} ${y + r * .28}L${x} ${y + r}L${x - r * .28} ${y + r * .28}L${x - r} ${y}L${x - r * .28} ${y - r * .28}Z`;
  // A supernova's rays, long and short in turn.
  const rays = Array.from({ length: 16 }, (_, i) => {
    const angle = (i / 16) * Math.PI * 2, inner = 9, outer = i % 2 ? 19 : 29;
    return { x1: 50 + Math.cos(angle) * inner, y1: 30 + Math.sin(angle) * inner, x2: 50 + Math.cos(angle) * outer, y2: 30 + Math.sin(angle) * outer };
  });
</script>

<svg viewBox="0 0 100 60" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
  {#if kind === 'confetti'}
    {#each confetti as bit}
      {#if bit.round}
        <circle cx={bit.x} cy={bit.y} r={bit.w * .7} fill={bit.tone}/>
      {:else}
        <rect x={bit.x - bit.w / 2} y={bit.y - bit.h / 2} width={bit.w} height={bit.h} rx=".5" fill={bit.tone}
          transform="rotate({bit.turn} {bit.x} {bit.y})"/>
      {/if}
    {/each}
  {:else if kind === 'starfall'}
    <defs>
      <linearGradient id="{id}-trail" x1="1" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#cfe0ff" stop-opacity="0"/>
        <stop offset="1" stop-color="#fff" stop-opacity=".9"/>
      </linearGradient>
    </defs>
    {#each twinkles as [x, y]}<circle cx={x} cy={y} r=".7" fill="#fff" opacity=".55"/>{/each}
    {#each falling as star}
      <line x1={star.x + star.run} y1={star.y - star.run * .62} x2={star.x} y2={star.y} stroke="url(#{id}-trail)" stroke-width="1.3" stroke-linecap="round"/>
      <path d={glint(star.x, star.y, 3 + star.run / 12)} fill="#fff7dc"/>
    {/each}
  {:else}
    <defs>
      <radialGradient id="{id}-core">
        <stop offset="0" stop-color="#fff"/>
        <stop offset=".28" stop-color="#ffe7a8"/>
        <stop offset=".6" stop-color="#ff8a3d" stop-opacity=".45"/>
        <stop offset="1" stop-color="#a36bff" stop-opacity="0"/>
      </radialGradient>
    </defs>
    <circle cx="50" cy="30" r="27" fill="url(#{id}-core)"/>
    <circle cx="50" cy="30" r="21" fill="none" stroke="#ffd27a" stroke-opacity=".55" stroke-width=".8"/>
    {#each rays as ray}
      <line x1={ray.x1} y1={ray.y1} x2={ray.x2} y2={ray.y2} stroke="#fff3cf" stroke-opacity=".8" stroke-width=".9" stroke-linecap="round"/>
    {/each}
    <path d={glint(50, 30, 7)} fill="#fff"/>
  {/if}
</svg>

<style>
  svg { display: block; width: 100%; height: 100%; }
</style>
