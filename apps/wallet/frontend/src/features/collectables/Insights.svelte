<script lang="ts">
  import Grid from '@lucide/svelte/icons/layout-grid';
  import Users from '@lucide/svelte/icons/users-round';
  import Pulse from '@lucide/svelte/icons/activity';
  import { display } from '../../preferences.svelte.ts';
  import type { CollectableRow, CommunityClient } from '../../services/community.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { owners } from './activity.ts';
  import { numbered, pieceName, posterUrl, priceUnits, type Collection } from './collections.ts';
  import Sales from './Sales.svelte';

  const tabs = [['Gallery', Grid], ['Holders', Users], ['Activity', Pulse]] as const;
  let { collection, tab = $bindable(), rows, client, viewer, listingError, reload, open }: {
    collection: Collection; tab: typeof tabs[number][0]; rows: Record<number, CollectableRow>;
    client?: CommunityClient; viewer?: number | null; listingError: boolean;
    reload: () => Promise<void>; open: (n: number) => void;
  } = $props();
  const { t } = display();
  const listings = $derived(Object.values(rows));
  const holders = $derived(owners(listings));
  const floor = $derived.by(() => {
    if (!listings.length) return collection.floor;
    const prices = listings.map(row => priceUnits(row.price)).filter(p => p !== undefined);
    return prices.length ? Math.min(...prices) : null;
  });

  $effect(() => {
    if (tab === 'Gallery' || !viewer) return;
    const refresh = () => { if (!document.hidden) void reload(); };
    const timer = setInterval(refresh, 60_000);
    document.addEventListener('visibilitychange', refresh);
    return () => { clearInterval(timer); document.removeEventListener('visibilitychange', refresh); };
  });
</script>

<nav aria-label={collection.name}>
  {#each tabs as [key, Icon]}
    <button type="button" aria-pressed={key === tab} onclick={() => { if (tab !== key && key !== 'Gallery') void reload(); tab = key; }}><Icon size={16}/>{t(key)}</button>
  {/each}
</nav>

{#if tab !== 'Gallery' && listingError}
  <button class="action" onclick={reload}>{t('Try again')}</button>
{/if}
{#if tab === 'Holders'}
  {#if !client || !viewer}
    <p>{t('Sign in to Orien Network first.')}</p>
  {:else if !listings.length && !listingError}
    <p role="status">{t('Loading…')}</p>
  {:else if listings.length}
    <ol>
      {#each holders as holder, i (holder.name)}
        <li>
          <span class="rank">{i + 1}</span>
          <Avatar name={holder.name} file={holder.picture} load={client.picture} size={38}/>
          <div class="identity">
            <strong>{holder.name}</strong>
            <span>{holder.pieces.length} {holder.pieces.length === 1 ? t('piece') : t('pieces')}</span>
          </div>
          <div class="works">
            {#each holder.pieces as n (n)}
              {@const label = '#' + numbered(n) + ' · ' + pieceName(collection, n)}
              <button type="button" title={label} aria-label={label} onclick={() => open(n)}>
                <img loading="lazy" src={posterUrl(collection.id,n,false)} alt=""/>
                <span>#{numbered(n)}</span>
              </button>
            {/each}
          </div>
        </li>
      {/each}
    </ol>
  {/if}
{:else if tab === 'Activity'}
  <Sales id={collection.id} {collection} {open} {floor} count={listings.length ? holders.length : undefined}/>
{/if}

<style>
  nav { display:flex; gap:clamp(14px,3cqi,32px); border-bottom:1px solid var(--stroke); overflow-x:auto; }
  nav button { display:flex; align-items:center; justify-content:center; gap:7px; padding:10px 2px 13px; background:none; border:0; border-bottom:2px solid transparent; color:var(--dim); font-size:14px; font-weight:550; }
  nav button[aria-pressed="true"] { color:var(--ink); border-bottom-color:var(--accent); }
  nav button:hover { color:var(--ink); }
  button { cursor:pointer; }
  ol { margin:0; padding:0; list-style:none; }
  li { display:grid; grid-template-columns:26px 38px minmax(110px,1fr) minmax(0,3fr); align-items:center; gap:13px; padding:15px 2px; border-bottom:1px solid var(--stroke); }
  .rank, .identity span, p { color:var(--dim); font-size:13px; }
  .rank { text-align:center; font-variant-numeric:tabular-nums; }
  .identity { display:grid; gap:4px; overflow-wrap:anywhere; font-size:15px; }
  .works { display:flex; justify-content:flex-end; gap:7px; flex-wrap:wrap; }
  .works button { position:relative; width:min(106px,calc((100% - 14px)/3)); aspect-ratio:16/9; padding:0; overflow:hidden; border-radius:9px; background:var(--panel); border:1px solid var(--stroke); }
  .works button:hover { border-color:var(--accent); }
  img { width:100%; height:100%; object-fit:cover; display:block; }
  .works span { position:absolute; bottom:4px; left:4px; padding:2px 5px; color:white; background:#000b; border-radius:5px; font-size:11px; font-weight:600; }
  @container cbx (max-width: 590px) {
    li { grid-template-columns:20px 38px 1fr; gap:10px; }
    .works { grid-column:2/-1; justify-content:flex-start; }
    nav { justify-content:space-between; gap:8px; }
    nav button { font-size:13px; gap:4px; }
  }
</style>
