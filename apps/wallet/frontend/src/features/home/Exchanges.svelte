<script lang="ts">
  import { onMount, tick } from 'svelte';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import X from '@lucide/svelte/icons/x';
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Exchange, WalletControls } from '../../services/wallet.ts';

  let { client, close, orien }: {
    client: NonNullable<WalletControls['exchanges']>;
    close: () => void;
    /** Opens Orien's own exchange, when it is available. */
    orien?: () => void;
  } = $props();
  const { t } = display();
  let dialog: HTMLDivElement;
  let exchanges = $state<Exchange[]>();
  let opening = $state(false);
  let failed = $state(false);

  async function load() {
    exchanges = undefined;
    failed = false;
    try { exchanges = await client.list(); }
    catch { exchanges = []; }
  }

  async function open(id: string) {
    if (opening) return;
    opening = true;
    failed = false;
    try {
      await client.open(id);
      if (dialog?.isConnected) close();
    } catch { failed = true; }
    finally { opening = false; }
  }

  function keyboard(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      close();
    } else if (event.key === 'Tab') {
      const buttons = dialog.querySelectorAll<HTMLButtonElement>('button:enabled');
      const first = buttons[0], last = buttons[buttons.length - 1];
      if (document.activeElement === dialog || document.activeElement === (event.shiftKey ? first : last)) {
        event.preventDefault();
        (event.shiftKey ? last : first)?.focus();
      }
    }
  }

  onMount(() => {
    const previous = document.activeElement;
    dialog.focus();
    document.addEventListener('keydown', keyboard, true);
    void load();
    return () => {
      document.removeEventListener('keydown', keyboard, true);
      if (previous instanceof HTMLElement) void tick().then(() => previous.focus({ preventScroll: true }));
    };
  });
</script>

<div class="overlay">
  <button class="veil" tabindex="-1" aria-label={t('Close')} onclick={close}></button>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t('Exchanges')} tabindex="-1" bind:this={dialog}>
    <header>
      <h2>{t('Exchanges')}</h2>
      <button class="icon" aria-label={t('Close')} onclick={close}><X size={16}/></button>
    </header>
    {#if orien}
      <section>
        <span class="initial orien" aria-hidden="true"><Mark unit="ORN" size={24}/></span>
        <div>
          <div class="name"><h3>{t('Orien Exchange')}</h3><span class="pair">ORN/SOL</span></div>
          <p>{t('Buy and sell ORN with SOL, person to person, right in this wallet.')}</p>
          <small>{t('Built into Orien Wallet')}</small>
        </div>
        <button class="action" aria-label={t('Open') + ' ' + t('Orien Exchange')} onclick={orien}>{t('Open')}<ArrowUpRight size={14}/></button>
      </section>
    {/if}
    {#if !exchanges}
      <div class="status" role="status">{t('Loading…')}</div>
    {:else if !exchanges.length && !orien}
      <div class="status" role="status">
        {t('Not available')}
        <button class="action" onclick={load}>{t('Try again')}</button>
      </div>
    {:else}
      {#each exchanges as exchange}
        <section>
          {#if exchange.logo}
            <img src={exchange.logo} alt="" width="44" height="44"/>
          {:else}
            <span class="initial" aria-hidden="true">{exchange.name[0]}</span>
          {/if}
          <div>
            <div class="name">
              <h3>{exchange.name}</h3>
              {#each exchange.pairs as item}<span class="pair">{item.pair}</span>{/each}
            </div>
            <p>{exchange.about}</p>
            <small>{t('Independent exchange')}</small>
          </div>
          <button class="action" disabled={opening} aria-label={t('Open') + ' ' + exchange.name}
            onclick={() => open(exchange.id)}>{t('Open')}<ArrowUpRight size={14}/></button>
        </section>
      {/each}
      {#if failed}<p role="alert">{t('Not available')} · {t('Try again')}</p>{/if}
    {/if}
  </div>
</div>

<style>
  .overlay { position: fixed; inset: 0; z-index: 80; display: grid; place-items: center; }
  .veil { position: absolute; inset: 0; width: 100%; height: 100%; background: #0007; }
  .dialog { position: relative; width: min(456px, 94vw); max-height: 85vh; overflow: auto; padding: 0 20px;
    border-radius: 15px; border: 1px solid var(--stroke); background: var(--panel); box-shadow: 0 18px 58px #0004; }
  header, .status { display: flex; justify-content: space-between; align-items: center; }
  header { height: 54px; margin-right: -7px; }
  h2, h3 { font-size: 15px; font-weight: 560; letter-spacing: -.015em; }
  section, .status { padding: 20px 0; border-top: 1px solid var(--stroke); }
  section { display: grid; grid-template-columns: 44px minmax(0, 1fr) auto; gap: 13px; align-items: center; overflow-wrap: anywhere; }
  img, .initial { border-radius: 11px; }
  .orien { color: var(--ink); }
  .initial { display: grid; place-items: center; height: 44px; background: var(--surface); font-size: 21px; }
  .name { display: flex; align-items: center; flex-wrap: wrap; gap: 7px; }
  .pair { font-size: 11px; padding: 2px 6px; border-radius: 5px; background: var(--selected); color: var(--quiet); }
  p, .status { font-size: 12.5px; color: var(--quiet); }
  p { margin: 4px 0 1px; }
  small { display: block; font-size: 11.5px; color: var(--dim); }
  [role="alert"] { margin: 0 0 16px; }
  button:focus-visible { box-shadow: 0 0 0 1px var(--accent); }
</style>
