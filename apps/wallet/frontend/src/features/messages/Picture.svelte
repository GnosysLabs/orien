<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import type { Messenger } from '../../services/messages.ts';

  let { file, load, label = '', fallback }: { file: string; load?: Messenger['picture']; label?: string; fallback?: Snippet } = $props();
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

<span bind:this={box}>
  {#if failed}{#if fallback}{@render fallback()}{:else}<small>{label} · unavailable</small>{/if}
  {:else if src}<img {src} alt={label} onerror={() => failed = true}/>{/if}
</span>

<style>
  span, img { display: block; width: 100%; height: 100%; }
  img { object-fit: var(--fit, cover); }
  small { display: grid; place-items: center; height: 100%; color: var(--dim); }
</style>
