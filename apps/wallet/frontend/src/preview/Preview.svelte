<script lang="ts">
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import FlaskConical from '@lucide/svelte/icons/flask-conical';
  import App from '../App.svelte';
  import { sampleSource, scenarios, type Scenario } from './sample.ts';
  import type { Preferences } from '../preferences.svelte.ts';

  let scenario = $state<Scenario>('Sample data');
  const source = $derived(sampleSource(scenario));
  const key = 'orien-v2-preview-display';

  function preferences(): Partial<Preferences> {
    try {
      return JSON.parse(localStorage.getItem(key) ?? '{}') ?? {};
    } catch { return {}; }
  }

  function save(prefs: Preferences) {
    try { localStorage.setItem(key, JSON.stringify(prefs)); } catch { /* Private browsing. */ }
  }
</script>

<App {source} initial={preferences()} onPreferences={save}>
  {#snippet banner()}
    <label class="select preview" lang="en">
      <FlaskConical size={15} />
      <span>2.0 preview</span>
      <b>{scenario}</b>
      <ChevronDown size={14} />
      <select aria-label="Preview scenario" bind:value={scenario}>
        {#each scenarios as name}<option>{name}</option>{/each}
      </select>
    </label>
  {/snippet}
</App>

<style>
  .preview span { color: var(--dim); }
  b { font-weight: 500; }
  @media (max-width: 640px) {
    .preview { order: 1; width: 100%; }
  }
</style>
