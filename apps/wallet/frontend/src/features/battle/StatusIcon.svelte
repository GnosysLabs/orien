<script lang="ts">
  import Flame from '@lucide/svelte/icons/flame';
  import ZapOff from '@lucide/svelte/icons/zap-off';
  import Wind from '@lucide/svelte/icons/wind';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Rabbit from '@lucide/svelte/icons/rabbit';
  import Repeat from '@lucide/svelte/icons/repeat-2';
  import Megaphone from '@lucide/svelte/icons/megaphone';
  import Anchor from '@lucide/svelte/icons/anchor';
  import type { StatusKey } from './battle.ts';

  let { status, size = 13 }: { status: StatusKey; size?: number } = $props();
  const icons = { burn: Flame, jam: ZapOff, gust: Wind, dazzle: Sparkles, hop: Rabbit, reflect: Repeat, cheer: Megaphone, steady: Anchor };
  const colours = { burn: '#ff8a5c', jam: '#ffd36b', gust: '#9fb4d8', dazzle: '#ffe9a0', hop: '#8fdc7a', reflect: '#5fd0ff', cheer: '#ffcf6a', steady: '#b9a6ff' };
  const Icon = $derived(icons[status]);
</script>

<span class="status-icon" style:--c={colours[status]}><Icon size={size} strokeWidth={2.2}/></span>

<style>
  .status-icon { display: inline-grid; place-items: center; color: color-mix(in srgb, var(--c) 80%, var(--ink)); }
</style>
