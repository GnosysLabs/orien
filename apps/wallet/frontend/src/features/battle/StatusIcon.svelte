<script lang="ts">
  import Flame from '@lucide/svelte/icons/flame';
  import Snail from '@lucide/svelte/icons/snail';
  import Wind from '@lucide/svelte/icons/wind';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Rabbit from '@lucide/svelte/icons/rabbit';
  import Shield from '@lucide/svelte/icons/shield';
  import Repeat from '@lucide/svelte/icons/repeat-2';
  import Megaphone from '@lucide/svelte/icons/megaphone';
  import Zap from '@lucide/svelte/icons/zap';
  import Crosshair from '@lucide/svelte/icons/crosshair';
  import Anchor from '@lucide/svelte/icons/anchor';
  import type { StatusKey } from './battle.ts';

  let { status, size = 13 }: { status: StatusKey; size?: number } = $props();
  const icons = { burn: Flame, slow: Snail, weak: Wind, dazzle: Sparkles, dodge: Rabbit, guard: Shield, reflect: Repeat, cheer: Megaphone,
    charge: Zap, crit: Crosshair, steady: Anchor };
  const colours = { burn: '#ff8a5c', slow: '#9fb4d8', weak: '#c9bcff', dazzle: '#ffe9a0', dodge: '#8fdc7a', guard: '#5fd0ff', reflect: '#5fd0ff',
    cheer: '#ffcf6a', charge: '#ffd36b', crit: '#ff9a8a', steady: '#b9a6ff' };
  const Icon = $derived(icons[status]);
</script>

<span class="status-icon" style:--c={colours[status]}><Icon size={size} strokeWidth={2.2}/></span>

<style>
  .status-icon { display: inline-grid; place-items: center; color: color-mix(in srgb, var(--c) 80%, var(--ink)); }
</style>
