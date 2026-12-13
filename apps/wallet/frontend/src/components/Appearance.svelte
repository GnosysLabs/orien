<script lang="ts">
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Languages from '@lucide/svelte/icons/languages';
  import { display, packs, themes } from '../preferences.svelte.ts';

  const { settings, t } = display();
</script>

<div role="group" aria-label={t('Appearance')}>
  <label class="select" title={t('Theme')}>
    <i></i>
    <span>{t(themes[settings.theme])}</span>
    <span class="chevron"><ChevronDown size={14} /></span>
    <select aria-label={t('Theme')} bind:value={settings.theme}>
      {#each Object.entries(themes) as [key, name]}
        <option value={key}>{t(name)}</option>
      {/each}
    </select>
  </label>
  <label class="select" title={t('Language')}>
    <Languages size={16} />
    <span>{packs[settings.language]?.name}</span>
    <span class="chevron"><ChevronDown size={14} /></span>
    <select aria-label={t('Language')} bind:value={settings.language}>
      {#each Object.entries(packs) as [code, pack]}
        <option value={code} lang={code}>{pack.name}</option>
      {/each}
    </select>
  </label>
</div>

<style>
  div { display: flex; align-items: center; gap: 8px; }
  i { width: 16px; height: 16px; border-radius: 50%; background: var(--pearl); }
  .chevron { display: flex; color: var(--dim); }
  @media (max-width: 740px) {
    span, .chevron { display: none; }
    .select { width: 44px; padding: 0; }
    i { width: 19px; height: 19px; }
  }
</style>
