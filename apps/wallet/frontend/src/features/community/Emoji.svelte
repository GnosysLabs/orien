<script lang="ts">
  import { tick } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Post } from '../../services/community.ts';
  import data from '../../../../ui/vendor/emoji.js?raw';
  import { feed } from './feed.svelte.ts';

  let { post }: { post: Post } = $props();
  type Item = [string, string, string];
  type Category = [string, Item[]];
  const { t } = display();
  const f = feed();
  const key = 'orien.emoji.used';
  const sections: Record<string,string> = {
    often:'Frequently used', people:'Smileys & People', nature:'Animals & Nature', foods:'Food & Drink',
    activity:'Activity', places:'Travel & Places', objects:'Objects', symbols:'Symbols', flags:'Flags',
  };
  // Read just the bundled JSON from the legacy data file. No script injection.
  const categories: Category[] = JSON.parse(data.slice(data.indexOf('window.ORIEN_EMOJI = ') + 'window.ORIEN_EMOJI = '.length, data.lastIndexOf(';')));
  const all = categories.flatMap(([, list]) => list);
  let used: Record<string,number> = {};
  try { used = JSON.parse(localStorage.getItem(key) || '{}') || {}; } catch { /* Optional history. */ }
  const often = all.filter(([emoji]) => used[emoji]).sort(([a],[b]) => used[b]! - used[a]!).slice(0,18);
  const groups: Category[] = [['often', often.length ? often : f.reactions.map(e => all.find(([emoji]) => emoji === e) ?? [e,e,''])], ...categories];
  let query = $state('');
  let grid: HTMLDivElement;
  const terms = $derived(query.trim().toLowerCase().split(/\s+/).filter(Boolean));
  const shown = $derived<Category[]>(terms.length ? [['search', all.filter(([emoji,,words]) => terms.every(q => emoji === q || words.includes(q)))]] : groups);
  function pick(emoji: string) {
    used[emoji] = (used[emoji] ?? 0) + 1;
    try { localStorage.setItem(key,JSON.stringify(used)); } catch { /* Private browsing */ }
    f.react(post, emoji);
  }
  async function jump(i: number) {
    query = '';
    await tick();
    const section = grid.children.item(i);
    if (section instanceof HTMLElement) grid.scrollTop = section.offsetTop;
  }
</script>

<div class="line tabs">
  {#each groups as [id,list], i}
    <button class="icon" title={sections[id]} aria-label={sections[id]} onclick={() => jump(i)}>{i === 0 ? '◷' : list[0]?.[0]}</button>
  {/each}
</div>
<input class="field" type="search" bind:value={query} placeholder={t('Search emoji')} oninput={() => grid.scrollTop = 0}/>
<div class="grid" bind:this={grid}>
  {#each shown as [id,list]}
    <section>
      {#if sections[id]}<h3>{sections[id]}</h3>{/if}
      <div class="cells">
        {#each list as [emoji,name]}<button title={name} aria-label={name} onclick={() => pick(emoji)}>{emoji}</button>{/each}
      </div>
      {#if !list.length}<p class="notice">{t('No emoji found')}</p>{/if}
    </section>
  {/each}
</div>

<style>
  .tabs { overflow-x: auto; gap: 1px; justify-content: space-between; margin-bottom: 9px; }
  .tabs button { font-size: 18px; }
  .grid { position: relative; overflow-y: auto; height: min(45vh,330px); margin-top: 10px; }
  .cells { display: grid; grid-template-columns: repeat(auto-fill,minmax(33px,1fr)); }
  h3 { margin: 10px 0 6px; color: var(--dim); }
  .cells button { font-size: 21px; padding: 4px 0; border-radius: 5px; }
  .cells button:hover { background: var(--surface); }
</style>
