<script lang="ts">
  import { onMount } from 'svelte';
  import { useWalletSettings } from '../settings/navigation.ts';
  import Settings from '@lucide/svelte/icons/settings';
  import Check from '@lucide/svelte/icons/check';
  import Search from '@lucide/svelte/icons/search';
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { formatAmount } from '../../services/amount.ts';
  import type { Snapshot, WalletControls } from '../../services/wallet.ts';
  import { haptic, phone } from '../../platform.ts';

  let { snapshot, controls, close, trigger, slim }: {
    snapshot: Snapshot; controls: WalletControls; close: (focus: boolean) => void;
    trigger: HTMLButtonElement; slim: boolean;
  } = $props();
  const { t } = display();
  const manage = useWalletSettings();
  let menu: HTMLDivElement;
  let query = $state('');
  let balances = $state.raw<Record<string, string>>({});
  let loading = $state(false);
  const wallets = $derived(snapshot.wallets ?? []);
  const matches = $derived(wallets.filter(w =>
    (w.name + ' ' + w.address).toLowerCase().includes(query.trim().toLowerCase())
  ));

  function choose(address: string) {
    close(true);
    if (address !== snapshot.overview.address) { haptic(); controls.choose(address); }
  }

  // iPhone: the sheet closes when swiped down from its top or an unscrolled list.
  let swipe: number | undefined;
  function swipeStart(event: TouchEvent) {
    const list = menu.querySelector<HTMLElement>('.list');
    const touch = event.touches[0];
    swipe = touch && event.touches.length === 1 && !(list?.contains(event.target as Node) && list.scrollTop > 0)
      ? touch.clientY : undefined;
  }
  function swipeEnd(event: TouchEvent) {
    const touch = event.changedTouches[0];
    if (swipe !== undefined && touch && touch.clientY - swipe > 70) close(false);
    swipe = undefined;
  }

  function outside(event: Event) {
    if (event.target instanceof Node && !menu.contains(event.target) && !trigger.contains(event.target)) close(false);
  }

  function keyboard(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      close(true);
      return;
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    const choices = Array.from(menu.querySelectorAll('button'));
    const index = choices.findIndex(button => button === document.activeElement);
    const next = event.key === 'ArrowDown' ? index + 1 : index <= 0 ? choices.length - 1 : index - 1;
    if (choices.length) {
      event.preventDefault();
      choices[next % choices.length]?.focus();
    }
  }

  onMount(() => {
    let active = true;
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('focusin', outside, true);
    document.addEventListener('keydown', keyboard, true);
    // On the iPhone, focusing the search would raise the keyboard.
    if (!phone) menu.querySelector<HTMLElement>('input, button[aria-current="true"]')?.focus({ preventScroll: true });
    if (wallets.length > 1) {
      loading = true;
      void controls.balances().then(result => { if (active) balances = result; })
        .catch(() => {}).finally(() => { if (active) loading = false; });
    }
    return () => {
      active = false;
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('focusin', outside, true);
      document.removeEventListener('keydown', keyboard, true);
    };
  });
</script>

