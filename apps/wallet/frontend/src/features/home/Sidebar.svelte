<script lang="ts">
  import BookUser from '@lucide/svelte/icons/book-user';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Swap from '@lucide/svelte/icons/arrow-right-left';
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import Layers from '@lucide/svelte/icons/layers';
  import Compass from '@lucide/svelte/icons/compass';
  import Message from '@lucide/svelte/icons/message-circle';
  import Users from '@lucide/svelte/icons/users-round';
  import Blocks from '@lucide/svelte/icons/blocks';
  import Settings from '@lucide/svelte/icons/settings';
  import Wifi from '@lucide/svelte/icons/wifi';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import Chevrons from '@lucide/svelte/icons/chevrons-up-down';
  import Mark from '../../components/Mark.svelte';
  import type { Snapshot } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Panel } from './panels.ts';

  let { snapshot, panel, open, close, reset }: {
    snapshot: Snapshot; panel: Panel | null; open: (panel: Panel) => void;
    close: () => void; reset: () => void;
  } = $props();
  const { t, settings } = display();
  const status = $derived(snapshot.overview.quorum ? 'Connected' : snapshot.overview.balance === null ? 'Catching up' : 'Connecting');
  const name = $derived(!settings.hidden && snapshot.walletName || t('Your wallet'));
  const groups = [
    { title: null, links: [['Wallet', Wallet], ['Contacts', BookUser], ['Swap', Swap]] },
    { title: 'Network', links: [['Mining', Pickaxe], ['Staking', Layers], ['Explorer', Compass]] },
    { title: 'Community', links: [['Messages', Message], ['Feed', Users], ['Apps', Blocks]] },
  ] as const;
</script>

<nav aria-label={t('Wallet')}>
  <div class="rail-head" data-tauri-drag-region>
    <button class="icon" aria-label={t('Close')} onclick={close}><PanelLeft size={17}/></button>
  </div>
  <button class="wallet" onclick={() => open('Your wallet')}>
    <Mark square size={23}/><strong>{name}</strong><Chevrons size={15}/>
  </button>
  <div class="sections">
    {#each groups as group}
      {#if group.title}<h2>{t(group.title)}</h2>{/if}
      {#each group.links as [label, Icon]}
        {@const future = label === 'Messages' || label === 'Feed' || label === 'Apps' || label === 'Swap'}
        <button class="link" class:current={label === panel || (label === 'Wallet' && (!panel || panel === 'Payment details'))}
          disabled={future} title={future ? t('Not available') : undefined}
          onclick={() => { if (label === 'Wallet') reset(); else if (!future) open(label); }}>
          <Icon size={16}/><span>{t(label)}</span>
          {#if label === 'Mining' && snapshot.hashrate && !settings.hidden}
            <small>{snapshot.hashrate}</small>
          {/if}
        </button>
      {/each}
    {/each}
  </div>
  <button class="link" class:current={panel === 'Settings'} onclick={() => open('Settings')}>
    <Settings size={16}/><span>{t('Settings')}</span>
  </button>
  <button class="connection" onclick={() => open('Explorer')}>
    <i class:online={snapshot.overview.quorum}></i><span>{t(status)}</span><Wifi size={15}/>
  </button>
</nav>

<style>
  nav { background: var(--rail); height: 100%; display: flex; flex-direction: column; border-right: 1px solid var(--stroke); }
  .rail-head { height: 50px; display: flex; align-items: center; justify-content: end; padding: 0 13px; flex: none; }
  .sections { flex: 1; overflow-y: auto; min-height: 0; }
  .link, .wallet, .connection { display: flex; align-items: center; text-align: left; gap: 10px; color: var(--dim); flex: none; }
  .wallet { margin: 11px 14px 15px; padding: 6px; border-radius: 5px; }
  strong { flex: 1; color: var(--ink); font-size: 14px; font-weight: 550; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  h2 { margin: 24px 23px 9px; font-size: 12px; font-weight: 470; color: var(--dim); }
  .link { padding: 6px 11px; margin: 1px 12px; min-height: 33px; font-size: 13px; font-weight: 440; border-radius: 5px; }
  .sections .link { width: calc(100% - 24px); }
  span { flex: 1; }
  .link span { color: var(--quiet); }
  button:enabled:hover { background: var(--surface); }
  .current, .current:hover:enabled { background: var(--selected); }
  .current, .current span { color: var(--ink); font-weight: 530; }
  small { font: 11px Menlo, monospace; }
  .connection { min-height: 49px; margin-top: 10px; padding: 0 24px; border-top: 1px solid var(--stroke); font-size: 12px; }
  i { width: 7px; height: 7px; border-radius: 50%; background: var(--dim); }
  i.online { background: #38b989; }
  @media (max-width: 740px) { .link { min-height: 42px; } }
</style>
