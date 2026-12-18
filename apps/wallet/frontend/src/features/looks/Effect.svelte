<script lang="ts">
  // A profile effect from the Rays shop: light and motion over the banner,
  // behind the avatar and name. It fills the nearest positioned box and never
  // takes a click. Hosts put it before the avatar and name, and give those a
  // position, so they paint on top of it.
  // That box must be its own layer (isolation: isolate). Otherwise the
  // effect's z-index lifts it over sticky tabs and headers while the box
  // scrolls under them.
  // Every effect but data rain is drawn on a canvas (fx/): one shared loop,
  // only while on screen, and one still frame for people who turn motion down.
  import type { Item } from './looks.ts';
  import Rain from './Rain.svelte';
  import { run } from './fx/engine.ts';
  import { effects } from './fx/index.ts';
  let { item, dense = 1 }: { item: Item; dense?: number } = $props();

  function draw(canvas: HTMLCanvasElement, { key, dense }: { key: string; dense: number }) {
    const fx = effects[key];
    const stop = fx ? run(canvas, fx, { dense }) : () => {};
    return { destroy: stop };
  }
</script>

<div class="effect {item.effect}" aria-hidden="true">
  {#if item.effect === 'data-rain'}<Rain/>
  {:else if item.effect && effects[item.effect]}
    {#key `${item.effect}:${dense}`}<canvas use:draw={{ key: item.effect, dense }}></canvas>{/key}
  {/if}
</div>

<style>
  .effect { position: absolute; inset: 0; pointer-events: none; overflow: hidden; z-index: 0; border-radius: inherit; }
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; display: block; }
  /* Data rain stays as it always was: over the avatar and name. */
  .data-rain { z-index: 3; background: linear-gradient(180deg, #03140b55, transparent 80%); }
</style>
