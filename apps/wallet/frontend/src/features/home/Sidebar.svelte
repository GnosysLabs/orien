<script lang="ts">
  import BookUser from '@lucide/svelte/icons/book-user';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import type { MiningSession } from '../miner/session.svelte.ts';
  import { hashrate } from '../../services/explorer.ts';
  import ShieldUser from '@lucide/svelte/icons/shield-user';
  import Compass from '@lucide/svelte/icons/compass';
  import Message from '@lucide/svelte/icons/message-circle';
  import Users from '@lucide/svelte/icons/users-round';
  import Blocks from '@lucide/svelte/icons/blocks';
  import Settings from '@lucide/svelte/icons/settings';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import Chevrons from '@lucide/svelte/icons/chevrons-up-down';
  import Mark from '../../components/Mark.svelte';
  import WalletMenu from './WalletMenu.svelte';
  import type { Snapshot, WalletControls } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Destination } from './panels.ts';
  import { exchangeSign } from './news.svelte.ts';

  let { snapshot, slim, panel, open, close, reset, controls, miner, messagesUnread = false }: {
    miner?: MiningSession;
    messagesUnread?: boolean;
    snapshot: Snapshot; controls?: WalletControls; slim: boolean; panel: Destination | null; open: (panel: Destination) => void;
    close: () => void; reset: () => void;
  } = $props();
  const view = display();
  const { t, settings } = view;
  const status = $derived(snapshot.overview.offline ? 'Offline' : snapshot.overview.quorum ? 'Connected' : snapshot.overview.balance === null ? 'Catching up' : 'Connecting');
  const name = $derived(!settings.hidden && snapshot.walletName || t('Your wallet'));
  let trigger = $state<HTMLButtonElement>();
  let expanded = $state(false);
  const account = $derived(snapshot.wallets?.find(w => w.address === snapshot.overview.address));
  const canSwitch = $derived(!!controls && !!account && !settings.hidden);
  const quick = $derived(!slim && !settings.hidden && miner?.view &&
    (miner.active || (miner.view.configured && !snapshot.overview.offline && !miner.stale)));
  const rate = $derived(!miner ? snapshot.hashrate : miner.stale ? t('Not available')
    : miner.total > 0 ? hashrate(miner.total) : undefined);

  async function toggleMining() {
    if (!miner?.view) return;
    await miner.act(miner.active ? { kind: 'stop' } : { kind: 'start', threads: miner.view.threads });
    if (miner.error) open('Mining');
  }
  function closeMenu(focus: boolean) {
    expanded = false;
    if (focus) trigger?.focus({ preventScroll: true });
  }
  // The built-in Orien Exchange is here: a little sign says so until it's been visited.
  const sign = $derived(!!controls?.exchanges?.orien && exchangeSign.shows);
  $effect(() => { if (sign) exchangeSign.shown(); });
  const groups = [
    { title: null, links: [['Wallet', Wallet], ['Contacts', BookUser], ['Exchange', ArrowLeftRight]] },
    { title: 'Network', links: [['Mining', Pickaxe], ['Staking', ShieldUser], ['Explorer', Compass]] },
    { title: 'Social', links: [['Messages', Message], ['Community', Users], ['Apps', Blocks]] },
  ] as const;
</script>

