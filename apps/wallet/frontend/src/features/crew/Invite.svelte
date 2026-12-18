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
  const message = $derived(format('Mine or stake ORN with me in {0} on Orien. Join within 12 hours of signing up. {1}', crew.name, link));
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
    <p>{t('New accounts have 12 hours to join with your link. Within 7 days, mine 10 qualifying hours or keep 100 ORN staked for 72 hours.')}</p>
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
    <div><small>{t('Your friend gets')}</small><b>{t('A crew to mine, stake and chat with')}</b>
      <p>{t('Mine 3 hours or keep 100 ORN staked all week to qualify for crew rewards.')}</p></div>
    <div><small>{t('Your crew gets')}</small><b>{format('{0} newcomers this week', counted)}</b>
      <p>{t('Earn up to 50 Rays per qualifying invite. One per connection, up to 10 newcomers per crew each week.')}</p></div>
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
        <span class="done"><Check size={14}/>{row.earned ? format('Counted · +{0} Rays', row.earned) : t('Counted')}</span>
      {:else if row.status === 'mining'}
        <span class="progress">
          <small>{format('Mining · {0}/{1} h', row.hours, row.needs)}</small>
          <small>{format('Staking · {0}/72 h', row.stake_hours ?? 0)}</small>
          <small>{format('Until {0}', new Date(row.until * 1000).toLocaleString(settings.language, { dateStyle: 'medium', timeStyle: 'short' }))}</small>
        </span>
      {:else}
        <span class="quiet">{row.status === 'shared' ? t('Same connection as another newcomer') : row.status === 'left' ? t('Left the crew') : t('Qualification window closed')}</span>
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
  .progress { display: grid; text-align: right; gap: 3px; font-variant-numeric: tabular-nums; }
  .progress small:last-child { color: var(--dim); }
  @media (max-width: 640px) { .share { flex-direction: column; align-items: stretch; } .qr { align-self: center; } .gets { grid-template-columns: 1fr; } }
</style>
