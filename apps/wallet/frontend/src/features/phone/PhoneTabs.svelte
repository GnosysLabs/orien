<script lang="ts" module>
  export type Tab = 'Wallet' | 'Messages' | 'Community' | 'Explorer' | 'More';
</script>

<script lang="ts">
  import Wallet from '@lucide/svelte/icons/wallet';
  import Message from '@lucide/svelte/icons/message-circle';
  import Users from '@lucide/svelte/icons/users-round';
  import Compass from '@lucide/svelte/icons/compass';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import { display } from '../../preferences.svelte.ts';
  import { haptic } from '../../platform.ts';

  let { current, unread = false, choose }: {
    current: Tab; unread?: boolean; choose: (tab: Tab) => void;
  } = $props();
  const { t } = display();
  const tabs = [['Wallet', Wallet], ['Messages', Message], ['Community', Users], ['Explorer', Compass], ['More', Ellipsis]] as const;
</script>

<!-- The iPhone's tab bar (49 pt, as UIKit's): the four places used most, and
     More for the rest. Tabs are never disabled; an empty section says why. -->
<nav class="tabs" aria-label={t('Wallet')}>
  {#each tabs as [label, Icon]}
    <button aria-current={current === label ? 'page' : undefined}
      class:unread={label === 'Messages' && unread} onclick={() => { if (current !== label) haptic(); choose(label); }}>
      <Icon size={24} strokeWidth={current === label ? 2.1 : 1.65}/>
      <span>{t(label)}</span>
    </button>
  {/each}
</nav>

<style>
  /* With the keyboard up the tab bar would sit over the message box: it
     steps aside until the keyboard goes down. */
  :global(.kb-up) nav { display: none; }
  nav {
    position: absolute; inset: auto 0 0; z-index: 4; display: grid; grid-template-columns: repeat(5, minmax(0, 1fr));
    padding: 0 max(4px, env(safe-area-inset-right)) env(safe-area-inset-bottom) max(4px, env(safe-area-inset-left));
    background: var(--background); border-top: 1px solid var(--stroke);
  }
  button {
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px;
    height: var(--tabbar); color: var(--dim); position: relative; -webkit-tap-highlight-color: transparent;
    padding-top: 2px;
  }
  button:active { opacity: 1; }
  /* 10 pt labels, as iOS's (rem: exact, not scaled with the rest). */
  span { font-size: .625rem; font-weight: 510; letter-spacing: .01em; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  [aria-current] { color: var(--active-ink, var(--ink)); }
  [aria-current] span { font-weight: 560; }
  /* A badge is red, as iOS's are. */
  .unread::after {
    content: ''; position: absolute; top: 5px; left: calc(50% + 8px); width: 10px; height: 10px; border-radius: 50%;
    background: #ff3b30; box-shadow: 0 0 0 2px var(--background);
  }
</style>
