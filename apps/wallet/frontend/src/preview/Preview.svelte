<script lang="ts">
  import Dropdown from '../components/Dropdown.svelte';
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
    <Dropdown variant="plain" label="Preview scenario" icon={FlaskConical} value={scenario}
      options={scenarios.map(value => ({ value, label: value, lang: 'en' }))} onchange={value => scenario = value}/>
  {/snippet}
</App>
