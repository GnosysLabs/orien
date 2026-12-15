<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  const { t } = display();
</script>

<span role="status"><i aria-hidden="true"></i>{t('Loading…')}</span>

<style>
  span { display: inline-flex; align-items: center; gap: 9px; vertical-align: middle; color: var(--dim); }
  i { width: 18px; height: 18px; border: 2px solid var(--stroke); border-top-color: var(--quiet); border-right-color: currentColor; border-radius: 50%; }
  @media (prefers-reduced-motion: no-preference) {
    i { animation: spin .9s linear infinite; }
  }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
