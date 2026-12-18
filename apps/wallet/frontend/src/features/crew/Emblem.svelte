<script lang="ts">
  import type { Component } from 'svelte';
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  type Glyph = Component<any>;
  import { emblems, tintOf } from './crew.ts';
  import { glyph, glyphNow } from './glyphs.ts';

  // A crew's emblem: any Lucide glyph on a hexagon in the crew's colour. Level 4 crews shimmer.
  let { emblem, colour, size = 40, animated = false }: { emblem: string; colour?: string | null; size?: number; animated?: boolean } = $props();
  let fetched = $state<{ name: string; icon: Glyph } | null>(null);
  const Icon = $derived((emblems as Record<string, Glyph | undefined>)[emblem] ?? glyphNow(emblem) ?? (fetched?.name === emblem ? fetched.icon : null));
  $effect(() => {
    const name = emblem;
    if (Icon) return;
    let current = true;
    void glyph(name).then(icon => { if (current && icon) fetched = { name, icon }; });
    return () => { current = false; };
  });
</script>

{#key emblem}
  <span class="hex {tintOf(emblem, colour)}" class:animated style:--emblem-size={size + 'px'} aria-hidden="true">
    {#if Icon}<Icon size="46%" strokeWidth={2.1}/>{/if}
  </span>
{/key}

<style>
  .hex { width: var(--crew-emblem, var(--emblem-size)); height: var(--crew-emblem, var(--emblem-size));
    display: inline-grid; grid-template: 100% / 100%; place-items: center; flex: none; color: #17131f;
    clip-path: polygon(50% 0, 93.3% 25%, 93.3% 75%, 50% 100%, 6.7% 75%, 6.7% 25%);
    background: linear-gradient(135deg, var(--a), var(--b)); }
  .violet { --a: #d9c8ff; --b: #a98bff; }
  .blue { --a: #c7dcff; --b: #8fb1ff; }
  .teal { --a: #bff3ea; --b: #74d6c6; }
  .green { --a: #d2f5c4; --b: #8bd98f; }
  .amber { --a: #ffe9a8; --b: #f5bf55; }
  .orange { --a: #ffd2b0; --b: #ff9d66; }
  .rose { --a: #ffd0e1; --b: #ff8fb4; }
  .pearl { --a: #ffffff; --b: #c9cbd6; }
  @media (prefers-reduced-motion: no-preference) {
    .animated { background-size: 220% 220%; animation: shimmer 4s ease-in-out infinite alternate;
      background-image: linear-gradient(135deg, var(--a), var(--b), #ffffff, var(--a)); }
  }
  @keyframes shimmer { from { background-position: 0% 0%; } to { background-position: 100% 100%; } }
</style>
