<script lang="ts">
  import LockKeyhole from '@lucide/svelte/icons/lock-keyhole';
  import { display } from '../preferences.svelte.ts';

  /**
   * The one way the wallet asks to verify a wallet's Bitcoin, EVM and Solana
   * receiving addresses on this device. Every coin tab and every Send,
   * Receive and Swap sheet shows this same strip, so the words, the button
   * and its place never change. One unlock covers every network. The strip
   * lies flat across its column (hairline above and below, edge to edge)
   * and stacks itself when the column is narrow, like a side sheet.
   */
  let { unlock, disabled = false, flush = false }: {
    unlock: () => Promise<unknown> | unknown;
    disabled?: boolean;
    /** Right under another full-width line: share it rather than draw a second one. */
    flush?: boolean;
  } = $props();
  const { t, tr } = display();
  let working = $state(false);
  let issue = $state('');

  async function run() {
    if (working || disabled) return;
    working = true;
    issue = '';
    try { await unlock(); }
    catch (error) { issue = tr(String(error)); }
    finally { working = false; }
  }
</script>

<section class="unlock" class:flush aria-label={t('Addresses locked on this device')}>
  <div class="row">
    <span class="glyph" aria-hidden="true"><LockKeyhole size={17}/></span>
    <div class="copy">
      <h3>{t('Addresses locked on this device')}</h3>
      <p>{t('Unlock once to show balances, activity and receiving addresses for every network. No funds move.')}</p>
    </div>
    <button class="action primary" disabled={working || disabled} aria-busy={working} onclick={run}>
      {working ? t('Unlocking…') : t('Unlock addresses')}
    </button>
  </div>
  {#if issue}<p class="issue" role="alert">{issue}</p>{/if}
</section>

<style>
  /* Lines reach both edges of the column; the words keep its padding (--gutter). */
  .unlock {
    container-type: inline-size;
    margin: 18px calc(var(--gutter, 0px) * -1) 0;
    padding: 18px var(--gutter, 0px);
    border-block: 1px solid var(--stroke);
  }
  .flush { margin-top: 0; border-top: 0; }
  .row {
    display: grid; align-items: center; gap: 4px 14px;
    grid-template-columns: auto minmax(0, 1fr) auto;
    grid-template-areas: 'glyph copy button';
  }
  .glyph {
    grid-area: glyph; display: grid; place-items: center; width: 36px; height: 36px;
    border: 1px solid var(--stroke); border-radius: 9px; color: var(--ink); background: var(--surface);
  }
  .copy { grid-area: copy; min-width: 0; display: grid; gap: 3px; }
  h3 { font-size: 13.5px; font-weight: 560; letter-spacing: -.015em; color: var(--ink); line-height: 1.3; }
  p { margin: 0; color: var(--dim); font-size: 12.5px; font-weight: 440; line-height: 1.5; text-align: left; }
  .action {
    grid-area: button; min-height: 36px; padding: 0 16px; border-radius: 9px; white-space: nowrap;
    font-size: 13px; font-weight: 560; color: var(--background); background: var(--ink); border-color: transparent;
  }
  .action:enabled:hover { color: var(--background); background: var(--quiet); }
  .issue { margin-top: 12px; color: var(--ink); border-left: 2px solid var(--accent); padding-left: 9px; }

  /* A side sheet, a dialog or a phone: the same parts, stacked. */
  @container (max-width: 520px) {
    .row {
      grid-template-columns: auto minmax(0, 1fr);
      grid-template-areas: 'glyph copy' 'button button';
      align-items: start; row-gap: 14px;
    }
    .action { width: 100%; }
  }
  :global(.phone) .action { min-height: 46px; border-radius: 10px; font-size: 15px; font-weight: 600; }
</style>
