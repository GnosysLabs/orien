<script lang="ts">
  import Users from '@lucide/svelte/icons/users-round';
  import type { Messenger } from '../../services/messages.ts';
  import { useRobot } from '../../services/robots.ts';
  import Mark from '../../components/Mark.svelte';
  import Picture from './Picture.svelte';

  let { name, file, kind = 'direct', load, size = 34 }: {
    name: string; file?: string | null; kind?: string; load?: Messenger['picture']; size?: number;
  } = $props();
  const robot = useRobot();
</script>

{#snippet bot()}<img src={robot(name)} alt=""/>{/snippet}

<span aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'} class:room={kind === 'room'}>
  {#if kind === 'room'}<Mark size={size * 0.58}/>
  {:else if kind === 'group'}<Users size={size * 0.49}/>
  {:else if file && load}<Picture {file} {load} fallback={bot}/>
  {:else}{@render bot()}
  {/if}
</span>

<style>
  span { flex: none; display: grid; grid-template: 100% / 100%; place-items: center; background: var(--selected);
    color: var(--quiet); border-radius: 50%; overflow: hidden; }
  .room { color: var(--background); background: var(--ink); }
  img { display: block; width: 100%; height: 100%; }
</style>
