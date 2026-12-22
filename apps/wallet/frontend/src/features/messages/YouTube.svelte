<script lang="ts">
  import type { Messenger } from '../../services/messages.ts';

  let { id, youtube }: { id: string; youtube: Messenger['youtube'] } = $props();
</script>

<div class="video">
  <iframe title="YouTube video" loading="lazy"
    src={youtube === 'direct' ? 'https://www.youtube-nocookie.com/embed/' + id + '?rel=0' : 'https://orien.network/embed/youtube/?v=' + id}
    sandbox="allow-scripts allow-same-origin" allow="encrypted-media; picture-in-picture; fullscreen"
    allowfullscreen referrerpolicy="strict-origin-when-cross-origin"></iframe>
</div>

<style>
  .video { position: relative; width: 460px; max-width: 100%; aspect-ratio: 16 / 9; margin-top: 8px;
    overflow: hidden; border-radius: 12px; background: #000; }
  .video iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; }
</style>
