<script lang="ts">
  import type { Overview } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';
  let { overview }: { overview: Overview } = $props();
  const { t } = display();
</script>

<dl>
  <div><dt>{t('Network')}</dt><dd>Orien</dd></div>
  <div><dt>{t('Validators')}</dt><dd>{overview.validators ? overview.answered + ' / ' + overview.validators : '—'}</dd></div>
  <div><dt>{t('Checkpoint')}</dt><dd>{overview.validators ? '#' + overview.epoch : '—'}</dd></div>
</dl>

<style>
  dl { border-top: 1px solid var(--stroke); font-size: 13px; }
  div { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 11px 0; }
  dt { color: var(--dim); }
  dd { font-variant-numeric: tabular-nums; }
</style>
