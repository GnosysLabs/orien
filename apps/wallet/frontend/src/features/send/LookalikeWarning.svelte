<script lang="ts">
  // Shown before a payment to an address that could be taken for another one.
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { shared, type Known } from '../../services/lookalike.ts';
  import { display } from '../../preferences.svelte.ts';
  import { compact } from '../activity/activity.ts';

  let { address, like, checked = $bindable(), disabled = false }: {
    address: string; like: Known; /** The address the person says they checked. */ checked: string; disabled?: boolean;
  } = $props();
  const { t, format } = display();
  const [start, end] = $derived(shared(address, like.address));
</script>

{#snippet full(value: string)}
  <code dir="ltr">{value.slice(0, start)}<mark>{value.slice(start, value.length - end)}</mark>{value.slice(value.length - end)}</code>
{/snippet}

<div class="lookalike" role="alert">
  <strong><TriangleAlert size={16}/>{t('Check this address')}</strong>
  <p>{format('It starts and ends like {0}, but it’s a different address. Scammers make lookalikes so you send to the wrong one.', like.name || compact(like.address))}</p>
  <small>{t('This address')}</small>
  {@render full(address)}
  <small>{t('The one you know')}</small>
  {@render full(like.address)}
  <label><input type="checkbox" {disabled} checked={checked === address}
    onchange={event => checked = event.currentTarget.checked ? address : ''}/>{t('I checked the full address')}</label>
</div>

<style>
  .lookalike { margin-top: 12px; padding: 13px; border: 1px solid var(--warn, #d9a13b); border-radius: 10px; color: var(--quiet); font-size: 12.5px; }
  strong { display: flex; align-items: center; gap: 8px; color: var(--ink); font-size: 13.5px; font-weight: 560; }
  strong :global(svg) { flex: none; color: var(--warn, #d9a13b); }
  p { margin: 7px 0 0; line-height: 1.55; color: var(--quiet); font-size: 12.5px; }
  small { display: block; margin-top: 10px; color: var(--dim); font-size: 11.5px; }
  code { display: block; margin-top: 2px; word-break: break-all; color: var(--dim); font: 12px/1.6 ui-monospace, Menlo, monospace; }
  mark { background: none; color: var(--ink); font-weight: 650; }
  label { display: flex; align-items: center; gap: 9px; margin: 13px 0 0; color: var(--ink); font-weight: 500; cursor: pointer; }
  /* The app's reset hides native boxes. */
  input { appearance: auto; -webkit-appearance: auto; flex: none; width: 16px; height: 16px; accent-color: var(--accent); }
</style>