<nav class:slim aria-label={t('Wallet')}>
  {#if !slim}
    <div class="rail-head" data-tauri-drag-region>
      <button class="icon" aria-label={t('Close') + ' · ' + t('Wallet')} aria-expanded="true"
        title={t('Close') + ' · ' + t('Wallet')} onclick={close}><PanelLeft size={17}/></button>
    </div>
  {/if}
  <button bind:this={trigger} class="wallet" aria-label={name}
    aria-haspopup={canSwitch ? 'dialog' : undefined} aria-expanded={canSwitch ? expanded : undefined}
    onclick={() => { if (canSwitch) expanded = !expanded; else open('Your wallet'); }}>
    {#if !settings.hidden && account?.icon}<span class="emoji" aria-hidden="true">{account.icon}</span>
    {:else}<Mark size={21}/>{/if}
    {#if !slim}<strong>{name}</strong>{#if canSwitch}<Chevrons size={15}/>{/if}{/if}
  </button>
  {#if expanded && controls && canSwitch && trigger}
    <WalletMenu {snapshot} {controls} {trigger} {slim} close={closeMenu}/>
  {/if}
  <div class="sections" class:artwork={view.showsArtwork()}>
    <div class="links">
      {#each groups as group}
        {#if group.title}
          {#if slim}<hr/>{:else}<h2>{t(group.title)}</h2>{/if}
        {/if}
        {#each group.links as [label, Icon]}
          {@const future = (label === 'Community' && !controls?.community) || (label === 'Exchange' && !controls?.exchanges)
            || (label === 'Staking' && !controls?.staking) || (label === 'Apps' && !controls?.apps)}
          {@const current = label === panel || (label === 'Wallet' && (!panel || panel === 'Payment details'))}
          {@const unread = label === 'Messages' && messagesUnread}
          {@const news = label === 'Exchange' && sign && !future}
          <div class:quick={label === 'Mining' && !!quick}>
            <button class="link" class:current class:unread class:news class:mining={label === 'Mining' && !!miner?.active && !settings.hidden} aria-current={current ? 'page' : undefined}
              aria-label={unread ? t(label) + ' · ' + t('Unread') : news && slim ? t(label) + ' · ' + t('Now open') : slim ? t(label) : undefined} disabled={future}
              title={slim ? t(label) : future ? t('Not available') : undefined}
              onclick={() => { if (label === 'Wallet') reset(); else if (!future) open(label); }}>
              <Icon size={slim ? 18 : 16}/>
              {#if !slim}
                <span>{t(label)}</span>
                {#if label === 'Mining' && rate && !settings.hidden}
                  <small title={rate}>{rate}</small>
                {/if}
                {#if news}<em class="sign"><i aria-hidden="true"></i>{t('Now open')}</em>{/if}
              {/if}
            </button>
            {#if label === 'Mining' && quick && miner}
              {@const title = t(miner.active ? 'Stop mining' : 'Start mining')}
              <button class="icon" {title} aria-label={title} disabled={!!miner.pending} onclick={toggleMining}>
                {#if miner.active}<Square size={12}/>{:else}<Play size={13}/>{/if}
              </button>
            {/if}
          </div>
        {/each}
      {/each}
    </div>
  </div>
  <button class="link" class:current={panel === 'Settings'} aria-label={slim ? t('Settings') : undefined} onclick={() => open('Settings')}>
    <Settings size={slim ? 18 : 16}/>{#if !slim}<span>{t('Settings')}</span>{/if}
  </button>
  <button class="connection" aria-label={'Orien · ' + t(status)} onclick={() => open('Explorer')}>
    <span class="ah-brand" aria-hidden="true">
      <span class="wordmark">
        <span class="mark brand"></span>
        {#if !slim}<span class="word brand"></span>{/if}
      </span>
      <i class="ah-beat" class:ok={snapshot.overview.quorum}></i>
    </span>
  </button>
</nav>

<style>
  nav { position: relative; z-index: 1; background: var(--rail) var(--rail-light, none); height: 100%; display: flex; flex-direction: column; border-right: 1px solid var(--stroke); }
  .rail-head { height: 50px; display: flex; align-items: center; justify-content: end; padding: 0 13px; flex: none; }
  .sections { flex: 1; overflow-y: auto; min-height: 0; display: flex; flex-direction: column; }
  .links { flex: none; }
  /* Let the scene shrink to the exact space left by navigation, even in the icon rail. */
  .sections.artwork::after {
    content: ''; flex: 1; max-height: 260px; margin-top: auto; pointer-events: none;
    background: var(--scene, none) center / cover no-repeat;
    -webkit-mask-image: linear-gradient(transparent, #000 21%, #000 76%, transparent);
    mask-image: linear-gradient(transparent, #000 21%, #000 76%, transparent);
  }
  .slim .sections::after { max-height: 190px; }
  .link, .wallet, .connection { display: flex; align-items: center; text-align: left; gap: 10px; color: var(--dim); flex: none; }
  .wallet { margin: 11px 14px 15px; padding: 6px; border-radius: 5px; }
  strong { flex: 1; color: var(--ink); font-size: 14px; font-weight: 550; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  h2 { margin: 24px 23px 9px; font-size: 12px; font-weight: 470; color: var(--dim); }
  .link { padding: 6px 11px; margin: 1px 12px; min-height: 33px; font-size: 13px; font-weight: 440; border-radius: 5px; }
  .sections .link { width: calc(100% - 24px); }
  span { flex: 1; white-space: nowrap; }
  small { flex: none; }
  .unread { position: relative; }
  .unread::before { content: ''; position: absolute; top: 6px; left: 22px; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 0 2px var(--rail); }
  .link span { color: var(--quiet); }
  /* "Now open": a small shop sign in the exchange's buy green, with a lamp that glows softly. */
  .sign {
    flex: none; display: inline-flex; align-items: center; gap: 5px; margin-right: -3px; padding: 0 7px 0 6px;
    height: 18px; border-radius: 9px; font-size: 10.5px; font-style: normal; font-weight: 520; line-height: 1; letter-spacing: .01em; white-space: nowrap;
    color: var(--good, #5fd3a1); background: color-mix(in srgb, var(--good, #5fd3a1) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--good, #5fd3a1) 30%, transparent);
  }
  .sign i { width: 5px; height: 5px; border-radius: 50%; background: currentColor; animation: lamp 2.8s ease-in-out infinite; }
  @keyframes lamp {
    0%, 100% { opacity: .55; box-shadow: 0 0 0 0 color-mix(in srgb, var(--good, #5fd3a1) 0%, transparent); }
    50% { opacity: 1; box-shadow: 0 0 6px 1px color-mix(in srgb, var(--good, #5fd3a1) 60%, transparent); }
  }
  .news span { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .slim .news::before {
    content: ''; position: absolute; top: 5px; right: 5px; width: 7px; height: 7px; border-radius: 50%;
    background: var(--good, #5fd3a1); box-shadow: 0 0 0 2px var(--rail); animation: lamp 2.8s ease-in-out infinite;
  }
  @media (prefers-reduced-motion: reduce) { .sign i, .slim .news::before { animation: none; opacity: 1; } }
  button:enabled:hover { background: var(--surface); }
  .current, .current:hover:enabled { background: var(--selected); }
  .current, .current span { color: var(--active-ink, var(--ink)); font-weight: 530; }
  .quick { display: flex; align-items: center; padding-right: 9px; }
  .quick .link { flex: 1; min-width: 0; margin-right: 2px; gap: 7px; }
  .mining :global(svg) { color: var(--good); }
  small { font: 10.5px Menlo, monospace; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .connection { min-height: 49px; margin-top: 10px; padding: 0 24px; border-top: 1px solid var(--stroke); font-size: 12px; }
  @keyframes brand-drift { 0%, 100% { background-position: 0% 50%; } 50% { background-position: 100% 50%; } }
  .wordmark { display: inline-flex; align-items: center; gap: 0.26em; font-size: 15px; }
  .brand {
    background-image: var(--brand, linear-gradient(115deg, #f4b6d4 0%, #b8c7ff 20%, #d3b6ff 38%, #a6ead6 56%, #f9dda4 74%, #f4b6d4 100%));
    background-size: 300% 300%;
    animation: brand-drift 12s ease-in-out infinite;
    -webkit-mask: var(--shape) center / contain no-repeat;
    mask: var(--shape) center / contain no-repeat;
  }
  .mark { width: 1.08em; height: 1.08em; --shape: url('../../../../ui/mark.svg'); }
  .word { width: 3.823em; height: 1em; --shape: url('../../assets/orien-wordmark.svg'); }
  .connection { justify-content: center; }
  .ah-brand { position: relative; display: flex; align-items: center; flex: none; }
  .ah-brand span { flex: none; }
  .ah-beat { position: absolute; left: calc(100% + 9px); top: 50%; margin-top: -3.5px; width: 7px; height: 7px; border-radius: 50%; background: var(--dim); }
  .ah-beat.ok { background: var(--status, #a6e3c6); animation: heartbeat 3.2s ease-in-out infinite; }
  @keyframes heartbeat {
    0%, 100% { transform: scale(0.85); opacity: 0.7; box-shadow: 0 0 0 0 color-mix(in srgb, var(--status, #a6e3c6) 0%, transparent); }
    50% { transform: scale(1.05); opacity: 1; box-shadow: 0 0 9px 1px color-mix(in srgb, var(--status, #a6e3c6) 55%, transparent); }
  }
  i { width: 7px; height: 7px; border-radius: 50%; background: var(--dim); }
  .emoji { flex: none; width: 21px; font-size: 18px; line-height: 21px; text-align: center; }
  .slim .wallet[aria-expanded="true"]::after { display: none; }
  .slim button { position: relative; justify-content: center; padding: 0; }
  .slim .link, .slim .wallet {
    width: 36px; height: 36px; margin: 4px auto; border-radius: 7px; color: var(--quiet);
  }
  .slim .wallet { margin: 12px auto 10px; }
  .slim .current, .slim .wallet, .slim button:enabled:hover { color: var(--ink); }
  .slim .current { color: var(--active-ink, var(--ink)); }
  .slim .current::before {
    content: ''; position: absolute; left: -12px; height: 19px; width: 2px;
    background: var(--accent); border-radius: 0 2px 2px 0;
  }
  hr { margin: 12px auto; border: 0; border-top: 1px solid var(--stroke); width: 24px; }
  .slim .connection { margin-top: 7px; }
  .slim .mark { width: 24px; height: 24px; }
  .slim .ah-beat { left: calc(100% + 4px); margin-top: -3px; width: 6px; height: 6px; }
  .slim button::after {
    content: attr(aria-label); position: absolute; left: 56px; top: 50%; transform: translateY(-50%);
    visibility: hidden; pointer-events: none; width: max-content; max-width: 240px;
    padding: 5px 9px; border-radius: 5px; background: var(--rail); border: 1px solid var(--stroke);
    font-size: 12px; font-weight: 460; color: var(--ink);
  }
  .slim .connection::after { left: 68px; }
  .slim button:hover::after { visibility: visible; transition: visibility 0s .3s; }
  .slim button:focus-visible::after { visibility: visible; }
  @media (min-height: 560px) { .slim .sections { overflow: visible; } }
  @media (max-width: 740px) { .link { min-height: 42px; } }
</style>
