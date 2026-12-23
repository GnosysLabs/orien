<script lang="ts">
  import Dropdown from './Dropdown.svelte';
  import ChatText from './ChatText.svelte';
  import { display, packs, themes, type Theme } from '../preferences.svelte.ts';
  const { settings, t } = display();
</script>

<div>
  <section>
    <span>{t('Theme')}</span>
    <Dropdown label={t('Theme')} value={settings.theme} onchange={value => settings.theme = value}
      options={Object.entries(themes).map(([key, name]) => ({ value: key as Theme, label: t(name) }))}/>
  </section>
  <section>
    <span>{t('Language')}</span>
    <Dropdown label={t('Language')} value={settings.language} onchange={value => settings.language = value}
      options={Object.entries(packs).map(([lang, pack]) => ({ value: lang, label: pack.name, lang }))}/>
  </section>
  <section>
    <span>{t('Chat text size')}</span>
    <ChatText/>
  </section>
</div>

<style>
  div, section { display: grid; grid-template-columns: minmax(0, 1fr); gap: 9px; }
  div { gap: 20px; }
  section { font-size: 13px; color: var(--dim); }
</style>
