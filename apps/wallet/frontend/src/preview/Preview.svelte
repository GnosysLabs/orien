<script lang="ts">
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import FlaskConical from '@lucide/svelte/icons/flask-conical';
  import App from '../App.svelte';
  import sky from '../../../ui/community/welcome.jpg?inline';
  import dawn from '../../../ui/community/record.jpg?inline';
  import { sampleSource, scenarios, type Scenario } from './sample.ts';
  import type { Preferences } from '../preferences.svelte.ts';

  let scenario = $state<Scenario>('Sample data');
  const source = $derived(sampleSource(scenario, [sky, dawn]));
  const key = 'orien-v2-minimal-display';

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
      <span>{scenario}</span>
      <ChevronDown size={14} />
      <select aria-label="Preview scenario" bind:value={scenario}>
        {#each scenarios as name}<option>{name}</option>{/each}
      </select>
    </label>
  {/snippet}
</App>

<style>
  .preview { color: var(--dim); gap: 6px; font-size: 12px; }
  @media (max-width: 740px) {
    .preview span { display: none; }
  }
</style>
