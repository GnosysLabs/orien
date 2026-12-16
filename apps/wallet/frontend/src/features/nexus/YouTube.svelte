<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import type { NexusSession } from './session.svelte.ts';
  import { channelKey, channelProblem, updateWallet } from './uploads.svelte.ts';

  let { session, full, playing, play, visit }: {
    session: NexusSession; full: boolean; playing: string;
    play: (id: string) => void; visit: (url: string) => void;
  } = $props();
  const direct = location.protocol === 'http:' && import.meta.env.VITE_ORIEN_LIVE_VIDEO === 'true';
  const ids = $derived(session.channels);
  const feeds = $derived(session.uploads.entries);
  const failures = $derived(ids.filter(id => feeds[id]?.failed));
  const outdated = $derived(failures.some(id => feeds[id]?.failed === updateWallet));
  const videos = $derived(ids.flatMap(id => {
    const channel = feeds[id]?.channel;
    return channel ? channel.videos.filter(v => Number.isFinite(Date.parse(v.date)))
      .map(v => ({ ...v, author: channel.name, channel: id })) : [];
  }).sort((a,b) => Date.parse(b.date) - Date.parse(a.date)));
  const current = $derived(videos.find(v => v.id === playing));
  const limit = 12;
  let input = $state('');
  let filter = $state('');
  let error = $state('');
  let adding = $state(false);
  let mounted = true;
  onDestroy(() => { mounted = false; });
  let retry = $state(0);
  $effect(() => {
    const client = session.client;
    const channels = ids;
    const force = retry;
    if (!client || !channels.length) return;
    let active = true;
    const refresh = (manual = false) => {
      if (!document.hidden) void session.uploads.refresh(client, channels, () => active, manual);
    };
    const check = () => refresh();
    untrack(() => refresh(force > 0));
    const timer = setInterval(check, 60000);
    document.addEventListener('visibilitychange', check);
    return () => {
      active = false;
      clearInterval(timer);
      document.removeEventListener('visibilitychange', check);
    };
  });
  async function follow() {
    if (!session.client || adding || ids.length >= limit) return;
    const key = channelKey(input);
    if (!key) { error = 'Enter a YouTube @handle, channel link or channel ID.'; return; }
    adding = true;
    error = '';
    try {
      const channel = await session.uploads.load(session.client, key);
      if (!mounted || !session.board.tiles.includes('youtube')) return;
      if (ids.includes(channel.id)) { error = 'You already follow this channel.'; return; }
      if (ids.length >= limit) return;
      session.update({ youtube: [...ids, channel.id] });
      input = '';
      filter = '';
    } catch (e) {
      error = channelProblem(e);
    } finally { adding = false; }
  }
  function remove(id: string) {
    if (filter === id) filter = '';
    if (current?.channel === id) play('');
    session.update({ youtube: ids.filter(c => c !== id) });
    error = '';
  }
</script>