{#if phone}<div class="scrim" aria-hidden="true"></div>{/if}
<div class="menu" class:slim class:phone bind:this={menu} role="dialog" tabindex="-1" aria-label={t('Your wallets')}
  ontouchstart={phone ? swipeStart : undefined} ontouchend={phone ? swipeEnd : undefined}>
  {#if phone}<div class="grabber" aria-hidden="true"></div>{/if}
  <h2>{t('Your wallets')} <span>{wallets.length}</span></h2>
  {#if wallets.length > 4}
    <label>
      <Search size={15}/>
      <input aria-label={t('Search wallets')} placeholder={t('Search wallets')} spellcheck="false" autocomplete="off"
        bind:value={query} onkeydown={e => { if (e.key === 'Enter' && matches.length === 1) choose(matches[0]!.address); }}/>
    </label>
  {/if}
  <div class="list">
    {#each matches as wallet (wallet.address)}
      {@const current = wallet.address === snapshot.overview.address}
      {@const amount = current ? snapshot.overview.balance : balances[wallet.address]}
      <button aria-current={current ? 'true' : undefined} onclick={() => choose(wallet.address)}>
        <span class="glyph" aria-hidden="true">{#if wallet.icon}{wallet.icon}{:else}<Mark size={19}/>{/if}</span>
        <span class="identity">
          <strong>{wallet.name}</strong>
          <small dir="ltr" title={wallet.address}>{wallet.address.length > 20 ? wallet.address.slice(0, 8) + '…' + wallet.address.slice(-6) : wallet.address}</small>
        </span>
        <span class="value">{amount != null ? formatAmount(amount, false) : loading && !current ? '…' : '—'} <span>ORN</span></span>
        {#if current}<Check size={15}/>{/if}
      </button>
    {:else}
      <p>{t('No results')}</p>
    {/each}
  </div>
  {#if controls.manager}
    <div class="footer">
      <button onclick={() => { close(false); manage(); }}><span class="glyph"><Settings size={16}/></span>Manage wallets</button>
    </div>
  {/if}
</div>

<style>
  .footer { margin-top: 6px; padding-top: 5px; border-top: 1px solid var(--stroke); }
  .footer button { grid-template-columns: 24px 1fr; }
  .footer .glyph { color: var(--dim); }
  .menu {
    position: absolute; top: 102px; left: 12px; z-index: 5; width: min(348px, calc(100vw - 24px));
    padding: 6px; background: var(--panel); color: var(--ink); border: 1px solid var(--stroke);
    box-shadow: 0 10px 38px #0002, 0 2px 7px #0001; border-radius: 10px;
    max-height: calc(100vh - 124px); display: flex; flex-direction: column;
  }
  .slim { top: 10px; left: 64px; }
  /* iPhone: a sheet from the bottom, above the tab bar's place. */
  .phone {
    position: fixed; inset: auto 0 0; width: auto; top: auto; z-index: 31;
    max-height: 72dvh; padding: 8px 8px calc(10px + env(safe-area-inset-bottom));
    border-radius: 14px 14px 0 0; border-width: 1px 0 0; box-shadow: 0 -10px 40px #0006;
  }
  .phone button { min-height: 52px; }
  .phone .footer { margin-inline: -8px; padding-inline: 8px; }
  /* The sheet's grabber, as on iOS sheets: swipe down to close. */
  .grabber { flex: none; width: 36px; height: 5px; border-radius: 3px; background: var(--stroke); margin: 0 auto 4px; }
  .scrim { position: fixed; inset: 0; z-index: 30; background: #0007; }
  h2, label { display: flex; gap: 9px; align-items: center; font-size: 12.5px; }
  h2 { font-weight: 530; padding: 9px 11px 14px; }
  h2 span { color: var(--dim); margin-left: auto; font-weight: 430; }
  label { margin: 0 6px 8px; padding: 7px 6px; border: 1px solid var(--stroke); border-radius: 5px; color: var(--dim); }
  label:focus-within { border-color: var(--accent); }
  input:focus-visible, input { flex: 1; outline: none; color: var(--ink); }
  .list { overflow-y: auto; }
  button {
    width: 100%; padding: 10px 10px; text-align: left; display: grid;
    grid-template-columns: 24px minmax(0,1fr) auto 16px; align-items: center; gap: 9px;
    border-radius: 6px; color: var(--ink); font-size: 13px;
  }
  button:focus-visible { outline-offset: -2px; }
  button:hover { background: var(--surface); }
  button[aria-current] { background: var(--selected); }
  .glyph { display: grid; place-items: center; font-size: 18px; }
  strong, small { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  strong { font-weight: 520; }
  small { font: 11px ui-monospace, Menlo, monospace; color: var(--dim); margin-top: 4px; }
  .value { font-variant-numeric: tabular-nums; text-align: right; max-width: 132px; }
  .value span { font-size: 10.5px; color: var(--dim); }
  p { font-size: 13px; color: var(--dim); text-align: center; padding: 14px; }
</style>
