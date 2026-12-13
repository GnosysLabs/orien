<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import Appearance from './components/Appearance.svelte';
  import Home from './features/home/Home.svelte';
  import { Display, setDisplay, type Preferences } from './preferences.svelte.ts';
  import type { WalletSource } from './services/wallet.ts';
  import './styles/base.css';

  let { source, initial = {}, onPreferences, banner }: {
    source: WalletSource;
    initial?: Partial<Preferences>;
    onPreferences?: (prefs: Preferences) => void;
    banner?: Snippet;
  } = $props();

  const view = setDisplay(new Display(untrack(() => initial)));
  let home = $state<Home>();
  $effect(() => { onPreferences?.({ ...view.settings }); });

  export function refresh() { return home?.refresh(); }
</script>

<div class="orien" data-theme={view.settings.theme} lang={view.settings.language}>
  <header>
    <h1 aria-label="Orien Wallet 2.0"><i></i><span>ORIEN</span></h1>
    {@render banner?.()}
    <Appearance />
  </header>
  <main>
    {#key source}
      <Home {source} bind:this={home} />
    {/key}
  </main>
</div>

<style>
  header, main { max-width: 1056px; margin: 0 auto; }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 14px; padding: 10px 3px 22px; }
  h1 { margin: 0 auto 0 0; display: flex; align-items: center; gap: 6px; font: 720 24px/1 'Orien Jost', sans-serif; letter-spacing: 0.14em; }
  h1 i, h1 span { background: var(--brand); }
  @media (min-width: 860px) { h1 { filter: drop-shadow(0 1px 4px #0005); } }
  h1 i { width: 34px; height: 34px; margin-left: -5px; -webkit-mask: url('../../ui/mark.svg') center / contain no-repeat; mask: url('../../ui/mark.svg') center / contain no-repeat; }
  h1 span { -webkit-background-clip: text; background-clip: text; color: transparent; }
  @media (min-width: 860px) {
    main { padding: 25px; border-radius: 36px; border: 1px solid var(--line); background: var(--glow), var(--ground-deep); box-shadow: 0 30px 80px #0004; }
  }
  @media (max-width: 740px) {
    header { padding: 0 0 16px; gap: 8px; }
    h1 { font-size: 19px; gap: 3px; }
    h1 i { width: 29px; height: 29px; }
  }
</style>
