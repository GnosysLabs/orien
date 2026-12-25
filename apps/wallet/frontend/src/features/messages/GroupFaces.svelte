<script lang="ts">
  import Users from '@lucide/svelte/icons/users-round';
  import type { Messenger, Person } from '../../services/messages.ts';
  import { useRobot } from '../../services/robots.ts';
  import Picture from './Picture.svelte';
  let { faces, load, size, style }: { faces: Person[]; load?: Messenger['picture']; size: number; style: string } = $props();
  const robot = useRobot();
  const n = $derived(Math.min(3, faces.length));
  // x, y, diameter as shares of the icon; first is in front.
  const spots: Record<string, number[][][]> = {
    cluster: [[], [[0, 0, .8]], [[.36, .36, .64], [0, 0, .58]], [[.2, .46, .54], [.48, .02, .52], [0, .02, .52]]],
    front: [[], [[0, 0, .8]], [[0, .2, .8], [.5, 0, .5]], [[.12, .26, .74], [.54, 0, .46], [0, 0, .46]]],
    orbit: [[], [[.18, .18, .64]], [[.2, .2, .6], [.66, .0, .36]], [[.2, .2, .6], [.68, .02, .36], [-.04, .62, .36]]],
  };
  const place = $derived(spots[style]?.[n] ?? []);
  const gap = $derived(size * .05);
  // A clear ring where a face in front covers one behind, so any row colour shows through.
  function cut(i: number) {
    const [x, y, d] = place[i]!;
    const holes = place.slice(0, i).map(([a, b, e]) => `radial-gradient(circle at ${(a! + e! / 2 - x!) * size}px ${(b! + e! / 2 - y!) * size}px, transparent ${e! / 2 * size + gap - .3}px, #000 ${e! / 2 * size + gap + .3}px)`);
    return holes.length ? holes.join(',') : 'none';
  }
</script>

{#snippet face(p: Person)}{#snippet bot()}<img src={robot(p.name)} alt=""/>{/snippet}{#if p.picture && load}<Picture file={p.picture} {load} fallback={bot}/>{:else}{@render bot()}{/if}{/snippet}

<span class="crew g {style}" aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'}>
  {#if style === 'slices' && n > 1}
    <span class="pie n{n}">{#each faces.slice(0, 3) as p}<span class="cell">{@render face(p)}</span>{/each}</span>
  {:else}
    {#if style === 'orbit'}<svg viewBox="0 0 36 36"><circle cx="18" cy="18" r="16.4"/></svg>{/if}
    {#each (style === 'slices' ? [[0, 0, .8]] : place) as [x, y, d], i}
      <span class="one" style:left={x! * size + 'px'} style:top={y! * size + 'px'} style:width={d! * size + 'px'} style:height={d! * size + 'px'}
        style:-webkit-mask={style === 'slices' ? 'none' : cut(i)} style:mask={style === 'slices' ? 'none' : cut(i)} style:mask-composite="intersect">{@render face(faces[i]!)}</span>
    {/each}
    {#if n === 1 && style !== 'orbit'}<span class="badge" style:width={size * .46 + 'px'} style:height={size * .46 + 'px'}><Users size={size * .27}/></span>{/if}
  {/if}
</span>

<style>
  .g { position: relative; flex: none; display: block; }
  .one { position: absolute; border-radius: 50%; overflow: hidden; background: var(--selected); display: block; }
  img { display: block; width: 100%; height: 100%; object-fit: cover; }
  svg { position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; }
  circle { fill: none; stroke: var(--ink); stroke-opacity: .38; stroke-width: 1; }
  .orbit .one:nth-of-type(n+2) { box-shadow: none; }
  .badge { position: absolute; right: 0; bottom: 0; border-radius: 50%; display: grid; place-items: center; background: var(--selected); color: var(--ink); box-shadow: 0 0 0 1.5px var(--panel); }
  .pie { display: grid; gap: 1.5px; width: 100%; height: 100%; border-radius: 50%; overflow: hidden; grid-template-columns: 1fr 1fr; }
  .pie .cell { overflow: hidden; min-width: 0; min-height: 0; display: block; }
  .pie.n2 .cell { grid-row: 1; }
  .pie.n3 .cell:first-child { grid-row: 1 / 3; }
</style>
