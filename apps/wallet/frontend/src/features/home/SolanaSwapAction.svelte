<script lang="ts">
  import ArrowRightLeft from '@lucide/svelte/icons/arrow-right-left';
  import { display } from '../../preferences.svelte.ts';

  /** `usdt`: the swap offers USDT beside USDC (it needs the portfolio client). */
  let { swap, usdt = true }: { swap: () => void; usdt?: boolean } = $props();
  const { settings, t } = display();
</script>

<button disabled={settings.hidden} aria-haspopup="dialog" onclick={swap}>
  <ArrowRightLeft size={17}/>{t('Swap')}<small>{usdt ? 'SOL ↔ USDC · USDT' : 'SOL ↔ USDC'}</small>
</button>

<style>
  button { display: flex; align-items: center; gap: 8px; min-height: 44px; padding: 9px 13px;
    color: var(--accent); font-size: 13px; font-weight: 600; border-radius: 12px; }
  button:hover:not(:disabled), button:active:not(:disabled) { background: var(--panel); }
  /* The pair never wraps or shortens; the button grows to fit it. */
  small { flex: none; color: var(--dim); margin-inline-start: auto; font-size: 12px; white-space: nowrap; font-weight: 450; }
  @media (max-width: 660px) { button { flex: 1 1 auto; padding-inline: 9px; } }
</style>
