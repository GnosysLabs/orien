<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import type { Act, Gif, Messenger } from '../../services/messages.ts';
  import GifGrid from '../../components/GifGrid.svelte';
  import { useMessages } from './mailbox.svelte.ts';
  import { problem } from './model.ts';

  let { act, client, gif }: {
    act: Act; client: Messenger; gif: (item: Gif) => void;
  } = $props();
  const { t } = display();
  const { mailbox } = useMessages();
  let query = $state('');
  const term = $derived(query.trim().toLowerCase());
  let gifs = $state.raw<Gif[]>([]);
  let next = $state<number | null>(null);
  let loading = $state(false);
  let issue = $state('');
  let revision = 0;
  async function load(q: string, page: number, id: number) {
    loading = true;
    issue = '';
    try {
      const data = await mailbox.gifs.page(q, page, () => act({ kind: 'gifs', term: q, page }));
      if (revision !== id) return;
      gifs = page === 1 ? data.gifs : [...gifs, ...data.gifs];
      next = data.next && data.next > page && data.gifs.length ? data.next : null;
    } catch (error) { if (revision === id) issue = problem(error); }
    finally { if (revision === id) loading = false; }
  }
  $effect(() => {
    const q = term;
    const id = ++revision;
    loading = true;
    gifs = [];
    next = null;
    const timer = setTimeout(() => load(q, 1, id), q ? 320 : 0);
    return () => { ++revision; clearTimeout(timer); };
  });
</script>

<input placeholder={t('Search')} aria-label={t('Search')} bind:value={query} maxlength="100" autocomplete="off"/>
<small>GIFs by KLIPY</small>
{#key term}
  <div class="gifs" aria-busy={loading}>
    <GifGrid {gifs} cache={mailbox.gifs} {client} pick={gif} square
      next={loading || issue ? null : next} loadMore={page => load(term, page, revision)}/>
    {#if loading}<small role="status">{t('Loading…')}</small>
    {:else if issue}<p role="alert">{issue}</p><button class="action" onclick={() => load(term, next ?? 1, revision)}>{t('Try again')}</button>
    {:else if !gifs.length}<small>{t('No results')}</small>{/if}
  </div>
{/key}

<style>
  .gifs { overflow: auto; max-height: 50vh; overscroll-behavior: contain; }
  small[role="status"] { display: block; padding: 8px 0; text-align: center; }
</style>
