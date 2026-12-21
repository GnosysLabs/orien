<script lang="ts">
  import { phone } from '../../platform.ts';
  import { clipUrl, numbered, posterUrl, previewUrl, stillUrl } from './collections.ts';
  import PreviewLoop from './PreviewLoop.svelte';
  import ShareDialog from './ShareDialog.svelte';

  let { viewer, collection, n, name, title, close }: {
    viewer: number; collection: string; n: number; name: string; title: string; close: () => void;
  } = $props();
  const mobile = phone || import.meta.env.MODE === 'v1';
</script>

<ShareDialog {viewer} url={clipUrl(collection, n)} name={name + ' · #' + numbered(n)} {title} {close}>
  {#snippet preview()}
    <img src={posterUrl(collection, n, false)} alt={title} draggable="false" onerror={e => {
      const fallback = stillUrl(collection, n);
      if (e.currentTarget.getAttribute('src') !== fallback) e.currentTarget.setAttribute('src', fallback);
    }}/>
    <!-- The open viewer pauses gallery tiles. Play this preview independently,
         reusing its cached desktop clip or the phone's wide animation. -->
    <PreviewLoop full={previewUrl(collection, n, false)} video={mobile ? undefined : clipUrl(collection, n)}/>
  {/snippet}
</ShareDialog>
