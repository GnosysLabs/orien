<script lang="ts">
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { display, packs, themes } from '../preferences.svelte.ts';
  const { settings, t } = display();
</script>

<div>
  <label>{t('Theme')}
    <span class="select action">{t(themes[settings.theme])}<ChevronDown size={14} />
      <select aria-label={t('Theme')} bind:value={settings.theme}>
        {#each Object.entries(themes) as [key, name]}
          <option value={key}>{t(name)}</option>
        {/each}
      </select>
    </span>
  </label>
  <label>{t('Language')}
    <span class="select action">{packs[settings.language]?.name}<ChevronDown size={14} />
      <select aria-label={t('Language')} bind:value={settings.language}>
        {#each Object.entries(packs) as [code, pack]}
          <option value={code} lang={code}>{pack.name}</option>
        {/each}
      </select>
    </span>
  </label>
</div>

<style>
  div, label { display: grid; gap: 9px; }
  div { gap: 20px; }
  label { font-size: 13px; color: var(--dim); }
  .select { justify-content: space-between; padding: 0 12px; min-height: 38px; color: var(--ink); }
</style>
