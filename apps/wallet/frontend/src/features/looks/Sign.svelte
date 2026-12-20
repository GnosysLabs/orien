<script lang="ts">
  // Someone's star sign, right after their name wherever it shows (chat
  // bylines, posts, chat headings). Draws nothing when they wear none and own no collectable.
  import type { Look } from '../../services/community.ts';
  import Gem from '@lucide/svelte/icons/gem';
  import Emblem from './Emblem.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { emblemOf } from './looks.ts';
  let { look, size = 15 }: { look?: Look | null; size?: number } = $props();
  const item = $derived(emblemOf(look));
  const { t } = display();
</script>

<!-- A collector's gem: they own one of the Collectables. -->
{#if look?.gem}<span class="sign gem" title={t('Collector')} role="img" aria-label={t('Collector')}><Gem size={Math.round(size * .9)} strokeWidth={2.2}/></span>{/if}
{#if item}<span class="sign"><Emblem {item} {size}/></span>{/if}

<style>
  /* Its own small gap after the name, the same in running text and in rows. */
  .gem { color: #5ad1c9; }
  .sign { display: inline-flex; flex: none; vertical-align: middle; margin-inline-start: .3em; line-height: 0; }
</style>
