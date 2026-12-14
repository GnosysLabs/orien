<script lang="ts">
  import { display } from '../preferences.svelte.ts';

  /** The amount is the hero of a payment dialog: a large centred number, its unit, then quick-pick pills. */
  let { value = $bindable(''), unit = 'ORN', presets = [], disabled = false, invalid = false, label, note, oninput, placeholder = '0', max }: {
    value?: string; unit?: string; presets?: string[]; disabled?: boolean; invalid?: boolean; label: string; note?: string;
    oninput?: () => void; placeholder?: string; max?: { label: string; pick: () => void; disabled?: boolean };
  } = $props();
  const { t } = display();
  const size = $derived(value.length > 12 ? 28 : value.length > 8 ? 36 : 46);
</script>

<div class="amount" class:invalid>
  <label class="hero">
    <input data-autofocus bind:value inputmode="decimal" autocomplete="off" aria-label={label} {placeholder} {disabled}
      aria-invalid={invalid} style:font-size={size + 'px'} style:width={Math.max(1, value.length || 1) + 'ch'} {oninput}/>
    <span class="unit">{unit}</span>
  </label>
  {#if presets.length || max}
    <div class="chips" role="group" aria-label={t('Amount')}>
      {#each presets as preset}
        <button type="button" class="chip" aria-pressed={value === preset} {disabled} onclick={() => { value = preset; oninput?.(); }}>{preset}</button>
      {/each}
      {#if max}<button type="button" class="chip" disabled={disabled || max.disabled} onclick={max.pick}>{max.label}</button>{/if}
    </div>
  {/if}
  {#if note}<p class="note" class:bad={invalid}>{note}</p>{/if}
</div>

<style>
  .amount { display: grid; justify-items: center; gap: 14px; padding: 18px 10px 6px; }
  .hero { display: flex; align-items: baseline; justify-content: center; gap: 9px; max-width: 100%; border: 0; cursor: text; }
  input { min-width: 1ch; max-width: 100%; text-align: center; font-weight: 600; letter-spacing: -.04em; line-height: 1.1; padding: 2px 0;
    font-variant-numeric: tabular-nums; color: var(--ink); background: none; border: 0; outline: none; }
  input::placeholder { color: var(--dim); opacity: .5; }
  .unit { color: var(--dim); font-size: 15px; font-weight: 600; letter-spacing: .02em; }
  .chips { display: flex; justify-content: center; flex-wrap: wrap; gap: 8px; }
  .chip { min-height: 32px; padding: 0 15px; border-radius: 99px; border: 1px solid var(--stroke); background: none; color: var(--quiet);
    font-size: 13px; font-weight: 560; font-variant-numeric: tabular-nums; transition: background .15s, color .15s, border-color .15s; }
  .chip:enabled:hover { background: var(--surface); color: var(--ink); }
  .chip[aria-pressed=true] { background: var(--ink); color: var(--background); border-color: transparent; }
  .note { color: var(--dim); font-size: 12.5px; text-align: center; line-height: 1.5; }
  .note.bad { color: var(--ink); }
  .invalid .unit { color: var(--ink); }
</style>
