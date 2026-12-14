<script lang="ts">
  // One shop item, shown on you: your name in the colour, your face in the
  // frame, a bubble in the skin, or the star sign.
  import Avatar from '../messages/Avatar.svelte';
  import Emblem from './Emblem.svelte';
  import { named, type Item } from './looks.ts';

  let { item, name, picture, load, size = 52, text }: {
    item: Item; name: string; picture?: string | null; load?: (file: string) => Promise<string>; size?: number; text?: string;
  } = $props();
</script>

{#if item.slot === 'name'}
  <span class="name" style:font-size="{Math.max(13, size / 3)}px" use:named={item.id}>{text ?? name}</span>
{:else if item.slot === 'frame'}
  <Avatar {name} file={picture} {load} {size} look={{ frame: item.id }}/>
{:else if item.slot === 'bubble'}
  <span class="bubble look-bubble look-{item.art}" style:--look-tone={item.tone} style:font-size="{Math.max(11, size / 4.3)}px">{text ?? 'gm ☀️'}</span>
{:else}
  <Emblem {item} size={size * 0.74}/>
{/if}

<style>
  .name { font-weight: 600; letter-spacing: -.02em; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bubble { display: inline-block; max-width: 100%; padding: .6em .9em; border-radius: 4px 14px 14px; color: var(--ink);
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
</style>