{#if full}
  <form class="tools" onsubmit={e => { e.preventDefault(); void follow(); }}>
    <b>Channels</b>
    <small>{ids.length} of {limit}</small>
    {#if ids.length < limit}
      <label class="search">
        <input aria-label="YouTube channel" placeholder="@handle or channel link" bind:value={input}
          oninput={() => error = ''} autocomplete="off" spellcheck="false" maxlength="512" disabled={adding}/>
      </label>
      <button class="action primary" disabled={adding || !input.trim() || !session.client}><Plus size={14}/>{adding ? 'Checking…' : 'Follow'}</button>
    {/if}
  </form>
  {#if error}<p role="alert">{error}</p>{/if}
  {#if ids.length}
    <div class="channels">
      {#if ids.length > 1}<button class="action" aria-pressed={!filter} onclick={() => filter = ''}>All uploads</button>{/if}
      {#each ids as id (id)}
        {@const name = feeds[id]?.channel?.name ?? id}
        <div class="channel" class:chosen={filter === id}>
          <button aria-pressed={filter === id} onclick={() => filter = filter === id ? '' : id} title={name}>{name}</button>
          <button aria-label={'Unfollow ' + name} title="Unfollow" onclick={() => remove(id)}><X size={14}/></button>
        </div>
      {/each}
    </div>
  {/if}
  {#if current}
    <div class="watch">
      <iframe src={direct ? 'https://www.youtube-nocookie.com/embed/' + current.id + '?rel=0'
        : 'https://orien.network/embed/youtube/?v=' + current.id} title={current.title}
        sandbox="allow-scripts allow-same-origin allow-presentation" allow="encrypted-media; picture-in-picture; fullscreen"
        referrerpolicy="strict-origin-when-cross-origin"></iframe>
      <div class="line">
        <div><b>{current.title}</b><small>{current.author}</small></div>
        <button class="action" onclick={() => visit('https://www.youtube.com/watch?v=' + current.id)}>Open YouTube <ExternalLink size={14}/></button>
        <button class="icon" aria-label="Close player" onclick={() => play('')}><X size={16}/></button>
      </div>
    </div>
  {/if}
{/if}
{#if failures.length && !error}
  <div class="warning">
    <span>{outdated ? updateWallet : failures.some(id => feeds[id]?.channel) ? 'Some uploads may be out of date' : 'Channel feed unavailable'}</span>
    {#if full && !outdated}<button class="action" onclick={() => retry++}>Retry</button>{/if}
  </div>
{/if}
{#if !ids.length}
  {#if !error && !adding}<p>{full ? 'Enter a channel above to see new uploads here.' : 'Open YouTube to follow a channel.'}</p>{/if}
{:else if videos.length}
  <div class="uploads" class:expanded={full}>
    {#each (full ? videos.filter(v => !filter || v.channel === filter) : videos.slice(0,3)) as video (video.id)}
      <button class="video" onclick={() => play(video.id)} aria-current={playing === video.id ? 'true' : undefined}>
        <span class="thumbnail">
          <img loading="lazy" referrerpolicy="no-referrer" src={'https://i.ytimg.com/vi/' + video.id + '/mqdefault.jpg'} alt="" onerror={e => e.currentTarget.setAttribute('hidden', '')}/>
          <span><Play size={13} fill="currentColor"/></span>
        </span>
        <span class="info">
          <b title={video.title}>{video.title}</b>
          <small>{video.author} · {new Date(video.date).toLocaleDateString(undefined, {month:'short',day:'numeric'})}</small>
        </span>
      </button>
    {:else}<p>No uploads to show for this channel.</p>{/each}
  </div>
{:else if !failures.length}
  <p>{!session.client ? 'YouTube unavailable' : ids.some(id => !feeds[id]) ? 'Checking for uploads…' : 'No public uploads yet.'}</p>
{/if}

<style>
  form .search input { width: 210px; }
  .channels, .channel, .warning { display: flex; align-items: center; }
  .channels, .warning { flex-wrap: wrap; gap: 8px; padding: 16px 0; }
  .channel { border: 1px solid var(--stroke); border-radius: 8px; max-width: 100%; }
  .channel.chosen, .channels .action[aria-pressed=true] { background: var(--selected); }
  .channel button:first-child { max-width: 230px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding: 6px 5px 6px 12px; }
  .channel button:last-child { display: grid; place-items: center; height: 30px; width: 30px; color: var(--dim); }
  .channel button:hover, .video:hover b, .video[aria-current] b { color: var(--accent); }
  .watch { max-width: 840px; margin: 0 auto 16px; }
  .watch iframe { border: 0; display: block; width: 100%; aspect-ratio: 16/9; background: #000; border-radius: 10px; }
  .watch .line div { flex: 1; overflow-wrap: anywhere; }
  .uploads { display: grid; gap: 13px; }
  .expanded { grid-template-columns: repeat(auto-fill,minmax(224px,1fr)); gap: 24px 18px; }
  .video { display: grid; grid-template-columns: min(32%,116px) minmax(0,1fr); align-items: center; gap: 12px; text-align: left; position: relative; z-index: 2; min-width: 0; }
  .expanded .video { display: flex; flex-direction: column; align-items: stretch; gap: 8px; }
  .thumbnail { position: relative; aspect-ratio: 16/9; background: var(--surface); border-radius: 7px; overflow: hidden; display: grid; place-items: center; }
  .thumbnail img { position: absolute; width: 100%; height: 100%; object-fit: cover; }
  .thumbnail span { position: relative; display: grid; place-items: center; color: white; background: #000a; width: 28px; height: 22px; border-radius: 6px; }
  .video:hover .thumbnail span { background: #e00019; }
  .info b { display: -webkit-box; line-clamp: 2; -webkit-line-clamp: 2; -webkit-box-orient: vertical; line-height: 1.35; overflow: hidden; overflow-wrap: anywhere; }
  small { display: block; margin-top: 3px; white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
  .info { min-width: 0; }
</style>
