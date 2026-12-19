<script lang="ts">
  import Sun from '@lucide/svelte/icons/sun';
  import Star from '@lucide/svelte/icons/star';
  import Leaf from '@lucide/svelte/icons/leaf';
  import Droplet from '@lucide/svelte/icons/droplet';
  import Flame from '@lucide/svelte/icons/flame';
  import Storm from '@lucide/svelte/icons/cloud-lightning';
  import { display } from '../../preferences.svelte.ts';
  import { CLASS_COLOURS, CLASS_NAMES, type ClassKey } from './battle.ts';

  // A class: its sign and its name, in its colour.
  let { of, size = 13, bare = false }: { of: ClassKey; size?: number; bare?: boolean } = $props();
  const { t } = display();
  const icons = { solar: Sun, astral: Star, grove: Leaf, tidal: Droplet, ember: Flame, storm: Storm };
  const Icon = $derived(icons[of]);
</script>

<span class="class-tag" style:--c={CLASS_COLOURS[of]}><Icon size={size} strokeWidth={2.2}/>{#if !bare}{t(CLASS_NAMES[of])}{/if}</span>

<style>
  .class-tag { display: inline-flex; align-items: center; gap: 4px; white-space: nowrap; font-weight: 560;
    color: color-mix(in srgb, var(--c) 78%, var(--ink)); }
</style>
