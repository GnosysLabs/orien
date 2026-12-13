<script lang="ts">
  import { onMount } from 'svelte';
  import type { Messenger } from '../../services/messages.ts';

  let { file, load, label = '' }: { file: string; load?: Messenger['picture']; label?: string } = $props();
  let box: HTMLSpanElement;
  let visible = $state(false);
  let src = $state('');
  onMount(() => {
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) { visible = true; observer.disconnect(); }
    });
    observer.observe(box);
    return () => observer.disconnect();
  });
  $effect(() => {
    let active = true;
    src = '';
    if (visible && load) {
      load(file).then(value => { if (active) src = value; }).catch(() => {});
    }
    return () => { active = false; };
  });
</script>

<span bind:this={box}>
  {#if src}<img {src} alt={label}/>{/if}
</span>

<style>
  span, img { display: block; width: 100%; height: 100%; }
  img { object-fit: cover; }
</style>
