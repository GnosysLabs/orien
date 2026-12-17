<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { setupRobots } from '../services/robots.ts';
  import Portfolio from '../features/home/Portfolio.svelte';
  import Modal from '../components/Modal.svelte';
  import { Display, setDisplay } from '../preferences.svelte';
  import type { PortfolioClient, NetworkHome, TransferTarget, PhoneTransfers } from '../services/portfolio.ts';
  import type { Snapshot, Unit } from '../services/wallet.ts';

  let { language, close, initial, tab, present, start, launch, phoneTransfers, privacy, verified, invoke, history, current, select, biometric, locked }: {
    start?: TransferTarget; launch?: (target: TransferTarget) => void; phoneTransfers: PhoneTransfers;
    tab?: number; present?: (state: NetworkHome) => void; privacy?: () => void; language: string; close: () => void; initial: Snapshot;
    verified: (address: string) => void;
    invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
    history: PortfolioClient['history']; current: () => boolean;
    select: (unit: Unit, action?: 'Send' | 'Receive') => void; biometric: boolean; locked: boolean;
  } = $props();
  onDestroy(setupRobots());
  // Keep the selected network mounted when the Home balance eye changes.
  const balancesHidden = () => document.documentElement.classList.contains('hide-bal');
  const display = new Display({ language: untrack(() => language), hidden: balancesHidden() });
  const privacyObserver = new MutationObserver(() => { display.settings.hidden = balancesHidden(); });
  privacyObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  onDestroy(() => privacyObserver.disconnect());
  setDisplay(display);
  const { t } = display;
  let snapshot = $state.raw(untrack(() => initial));
  let answer = $state<((value: string | null) => void)>();
  let password = $state('');
  let disposed = false;
  function check() {
    if (disposed || !current()) throw 'The open wallet changed. Review again.';
  }
  function finish(value: string | null) {
    const resolve = answer;
    answer = undefined; password = '';
    resolve?.(value);
  }
  onDestroy(() => { disposed = true; finish(null); });
  async function approval() {
    check();
    if (biometric) { await invoke('biometric_unlock'); check(); return null; }
    if (!locked) return null;
    const result = await new Promise<string | null>(resolve => { answer = resolve; });
    check();
    if (!result) throw 'Approval cancelled.';
    return result;
  }
  const client: PortfolioClient = {
    profiles: text => { check(); return invoke('market_search', { text }); },
    picture: name => invoke('market_image', { name }),
    async request(owner, request) {
      check();
      const password = request.kind === 'setup' || request.kind === 'send' ? await approval() : null;
      check();
      return invoke('chain_request', { owner, request, password });
    },
    async usdt(walletAddress, request) {
      check();
      if (request.kind === 'send') {
        const password = await approval();
        check();
        return invoke('solana_devnet_send', { walletAddress, quoteId: request.id, password });
      }
      if (request.kind === 'quote') return invoke('solana_devnet_quote', { walletAddress, asset: request.asset, amount: request.amount, to: request.to });
      return invoke('solana_devnet_receipt', { walletAddress });
    },
    history: () => history(),
    verifiedSolana(owner, address) {
      check();
      if (owner !== snapshot.overview.address) throw 'The open wallet changed. Review again.';
      verified(address);
      if (snapshot.solanaAddress !== address) snapshot = { ...snapshot, solanaAddress: address, otherAssets: undefined };
    },
    async refreshSolana() {
      check();
      const amounts = await invoke<{sol: string | null; usdc: string | null}>('solana_devnet_balances', { address: snapshot.solanaAddress });
      check();
      snapshot = { ...snapshot, otherAssets: [
        { unit: 'SOL', balance: amounts.sol, entries: [] }, { unit: 'USDC', balance: amounts.usdc, entries: [] },
      ] };
    },
  };
</script>

<div class="v1-portfolio">
  <div inert={!!answer}>
    <Portfolio {tab} {present} {start} {launch} {phoneTransfers} {privacy} {snapshot} {client} {close} select={(unit, action) => { check(); close(); select(unit, action); }}/>
  </div>
  {#if answer}
    <Modal title={t('Wallet password')} z={45} close={() => finish(null)} submit={() => password && finish(password)}>
      <input type="password" aria-label={t('Wallet password')} bind:value={password} autocomplete="off" spellcheck="false"/>
      <button class="action primary" disabled={!password} onclick={() => finish(password)}>{t('Continue')}</button>
    </Modal>
  {/if}
</div>

<style>
  .v1-portfolio { --background: var(--ground); --panel: var(--surface); --stroke: var(--line); color: var(--ink); font: 14px/1.4 system-ui, sans-serif; }
  .v1-portfolio :global(.network) { overflow-wrap: anywhere; }
  .v1-portfolio :global(.network > :not(.phone-activity)) { margin: 12px; }
  .v1-portfolio :global(.layer) { grid-template-columns: minmax(0, 1fr); }
  .v1-portfolio :global(.frame) { min-width: 0; max-height: calc(100dvh - 36px - env(safe-area-inset-top) - env(safe-area-inset-bottom)); }
  .v1-portfolio :global(.frame > header) { margin: 0; height: auto; padding: 20px 20px 6px; }
  .v1-portfolio :global(.action.primary) { color: var(--ground); background: var(--ink); border-radius: 10px; }
  .v1-portfolio :global(input[type="checkbox"]) { appearance: auto; -webkit-appearance: auto; }
  input[type="password"] { min-height: 44px; border: 1px solid var(--line); background: var(--field); padding: 0 12px; font-size: 16px; border-radius: 10px; }
</style>
