<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import Home from './features/home/Home.svelte';
  import { Display, setDisplay, type Preferences } from './preferences.svelte.ts';
  import type { WalletSource } from './services/wallet.ts';
  import { phone } from './platform.ts';
  import './styles/base.css';

  let { source, initial = {}, onPreferences, banner }: {
    source: WalletSource;
    initial?: Partial<Preferences>;
    onPreferences?: (prefs: Preferences) => void;
    banner?: Snippet<[boolean?, boolean?, Snippet?]>;
  } = $props();

  const view = setDisplay(new Display(untrack(() => initial)));
  let home = $state<Home>();
  $effect(() => { onPreferences?.({ ...view.settings }); });

  export function refresh() { return home?.refresh(); }
</script>

<div class="orien" class:phone data-theme={view.settings.theme} lang={view.settings.language}>
  {#key source}
    <Home {source} {banner} bind:this={home} />
  {/key}
</div>
