<script module lang="ts">
  // A profile and its viewer can live in different Svelte roots on the phone.
  let viewers = $state(0);
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { phone } from '../../platform.ts';
  import Clip from './Clip.svelte';
  import PhoneClip from './PhoneClip.svelte';
  import { clipUrl, previewUrl, stillUrl, thumbUrl } from './collections.ts';

  let { collection, n, label, expanded = false }: {
    collection: string; n: number; label: string; expanded?: boolean;
  } = $props();
  const mobile = phone || import.meta.env.MODE === 'v1';
  let box = $state<HTMLDivElement>();
  let visible = $state(false);
  let foreground = $state(false);
  let retry = $state(0);
  let timer: ReturnType<typeof setTimeout>;

  onMount(() => {
    if (expanded) {
      viewers++;
      return () => { viewers--; };
    }
    if (!box) return;
    const sync = () => { foreground = !document.hidden; };
    sync();
    document.addEventListener('visibilitychange', sync);
    // Skip tiles swept past in a swipe. Offscreen cards retain just the still.
    let settle: ReturnType<typeof setTimeout>;
    const observer = new IntersectionObserver(entries => {
      const last = entries[entries.length - 1]!;
      clearTimeout(settle);
      if (last.isIntersecting && last.intersectionRatio > 0) {
        settle = setTimeout(() => { visible = true; }, 100);
      } else {
        visible = false;
      }
    }, { threshold: 0.001 });
    observer.observe(box);
    return () => {
      observer.disconnect();
      clearTimeout(settle);
      document.removeEventListener('visibilitychange', sync);
    };
  });

  // A transient download failure leaves the poster in place. Retry once,
  // and give the card a fresh attempt when it returns to the viewport.
  const preview = $derived(visible && foreground && !viewers ? previewUrl(collection, n) : undefined);
  $effect(() => {
    if (preview) retry = 0;
    return () => clearTimeout(timer);
  });
  function failed(event: Event) {
    (event.currentTarget as HTMLImageElement).hidden = true;
    if (!retry) timer = setTimeout(() => { retry = 1; }, 1500);
  }
</script>

{#if !expanded}
  <div class="clip" bind:this={box} role="img" aria-label={label}>
    <img src={stillUrl(collection, n)} alt="" loading="lazy" decoding="async" draggable="false"/>
    {#if preview}
      {#key preview + retry}
        <img class="loop" src={preview} alt="" decoding="async" draggable="false" onerror={failed}/>
      {/key}
    {/if}
  </div>
{:else if mobile}
  <PhoneClip {collection} {n} {label}/>
{:else}
  <Clip clip={thumbUrl(collection, n)} full={clipUrl(collection, n)} {label}/>
{/if}

<style>
  .clip { position: relative; width: 100%; aspect-ratio: 16 / 9; overflow: hidden; background: #0c0c0c; }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
</style>
