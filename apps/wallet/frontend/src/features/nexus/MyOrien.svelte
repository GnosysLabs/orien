<script lang="ts">
  import { readWorld } from '../orienverse/world.ts';
  import { ground, scene, type Selection } from '../orienverse/scene.ts';
  import type { Messenger } from '../../services/messages.ts';
  import type { Destination } from '../home/panels.ts';
  import { live, visible } from './live.svelte.ts';
  import type { NexusSession } from './session.svelte.ts';
  let {
    session,
    read,
    full,
    open,
  }: { session: NexusSession; read: Messenger['world']; full: boolean; open: (d: Destination) => void } =
    $props();
  let canvas = $state<HTMLCanvasElement>();
  let onScreen = $state(false);
  let selected = $state.raw<Selection | null>(null);
  const world = live(
    () => session,
    () => undefined,
    60000,
    async () => {
      if (!read || !session.viewer) throw Error('Sign in');
      const data = readWorld(await read(session.viewer));
      return { data, received: performance.now() };
    }
  );
  const data = $derived(world.data?.data);
  const mine = $derived(data?.residents.find((r) => r.plot === data?.mine));
  $effect(() => {
    if (!canvas || !onScreen || !data || !world.data || !mine) return;
    const place = canvas, village = data, plot = mine.plot, { received } = world.data;
    let current: ReturnType<typeof scene> | undefined;
    let gone = false;
    void ground(village, true, () => !gone, true).then((made) => {
      if (!made || gone) return;
      current = scene(place, village, made, (s) => (selected = s), undefined, true);
      current.sync(village.time + performance.now() - received, village.timeline);
      current.select({ plot, home: false });
      if (matchMedia('(prefers-reduced-motion: reduce)').matches) current.pause(true);
    });
    return () => { gone = true; current?.destroy(); };
  });
</script>

{#if !session.viewer}
  <p>Sign in to see your Orien.</p>
{:else if data && mine}
  <canvas bind:this={canvas} use:visible={v=>onScreen=v} class:full aria-label="Your Orien"></canvas>
  <div class="line"><b>{mine.name||'My Orien'}</b><small>{selected?.activity.replace('{0}',selected.friend||'another Orien')??'Orienverse'}</small></div>
  {#if world.failed}<small>Village updates unavailable</small>{/if}
{:else if world.failed}
  <p>Village unavailable</p>
  {#if full}<button class="action" onclick={world.retry}>Retry</button>{/if}
{:else}<p>{data?'Visit Orienverse to adopt an Orien.':'Loading village…'}</p>{/if}
{#if full}<button class="action" onclick={()=>open('Orienverse')}>Open Orienverse</button>{/if}

<style>
  canvas{display:block;width:100%;height:164px;border-radius:12px;image-rendering:pixelated;pointer-events:none}
  canvas.full{height:clamp(270px,52vh,680px)}
  small{text-transform:capitalize}
</style>
