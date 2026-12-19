<script lang="ts">
  // One shop item, shown on you: your name in the colour, font or size, your
  // face in the frame, a bubble in the skin, the emblem, or the effect. An
  // outfit is shown on your Orien (`orien`), or on a sample one. A skin is
  // shown as a small lucky wheel or red envelope painted in it (skins.ts). A
  // send effect is drawn still; picking it in the shop plays the real thing.
  // With a slot and no item, the plain look of that slot: nothing worn there
  // (for a skin, the classic wheel or the plain red envelope).
  // `turning`: the wheel's disc rocks under its pointer (the shop's preview).
  // A sticker pack's stickers are shown on your Orien too, a few fanned out,
  // in what it wears.
  import Mark from '../../components/Mark.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import Orien from '../pets/Orien.svelte';
  import { isOutfitSlot, SAMPLE_ORIEN, type Outfit } from '../pets/outfits.ts';
  import type { Stage } from '../pets/orien.ts';
  import Sticker from '../pets/Sticker.svelte';
  import { MOODS, type StickerMood } from '../pets/stickers.ts';
  import Effect from './Effect.svelte';
  import Emblem from './Emblem.svelte';
  import Rain from './Rain.svelte';
  import SendMotif from './SendMotif.svelte';
  import type { Slot } from '../../services/community.ts';
  import { display } from '../../preferences.svelte.ts';
  import { named, type Item } from './looks.ts';
  import { envelopeLook, envelopeSkin, miniWheel, wheelSkin } from './skins.ts';

  let { item, slot, name, picture, load, size = 52, text, orien, turning = false, all = false }: {
    item?: Item; slot?: Slot; name: string; picture?: string | null; load?: (file: string) => Promise<string>; size?: number; text?: string;
    orien?: { seed: number; stage: Stage; evo?: import('../pets/orien.ts').Evo; outfit?: Outfit | null } | null; turning?: boolean;
    /** A sticker pack shown whole: every sticker in a row, where there's the room. */
    all?: boolean;
  } = $props();
  // The envelope's flap gradient needs an id of its own on a page of many.
  const uid = $props.id();
  const kind = $derived(item?.slot ?? slot);
  const { t } = display();
  const greeting = $derived(text ?? t('gm everyone ☀️'));
  const fanned: StickerMood[] = ['love', 'happy', 'cool'];
</script>

