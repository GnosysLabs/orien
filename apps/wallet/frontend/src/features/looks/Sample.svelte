<script lang="ts">
  // One shop item, shown on you: your name in the colour, font or size, your
  // face in the frame, a bubble in the skin, the emblem, or the effect.
  import Avatar from '../messages/Avatar.svelte';
  import Effect from './Effect.svelte';
  import Emblem from './Emblem.svelte';
  import Rain from './Rain.svelte';
  import { named, type Item } from './looks.ts';

  let { item, name, picture, load, size = 52, text }: {
    item: Item; name: string; picture?: string | null; load?: (file: string) => Promise<string>; size?: number; text?: string;
  } = $props();
</script>

{#if item.slot === 'name' || item.slot === 'font' || item.slot === 'size'}
  <span class="name" style:font-size="{Math.max(15, size / 2.3)}px"><span class="crop" use:named={{ [item.slot]: item.id }}>{text ?? name}</span></span>
{:else if item.slot === 'frame'}
  <Avatar {name} file={picture} {load} {size} look={{ frame: item.id }}/>
{:else if item.slot === 'bubble'}
  <span class="bubble look-bubble look-{item.art}" style:--look-tone={item.tone} style:--look-tone2={item.tone2}
    style:font-size="{Math.max(12, size / 3.7)}px">{#if item.art === 'rain'}<Rain cell={10} under/>{/if}{text ?? 'gm everyone ☀️'}</span>
{:else if item.slot === 'effect'}
  <span class="scene" style:height="{size + 8}px"><Effect {item} dense={0.6}/></span>
{:else}
  <Emblem {item} size={size * 0.74}/>
{/if}

<style>
  /* The name itself crops, not the box around it, so a glowing name's room
     (looks.css) keeps its light from being cut off at the box's edges. */
  .name { display: flex; font-weight: 600; letter-spacing: -.02em; max-width: 100%; min-width: 0; }
  .crop { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bubble { display: inline-block; max-width: 100%; padding: .6em .9em; border-radius: 4px 14px 14px; color: var(--ink);
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .scene { position: relative; display: block; width: 100%; overflow: hidden;
    background: linear-gradient(160deg, color-mix(in oklab, var(--accent) 18%, #0b1512), #050a08); }
</style>
