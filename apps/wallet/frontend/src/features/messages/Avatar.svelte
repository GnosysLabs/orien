<script lang="ts">
  import Users from '@lucide/svelte/icons/users-round';
  import type { Messenger } from '../../services/messages.ts';
  import Mark from '../../components/Mark.svelte';
  import Picture from './Picture.svelte';

  let { name, file, kind = 'direct', load, size = 34 }: {
    name: string; file?: string | null; kind?: string; load?: Messenger['picture']; size?: number;
  } = $props();
  const letters = $derived(name.split(/[ _]+/).filter(Boolean).slice(0, 2).map(n => n[0]).join('').toUpperCase());
</script>

<span aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'} class:room={kind === 'room'}>
  {#if kind === 'room'}<Mark size={size * 0.58}/>
  {:else if kind === 'group'}<Users size={size * 0.49}/>
  {:else}
    {letters}
    {#if file}<i><Picture {file} {load}/></i>{/if}
  {/if}
</span>

<style>
  span { position: relative; flex: none; display: grid; place-items: center; background: var(--selected);
    color: var(--quiet); font-size: 11.5px; font-weight: 530; border-radius: 50%; overflow: hidden; }
  .room { color: var(--background); background: var(--ink); }
  i { position: absolute; inset: 0; }
</style>
