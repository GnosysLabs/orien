<script lang="ts">
  import Dropdown from '../components/Dropdown.svelte';
  import FlaskConical from '@lucide/svelte/icons/flask-conical';
  import App from '../App.svelte';
  import PasswordPrompt, { type Prompt, type PromptHost } from '../desktop/PasswordPrompt.svelte';
  import sky from '../../../ui/community/welcome.jpg?inline';
  import dawn from '../../../ui/community/record.jpg?inline';
  import { sampleSource, scenarios, type Scenario } from './sample.ts';
  import type { Preferences } from '../preferences.svelte.ts';

  let scenario = $state<Scenario>('Sample data');

  // ?prompt=password|remember|words|backup shows the in-app password prompt.
  const words = 'orbit lantern maple river quartz ember velvet harbor cobalt meadow silent prism '
    + 'canyon falcon willow tide copper atlas nectar summit glacier echo saffron dune';
  const samples: Record<string, Omit<Prompt, 'id'>> = {
    password: { kind: 'password', title: 'Wallet password', detail: 'Unlock your wallet to stake 25 ORN.', remember: false, words: [] },
    remember: { kind: 'password', title: 'Wallet password', detail: 'Unlock your wallet to send 1 ORN.', remember: true, words: [] },
    words: { kind: 'words', title: 'Restore Orien wallet', detail: 'Enter all 24 Orien recovery words in order, separated by spaces. This restores the first account.', remember: false, words: [] },
    backup: { kind: 'backup', title: 'Write down your 24 recovery words', detail: 'Store these words offline, in order. Anyone with them can spend your funds.', remember: false, words: words.split(' ') },
  };
  const sample = samples[new URLSearchParams(location.search).get('prompt') ?? ''];
  const demo: PromptHost | undefined = sample && {
    next: after => after ? new Promise(() => {}) : Promise.resolve({ id: 1, ...sample }),
    waiting: async () => [1],
    answer: async () => {},
  };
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
    {#if demo}<PasswordPrompt host={demo}/>{/if}
    <Dropdown variant="plain" label="Preview scenario" icon={FlaskConical} value={scenario}
      options={scenarios.map(value => ({ value, label: value, lang: 'en' }))} onchange={value => scenario = value}/>
  {/snippet}
</App>
