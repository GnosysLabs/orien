<script lang="ts">
  // Gives a look piece mounted into the 1.x page the one context 2.0's look
  // components read: the display (language, item names).
  import type { Component } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte';
  let { piece, props, language = 'en' }: { piece: Component<any>; props: Record<string, unknown>; language?: string } = $props();
  setDisplay(new Display({ language }));
  const Piece = $derived(piece);
</script>

<Piece {...props}/>
