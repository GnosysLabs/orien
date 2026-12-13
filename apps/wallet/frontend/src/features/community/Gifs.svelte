<script lang="ts">
  import { tick } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { klipy, problem, type Draft, type Gif } from '../../services/community.ts';
  import { feed } from './feed.svelte.ts';
  import GifGrid from '../../components/GifGrid.svelte';
  let { draft }: { draft: Draft } = $props();
  const f = feed();
  const { t } = display();
  let term = $state('');
  const query = $derived(term.trim());
  let gifs = $state.raw<Gif[]>([]);
  let next = $state<number | null>(null);
  let busy = $state(true);
  let error = $state('');
  let grid: HTMLDivElement;
  let serial = 0;

  $effect(() => {
    const q = query;
    const token = ++serial;
    busy = true;
    gifs = [];
    next = null;
    const timer = setTimeout(() => void load(q, token, 1), q ? 350 : 0);
    return () => { ++serial; clearTimeout(timer); };
  });

  async function load(query: string, token: number, page: number) {
    busy = true; error = '';
    try {
      const result = await f.memory.gifs.page(query, page, () => f.call({ kind: 'gifs', term: query, page }));
      if (token !== serial) return;
      const list = result.gifs.filter(g => f.client.offline || (klipy(g.url) && klipy(g.preview)));
      gifs = [...gifs, ...list];
      next = result.next && result.next > page && list.length ? result.next : null;
      await tick();
    } catch (e) { if (token === serial) error = problem(e); }
    finally {
      if (token === serial) { busy = false; scroll(); }
    }
  }
  function scroll() {
    if (!error && next && !busy && grid && grid.scrollTop + grid.clientHeight >= grid.scrollHeight - 300) void load(query, serial, next);
  }
</script>

<input class="field" type="search" placeholder="Search KLIPY" aria-label="Search KLIPY" bind:value={term} maxlength="100"/>
<div class="scroll" onscroll={scroll} bind:this={grid}>
  {#key query}
    <GifGrid {gifs} cache={f.memory.gifs} client={f.client} pick={gif => { draft.gif = gif; f.dialog = undefined; }}/>
  {/key}
  {#if error}<div class="notice">{error}<button class="action" onclick={() => load(query, serial, next ?? 1)}>{t('Try again')}</button></div>
  {:else if busy}<div class="notice">{t('Loading…')}</div>
  {:else if !gifs.length}<div class="notice">No GIFs found.</div>{/if}
</div>
<small>Powered by KLIPY</small>

<style>
  .scroll { margin: 12px 0; height: min(47vh,360px); overflow-y: auto; }
</style>
