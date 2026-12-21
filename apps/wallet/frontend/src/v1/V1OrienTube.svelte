<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { setupRobots } from '../services/robots.ts';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import OrienTube from '../features/orientube/OrienTube.svelte';
  import './phone-collectables.css';
  let { viewer, current, close }: { viewer: number; current: () => boolean; close: () => void } = $props();
  let page = $state<OrienTube>();
  export function back() { if (!page?.back()) close(); }
  onDestroy(setupRobots());
  onMount(() => {
    const timer = setInterval(() => { if (!current()) close(); }, 500);
    return () => clearInterval(timer);
  });
</script>

<div class="v1-shop phone-collectables">
  <OrienTube bind:this={page} {viewer} {current}>
    {#snippet menu()}
      <button class="icon back v1-back" aria-label="Back" onclick={back}><ChevronLeft size={20}/></button>
    {/snippet}
  </OrienTube>
</div>
