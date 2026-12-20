<script lang="ts">
  import { phone } from '../../platform.ts';
  import Clip from './Clip.svelte';
  import PhoneClip from './PhoneClip.svelte';
  import { clipUrl, stillUrl, thumbUrl } from './collections.ts';

  let { collection, n, label, expanded = false, hold = false }: {
    collection: string; n: number; label: string; expanded?: boolean; hold?: boolean;
  } = $props();

  // The shipping iOS and Android add-ons use the v1 build, even with a mouse attached.
  const mobile = phone || import.meta.env.MODE === 'v1';
</script>

{#if !mobile}
  <Clip clip={thumbUrl(collection, n)} {label} {hold} always={expanded} full={expanded ? clipUrl(collection, n) : undefined}/>
{:else if expanded}
  <PhoneClip {collection} {n} {label}/>
{:else}
  <!-- A grid card never constructs a decoder, a clip cache entry or a scroll observer. -->
  <img class="clip" src={stillUrl(collection, n)} alt="" loading="lazy" decoding="async" draggable="false"/>
{/if}

<style>
  .clip { display: block; width: 100%; height: auto; aspect-ratio: 16 / 9; object-fit: cover; background: #0c0c0c; }
</style>
