<script lang="ts">
  import { renderSVG } from 'uqr';
  import Link from '@lucide/svelte/icons/link';
  import Copy from '@lucide/svelte/icons/copy';
  import Check from '@lucide/svelte/icons/check';
  import Share from '@lucide/svelte/icons/share-2';
  import Chat from '@lucide/svelte/icons/message-circle';
  import Modal from '../../components/Modal.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import Emblem from './Emblem.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { CrewPage } from '../../services/community.ts';

  let { page, picture, close }: { page: CrewPage; picture: (name: string) => Promise<string>; close: () => void } = $props();
  const { t, format, settings } = display();
  const crew = $derived(page.crew!);
  const link = $derived(page.link ?? '');
  const shown = $derived(link.replace(/^https?:\/\//, ''));
  let copied = $state<'link' | 'message' | ''>('');
  const qr = $derived.by(() => {
    try { return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(renderSVG(link, { ecc: 'M', border: 2 })); }
    catch { return null; }
  });
  const message = $derived(format('Mine ORN with me in {0} on Orien. Join with my link within 12 hours of signing up: {1}', crew.name, link));
  const days = $derived(new Intl.DateTimeFormat(settings.language, { day: 'numeric', month: 'short' }));
  const counted = $derived((page.goals ?? []).find(g => g.goal === 'recruit')?.done ?? 0);

  async function copy(text: string, which: 'link' | 'message') {
    try { await navigator.clipboard.writeText(text); copied = which; setTimeout(() => { if (copied === which) copied = ''; }, 1600); } catch { /* Shown below as the link itself. */ }
  }
  async function share() {
    try { await navigator.share({ title: crew.name, text: message, url: link }); } catch { /* Cancelled. */ }
  }
</script>

<Modal title={format('Invite to {0}', crew.name)} size="wide" {close}>
  <div class="intro">
    <Emblem emblem={crew.emblem} colour={crew.colour} size={38}/>
    <p>{t('Anyone new who joins with your link and mines 10 hours moves the crew’s goal.')}</p>
  </div>
  <div class="share">
    <div>
      <p class="link"><Link size={15}/><span>{shown}</span></p>
      <div class="buttons">
        <button class="action primary" onclick={() => copy(link, 'link')}>{#if copied === 'link'}<Check size={15}/>{t('Copied')}{:else}<Copy size={15}/>{t('Copy link')}{/if}</button>
        {#if typeof navigator.share === 'function'}<button class="action" onclick={share}><Share size={15}/>{t('Share')}</button>{/if}
        <button class="action" onclick={() => copy(message, 'message')}>{#if copied === 'message'}<Check size={15}/>{t('Copied')}{:else}<Chat size={15}/>{t('Copy a message')}{/if}</button>
      </div>
    </div>
    {#if qr}<img class="qr" src={qr} alt={t('QR code of your invite link')}/>{/if}
  </div>
  <div class="gets">
    <div><small>{t('Your friend gets')}</small><b>{t('A crew to mine and chat with')}</b>
      <p>{t('And a share of every crew reward in weeks they mine 3 hours or more.')}</p></div>
    <div><small>{t('Your crew gets')}</small><b>{format('{0} of 5 toward 300 Rays each', Math.min(5, counted + 1))}</b>
      <p>{t('And +50 Rays for you, as the one who invited them.')}</p></div>
  </div>
  <h3>{format('Your invites · {0}', page.invites?.length ?? 0)}</h3>
  {#if !page.invites?.length}
    <p class="empty">{t('No one has joined with your link yet. New accounts have 12 hours after signing up to join with it.')}</p>
  {/if}
  {#each page.invites ?? [] as row (row.id)}
    <div class="row">
      <Avatar name={row.name} file={row.picture} id={row.id} load={picture} size={34}/>
      <div class="who"><b>{row.name}</b><small>{format('Joined {0}', days.format(new Date(row.joined * 1000)))}</small></div>
      {#if row.status === 'counted'}
        <span class="done"><Check size={14}/>{t('Counted · +50 Rays')}</span>
      {:else if row.status === 'mining'}
        <span class="bar"><i style:width={(row.hours / row.needs) * 100 + '%'}></i></span>
        <b class="hours">{format('{0} of {1} h', row.hours, row.needs)}</b>
      {:else}
        <span class="quiet">{row.status === 'shared' ? t('Same connection as another new miner') : row.status === 'left' ? t('Left the crew') : t('Didn’t mine 10 hours in 7 days')}</span>
      {/if}
    </div>
  {/each}
</Modal>

<style>
  .intro { display: flex; gap: 14px; align-items: center; color: var(--dim); font-size: 13.5px; line-height: 1.45; }
  .share { display: flex; gap: 20px; align-items: center; margin: 18px 0; padding: 16px 0; border-top: 1px solid var(--divider); border-bottom: 1px solid var(--divider); }
  .share > div { flex: 1; min-width: 0; }
  .link { display: flex; gap: 10px; align-items: center; padding: 11px 14px; border: 1px solid var(--stroke); border-radius: 10px; font-family: ui-monospace, monospace; font-size: 13px; }
  .link span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .buttons { display: flex; gap: 8px; flex-wrap: wrap; margin-top: 12px; }
  .qr { width: 132px; height: 132px; border-radius: 10px; background: white; image-rendering: pixelated; flex: none; }
  .gets { display: grid; grid-template-columns: 1fr 1fr; gap: 20px; padding-bottom: 16px; border-bottom: 1px solid var(--divider); }
  .gets small { display: block; color: var(--dim); font-size: 12px; }
  .gets b { display: block; margin: 4px 0; font-size: 14px; font-weight: 600; }
  .gets p { color: var(--dim); font-size: 12.5px; line-height: 1.45; }
  h3 { margin: 16px 0 4px; font-size: 13px; font-weight: 600; }
  .empty { color: var(--dim); font-size: 13px; padding: 8px 0; }
  .row { display: flex; align-items: center; gap: 12px; padding: 11px 0; border-bottom: 1px solid var(--divider); }
  .row:last-child { border-bottom: 0; }
  .who { flex: 1; min-width: 0; }
  .who b { display: block; font-size: 13.5px; font-weight: 600; }
  .who small, .quiet { color: var(--dim); font-size: 12px; }
  .done { display: flex; gap: 6px; align-items: center; color: var(--dim); font-size: 12.5px; }
  .bar { width: 120px; height: 5px; border-radius: 3px; background: var(--surface); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 3px; background: linear-gradient(90deg, #c9b8ff, #ff9dc4); }
  .hours { font-size: 13px; font-weight: 600; min-width: 64px; text-align: right; }
  @media (max-width: 640px) { .share { flex-direction: column; align-items: stretch; } .qr { align-self: center; } .gets { grid-template-columns: 1fr; } }
</style>
