<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import type { Photo } from '../../services/community.ts';
  import type { Gif, Messenger } from '../../services/messages.ts';
  import type { Panel } from './model.ts';
  import Picture from './Picture.svelte';

  let { pictures, gif, picture, open }: {
    pictures?: (Photo | string)[]; gif?: Gif | null; picture: Messenger['picture']; open: (panel: Panel) => void;
  } = $props();
  const { t } = display();
  const photos = $derived<Photo[]>((pictures ?? []).slice(0, 4).map(item => typeof item === 'string' ? { name: item } : item));
  // A lone photo or GIF narrows to its own shape, so a tall one is never cropped.
  const one = $derived(photos.length === 1 ? photos[0] : photos.length ? undefined : gif ?? undefined);
  const ratio = $derived(one?.width && one.height ? one.width / one.height : undefined);
</script>

{#if photos.length}
  <div class="media" class:multiple={photos.length > 1} class:split={photos.length > 2} class:three={photos.length === 3} class:fitted={!!ratio} style:--ratio={ratio}>
    {#each photos as photo, index}
      <button aria-label={t('Photos') + ' ' + (index + 1)}
        onclick={() => open({ kind: 'photo', files: photos.map(p => p.name), index })}>
        <Picture file={photo.name} load={picture} label={t('Photos')} dimensions={photos.length === 1 ? photo : undefined}/>
      </button>
    {/each}
  </div>
{:else if gif}
  <div class="media" class:fitted={!!ratio} style:--ratio={ratio}>
    <Picture file={gif.url} load={picture} label="GIF" dimensions={gif}/>
    <span class="tag" aria-hidden="true">GIF</span>
  </div>
{/if}

<style>
  .media { position: relative; width: 100%; overflow: hidden; border-radius: 14px; background: var(--surface);
    --media-height: 520px; -webkit-mask-box-image: url('../../assets/chat-mask.svg') 40 fill / 30px stretch; }
  .fitted { width: min(100%, calc(var(--media-height) * var(--ratio))); }
  .multiple { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 3px; aspect-ratio: 16 / 9; }
  .split { grid-template-rows: repeat(2, minmax(0, 1fr)); }
  .three > :first-child { grid-row: span 2; }
  .media button { display: block; width: 100%; min-width: 0; min-height: 0; overflow: hidden; cursor: zoom-in; }
  .media button:focus-visible { outline: 2px solid var(--accent); outline-offset: -3px; }
  .tag { position: absolute; left: 10px; bottom: 10px; padding: 2px 6px; border-radius: 6px;
    background: #0009; color: white; font-size: calc(11px * var(--chat-text, 1)); font-weight: 700; letter-spacing: .04em; }
</style>
