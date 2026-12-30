<script lang="ts">
  import Dashboard from '@lucide/svelte/icons/layout-dashboard';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import type { MiningSession } from '../miner/session.svelte.ts';
  import { hashrate } from '../../services/explorer.ts';
  import ShieldUser from '@lucide/svelte/icons/shield-user';
  import Telescope from '@lucide/svelte/icons/telescope';
  import ConnectMark from '../walletconnect/Mark.svelte';
  import Message from '@lucide/svelte/icons/message-circle';
  import Users from '@lucide/svelte/icons/users-round';
  import Blocks from '@lucide/svelte/icons/blocks';
  import Flag from '@lucide/svelte/icons/flag';
  import Gem from '@lucide/svelte/icons/gem';
  import Clapperboard from '@lucide/svelte/icons/clapperboard';
  import Planet from '../orienverse/Planet.svelte';
  import Settings from '@lucide/svelte/icons/settings';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import Chevrons from '@lucide/svelte/icons/chevrons-up-down';
  import Mark from '../../components/Mark.svelte';
  import WalletMenu from './WalletMenu.svelte';
  import type { Snapshot, WalletControls } from '../../services/wallet.ts';
  import { portal } from '../../platform.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Destination } from './panels.ts';

  let { connect, snapshot, slim, panel, open, close, reset, controls, miner, messagesUnread = false, ordersNew = false, postsNew = false }: {
    connect?: () => void;
    miner?: MiningSession;
    messagesUnread?: boolean;
    /** Orders on the Exchange not looked at yet. */
    ordersNew?: boolean;
    /** Posts in Community not looked at yet. */
    postsNew?: boolean;
    snapshot: Snapshot; controls?: WalletControls; slim: boolean; panel: Destination | null; open: (panel: Destination) => void;
    close: () => void; reset: () => void;
  } = $props();
  const view = display();
  const { t, settings } = view;
  const status = $derived(snapshot.loading ? 'Connecting' : snapshot.overview.offline ? 'Offline' : snapshot.overview.quorum ? 'Connected' : snapshot.overview.balance === null ? 'Catching up' : 'Connecting');
  const name = $derived(!settings.hidden && snapshot.walletName || t('Your wallet'));
  let trigger = $state<HTMLButtonElement>();
  let expanded = $state(false);
  const account = $derived(snapshot.wallets?.find(w => w.address === snapshot.overview.address));
  const canSwitch = $derived(!!controls && !!account && !settings.hidden);
  const quick = $derived(!slim && !settings.hidden && miner?.view &&
    (miner.active || (miner.view.configured && !snapshot.overview.offline && !miner.stale)));
  const rate = $derived(!miner ? snapshot.hashrate : miner.stale ? t('Not available')
    : miner.ready && miner.total > 0 ? hashrate(miner.total) : undefined);

  async function toggleMining() {
    if (!miner?.view) return;
    await miner.act(miner.active ? { kind: 'stop' } : { kind: 'start', threads: miner.view.threads });
    if (miner.error) open('Mining');
  }
  function closeMenu(focus: boolean) {
    expanded = false;
    if (focus) trigger?.focus({ preventScroll: true });
  }
  // OrienTube is drawn right under Community, so Collectables comes after it.
  const groups = [
    { title: null, links: [['Wallet', Wallet], ['Nexus', Dashboard], ['Exchange', ArrowLeftRight]] },
    { title: 'Network', links: [['Mining', Pickaxe], ['Staking', ShieldUser], ['Explorer', Telescope]] },
    { title: 'Social', links: [['Messages', Message], ['Community', Users], ['Collectables', Gem], ['Orienverse', Planet], ['Crew', Flag], ['Apps', Blocks]] },
  ] as const;
  const walletOnly: readonly string[] = ['Wallet', 'Exchange', 'Mining', 'Staking', 'Explorer', 'Apps'];
  const title = portal ? 'Portal' : t('Wallet');
</script>

