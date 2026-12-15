<script lang="ts">
  // Someone's name in what they wear from the Rays shop: its colour and font,
  // and their star sign after it (sign = its size; 0 for none). A name with
  // too little room shrinks until it shows whole (looks/fit.ts); the sign
  // always stays beside it.
  import type { Look } from '../../services/community.ts';
  import { named } from './looks.ts';
  import Sign from './Sign.svelte';
  let { name, look, sign = 14 }: { name: string; look?: Look | null; sign?: number } = $props();
</script>

<span class="name"><bdi use:named={look}>{name}</bdi>{#if sign}<Sign {look} size={sign}/>{/if}</span>

<style>
  .name { display: inline-flex; align-items: center; min-width: 0; max-width: 100%; }
  bdi { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
</style>
