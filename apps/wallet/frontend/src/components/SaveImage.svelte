<script lang="ts">
  import { getContext } from 'svelte';
  import Download from '@lucide/svelte/icons/download';
  import { display } from '../preferences.svelte.ts';

  let { src }: { src: string } = $props();
  const save = getContext<((src: string) => void) | undefined>('save-image');
  const { t } = display();
</script>

{#if save && /^data:image\/(jpeg|png|webp|gif);base64,/.test(src)}
  <button type="button" title={t('Download image')} aria-label={t('Download image')} onclick={() => save(src)}>
    <Download size={20}/>
  </button>
{/if}

<style>
  button { position: absolute; z-index: 1; top: calc(12px + env(safe-area-inset-top)); right: 12px; display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: #000a; color: white; }
  button:hover { background: #333; }
</style>
