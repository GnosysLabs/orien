<script lang="ts">
  // Someone's star sign, right after their name wherever it shows (chat
  // bylines, posts, chat headings). Draws nothing when they wear none.
  import type { Look } from '../../services/community.ts';
  import Emblem from './Emblem.svelte';
  import { emblemOf } from './looks.ts';
  let { look, size = 15 }: { look?: Look | null; size?: number } = $props();
  const item = $derived(emblemOf(look));
</script>

{#if item}<span class="sign"><Emblem {item} {size}/></span>{/if}

<style>
  /* Its own small gap after the name, the same in running text and in rows. */
  .sign { display: inline-flex; flex: none; vertical-align: middle; margin-inline-start: .3em; line-height: 0; }
</style>
