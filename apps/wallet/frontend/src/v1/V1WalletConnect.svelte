<script lang="ts">
  // Gives WalletConnect in the 1.x page the one context it reads: the display (language).
  import { onMount, tick, untrack, type ComponentProps } from 'svelte';
  import { Display, packs, setDisplay } from '../preferences.svelte.ts';
  import WalletConnect from '../features/walletconnect/WalletConnect.svelte';
  let { language, options }: { language: () => string; options: ComponentProps<typeof WalletConnect> } = $props();
  const display = setDisplay(new Display({ language: untrack(() => language()) }));
  let wc = $state<WalletConnect>();
  // Asked for in the same breath as mounting, it is not there yet.
  export function manage() { if (wc) wc.manage(); else void tick().then(() => wc?.manage()); }
  export function back() { return wc?.back() ?? false; }
  export function leave() { wc?.leave(); }
  // It stays mounted for requests from apps while the person changes language.
  onMount(() => {
    const seen = new MutationObserver(() => { if (language() in packs) display.settings.language = language(); });
    seen.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
    return () => seen.disconnect();
  });
</script>

<WalletConnect bind:this={wc} {...options}/>
