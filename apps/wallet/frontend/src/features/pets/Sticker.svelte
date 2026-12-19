<script lang="ts">
  import { drawSticker, MOOD_NAME, type StickerMood } from './stickers.ts';
  import type { Evo } from './orien.ts';
  import type { Outfit } from './outfits.ts';

  // One Orien sticker, `size` pixels square: in a chat, the picker and the shop.
  let { seed, mood, stage, evo, outfit, size = 132, label }: {
    seed: number; mood: StickerMood; stage?: string | null; evo?: Evo; outfit?: Outfit | null; size?: number; label?: string;
  } = $props();
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  const markup = $derived(drawSticker(seed, mood, { stage, evo, outfit, still }));
</script>

<span class="sticker" class:still role="img" aria-label={label ?? MOOD_NAME[mood]} style:width={size + 'px'} style:height={size + 'px'}>{@html markup}</span>

<style>
  .sticker { display: inline-grid; place-items: center; flex: none; }
  .sticker :global(svg) { display: block; width: 100%; height: 100%; overflow: visible; }
  /* Each mood moves the Orien its own way, easing to and fro so a loop
     never jumps back to its start. */
  .sticker :global(.bod) { transform-box: view-box; transform-origin: 100px 190px; }
  .sticker :global(.sk-happy) { animation: hop .8s ease-in-out infinite alternate; }
  .sticker :global(.sk-love) { animation: sway 1.6s ease-in-out infinite alternate; }
  .sticker :global(.sk-haha) { animation: giggle .3s ease-in-out infinite alternate; }
  .sticker :global(.sk-sad) { animation: sag 2.4s ease-in-out infinite alternate; }
  .sticker :global(.sk-angry) { animation: tremble .12s linear infinite alternate; }
  .sticker :global(.sk-wow) { animation: gasp .9s ease-in-out infinite alternate; }
  .sticker :global(.sk-sleepy) { animation: breathe 2.2s ease-in-out infinite alternate; }
  .sticker :global(.sk-cool) { animation: nod 1.4s ease-in-out infinite alternate; }
  /* Its props: sparkles twinkle, hearts beat and float, steam puffs, the
     wave waves. */
  .sticker :global(:is(.sk-tw, .sk-beat, .sk-pop, .sk-puff, .sk-fling)) { transform-box: fill-box; transform-origin: center; }
  .sticker :global(.sk-tw) { animation: twinkle 1s ease-in-out infinite alternate; }
  .sticker :global(.sk-float) { animation: float 1.3s ease-in-out infinite alternate; }
  .sticker :global(.sk-beat) { animation: beat .42s ease-in-out infinite alternate; }
  .sticker :global(.sk-pop) { animation: pop .45s ease-in-out infinite alternate; }
  .sticker :global(.sk-puff) { animation: puff .4s ease-in-out infinite alternate; }
  .sticker :global(.sk-fling) { animation: fling .3s ease-in-out infinite alternate; }
  .sticker :global(.sk-bubble) { transform-box: fill-box; transform-origin: 0 100%; animation: bubble 1.1s ease-in-out infinite alternate; }
  .sticker :global(.sk-drip) { transform-box: fill-box; transform-origin: 50% 0; animation: drip .9s ease-in-out infinite alternate; }
  .sticker :global(.sk-wave) { transform-box: view-box; animation: wave .42s ease-in-out infinite alternate; }
  /* Its level's stars and a flame on its head flicker as on the pet. Wings
     and capes hold still: flapping would reach past the sticker's edge. */
  .sticker :global(.pet .tw) { transform-box: fill-box; transform-origin: center; animation: glint 1.8s ease-in-out infinite; }
  .sticker :global(.pet .flick) { transform-box: fill-box; transform-origin: center bottom; animation: flick .5s ease-in-out infinite alternate; }
  .still :global(*) { animation: none !important; }
  @keyframes hop { from { transform: translateY(0) scaleY(.985); } to { transform: translateY(-4px) scaleY(1.015); } }
  @keyframes sway { from { transform: translateY(0) rotate(-1deg); } to { transform: translateY(-3px) rotate(1deg); } }
  @keyframes giggle { from { transform: rotate(-1deg) translateY(0); } to { transform: rotate(1deg) translateY(-3px); } }
  @keyframes sag { from { transform: scaleY(1); } to { transform: scaleY(.975); } }
  @keyframes tremble { from { transform: translateX(-.7px); } to { transform: translateX(.7px); } }
  @keyframes gasp { from { transform: scaleY(1); } to { transform: translateY(-2px) scaleY(1.02); } }
  @keyframes breathe { from { transform: scaleY(1); } to { transform: scaleY(.98); } }
  @keyframes nod { from { transform: rotate(0); } to { transform: rotate(-1.2deg); } }
  @keyframes twinkle { from { transform: scale(.55); opacity: .6; } to { transform: scale(1.1); opacity: 1; } }
  @keyframes float { from { transform: translateY(2px); } to { transform: translateY(-4px); } }
  @keyframes beat { from { transform: scale(.92); } to { transform: scale(1.1); } }
  @keyframes pop { from { transform: scale(.9) rotate(-4deg); } to { transform: scale(1.12) rotate(4deg); } }
  @keyframes puff { from { transform: scale(.85); opacity: .8; } to { transform: scale(1.1); opacity: 1; } }
  @keyframes fling { from { transform: translateY(0); } to { transform: translateY(-2px) scale(1.06); } }
  @keyframes bubble { from { transform: scale(.45); } to { transform: scale(1.1); } }
  @keyframes drip { from { transform: scaleY(.8); } to { transform: translateY(2px) scaleY(1.1); } }
  @keyframes wave { from { transform: rotate(-8deg); } to { transform: rotate(12deg); } }
  @keyframes glint { 50% { transform: scale(.3); opacity: .3; } }
  @keyframes flick { to { transform: scale(.9, 1.12) skewX(4deg); } }
</style>
