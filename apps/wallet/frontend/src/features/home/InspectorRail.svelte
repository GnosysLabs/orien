<script lang="ts">
  import ReceiptText from '@lucide/svelte/icons/receipt-text';
  import Bell from '@lucide/svelte/icons/bell';
  import WalletCards from '@lucide/svelte/icons/wallet-cards';
  import BookUser from '@lucide/svelte/icons/book-user';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import { display } from '../../preferences.svelte.ts';
  import type { Panel } from './panels.ts';

  let { open, hasPayments, selected }: {
    open: (panel: Panel) => void;
    hasPayments: boolean;
    selected: boolean;
  } = $props();
  const { t } = display();
  const tools = [
    ['Payment details', ReceiptText],
    ['Notifications', Bell],
    ['Your wallet', WalletCards],
    ['Contacts', BookUser],
    ['Settings', SlidersHorizontal],
  ] as const;
</script>

<nav aria-label={t('More')}>
  {#each tools as [label, Icon]}
    {#if label === 'Your wallet'}<hr/>{/if}
    <button class="icon" aria-label={t(label)} class:marked={label === 'Payment details' && selected}
      disabled={label === 'Payment details' && !hasPayments} onclick={() => open(label)}>
      <Icon size={17}/>
      <span aria-hidden="true">{t(label)}</span>
    </button>
  {/each}
</nav>

<style>
  nav {
    grid-area: 1 / 2; display: flex; flex-direction: column; align-items: center;
    gap: 6px; padding: 14px 0 9px; background: var(--panel);
    border-left: 1px solid var(--stroke);
  }
  .icon { position: relative; width: 34px; min-height: 34px; }
  .icon:last-child { margin-top: auto; }
  .marked { color: var(--ink); }
  .marked::before {
    content: ''; position: absolute; left: -9px; width: 2px; height: 18px;
    background: var(--accent); border-radius: 2px;
  }
  hr { margin: 4px 0; width: 22px; border: 0; border-top: 1px solid var(--stroke); }
  span {
    visibility: hidden; pointer-events: none; position: absolute; z-index: 1;
    right: calc(100% + 13px); top: 50%; transform: translateY(-50%); white-space: nowrap;
    background: var(--rail); border: 1px solid var(--stroke); color: var(--ink);
    font-size: 12px; font-weight: 460; padding: 5px 9px; border-radius: 5px;
  }
  .icon:hover span { visibility: visible; transition: visibility 0s .32s; }
  .icon:focus-visible span { visibility: visible; }
</style>
