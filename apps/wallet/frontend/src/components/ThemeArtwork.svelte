<script lang="ts">
  import { display, themes } from '../preferences.svelte.ts';

  const view = display();
</script>

{#if view.settings.theme !== 'obsidian'}
  <label>
    {view.format('Show artwork for {0}', themes[view.settings.theme])}
    <input type="checkbox" class="switch" checked={view.showsArtwork()}
      onchange={event => view.setArtwork(event.currentTarget.checked)}/>
  </label>
{/if}

<style>
  label {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    min-height: 30px; color: var(--quiet); font-size: 13px; cursor: pointer;
  }
  label:hover, label:focus-within { color: var(--ink); }
</style>
