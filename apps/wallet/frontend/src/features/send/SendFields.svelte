<script lang="ts">
  import { tick, type Snippet } from 'svelte';
  import { display } from '../../preferences.svelte.ts';

  let { unit, amount = $bindable(), destination, notice, issue, canMax, max, review, ready,
    busy = false, disabled = false, invalid, problem, children }: {
    unit: string; amount: string; destination: Snippet<[() => void]>;
    notice?: string | null; issue?: string; canMax?: boolean; max?: () => void;
    review: () => void; ready: boolean; busy?: boolean; disabled?: boolean;
    invalid?: string | null; problem?: string | null; children?: Snippet;
  } = $props();
  const { t } = display();
  const id = $props.id();
  let amountInput = $state<HTMLInputElement>();
  function focusAmount() { void tick().then(() => amountInput?.focus()); }
</script>

<fieldset {disabled}>
  {#if notice}<p role="status">{notice}</p>{/if}
  {@render destination(focusAmount)}
  <label for={id}>{t('Amount')}</label>
  <div class="amount">
    <input bind:this={amountInput} {id} placeholder="0" inputmode="decimal" autocomplete="off" maxlength="40"
      class:long={amount.length > 11} bind:value={amount} aria-invalid={!!(invalid || problem)}
      oninput={event => {
        if (event instanceof InputEvent && event.data === ',' && navigator.maxTouchPoints && (1.5).toLocaleString()[1] === ',') {
          event.currentTarget.value = event.currentTarget.value.replace(',', '.');
        }
      }}
      onkeydown={e => { if (e.key === 'Enter' && !e.isComposing && ready && !busy) review(); }}/>
    <span>{unit}</span>
    {#if max}<button type="button" class="icon" disabled={!canMax} onclick={max}>{t('Max')}</button>{/if}
  </div>
  <div aria-live="polite">
    {#if invalid}
      <p role="alert">{invalid === 'precision' ? (unit === 'USDC' ? 'Use at most six decimal places.' : 'Use at most nine decimal places.') :
        invalid === 'zero' ? 'Enter an amount above zero.' : t('Enter an amount, such as 12 or 0.25.')}</p>
    {:else if problem}
      <p role="alert">{problem}</p>
    {:else}
      {@render children?.()}
    {/if}
  </div>
  {#if issue}<p role="alert">{issue}</p>{/if}
  <button type="button" class="action primary" onclick={review} disabled={!ready || busy}>
    {busy ? t('Loading…') : t('Review payment')}
  </button>
</fieldset>

<style>
  fieldset { min-inline-size: 0; margin: 15px calc(var(--gutter, 0px) * -1) 0; padding: 16px var(--gutter, 0px) 0; border: 0; border-top: 1px solid var(--stroke); }
  label { display: block; margin: 17px 0 7px; }
  .amount { display: flex; align-items: center; gap: 8px; min-height: 51px; padding: 4px 5px 4px 11px; border: 1px solid var(--stroke); border-radius: 8px; }
  .amount:focus-within { border-color: var(--accent); }
  input { min-width: 0; flex: 1; outline: none; color: var(--ink); font-size: 21px; letter-spacing: -.02em; }
  input.long { font-size: 14px; }
  p { margin-top: 9px; line-height: 1.55; }
  p[role="alert"] { color: var(--ink); border-left: 2px solid var(--accent); padding-left: 9px; }
  .primary { width: 100%; margin-top: 18px; min-height: 36px; background: var(--ink); color: var(--background); font-weight: 550; }
  .primary:enabled:hover { background: var(--quiet); color: var(--background); }
</style>
