<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import type { Messenger } from '../../services/messages.ts';

  let { file, load, label = '', fallback, dimensions }: {
    file: string; load?: Messenger['picture']; label?: string; fallback?: Snippet;
    dimensions?: { width?: number; height?: number };
  } = $props();
  // Reserve a single attachment's space before its pixels arrive. Older
  // photos without dimensions can still use their intrinsic size on load.
  const ratio = $derived(dimensions?.width && dimensions.height ? dimensions.width + ' / ' + dimensions.height : '4 / 3');
  let box: HTMLSpanElement;
  let visible = $state(false);
  let src = $state('');
  let failed = $state(false);
  onMount(() => {
    // Start fetching just outside the chat viewport so a scroll doesn't
    // have to stop on an empty avatar or photo.
    const log = box.closest('[role="log"]');
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) { visible = true; observer.disconnect(); }
    }, log ? { root: log, rootMargin: '300px 0px' } : undefined);
    observer.observe(box);
    return () => observer.disconnect();
  });
  $effect(() => {
    let active = true;
    src = '';
    failed = false;
    if (visible && load) {
      load(file).then(value => { if (active) src = value; }).catch(() => { if (active) failed = true; });
    }
    return () => { active = false; };
  });
</script>

<span bind:this={box} class:natural={!!dimensions} style:aspect-ratio={dimensions && !src ? ratio : undefined}>
  {#if failed}{#if fallback}{@render fallback()}{:else}<small>{label} · unavailable</small>{/if}
  {:else if src}<img {src} width={dimensions?.width} height={dimensions?.height} alt={label} onerror={() => failed = true}/>{/if}
</span>

<style>
  span, img { display: block; width: 100%; height: 100%; }
  img { object-fit: var(--fit, cover); }
  .natural, .natural img { height: auto; max-height: var(--media-height, none); }
  small { display: grid; place-items: center; height: 100%; color: var(--dim); }
</style>
