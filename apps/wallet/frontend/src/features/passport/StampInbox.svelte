<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import Stamp from '@lucide/svelte/icons/stamp';
  import { stampActivity } from './context.ts';

  const { t, format } = display();
  let { viewer, open }: { viewer: number; open(): void } = $props();
  const activity = stampActivity();
  const count = $derived(activity?.viewer === viewer ? activity.requests : 0);
</script>

{#if count}
  <button class="icon" title={t('Stamp requests')} aria-label={count === 1 ? t('1 pending stamp request') : format('{0} pending stamp requests', count)} onclick={open}>
    <Stamp size={16}/><span>{count}</span>
  </button>
{/if}

<style>
  button { position:relative; }
  span { position:absolute; right:-5px; top:-4px; background:#f2d59c; color:#182e36; padding:1px 4px; border-radius:9px; font:600 10px/14px system-ui; }
</style>
