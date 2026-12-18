<script lang="ts">
  // One shop item, shown on you: your name in the colour, font or size, your
  // face in the frame, a bubble in the skin, the emblem, or the effect. An
  // outfit is shown on your Orien (`orien`), or on a sample one, and so are
  // a sticker pack's stickers, a few fanned out, in what your Orien wears.
  // With a slot and no item, the plain look of that slot: nothing worn there.
  import Avatar from '../messages/Avatar.svelte';
  import Orien from '../pets/Orien.svelte';
  import { isOutfitSlot, SAMPLE_ORIEN, type Outfit } from '../pets/outfits.ts';
  import type { Stage } from '../pets/orien.ts';
  import Sticker from '../pets/Sticker.svelte';
  import { MOODS, type StickerMood } from '../pets/stickers.ts';
  import Effect from './Effect.svelte';
  import Emblem from './Emblem.svelte';
  import Rain from './Rain.svelte';
  import type { Slot } from '../../services/community.ts';
  import { display } from '../../preferences.svelte.ts';
  import { named, type Item } from './looks.ts';

  let { item, slot, name, picture, load, size = 52, text, orien, all = false }: {
    item?: Item; slot?: Slot; name: string; picture?: string | null; load?: (file: string) => Promise<string>; size?: number; text?: string;
    orien?: { seed: number; stage: Stage; outfit?: Outfit | null } | null;
    /** A sticker pack shown whole: every sticker in a row, where there's the room. */
    all?: boolean;
  } = $props();
  const kind = $derived(item?.slot ?? slot);
  const { t } = display();
  const greeting = $derived(text ?? t('gm everyone ☀️'));
  const fanned: StickerMood[] = ['love', 'happy', 'cool'];
</script>

{#if kind && isOutfitSlot(kind)}
  <!-- Head, face and neck read best close up; wings and auras need the whole Orien. -->
  {@const near = kind === 'hat' || kind === 'face' || kind === 'neck'}
  <Orien seed={orien?.seed ?? SAMPLE_ORIEN} stage={orien?.stage ?? 'Regular'} outfit={item ? { [kind]: item.id } : null} close={near}
    size={near ? size * 1.15 : size * 1.4}/>
{:else if kind === 'stickers' && all}
  <span class="row">
    {#each MOODS as mood (mood)}
      <Sticker seed={orien?.seed ?? SAMPLE_ORIEN} {mood} stage={orien?.stage ?? 'Regular'} outfit={orien?.outfit} size={size * 1.25}/>
    {/each}
  </span>
{:else if kind === 'stickers'}
  <span class="fan" style:--overlap="{-size * .4}px">
    {#each fanned as mood (mood)}
      <Sticker seed={orien?.seed ?? SAMPLE_ORIEN} {mood} stage={orien?.stage ?? 'Regular'} outfit={orien?.outfit} size={size * 1.12}/>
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
{:else if kind === 'effect'}
  {#if item}<span class="scene" style:height="{size + 8}px"><Effect {item} dense={0.6}/></span>
  {:else}<span class="scene bare" style:height="{size + 8}px"></span>{/if}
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
  /* A sticker pack: three of its stickers overlapping, the middle one in front. */
  .fan { display: flex; align-items: center; }
  .row { display: flex; align-items: center; gap: 6px; min-width: 0; overflow: hidden; }
  .fan :global(.sticker + .sticker) { margin-left: var(--overlap); }
  .fan :global(.sticker:first-child) { transform: rotate(-8deg) scale(.86); }
  .fan :global(.sticker:nth-child(2)) { position: relative; z-index: 1; }
  .fan :global(.sticker:last-child) { transform: rotate(8deg) scale(.86); }
</style>
