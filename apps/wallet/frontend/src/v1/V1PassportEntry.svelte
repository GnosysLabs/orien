<script lang="ts">
  import Book from '@lucide/svelte/icons/book-open';
  import Postage from '../features/passport/Postage.svelte';
  import Cover from '../features/passport/Cover.svelte';
  import { coverFor, passport, stampActivity } from '../features/passport/context.ts';
  import { display } from '../preferences.svelte.ts';
  import type { Person } from '../services/community.ts';

  let { kind, member, viewer, dismiss }: {
    kind: 'menu' | 'notices' | 'cover' | 'swap'; member?: Person; viewer?: number; dismiss?: () => void;
  } = $props();
  const { t, tr, format } = display();
  const activity = stampActivity()!;
  const open = passport()!;
  const unread = $derived(activity.forViewer(viewer));
  const requests = $derived(activity.requests);
</script>

{#if kind === 'menu' && viewer}
  <button class="menu-row" onclick={() => { dismiss?.(); open(); }}>
    <span>{t('My Passport')}</span>
    {#if requests || unread.length}<b>{requests + unread.length}</b>{/if}
    <Book size={17}/>
  </button>
{:else if kind === 'notices' && viewer}
  {#if requests}
    <button class="ib-row nt-row unread" onclick={() => open(undefined, true)}>
      <Postage size={21}/>{requests === 1 ? t('1 pending stamp request') : format('{0} pending stamp requests', requests)}
    </button>
  {/if}
  {#each unread as award (award.key)}
    <button class="ib-row nt-row unread" onclick={() => open(undefined, false, award.key)}>
      <Book size={21}/><span>{t('Passport stamp earned')}<br/><strong>{tr(award.title)}</strong></span>
    </button>
  {/each}
{:else if kind === 'cover' && member}
  <h3>{t('Passport')}</h3>
  <Cover small name={member.name} color={coverFor(member.id, member.passportCover).color}
    fresh={member.id === viewer ? unread.length : 0}
    open={() => open(member, false, member.id === viewer ? unread[0]?.key : undefined)}/>
{:else if kind === 'swap' && viewer && member && member.id !== viewer}
  <button class="sl-act main" aria-label={t('Swap stamps')} title={t('Swap stamps')} onclick={() => { dismiss?.(); open(member, true); }}>
    <Postage size={20}/>
  </button>
{/if}

<style>
  .menu-row b { font-size: 12px; color: var(--accent); margin-left: auto; }
  .nt-row { gap: 14px; text-align: start; }
  .menu-row, .nt-row, .sl-act { min-width:44px; min-height:44px; }
</style>
