<script lang="ts">
  import type { StrayLook } from './battle.ts';
  import { drawStray } from './stray.ts';

  // A stray checkpoint drawn from its seed and class: it floats, its cracks
  // pulse and a glitch flickers through it. Asleep, it settles and dims.
  // `size` is the width; bosses are drawn a quarter larger.
  let { look, size = 110, asleep = false, label }: { look: StrayLook; size?: number; asleep?: boolean; label?: string } = $props();
  const markup = $derived(drawStray(look, asleep));
  const width = $derived(look.boss ? size * 1.25 : size);
</script>

<span class="stray-art" class:asleep role={label ? 'img' : undefined} aria-label={label} aria-hidden={label ? undefined : 'true'}
  style:width={width + 'px'} style:height={width + 'px'}>{@html markup}</span>

<style>
  .stray-art { display: inline-grid; flex: none; place-items: center; }
  .stray-art :global(svg) { display: block; width: 100%; height: 100%; overflow: visible; }
  .stray-art :global(.float) { animation: float 3.4s ease-in-out infinite; }
  .stray-art :global(.leak) { animation: leak 2.2s ease-in-out infinite; }
  .stray-art :global(.glitch) { opacity: 0; animation: glitch 3.1s steps(1) infinite; }
  .stray-art :global(.bit) { transform-box: fill-box; transform-origin: center; animation: bit 3.8s ease-in-out infinite; }
  .stray-art :global(.eye) { transform-box: fill-box; transform-origin: center; animation: blink 5.2s ease-in-out infinite; }
  .stray-art :global(.hands) { transform-origin: 60px 82px; animation: back 6s linear infinite; }
  .stray-art :global(.ring) { transform-origin: 60px 62px; animation: back 40s linear infinite; }
  .stray-art :global(.crown) { animation: float 2.6s ease-in-out infinite; }
  .stray-art :global(.halo) { transform-box: fill-box; transform-origin: center; animation: halo 3.4s ease-in-out infinite; }
  .stray-art :global(.zz) { opacity: 0; animation: zz 2.4s linear infinite; }
  .stray-art :global(.zz:nth-of-type(2)) { animation-delay: .8s; }
  .stray-art :global(.zz:nth-of-type(3)) { animation-delay: 1.6s; }
  .asleep :global(.float) { animation-duration: 6s; }
  @keyframes float { 50% { transform: translateY(-3px); } }
  @keyframes leak { 50% { stroke-opacity: .15; } }
  @keyframes glitch { 0%, 61%, 66%, 88%, 92%, 100% { opacity: 0; } 62%, 89% { opacity: 1; } 64% { opacity: .5; transform: translateX(-4px); } }
  @keyframes bit { 50% { transform: translateY(-4px) rotate(14deg); opacity: .5; } }
  @keyframes blink { 0%, 92%, 100% { transform: scaleY(1); } 95% { transform: scaleY(.1); } }
  @keyframes back { to { transform: rotate(-360deg); } }
  @keyframes halo { 50% { opacity: .65; transform: scale(.95); } }
  @keyframes zz { 0% { opacity: 0; transform: translate(0, 0); } 20% { opacity: 1; } 100% { opacity: 0; transform: translate(12px, -26px); } }
  @media (prefers-reduced-motion: reduce) {
    .stray-art :global(*) { animation: none !important; }
    .stray-art :global(.zz) { opacity: 1; }
    .stray-art :global(.glitch) { opacity: 0; }
  }
</style>
