<script lang="ts">
  import { onMount } from 'svelte';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Exchange, WalletControls } from '../../services/wallet.ts';

  // The independent exchanges on the app's signed list, each opening on its own site.
  let { client, close }: { client: NonNullable<WalletControls['exchanges']>; close: () => void } = $props();
  const { t } = display();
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
    try { await client.open(id); close(); }
    catch { failed = true; }
    finally { opening = false; }
  }
  onMount(() => { void load(); });
</script>

<Modal title={t('Other exchanges')} {close} size="md" bare label={t('Other exchanges')}>
  <header>
    <h2>{t('Other exchanges')}</h2>
    <button class="icon" aria-label={t('Close')} onclick={close}>×</button>
  </header>
  {#if !exchanges}
    <p class="status" role="status">{t('Loading…')}</p>
  {:else if !exchanges.length}
    <div class="status" role="status">
      {t('Not available')}
      <button class="action" onclick={load}>{t('Try again')}</button>
    </div>
  {:else}
    <div class="list">
      {#each exchanges as exchange (exchange.id)}
        <section>
          {#if exchange.logo}
            <img src={exchange.logo} alt="" width="36" height="36"/>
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
    </div>
    {#if failed}<p class="status" role="alert">{t('Not available')} · {t('Try again')}</p>{/if}
  {/if}
</Modal>

<style>
  header { display: flex; justify-content: space-between; align-items: center; min-height: 50px; padding: 0 12px 0 22px; border-bottom: 1px solid var(--stroke); }
  h2 { font-size: 14px; font-weight: 560; letter-spacing: -.01em; }
  header .icon { font-size: 20px; color: var(--dim); }
  header .icon:hover { color: var(--ink); }
  .list { overflow-y: auto; }
  section { display: grid; grid-template-columns: 36px minmax(0, 1fr) auto; gap: 14px; align-items: center; padding: 16px 22px; border-bottom: 1px solid var(--divider); overflow-wrap: anywhere; }
  section:last-child { border-bottom: 0; }
  img, .initial { border-radius: 8px; }
  .initial { display: grid; place-items: center; height: 36px; background: var(--surface); font-size: 17px; color: var(--quiet); }
  .name { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
  h3 { font-size: 14px; font-weight: 540; letter-spacing: -.01em; }
  .pair { font-size: 11.5px; color: var(--quiet); padding-left: 8px; border-left: 1px solid var(--stroke); }
  p { margin: 3px 0 1px; font-size: 12.5px; color: var(--quiet); }
  small { display: block; font-size: 11.5px; color: var(--dim); }
  .status { display: flex; justify-content: space-between; align-items: center; margin: 0; padding: 20px 22px; font-size: 12.5px; color: var(--quiet); }
  .action { min-height: 30px; }
</style>
