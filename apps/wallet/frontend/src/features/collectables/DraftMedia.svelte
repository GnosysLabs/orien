<script lang="ts">
  import type { Review } from './collections.ts';
  import { display } from '../../preferences.svelte.ts';
  import Play from '@lucide/svelte/icons/play';

  let { draft, n, file, expanded = false }: {
    draft: Review; n: number; file: string; expanded?: boolean;
  } = $props();
  const { t } = display();
  let url = $state<string>();
  let retry = $state(false);
  let attempt = $state(0);
  let player = $state<HTMLVideoElement>();
  const video = $derived(file.endsWith('.mp4'));

  // Blob URLs belong to one mounted tile. A new revision invalidates that
  // tile, and leaving the gallery or changing accounts releases its bytes.
  $effect(() => {
    const revision = draft.revision, id = draft.id, piece = n, name = file;
    attempt;
    let closed = false;
    let local: string | undefined;
    url = undefined;
    retry = false;
    const type = video ? 'video/mp4' : name.endsWith('.webp') ? 'image/webp' : 'image/jpeg';
    void draft.read(piece, name).then(data => {
      if (closed || id !== draft.id || revision !== draft.revision) return;
      local = URL.createObjectURL(new Blob([data instanceof ArrayBuffer ? data : new Uint8Array(data)], { type }));
      url = local;
    }).catch(() => { if (!closed) retry = true; });
    return () => {
      closed = true;
      if (local) URL.revokeObjectURL(local);
    };
  });
</script>

{#if url}
  {#if video}
    <video bind:this={player} src={url} muted autoplay loop playsinline disablepictureinpicture
      onloadeddata={e => { void e.currentTarget.play().catch(() => { retry = true; }); }}
      onplaying={() => { retry = false; }} onerror={() => { retry = true; }}></video>
  {:else}
    <img src={url} alt="" draggable="false" decoding="async"/>
  {/if}
{/if}
{#if expanded && retry}
  <button aria-label={t('Try again')} onclick={() => {
    if (player && !player.error) void player.play().catch(() => { attempt++; });
    else attempt++;
  }}><Play size={24}/></button>
{/if}

<style>
  img, video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  button { position: absolute; inset: 0; margin: auto; width: 52px; height: 52px; display: grid; place-items: center;
    border-radius: 50%; background: #0009; color: #fff; border: 1px solid #fff7; }
</style>
