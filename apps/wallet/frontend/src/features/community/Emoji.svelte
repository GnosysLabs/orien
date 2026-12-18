<script lang="ts">
  import { tick } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Post } from '../../services/community.ts';
  import EmojiGrid from '../../components/EmojiGrid.svelte';
  import { emojiPicker, sections } from '../../components/emoji.ts';
  import { feed } from './feed.svelte.ts';
  import SuperSwitch from '../messages/SuperSwitch.svelte';

  let { post }: { post: Post } = $props();
  const { t } = display();
  const f = feed();
  const { groups, search, remember } = emojiPicker(f.reactions);
  let query = $state('');
  // Off each time it opens: a super reaction spends Rays.
  let boost = $state(false);
  let grid: EmojiGrid;
  const shown = $derived(search(query));
  function pick(emoji: string) {
    remember(emoji);
    f.react(post, emoji, boost);
  }
  async function jump(i: number) {
    query = '';
    await tick();
    grid.jump(i);
  }
</script>

<div class="super"><SuperSwitch bind:on={boost}/></div>
<div class="line tabs">
  {#each groups as [id,list], i}
    <button class="icon" title={t(sections[id]!)} aria-label={t(sections[id]!)} onclick={() => jump(i)}>{i === 0 ? '◷' : list[0]?.[0]}</button>
  {/each}
</div>
<input class="field" type="search" bind:value={query} placeholder={t('Search emoji')} oninput={() => grid.jump(0)}/>
<div class="pick" class:boost><EmojiGrid bind:this={grid} {shown} {pick} community/></div>

<style>
  .tabs { overflow-x: auto; gap: 1px; justify-content: space-between; margin-bottom: 9px; }
  .tabs button { font-size: 18px; }
  /* The Super switch: a band across the whole dialog, under its title. */
  .super { display: contents; --gutter: 26px; }
  .super :global(.super-switch) { margin-top: -6px; border-top: 1px solid var(--stroke); }
  .pick { display: contents; }
  .boost :global(.grid button:is(:hover, :focus-visible)) { background: linear-gradient(135deg, #f4b6d466, #b8c7ff66, #a6ead666); }
</style>
