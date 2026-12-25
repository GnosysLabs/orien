<script lang="ts">
  import Users from '@lucide/svelte/icons/users-round';
  import type { Messenger, Person } from '../../services/messages.ts';
  import { useRobot } from '../../services/robots.ts';
  import Picture from './Picture.svelte';

  // A group's icon: the first face a little bigger in front, up to two more
  // behind it. One face alone carries the group badge, so it isn't taken for a direct message.
  let { faces, load, size }: { faces: Person[]; load?: Messenger['picture']; size: number } = $props();
  const robot = useRobot();

  type Spot = [left: number, top: number, width: number];
  // Shares of the icon's size, by how many faces there are, the front one first.
  const SPOTS: Spot[][] = [[], [[0, 0, .8]], [[0, .34, .66], [.44, 0, .56]], [[.2, .4, .6], [.52, 0, .48], [0, 0, .48]]];
  const BADGE: Spot = [.54, .54, .46];
  const spots = $derived(SPOTS[Math.min(faces.length, 3)]!);

  // What's behind is cut away around what's in front, so the row's own colour
  // shows between them, whether it's hovered, chosen or neither.
  function cut([x, y]: Spot, [left, top, width]: Spot) {
    const edge = (width / 2 + .05) * size;
    return `radial-gradient(circle at ${(left + width / 2 - x) * size}px ${(top + width / 2 - y) * size}px, transparent ${edge - .3}px, #000 ${edge + .3}px)`;
  }
</script>

<span class="group" aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'}>
  {#each spots as spot, i (faces[i]!.name)}
    {@const person = faces[i]!}
    {@const mask = spots.length === 1 ? cut(spot, BADGE) : i ? cut(spot, spots[0]!) : undefined}
    <span class="one" style:left={spot[0] * size + 'px'} style:top={spot[1] * size + 'px'} style:width={spot[2] * size + 'px'} style:height={spot[2] * size + 'px'}
      style:-webkit-mask-image={mask} style:mask-image={mask}>
      {#snippet bot()}<img src={robot(person.name)} alt=""/>{/snippet}
      {#if person.picture && load}<Picture file={person.picture} {load} fallback={bot}/>{:else}{@render bot()}{/if}
    </span>
  {/each}
  {#if spots.length === 1}<span class="badge" style:width={BADGE[2] * size + 'px'} style:height={BADGE[2] * size + 'px'}><Users size={size * .27}/></span>{/if}
</span>

<style>
  .group { position: relative; flex: none; display: block; }
  .one, .badge { position: absolute; border-radius: 50%; background: var(--selected); }
  .one { display: block; overflow: hidden; }
  .badge { right: 0; bottom: 0; display: grid; place-items: center; color: var(--ink); }
  img { display: block; width: 100%; height: 100%; }
</style>