{#if kind && isOutfitSlot(kind)}
  <!-- Head, face and neck read best close up; wings and auras need the whole Orien. -->
  {@const near = kind === 'hat' || kind === 'face' || kind === 'neck'}
  <Orien seed={orien?.seed ?? SAMPLE_ORIEN} stage={orien?.stage ?? 'Regular'} evo={orien?.evo} outfit={item ? { [kind]: item.id } : null} close={near}
    size={near ? size * 1.15 : size * 1.4}/>
{:else if kind === 'stickers' && all}
  <span class="row">
    {#each MOODS as mood (mood)}
      <Sticker seed={orien?.seed ?? SAMPLE_ORIEN} {mood} stage={orien?.stage ?? 'Regular'} evo={orien?.evo} outfit={orien?.outfit} size={size * 1.25}/>
    {/each}
  </span>
{:else if kind === 'stickers'}
  <span class="fan" style:--overlap="{-size * .4}px">
    {#each fanned as mood (mood)}
      <Sticker seed={orien?.seed ?? SAMPLE_ORIEN} {mood} stage={orien?.stage ?? 'Regular'} evo={orien?.evo} outfit={orien?.outfit} size={size * 1.12}/>
    {/each}
  </span>
{:else if kind === 'name' || kind === 'font' || kind === 'size'}
  <span class="name" style:font-size="{Math.max(15, size / 2.3)}px"><span class="crop" use:named={item ? { [item.slot]: item.id } : null}>{text ?? name}</span></span>
{:else if kind === 'frame'}
  <Avatar {name} file={picture} {load} {size} look={item ? { frame: item.id } : null}/>
{:else if kind === 'bubble'}
  {#if item}
    <span class="bubble look-bubble look-{item.art}" style:--look-tone={item.tone} style:--look-tone2={item.tone2}
      style:font-size="{Math.max(12, size / 3.7)}px">{#if item.art === 'rain'}<Rain cell={10} under/>{/if}{greeting}</span>
  {:else}
    <span class="bubble plain" style:font-size="{Math.max(12, size / 3.7)}px">{greeting}</span>
  {/if}
{:else if kind === 'wheel'}
  {@const skin = wheelSkin(item?.id)}
  {@const side = Math.round(size * 1.12)}
  <span class="wheel fx-{skin.fx ?? 'flat'}" class:turning style:width="{side}px" style:height="{side}px" style:--glow={skin.glow}>
    {#if turning}
      <!-- The disc rocks; the pointer and the hub's core stay still over it. -->
      <span class="disc">{@html miniWheel(skin, { lights: true })}</span>
      <svg class="tip" viewBox="-52 -52 104 104" aria-hidden="true"><circle r="4" fill={skin.hubCore}/>
        <path d="M-7 -53h14l-7 14z" fill={skin.pointer} stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg>
    {:else}
      {@html miniWheel(skin, { lights: true, pointer: true })}
    {/if}
  </span>
{:else if kind === 'envelope'}
  <!-- The red envelope, small: the 2.0 dialog's angular flap, its seal and floor, in the skin's paint. -->
  {@const paint = envelopeLook(item?.id)}
  {@const fx = envelopeSkin(item?.id).fx ?? 'flat'}
  {@const high = Math.round(size * 1.04)}
  {@const seal = Math.max(12, Math.round(size * .36))}
  <span class="envelope fx-{fx}" style={paint.style} style:width="{Math.round(size * 1.56)}px" style:height="{high}px"
    style:--seal="{seal}px" style:--seal-top="{Math.round(high * .44 - seal / 2)}px">
    {#if fx === 'aurora'}<span class="veil" aria-hidden="true"></span>{/if}
    <svg class="floor" viewBox="0 0 200 100" preserveAspectRatio="none" fill="none" aria-hidden="true">
      {#each Array(9) as _, i}<path d="M100 0L{-100 + i * 50} 100" vector-effect="non-scaling-stroke"/>{/each}
      {#each [0, 16, 38, 66] as y}<path d="M0 {y}H200" vector-effect="non-scaling-stroke"/>{/each}
    </svg>
    {#if fx === 'stars'}
      {#each [[14, 58, 0], [30, 80, -1.1], [52, 66, -.4], [71, 84, -1.7], [86, 60, -.8], [8, 30, -1.4], [92, 26, -.2]] as [x, y, delay]}
        <i class="speck" style:left="{x}%" style:top="{y}%" style:animation-delay="{delay}s"></i>
      {/each}
    {/if}
    <svg class="flap" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
      <defs>
        <linearGradient id="{uid}-flap" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" style:stop-color="var(--env-flap-1, #e2402f)"/><stop offset="1" style:stop-color="var(--env-flap-2, #c81d26)"/>
        </linearGradient>
      </defs>
      <path class="shade" d="M0 0H100V12L50 100L0 12Z"/>
      <path fill="url(#{uid}-flap)" d="M0 0H100V9L50 95L0 9Z"/>
      <path class="edge" d="M0 9L50 95L100 9" fill="none" vector-effect="non-scaling-stroke"/>
    </svg>
    <span class="seal" aria-hidden="true"><Mark size={Math.round(seal * .56)}/></span>
  </span>
{:else if kind === 'effect'}
  {#if item}<span class="scene" style:height="{size + 8}px"><Effect {item} dense={0.6}/></span>
  {:else}<span class="scene bare" style:height="{size + 8}px"></span>{/if}
{:else if kind === 'send'}
  <span class="scene" style:height="{size + 8}px">{#if item?.send}<SendMotif kind={item.send}/>{/if}</span>
{:else if item}
  <Emblem {item} size={size * 0.74}/>
{:else}
  <span class="bare" style:width="{size * 0.74}px" style:height="{size * 0.74}px" style:border-radius="50%"></span>
{/if}

<style>
  /* The name itself crops, not the box around it, so a glowing name's room
     (looks.css) keeps its light from being cut off at the box's edges. */
  .name { display: flex; font-weight: 600; letter-spacing: -.02em; max-width: 100%; min-width: 0; }
  .crop { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bubble { display: inline-block; max-width: 100%; padding: .6em .9em; border-radius: 4px 14px 14px; color: var(--ink);
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  /* Its own layer, so the effect inside never paints over sticky tabs or headers. */
  .scene { position: relative; isolation: isolate; display: block; width: 100%; overflow: hidden;
    background: linear-gradient(160deg, color-mix(in oklab, var(--accent) 18%, #0b1512), #050a08); }
  /* Nothing worn: a plain bubble, and an empty outline where an emblem or effect would be. */
  .plain { background: var(--surface); }
  .bare { display: block; flex: none; background: none; border: 1px dashed var(--stroke); }

  /* A lucky wheel skin: the shared small wheel, with its skin's light. */
  .wheel { position: relative; display: block; flex: none; line-height: 0; }
  .wheel :global(svg) { display: block; width: 100%; height: 100%; overflow: visible; }
  .disc, .tip { position: absolute; inset: 0; }
  .fx-neon :global(svg.wh-mini) { filter: drop-shadow(0 0 2px var(--glow)); }
  /* Chrome: a sheen glides over the disc and back. */
  .wheel.fx-glint::after { content: ''; position: absolute; inset: 6%; border-radius: 50%; pointer-events: none;
    background: linear-gradient(115deg, transparent 40%, #ffffffa0 50%, transparent 60%) 0 0 / 300% 100% no-repeat; mix-blend-mode: soft-light; }

  /* A red envelope skin. Without one the variables are unset and the classic red shows. */
  .envelope { position: relative; isolation: isolate; overflow: hidden; display: block; flex: none; border-radius: 4px;
    background: radial-gradient(90% 55% at 50% 50%, var(--env-glow, #e3362e) 0%, transparent 72%),
      linear-gradient(168deg, var(--env-paper-1, #ca191e) 0%, var(--env-paper-2, #b71024) 52%, var(--env-paper-3, #990d1a) 100%);
    box-shadow: 0 2px 6px #0000002e, inset 0 0 0 1px color-mix(in srgb, var(--env-edge, #ffd894) 26%, transparent); }
  .envelope svg { position: absolute; left: 0; width: 100%; }
  .flap { top: 0; height: 46%; z-index: 1; }
  .flap .shade { fill: var(--env-shade, #580614); opacity: .45; }
  .flap .edge { stroke: var(--env-edge, #ffd894); stroke-opacity: .75; stroke-width: 1; }
  .floor { bottom: 0; height: 44%; stroke: var(--env-line, #ffd891); stroke-opacity: .26; stroke-width: 1;
    -webkit-mask: linear-gradient(transparent, #000 70%); mask: linear-gradient(transparent, #000 70%); }
  .seal { position: absolute; z-index: 2; top: var(--seal-top); left: 50%; width: var(--seal); height: var(--seal); margin-left: calc(var(--seal) / -2);
    display: grid; place-items: center; border-radius: 50%; color: var(--env-seal-ink, #8a3414);
    background: linear-gradient(135deg, var(--env-seal-1, #fff1bc), var(--env-seal-2, #e1a13b) 42%, var(--env-seal-3, #fff1ad) 74%, var(--env-seal-4, #cc761e));
    box-shadow: inset 0 1px 1px #ffffffa0, 0 1px 0 color-mix(in srgb, var(--env-seal-4, #cc761e) 80%, #000), 0 2px 5px #00000059; }
  /* Gold foil: a sheen glides over the paper and back. */
  .envelope.fx-foil::after { content: ''; position: absolute; inset: 0; z-index: 3; pointer-events: none;
    background: linear-gradient(110deg, transparent 38%, #fffbe0b0 50%, transparent 62%) 0 0 / 300% 100% no-repeat; mix-blend-mode: overlay; }
  /* Aurora: soft light drifting low across the paper. */
  .veil { position: absolute; inset: 30% -30% -10%; z-index: 0; pointer-events: none; opacity: .75;
    background: radial-gradient(40% 55% at 30% 60%, color-mix(in srgb, var(--env-glow, #53eca6) 70%, transparent), transparent 70%),
      radial-gradient(34% 50% at 72% 50%, color-mix(in srgb, var(--env-line, #7ff0e6) 55%, transparent), transparent 70%); }
  /* Galaxy: specks that slowly brighten and fade. */
  .speck { position: absolute; z-index: 0; width: 2px; height: 2px; border-radius: 50%; background: #fff; opacity: .7; }

  @media (prefers-reduced-motion: no-preference) {
    .turning .disc { animation: rock 6s ease-in-out infinite alternate; }
    .fx-neon :global(svg.wh-mini) { animation: neon 2.6s ease-in-out infinite alternate; }
    .wheel.fx-glint::after, .envelope.fx-foil::after { animation: sheen 3.4s ease-in-out infinite alternate; }
    .fx-twinkle :global(circle[opacity]) { animation: twinkle 2.2s ease-in-out infinite alternate; }
    .fx-twinkle :global(circle[opacity]:nth-of-type(2n)) { animation-delay: -.9s; }
    .fx-twinkle :global(circle[opacity]:nth-of-type(3n)) { animation-delay: -1.6s; }
    .veil { animation: drift 7s ease-in-out infinite alternate; }
    .speck { animation: twinkle 2.4s ease-in-out infinite alternate; }
  }
  @keyframes rock { from { transform: rotate(-18deg); } to { transform: rotate(18deg); } }
  @keyframes neon { to { filter: drop-shadow(0 0 5px var(--glow)); } }
  @keyframes sheen { from { background-position: 100% 0; } to { background-position: 0 0; } }
  @keyframes twinkle { from { opacity: .9; } to { opacity: .15; } }
  @keyframes drift { from { transform: translateX(-14%); } to { transform: translateX(14%); } }
  /* A sticker pack: three of its stickers overlapping, the middle one in front. */
  .fan { display: flex; align-items: center; }
  .row { display: flex; align-items: center; gap: 6px; min-width: 0; overflow: hidden; }
  .fan :global(.sticker + .sticker) { margin-left: var(--overlap); }
  .fan :global(.sticker:first-child) { transform: rotate(-8deg) scale(.86); }
  .fan :global(.sticker:nth-child(2)) { position: relative; z-index: 1; }
  .fan :global(.sticker:last-child) { transform: rotate(8deg) scale(.86); }
</style>
