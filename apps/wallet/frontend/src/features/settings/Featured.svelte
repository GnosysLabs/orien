<script lang="ts">
  import { onMount } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { CommunityClient } from '../../services/community.ts';
  import { catalog, refreshCatalog } from '../collectables/catalog.svelte.ts';
  import { pieceName } from '../collectables/collections.ts';

  // Pick one collectable you own to show above your details on your profile.
  let { client, viewer }: { client: CommunityClient; viewer: number } = $props();
  const { t } = display();
  type Owned = { collection: string; n: number; name: string; of: string; featured: boolean };
  let owned = $state<Owned[]>([]);
  let loaded = $state(false);
  let busy = $state(false);
  let problem = $state('');

  async function load() {
    const found: Owned[] = [];
    await refreshCatalog(client, viewer, true);
    for (const collection of catalog.entries) {
      if (!collection.names.length || collection.mine === 0) continue;
      try {
        const answer = await client.request(viewer, { kind: 'collectables', collection: collection.id });
        for (const row of answer.items) {
          if (row.mine) found.push({ of: collection.name, collection: collection.id, n: row.n, name: pieceName(collection, row.n), featured: !!row.featured });
        }
      } catch { /* leave this collection out until the next visit */ }
    }
    owned = found;
    loaded = true;
  }
  onMount(() => { void load(); });

  async function choose(pick?: Owned) {
    if (busy) return;
    busy = true; problem = '';
    try {
      await client.request(viewer, { kind: 'collectable_feature', collection: pick?.collection ?? null, n: pick?.n ?? null });
      owned = owned.map(o => ({ ...o, featured: o === pick }));
    } catch { problem = t('Couldn’t save that. Try again.'); }
    finally { busy = false; }
  }
</script>

<h3>{t('Featured collectable')}</h3>
{#if loaded && !owned.length}
  <p class="dim">{t('You don’t own any collectables yet.')}</p>
{:else}
  <p class="dim">{t('Pick one you own to show above your details on your profile. Everyone sees it move.')}</p>
  <div class="picks">
    <button type="button" class="ui-chip" aria-pressed={!owned.some(o => o.featured)} disabled={busy || !loaded} onclick={() => choose()}>{t('None')}</button>
    {#each owned as o (o.collection + '/' + o.n)}
      <button type="button" class="ui-chip" aria-pressed={o.featured} disabled={busy} onclick={() => choose(o)}>{o.of} · {o.name}</button>
    {/each}
  </div>
  {#if problem}<p class="dim" role="alert">{problem}</p>{/if}
{/if}

<style>
  .picks { display: flex; flex-wrap: wrap; gap: 8px; }
</style>
