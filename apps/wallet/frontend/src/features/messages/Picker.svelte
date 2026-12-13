<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import type { Act, Gif, Messenger } from '../../services/messages.ts';
  import emojiSource from '../../../../ui/vendor/emoji.js?raw';
  import Picture from './Picture.svelte';
  import { problem } from './model.ts';

  let { act, picture, react, gif, busy }: {
    act: Act; picture: Messenger['picture']; react?: (emoji: string) => void;
    gif?: (item: Gif) => void; busy: boolean;
  } = $props();
  const { t } = display();
  type Category = [string, [string, string, string][]];
  // Read the shared offline catalogue as data without executing the legacy script.
  const categories: Category[] = JSON.parse(emojiSource.slice(emojiSource.indexOf('[['), emojiSource.lastIndexOf(';')));
  let category = $state(0);
  let query = $state('');
  const term = $derived(query.trim().toLowerCase());
  const matches = $derived(term ? categories.flatMap(([, list]) => list).filter(([emoji,, tags]) =>
    tags.includes(term) || emoji === term) : categories[category]![1]);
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
    if (!gif) return;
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
{#if react}
  {#if !term}
    <div class="categories">
      {#each categories as [name, list], i}
        <button class="icon" aria-pressed={category === i} title={name} onclick={() => category = i}>{list[0]?.[0]}</button>
      {/each}
    </div>
  {/if}
  <div class="grid">
    {#each matches as [emoji, name]}
      <button class="icon" title={name} aria-label={name} disabled={busy} onclick={() => react?.(emoji)}>{emoji}</button>
    {:else}<small>{t('No results')}</small>{/each}
  </div>
{:else if gif}
  <small>GIFs by KLIPY</small>
  <div class="grid gifs">
    {#each gifs as item}
      <button aria-label="GIF" onclick={() => gif?.(item)}><Picture file={item.preview} load={picture} label="GIF"/></button>
    {/each}
  </div>
  {#if loading}<small>{t('Loading…')}</small>
  {:else if issue}<p role="alert">{issue}</p><button class="action" onclick={() => load(term, next ?? 1, revision)}>{t('Try again')}</button>
  {:else if next}<button class="action" onclick={() => load(term, next!, revision)}>{t('Show more')}</button>
  {:else if !gifs.length}<small>{t('No results')}</small>{/if}
{/if}

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(35px, 1fr)); max-height: min(32vh, 240px); overflow: auto; gap: 2px; }
  .categories { display: flex; gap: 3px; flex-wrap: wrap; }
  .grid .icon { font-size: 21px; min-height: 35px; }
  .gifs { grid-template-columns: repeat(3, minmax(0, 1fr)); grid-auto-rows: max-content; align-content: start; max-height: 50vh; gap: 5px; }
  .gifs button { position: relative; display: block; height: 0; padding: 0 0 100%; align-self: start; border-radius: 7px; overflow: hidden; background: var(--selected); }
  .gifs button :global(span) { position: absolute; inset: 0; }
</style>
