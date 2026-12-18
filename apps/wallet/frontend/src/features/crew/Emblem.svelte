<script lang="ts">
  import { emblems, tintOf } from './crew.ts';

  // A crew's emblem: its icon on a hexagon in the crew's tint. Level 4 crews shimmer.
  let { emblem, colour, size = 40, animated = false }: { emblem: string; colour?: string | null; size?: number; animated?: boolean } = $props();
  const Icon = $derived(emblems[emblem as keyof typeof emblems] ?? emblems.pickaxe);
</script>

<span class="hex {tintOf(emblem, colour)}" class:animated style:width={size + 'px'} style:height={size + 'px'} aria-hidden="true">
  <Icon size={Math.round(size * 0.46)} strokeWidth={2.1}/>
</span>

<style>
  .hex { display: inline-grid; place-items: center; flex: none; color: #17131f;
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
