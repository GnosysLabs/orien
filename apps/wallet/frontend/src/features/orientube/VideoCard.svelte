<script lang="ts">
  import Play from '@lucide/svelte/icons/play';
  import { display } from '../../preferences.svelte.ts';
  import type { MessageTarget } from '../messages/mailbox.svelte.ts';
  import { sharing } from '../collectables/share.ts';
  import { duration, findVideo, type TubeVideo } from './share.ts';
  import { words } from './words.svelte.ts';

  // An OrienTube video shared in a post or a chat, which Back returns to.
  let { id, chat }: { id: string; chat?: MessageTarget } = $props();
  const { t, settings } = display();
  const scope = sharing();
  let found = $state.raw<TubeVideo>();
  let gone = $state(false);
  let near = $state(false);
  function observe(node: HTMLElement) {
    const observer = new IntersectionObserver(entries => {
      if (entries.some(e => e.isIntersecting)) { near = true; observer.disconnect(); }
    }, { rootMargin: '300px' });
    observer.observe(node);
    return () => observer.disconnect();
  }
  $effect(() => {
    const viewer = scope?.viewer, wanted = id;
    found = undefined;
    gone = false;
    if (!near || !viewer) return;
    let live = true;
    // Unreadable (offline, no verified wallet): the card stays, and OrienTube says why when it's opened.
    findVideo(viewer, wanted).then(video => { if (live) { found = video; gone = !video; } }, () => {});
    return () => { live = false; };
  });
  const title = $derived(gone ? t('Not available') : found ? words.title(settings.language, found) : t('OrienTube video'));
  $effect(() => { if (words.on && found && scope?.viewer) words.want(scope.viewer, settings.language, [found]); });
  const watch = $derived(gone ? undefined : scope?.watch);
</script>

<svelte:element this={watch ? 'button' : 'div'} type={watch ? 'button' : undefined} role={watch ? 'button' : undefined}
  class="video-card" class:tube-gone={gone} {@attach observe} onclick={watch ? () => watch(id, chat) : undefined}>
  <span class="tube-screen">
    {#if found?.poster}<img src={found.poster} alt="" draggable="false" onerror={e => (e.currentTarget as HTMLImageElement).hidden = true}/>{/if}
    {#if watch}<span class="tube-play"><Play size={22} fill="currentColor"/></span>{/if}
    {#if found?.seconds}<small>{duration(found.seconds)}</small>{/if}
  </span>
  <span class="tube-info">
    <small>{t('OrienTube')}{found ? ' · ' + found.creator : ''}</small>
    <strong dir="auto">{title}</strong>
    {#if !gone && !watch}<small>{t('Can’t play in this app yet')}</small>{/if}
  </span>
</svelte:element>

<style>
  /* The same card as a shared collectable (collectables/SharedCard.svelte). */
  .video-card { box-sizing: border-box; display: block; width: 100%; max-width: 420px; margin-top: 7px; padding: 0; border: 1px solid var(--stroke); border-radius: 15px; overflow: hidden; color: var(--ink); background: var(--surface); font: inherit; text-align: left; overflow-wrap: anywhere; }
  button.video-card { cursor: pointer; }
  button.video-card:focus-visible { outline: 2px solid var(--ink); outline-offset: 2px; }
  .tube-screen { position: relative; display: grid; place-items: center; aspect-ratio: 16 / 9; overflow: hidden; background: var(--screen-art); }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .tube-play { position: relative; display: grid; place-items: center; width: 54px; height: 54px; padding-left: 3px; border-radius: 50%; background: rgba(9, 8, 16, .72); color: white; transition: transform .15s; }
  button.video-card:hover .tube-play { transform: scale(1.08); }
  .tube-screen small { position: absolute; right: 9px; bottom: 9px; padding: 3px 6px; border-radius: 5px; background: rgba(9, 8, 16, .78); color: white; font-size: calc(12px * var(--chat-text, 1)); font-variant-numeric: tabular-nums; }
  .tube-info { display: grid; gap: 4px; padding: 13px 15px 15px; }
  .tube-info small { color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); line-height: 1.4; }
  strong { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; font-size: calc(17px * var(--chat-text, 1)); font-weight: 600; line-height: 1.35; }
  .tube-gone .tube-screen { opacity: .5; }
  .tube-gone strong { color: var(--dim); }
  @media (prefers-reduced-motion: reduce) { .tube-play { transition: none; } }
</style>
