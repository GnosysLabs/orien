<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import Dropdown from '../components/Dropdown.svelte';
  import FlaskConical from '@lucide/svelte/icons/flask-conical';
  import App from '../App.svelte';
  import PasswordPrompt, { type Prompt, type PromptHost } from '../desktop/PasswordPrompt.svelte';
  import AiAsk from '../desktop/AiAsk.svelte';
  import AiProgress from '../desktop/AiProgress.svelte';
  import RaysPay from '../desktop/RaysPay.svelte';
  import { sampleRaysPay } from './raysPay.ts';
  import appIcon from '../../../miniapp-demo/icon.png?inline';
  import { provideAi } from '../services/ai.ts';
  import { sampleAi, sampleAsk, samplePrices } from './ai.ts';
  import sky from '../../../ui/community/welcome.jpg?inline';
  import dawn from '../../../ui/community/record.jpg?inline';
  import { sampleSource, scenarios, type Scenario } from './sample.ts';
  import type { Preferences } from '../preferences.svelte.ts';

  let scenario = $state<Scenario>('Sample data');

  // ?prompt=password|remember|words|backup shows the in-app password prompt.
  const words = 'orbit lantern maple river quartz ember velvet harbor cobalt meadow silent prism '
    + 'canyon falcon willow tide copper atlas nectar summit glacier echo saffron dune';
  type Step = Omit<Prompt, 'id'>;
  const samples = {
    password: { kind: 'password', title: 'Wallet password', detail: 'Unlock your wallet to stake 25 ORN.', remember: false, words: [] },
    remember: { kind: 'password', title: 'Wallet password', detail: 'Unlock your wallet to send 1 ORN.', remember: true, words: [] },
    words: { kind: 'words', title: 'Restore Orien wallet', detail: 'Enter all 24 Orien recovery words in order, separated by spaces. This restores the first account.', remember: false, words: [] },
    backup: { kind: 'backup', title: 'Back up your 24 recovery words', detail: 'Account 1. Keep this number and the words in order offline. Anyone with the words can spend your funds.', remember: false, words: words.split(' ') },
  } satisfies Record<string, Step>;
  // ?prompt=restore|create plays the real step order of wallet.rs, each step
  // opening a moment after the last answer, as the native side does.
  const set: Step = { kind: 'password', title: 'Set wallet password', detail: 'Choose a password to encrypt this wallet. Keep it safe even if you use system approval.', remember: false, words: [] };
  const confirm: Step = { kind: 'password', title: 'Confirm wallet password', detail: 'Enter the same password again.', remember: true, words: [] };
  const flows: Record<string, Step[]> = {
    ...Object.fromEntries(Object.entries(samples).map(([name, step]) => [name, [step]])),
    restore: [samples.words, set, confirm],
    create: [set, confirm, samples.backup],
  };
  const steps = flows[new URLSearchParams(location.search).get('prompt') ?? ''];
  const demo: PromptHost | undefined = steps?.[0] && flow(steps[0], steps.slice(1));

  // Prompt n + 1 opens a moment after prompt n is answered.
  function flow(first: Step, rest: Step[]): PromptHost {
    let open: Prompt[] = [{ id: 1, ...first }];
    let wake: (() => void)[] = [];
    return {
      async next(after) {
        for (;;) {
          const found = open.find(item => item.id > after);
          if (found) return found;
          await new Promise<void>(done => wake.push(done));
        }
      },
      waiting: async () => open.map(item => item.id),
      saveBackup: async () => false, // Sample data never writes a file.
      async answer(id, reply) {
        open = open.filter(item => item.id !== id);
        const step = rest[id - 1];
        if (reply && step) setTimeout(() => { open = [...open, { id: id + 1, ...step }]; wake.splice(0).forEach(done => done()); }, 40);
      },
    };
  }
  // ?ai=none|stopped|unavailable, ?ask=buy|sell|… and ?price=none (preview/ai.ts).
  const query = new URLSearchParams(location.search);
  provideAi(sampleAi(query.get('ai')));
  let progress = $state<AiProgress>();
  const question = sampleAsk(query.get('ask'), query);
  // ?pay=enough|test|short|today (preview/raysPay.ts).
  const paying = sampleRaysPay(query.get('pay'), appIcon);
  // ?battle=map|fight|won opens the Orienverse and its adventure (preview/battle.ts says what each shows).
  if (new URLSearchParams(location.search).has('battle')) onMount(() => {
    let tries = 0;
    const named = (text: string) => [...document.querySelectorAll<HTMLButtonElement>('button')]
      .find(button => button.textContent?.trim() === text || button.getAttribute('aria-label') === text);
    let went = false, more = false;
    const timer = setInterval(() => {
      const quest = document.querySelector<HTMLButtonElement>('.verse button.quest');
      if (quest || ++tries > 120) { quest?.click(); clearInterval(timer); return; }
      if (went || document.querySelector('.verse')) return;
      const page = named('Orienverse');
      // A narrow window keeps the sidebar in a drawer: open it first.
      if (page) { went = true; page.click(); }
      else if (!more) { more = true; (named('More') ?? document.querySelector<HTMLButtonElement>('button[aria-label^="Open ·"]'))?.click(); }
    }, 160);
    return () => clearInterval(timer);
  });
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
  {#snippet banner(_busy?: boolean, _wide?: boolean, beside?: Snippet)}
    {#if demo}<PasswordPrompt host={demo}/>{/if}
    {#if question}<AiAsk host={question} prices={samplePrices(query.get('price'))} allowed={() => progress?.look()}/><AiProgress bind:this={progress} host={question}/>{/if}
    {#if paying}<RaysPay host={paying}/>{/if}
    {@render beside?.()}
    <Dropdown variant="plain" label="Preview scenario" icon={FlaskConical} value={scenario}
      options={scenarios.map(value => ({ value, label: value, lang: 'en' }))} onchange={value => scenario = value}/>
    {@render beside?.()}
  {/snippet}
</App>
