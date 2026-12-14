<script lang="ts">
  import { tick } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Post } from '../../services/community.ts';
  import EmojiGrid from '../../components/EmojiGrid.svelte';
  import { emojiPicker, sections } from '../../components/emoji.ts';
  import { feed } from './feed.svelte.ts';

  let { post }: { post: Post } = $props();
  const { t } = display();
  const f = feed();
  const { groups, search, remember } = emojiPicker(f.reactions);
  let query = $state('');
  let grid: EmojiGrid;
  const shown = $derived(search(query));
  function pick(emoji: string) {
    remember(emoji);
    f.react(post, emoji);
  }
  async function jump(i: number) {
    query = '';
    await tick();
    grid.jump(i);
  }
</script>

<div class="line tabs">
  {#each groups as [id,list], i}
    <button class="icon" title={t(sections[id]!)} aria-label={t(sections[id]!)} onclick={() => jump(i)}>{i === 0 ? '◷' : list[0]?.[0]}</button>
  {/each}
</div>
<input class="field" type="search" bind:value={query} placeholder={t('Search emoji')} oninput={() => grid.jump(0)}/>
<EmojiGrid bind:this={grid} {shown} {pick} community/>

<style>
  .tabs { overflow-x: auto; gap: 1px; justify-content: space-between; margin-bottom: 9px; }
  .tabs button { font-size: 18px; }
</style>
