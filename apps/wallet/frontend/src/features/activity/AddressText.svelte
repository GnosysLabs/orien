<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { compact } from './activity.ts';

  let { address }: { address: string } = $props();
  const { t } = display();
  let revealed = $state<string>();
  const expanded = $derived(revealed === address);
</script>

<button type="button" title={address} aria-expanded={expanded}
  aria-label={t(expanded ? 'Show less' : 'Show more') + ' · ' + address}
  onclick={() => revealed = expanded ? undefined : address}>
  <code dir="ltr">{expanded ? address : compact(address)}</code>
</button>

<style>
  button { display: block; text-align: left; min-width: 0; max-width: 100%; color: var(--quiet); }
  code { display: block; word-break: break-all; font: 11.5px/1.6 ui-monospace, Menlo, monospace; }
  button:hover, button:focus-visible { color: var(--ink); }
  button:focus-visible { background: var(--selected); border-radius: 4px; }
  button[aria-expanded=true] code { user-select: text; -webkit-user-select: text; }
</style>
