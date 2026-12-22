<script lang="ts">
  // Someone's OrienTube at a glance, on their profile: their newest videos and
  // the way to the rest. Draws nothing for those without any, or where
  // OrienTube can't play yet.
  import Clapperboard from '@lucide/svelte/icons/clapperboard';
  import Play from '@lucide/svelte/icons/play';
  import { display } from '../../preferences.svelte.ts';
  import { sharing } from '../collectables/share.ts';
  import { age, duration, videosBy, views, type TubeVideo } from '../orientube/share.ts';
  import { words } from '../orientube/words.svelte.ts';

  type Video = TubeVideo & { created?: number; views?: number };
  let { name }: { name: string } = $props();
  const say = display();
  const { t, format, settings } = say;
  const scope = sharing();
  let found = $state.raw<{ videos: Video[]; total: number }>();
  $effect(() => {
    const viewer = scope?.viewer, who = name;
    found = undefined;
    if (!viewer || !scope?.watch) return;
    let live = true;
    // Unreadable: the profile does without it.
    videosBy<Video>(viewer, who).then(read => { if (live) found = read; }, () => {});
    return () => { live = false; };
  });
  const shown = $derived(found?.videos.slice(0, 3) ?? []);
  $effect(() => { if (words.on && scope?.viewer && shown.length) words.want(scope.viewer, settings.language, shown); });
  const facts = (video: Video) => [views(video.views, say), video.created ? age(video.created, say) : ''].filter(Boolean).join(' · ');
</script>

{#if found && shown.length}
  <section class="group tube">
    <h3><Clapperboard size={15}/>{t('OrienTube')}<small>{found.total === 1 ? t('1 video') : format('{0} videos', found.total)}</small></h3>
    {#each shown as video, i (video.id)}
      <button class="clip-row" class:first={i === 0} onclick={() => scope?.watch?.(video.id)}>
        <span class="shot">
          <Play size={i ? 15 : 22}/>
          {#if video.poster}<img src={video.poster} alt="" loading="lazy" draggable="false" onerror={e => (e.currentTarget as HTMLImageElement).hidden = true}/>{/if}
          {#if video.seconds}<i>{duration(video.seconds)}</i>{/if}
        </span>
        <span class="about"><strong dir="auto">{words.title(settings.language, video)}</strong><small>{facts(video)}</small></span>
      </button>
    {/each}
    {#if scope?.creator}<button class="action all" onclick={() => scope.creator?.(name)}>{t('View all')}</button>{/if}
  </section>
{/if}

<style>
  h3 { display: flex; align-items: center; gap: 7px; }
  h3 small { margin-left: auto; font-weight: 400; }
  small { color: var(--dim); font-size: 12px; }
  .clip-row { display: grid; grid-template-columns: 104px minmax(0, 1fr); align-items: center; gap: 11px; width: 100%; padding: 6px 0; text-align: left; }
  .clip-row.first { grid-template-columns: minmax(0, 1fr); gap: 8px; padding: 2px 0 8px; }
  .shot { position: relative; display: grid; place-items: center; aspect-ratio: 16 / 9; overflow: hidden; border-radius: 8px; background: var(--screen-art); color: var(--ink); }
  .first .shot { border-radius: 12px; }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  i { position: absolute; right: 5px; bottom: 5px; padding: 1px 5px; border-radius: 4px; background: rgba(9, 8, 16, .78); color: white; font-size: 11px; font-style: normal; font-variant-numeric: tabular-nums; }
  .about { display: grid; gap: 2px; min-width: 0; }
  strong { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; font-size: 13px; font-weight: 570; line-height: 1.35; overflow-wrap: anywhere; }
  .first strong { font-size: 14px; }
  .clip-row:focus-visible { outline: 2px solid var(--ink); outline-offset: 2px; border-radius: 8px; }
  .all { width: 100%; margin-top: 8px; }
</style>
