<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import type { Act, Gif, Messenger } from '../../services/messages.ts';
  import Picture from './Picture.svelte';
  import { problem } from './model.ts';

  let { act, picture, gif }: {
    act: Act; picture: Messenger['picture']; gif: (item: Gif) => void;
  } = $props();
  const { t } = display();
  let query = $state('');
  const term = $derived(query.trim().toLowerCase());
  let gifs = $state.raw<Gif[]>([]);
  let next = $state<number | null>();
  let loading = $state(false);
  let issue = $state('');
  let revision = 0;
  async function load(q: string, page: number, id: number) {
    loading = true;
    issue = '';
    try {
      const data = await act({ kind: 'gifs', term: q, page });
      if (revision !== id) return;
      gifs = page === 1 ? data.gifs : [...gifs, ...data.gifs];
      next = data.next;
    } catch (error) { if (revision === id) issue = problem(error); }
    finally { if (revision === id) loading = false; }
  }
  $effect(() => {
    const q = term;
    const id = ++revision;
    loading = true;
    gifs = [];
    next = null;
    const timer = setTimeout(() => load(q, 1, id), 320);
    return () => { ++revision; clearTimeout(timer); };
  });
</script>

<input placeholder={t('Search')} aria-label={t('Search')} bind:value={query} maxlength="100" autocomplete="off"/>
<small>GIFs by KLIPY</small>
<div class="gifs">
  {#each gifs as item}
    <button aria-label="GIF" onclick={() => gif(item)}><Picture file={item.preview} load={picture} label="GIF"/></button>
  {/each}
</div>
{#if loading}<small>{t('Loading…')}</small>
{:else if issue}<p role="alert">{issue}</p><button class="action" onclick={() => load(term, next ?? 1, revision)}>{t('Try again')}</button>
{:else if next}<button class="action" onclick={() => load(term, next!, revision)}>{t('Show more')}</button>
{:else if !gifs.length}<small>{t('No results')}</small>{/if}

<style>
  .gifs { display: grid; overflow: auto; grid-template-columns: repeat(3, minmax(0, 1fr)); grid-auto-rows: max-content; align-content: start; max-height: 50vh; gap: 5px; }
  .gifs button { position: relative; display: block; height: 0; padding: 0 0 100%; align-self: start; border-radius: 7px; overflow: hidden; background: var(--selected); }
  .gifs button :global(span) { position: absolute; inset: 0; }
</style>