<nav class:slim aria-label={title}>
  {#if !slim}
    <div class="rail-head" data-tauri-drag-region>
      <button class="icon" aria-label={t('Close') + ' · ' + title} aria-expanded="true"
        title={t('Close') + ' · ' + title} onclick={close}><PanelLeft size={17}/></button>
    </div>
  {/if}
  {#if portal}
    <a class="wallet" href="/" aria-label="ORIEN Portal" title={slim ? 'orien.network' : undefined}><Mark size={21}/>{#if !slim}<strong>ORIEN Portal</strong>{/if}</a>
  {:else}
  <button bind:this={trigger} class="wallet" aria-label={name}
    aria-haspopup={canSwitch ? 'dialog' : undefined} aria-expanded={canSwitch ? expanded : undefined}
    onclick={() => { if (canSwitch) expanded = !expanded; else open('Your wallet'); }}>
    {#if !settings.hidden && account?.icon}<span class="emoji" aria-hidden="true">{account.icon}</span>
    {:else}<Mark size={21}/>{/if}
    {#if !slim}<strong>{name}</strong>{#if canSwitch}<Chevrons size={15}/>{/if}{/if}
  </button>
  {/if}
  {#if expanded && controls && canSwitch && trigger}
    <WalletMenu {snapshot} {controls} {trigger} {slim} close={closeMenu}/>
  {/if}
  <div class="sections">
    <div class="links">
      {#each groups as group}
        {#if group.title && !(portal && group.title === 'Network')}
          {#if slim}<hr/>{:else}<h2>{t(group.title)}</h2>{/if}
        {/if}
        {#each group.links.filter(([label]) => !portal || !walletOnly.includes(label)) as [label, Icon]}
          {@const caption = t(label)}
          {@const future = ((label === 'Community' || label === 'Crew') && !controls?.community) || (label === 'Exchange' && !controls?.exchanges)
            || (label === 'Orienverse' && !controls?.messages?.world)
            || (label === 'Staking' && !controls?.staking) || (label === 'Apps' && !controls?.apps)}
          {@const current = label === panel || (label === 'Wallet' && (!panel || panel === 'Payment details'))}
          {@const unread = label === 'Messages' ? messagesUnread : !future && (label === 'Exchange' ? ordersNew : label === 'Community' && postsNew)}
          {@const full = label === 'Exchange' ? caption + ' · ORN/SOL' : caption}
          <div class:quick={label === 'Mining' && !!quick}>
            <button class="link" class:current class:unread class:mining={label === 'Mining' && !!miner?.active && !settings.hidden} aria-current={current ? 'page' : undefined}
              aria-label={unread ? full + ' · ' + t(label === 'Exchange' ? 'New orders' : label === 'Community' ? 'New posts' : 'Unread') : slim ? full : undefined} disabled={future}
              title={slim ? caption : future ? t('Not available') : undefined}
              onclick={() => { if (label === 'Wallet') reset(); else if (!future) open(label); }}>
              <Icon size={slim ? 18 : 16}/>
              {#if !slim}
                <span>{caption}</span>
                {#if label === 'Mining' && rate && !settings.hidden}
                  <small title={rate}>{rate}</small>
                {/if}
                <!-- The only pair the exchange trades: ORN, paid for in SOL (never USDT or USDC). -->
                {#if label === 'Exchange'}<em class="pair">ORN/<b>SOL</b></em>{/if}
              {/if}
            </button>
            {#if label === 'Mining' && quick && miner}
              {@const title = t(miner.active ? 'Stop mining' : 'Start mining')}
              <button class="icon" {title} aria-label={title} disabled={!!miner.pending} onclick={toggleMining}>
                {#if miner.active}<Square size={12}/>{:else}<Play size={13}/>{/if}
              </button>
            {/if}
          </div>
          {#if label === 'Community' && controls?.community}
            <button class="link" aria-label={t('OrienTube')} title={slim ? t('OrienTube') : undefined}
              class:current={panel === 'OrienTube'} aria-current={panel === 'OrienTube' ? 'page' : undefined} onclick={() => open('OrienTube')}>
              <Clapperboard size={slim ? 18 : 16}/>{#if !slim}<span>{t('OrienTube')}</span>{/if}
            </button>
          {/if}
        {/each}
        {#if group.title === 'Network' && !portal}
          <button class="link" aria-label="WalletConnect" title={slim ? 'WalletConnect' : undefined} class:current={panel === 'WalletConnect'}
            aria-current={panel === 'WalletConnect' ? 'page' : undefined}
            disabled={!connect} onclick={connect}>
            <ConnectMark size={slim ? 19 : 17}/>{#if !slim}<span>WalletConnect</span>{/if}
          </button>
        {/if}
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
  /* Rows and headings give up height evenly as the window gets shorter, so every link stays in
     view however many there are. The list only scrolls once they are all at their smallest. */
  .links { --row: 33px; --tight: 25px; --gap: 1px; flex: 0 1 auto; min-height: 0; display: flex; flex-direction: column; }
  .links > div { display: flex; }
  .links > * { flex: 0 1 calc(var(--row) + var(--gap)); min-height: calc(var(--tight) + var(--gap)); }
  .links .link { min-height: 0; padding-block: 0; margin-block: 0 var(--gap); }
  .links > .link { flex: 0 1 var(--row); min-height: var(--tight); }
  .link, .wallet, .connection { display: flex; align-items: center; text-align: left; gap: 10px; color: var(--dim); flex: none; }
  .wallet { margin: 11px 14px 15px; padding: 6px; border-radius: 5px; }
  strong { flex: 1; color: var(--ink); font-size: 14px; font-weight: 550; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .links > h2 { flex-basis: auto; min-height: 24px; margin: 0 23px; display: flex; flex-direction: column; }
  h2::before { content: ''; flex: 0 1 24px; }
  h2::after { content: ''; flex: 0 1 9px; }
  h2 { font-size: 12px; font-weight: 470; color: var(--dim); }
  .link { padding: 6px 11px; margin: 1px 12px; min-height: 33px; font-size: 13px; font-weight: 440; border-radius: 5px; }
  .sections .link { width: calc(100% - 24px); }
  span { flex: 1; white-space: nowrap; }
  small { flex: none; }
  .unread { position: relative; }
  .unread::before { content: ''; position: absolute; top: 6px; left: 22px; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 0 2px var(--rail); }
  .link span { color: var(--quiet); }
  button:enabled:hover { background: var(--surface); }
  .current, .current:hover:enabled { background: var(--selected); }
  .current, .current span { color: var(--active-ink, var(--ink)); font-weight: 530; }
  .pair { flex: none; padding: 1px 7px; border: 1px solid var(--stroke); border-radius: 999px;
    font-size: 10.5px; font-style: normal; font-weight: 500; line-height: 16px; letter-spacing: .02em; color: var(--quiet); }
  .pair b { font-weight: 600; color: var(--ink); }
  .quick { align-items: center; padding-right: 9px; }
  .quick .link { align-self: stretch; flex: 1; min-width: 0; margin-right: 2px; gap: 7px; }
  .mining :global(svg) { color: var(--good); }
  small { font: 10.5px Menlo, monospace; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .connection { min-height: 49px; margin-top: 10px; padding: 0 24px; border-top: 1px solid var(--stroke); font-size: 12px; }
  /* This runs for as long as the app is open, on every page. Moving the light itself, three times the
     size of the letters it shines through, is work for the graphics card; moving a background made the
     whole page draw again 60 times a second. */
  @keyframes brand-drift { 0%, 100% { transform: translateX(0); } 50% { transform: translateX(-66.6667%); } }
  .wordmark { display: inline-flex; align-items: center; gap: 0.26em; font-size: 15px; }
  .brand {
    position: relative; overflow: hidden;
    -webkit-mask: var(--shape) center / contain no-repeat;
    mask: var(--shape) center / contain no-repeat;
  }
  .brand::before {
    content: ''; position: absolute; left: 0; top: -100%; width: 300%; height: 300%;
    background: var(--brand, linear-gradient(115deg, #f4b6d4 0%, #b8c7ff 20%, #d3b6ff 38%, #a6ead6 56%, #f9dda4 74%, #f4b6d4 100%));
    animation: brand-drift 12s ease-in-out infinite;
  }
  .mark { width: 1.08em; height: 1.08em; --shape: url('../../../../ui/mark.svg'); }
  .word { width: 3.823em; height: 1em; --shape: url('../../assets/orien-wordmark.svg'); }
  .connection { justify-content: center; }
  .ah-brand { position: relative; display: flex; align-items: center; flex: none; }
  .ah-brand span { flex: none; }
  .ah-beat { position: absolute; left: calc(100% + 9px); top: 50%; margin-top: -3.5px; width: 7px; height: 7px; border-radius: 50%; background: var(--dim); }
  .ah-beat.ok { background: var(--status, #a6e3c6); animation: heartbeat 3.2s ease-in-out infinite; }
  @keyframes heartbeat {
    0%, 100% { transform: scale(0.85); opacity: 0.7; }
    50% { transform: scale(1.05); opacity: 1; }
  }
  /* Its glow comes and goes by opacity, for the same reason as the letters' light. */
  .ah-beat.ok::after { content: ''; position: absolute; inset: 0; border-radius: 50%; opacity: 0;
    box-shadow: 0 0 9px 1px color-mix(in srgb, var(--status, #a6e3c6) 55%, transparent); animation: glow 3.2s ease-in-out infinite; }
  @keyframes glow { 0%, 100% { opacity: 0; } 50% { opacity: 1; } }
  i { width: 7px; height: 7px; border-radius: 50%; background: var(--dim); }
  .emoji { flex: none; width: 21px; font-size: 18px; line-height: 21px; text-align: center; }
  .slim .wallet[aria-expanded="true"]::after { display: none; }
  .slim button { position: relative; justify-content: center; padding: 0; }
  a.wallet { text-decoration: none; }
  .slim a.wallet { justify-content: center; padding: 0; }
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
  .slim .links { --row: 36px; --tight: 26px; --gap: 4px; }
  .slim .links .link { height: auto; margin: 0 auto var(--gap); }
  .links > hr { flex-basis: 25px; min-height: 9px; margin: 0 auto; border: 0; width: 24px;
    background: linear-gradient(var(--stroke), var(--stroke)) center / 100% 1px no-repeat; }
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
  @media (max-height: 790px) {
    .rail-head { height: 42px; }
    .link { min-height: 30px; }
    .wallet { margin-block: 5px 9px; }
    .connection { margin-top: 4px; min-height: 40px; }
    .slim .wallet { margin-block: 6px; }
  }
  @media (max-height: 700px) { .slim .links { --row: 34px; --gap: 1px; } }
  @media (min-height: 600px) { .slim .sections { overflow: visible; } }
  @media (max-width: 740px) { .link { min-height: 42px; } .links { --row: 42px; } }
</style>
