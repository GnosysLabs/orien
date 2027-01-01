<script lang="ts">
  import Book from '@lucide/svelte/icons/book-open';
  import { passport, stampActivity } from '../passport/context.ts';
  import Flag from '@lucide/svelte/icons/flag';
  import Gem from '@lucide/svelte/icons/gem';
  import type { Snippet } from 'svelte';
  import Planet from '../orienverse/Planet.svelte';
  import BookUser from '@lucide/svelte/icons/book-user';
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import ShieldUser from '@lucide/svelte/icons/shield-user';
  import Settings from '@lucide/svelte/icons/settings';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Chevrons from '@lucide/svelte/icons/chevrons-up-down';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Mark from '../../components/Mark.svelte';
  import WalletMenu from '../home/WalletMenu.svelte';
  import type { MiningSession } from '../miner/session.svelte.ts';
  import type { Snapshot, WalletControls } from '../../services/wallet.ts';
  import { hashrate } from '../../services/explorer.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Destination } from '../home/panels.ts';

  let { snapshot, controls, miner, open, banner, viewer }: {
    viewer?: number;
    snapshot: Snapshot; controls?: WalletControls; miner?: MiningSession;
    open: (to: Destination) => void; banner?: Snippet<[boolean?, boolean?]>;
  } = $props();
  const openPassport = passport();
  const activity = stampActivity();
  const fresh = $derived((activity?.forViewer(viewer).length ?? 0) + (activity?.requests ?? 0));
  const view = display();
  const { t, settings } = view;
  const account = $derived(snapshot.wallets?.find(w => w.address === snapshot.overview.address));
  const name = $derived(!settings.hidden && snapshot.walletName || t('Your wallet'));
  const canSwitch = $derived(!!controls && !!account && !settings.hidden);
  const status = $derived(snapshot.loading ? 'Connecting' : snapshot.overview.offline ? 'Offline' : snapshot.overview.quorum ? 'Connected'
    : snapshot.overview.balance === null ? 'Catching up' : 'Connecting');
  // Rigs mining for this person, from the Market (the iPhone itself never mines).
  const rate = $derived(!settings.hidden && miner?.ready && miner.total > 0 ? hashrate(miner.total) : undefined);
  const staked = $derived(!settings.hidden ? snapshot.overview.staked : null);
  let trigger = $state<HTMLButtonElement>();
  let switching = $state(false);
  const rows = $derived([
    ['Staking', ShieldUser, !!controls?.staking, staked],
    ['Orienverse', Planet, !!controls?.messages?.world, undefined],
    ['Collectables', Gem, true, undefined],
    ['Contacts', BookUser, true, undefined],
    ['Crew', Flag, !!controls?.community, undefined],
    ['Mining', Pickaxe, !!controls?.miner, rate],
    ['Settings', Settings, true, undefined],
  ] as const);
</script>

<div class="more">
  <header>
    <h1>{t('More')}</h1>
    <div class="spacer"></div>
    {@render banner?.()}
  </header>
  <main>
    <!-- Grouped as iOS's Settings: the wallet, then places, then the network. -->
    <section>
      <button bind:this={trigger} class="row wallet" aria-haspopup={canSwitch ? 'dialog' : undefined} aria-expanded={canSwitch ? switching : undefined}
        onclick={() => { if (canSwitch) switching = !switching; else open('Your wallet'); }}>
        <span class="glyph" aria-hidden="true">{#if !settings.hidden && account?.icon}{account.icon}{:else}<Mark size={22}/>{/if}</span>
        <span class="label"><strong>{name}</strong><small>{t('Your wallets')}</small></span>
        {#if canSwitch}<Chevrons size={16}/>{:else}<ChevronRight size={16}/>{/if}
      </button>
    </section>
    <section>
      {#each rows as [label, Icon, on, detail]}
        {#if on}
          <button class="row" onclick={() => open(label)}>
            <span class="glyph"><Icon size={19}/></span>
            <span class="label">{t(label)}</span>
            {#if detail}<small class="rate">{detail}</small>{/if}
            <ChevronRight size={16}/>
          </button>
        {/if}
      {/each}
      {#if viewer && openPassport}
        <button class="row" onclick={() => openPassport()}>
          <span class="glyph"><Book size={19}/></span>
          <span class="label">{t('My Passport')}</span>
          {#if fresh}<small class="rate">{fresh}</small>{/if}
          <ChevronRight size={16}/>
        </button>
      {/if}
      <div class="row plain">
        <span class="glyph">{#if settings.hidden}<EyeOff size={19}/>{:else}<Eye size={19}/>{/if}</span>
        <span class="label">{t('Hide balance')}</span>
        <input class="switch" type="checkbox" checked={!settings.hidden}
          aria-label={t('Hide balance')} onchange={e => settings.hidden = !e.currentTarget.checked}/>
      </div>
    </section>
    <section>
      <button class="row" onclick={() => open('Your wallet')}>
        <span class="glyph"><Wallet size={19}/></span>
        <span class="label">{t('Your wallet')}</span>
        <ChevronRight size={16}/>
      </button>
      <button class="row status" onclick={() => open('Explorer')}>
        <span class="glyph"><i class:ok={snapshot.overview.quorum}></i></span>
        <span class="label">Orien Network<small>{t(status)}</small></span>
        <ChevronRight size={16}/>
      </button>
    </section>
  </main>
  {#if switching && controls && canSwitch && trigger}
    <WalletMenu {snapshot} {controls} {trigger} slim={false} close={() => switching = false}/>
  {/if}
</div>

<style>
  .more { height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); padding-bottom: calc(84px + env(safe-area-inset-bottom)); }
  header { display: flex; align-items: center; gap: 8px; padding: 0 12px 0 var(--traffic, 16px); border-bottom: 1px solid var(--stroke); color: var(--dim); font-size: 13px; }
  h1 { color: var(--ink); font-size: 17px; font-weight: 560; letter-spacing: -.02em; }
  .spacer { flex: 1; }
  main { overflow-y: auto; overscroll-behavior: contain; padding: 16px 16px 24px; }
  /* Inset groups, as iOS's Settings; inside one, hairlines start at the text. */
  section { background: var(--surface); border-radius: 14px; overflow: hidden; }
  section + section { margin-top: 20px; }
  .row {
    width: 100%; display: flex; align-items: center; gap: 14px; min-height: 52px; padding: 0 14px;
    text-align: left; color: var(--dim); -webkit-tap-highlight-color: transparent; position: relative;
  }
  .row + .row::before { content: ''; position: absolute; top: 0; right: 0; left: 54px; border-top: 1px solid var(--stroke); }
  .row:active { background: var(--selected); }
  .row.plain { cursor: default; }
  .glyph { width: 26px; flex: none; display: grid; place-items: center; font-size: 21px; color: var(--quiet); }
  .label { flex: 1; min-width: 0; color: var(--ink); font-size: 15.5px; font-weight: 470; display: flex; flex-direction: column; gap: 2px; }
  .label strong { font-weight: 560; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .label small { font-size: 12px; color: var(--dim); font-weight: 430; }
  /* A reading beside a row, as iOS's detail text: body font, tabular figures. */
  .rate { font-size: 14.5px; color: var(--dim); font-weight: 430; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .wallet { min-height: 64px; }
  i { width: 9px; height: 9px; border-radius: 50%; background: var(--dim); }
  i.ok { background: var(--good); }
</style>
