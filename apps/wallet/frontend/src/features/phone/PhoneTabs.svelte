<script lang="ts" module>
  export type Tab = 'Wallet' | 'Messages' | 'Community' | 'Explorer' | 'WalletConnect' | 'More';
</script>

<script lang="ts">
  import Wallet from '@lucide/svelte/icons/wallet';
  import Message from '@lucide/svelte/icons/message-circle';
  import Users from '@lucide/svelte/icons/users-round';
  import ConnectMark from '../walletconnect/Mark.svelte';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import { display } from '../../preferences.svelte.ts';
  import { haptic } from '../../platform.ts';

  let { current, unread = false, choose, connect }: {
    connect?: () => void; current: Tab; unread?: boolean; choose: (tab: Tab) => void;
  } = $props();
  const { t } = display();
  const tabs = [['Wallet', Wallet], ['Messages', Message], ['Community', Users], ['More', Ellipsis]] as const;
</script>

<!-- The iPhone tab bar: a floating frosted pill in thumb reach, the way
     current iOS bars float over the content. With the keyboard up it steps aside. -->
<nav class="tabs" aria-label={t('Wallet')}>
  {#each tabs as [label, Icon]}
    {#if label === 'More'}
      <button aria-label="WalletConnect" aria-current={current === 'WalletConnect' ? 'page' : undefined} disabled={!connect} onclick={() => { haptic(); connect?.(); }}>
        <span class="glyph"><ConnectMark size={23}/></span><span>Connect</span>
      </button>
    {/if}
    <button aria-current={current === label ? 'page' : undefined}
      onclick={() => { if (current !== label) haptic(); choose(label); }}>
      <span class="glyph">
        <Icon size={23} strokeWidth={current === label ? 2.1 : 1.65}/>
        {#if label === 'Messages' && unread}<span class="dot" aria-hidden="true"></span>{/if}
      </span>
      <span>{t(label)}</span>
    </button>
  {/each}
</nav>

<style>
  :global(.kb-up) nav { display: none; }
  nav {
    position: absolute; z-index: 4; display: grid; grid-template-columns: repeat(5, minmax(0, 1fr));
    left: 12px; right: 12px; bottom: calc(10px + env(safe-area-inset-bottom));
    padding: 6px;
    background: color-mix(in oklab, var(--background) 74%, transparent);
    -webkit-backdrop-filter: blur(22px) saturate(1.6); backdrop-filter: blur(22px) saturate(1.6);
    border: 1px solid color-mix(in oklab, var(--ink) 10%, transparent); border-radius: 30px;
    box-shadow: 0 10px 34px #0007, inset 0 1px 0 #fff1;
  }
  button {
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px;
    min-height: 54px; color: var(--dim); position: relative; border-radius: 24px;
    -webkit-tap-highlight-color: transparent; padding: 5px 2px 4px;
  }
  button:active { opacity: 1; }
  button[aria-current] { color: var(--ink); background: color-mix(in oklab, var(--accent) 16%, var(--surface)); }
  /* 10 pt labels, as iOS's (rem: exact, not scaled with the rest). */
  span { font-size: .625rem; font-weight: 510; letter-spacing: .01em; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button[aria-current] span { font-weight: 560; }
  .glyph { position: relative; display: grid; place-items: center; }
  /* A badge is red, as iOS's are. */
  .dot { position: absolute; top: -2px; right: -7px; width: 9px; height: 9px; border-radius: 50%;
    background: #ff3b30; box-shadow: 0 0 0 2px var(--background); }
</style>
