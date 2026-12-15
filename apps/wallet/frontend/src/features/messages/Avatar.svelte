<script lang="ts">
  import Users from '@lucide/svelte/icons/users-round';
  import type { Messenger } from '../../services/messages.ts';
  import { useRobot } from '../../services/robots.ts';
  import Mark from '../../components/Mark.svelte';
  import { frameOf } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import type { Look } from '../../services/community.ts';
  import Picture from './Picture.svelte';

  // A frame from the Rays shop is drawn inside the same size, so it never moves the layout.
  // Without a `look`, the one last seen for this account (by `id`, else by name) is
  // worn; `look={null}` when `name` is only a label, not an Orien account.
  let { name, file, kind = 'direct', load, size = 34, look, id }: {
    name: string; file?: string | null; kind?: string; load?: Messenger['picture']; size?: number; look?: Look | null; id?: number | null;
  } = $props();
  const robot = useRobot();
  const frame = $derived(kind === 'direct' ? frameOf(look !== undefined ? look : lookOf({ id, name })) : undefined);
</script>

{#snippet bot()}<img src={robot(name)} alt=""/>{/snippet}
{#snippet face()}
  <span class="face" aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'} class:room={kind === 'room'}>
    {#if kind === 'room'}<Mark size={size * 0.58}/>
    {:else if kind === 'group'}<Users size={size * 0.49}/>
    {:else if file && load}<Picture {file} {load} fallback={bot}/>
    {:else}{@render bot()}
    {/if}
  </span>
{/snippet}

{#if frame}
  <span class="look-frame look-{frame.art}" class:look-shaped={frame.shaped} aria-hidden="true" style:--s="{size}px" style:--look-tone={frame.tone}
    style:width={size + 'px'} style:height={size + 'px'}>{@render face()}</span>
{:else}
  {@render face()}
{/if}

<style>
  .face { flex: none; display: grid; grid-template: 100% / 100%; place-items: center; background: var(--selected);
    color: var(--quiet); border-radius: 50%; overflow: hidden; }
  .room { color: var(--background); background: var(--ink); }
  img { display: block; width: 100%; height: 100%; }
</style>
