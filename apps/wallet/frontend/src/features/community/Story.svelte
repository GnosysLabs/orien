<script lang="ts">
  import { units, type Post } from '../../services/community.ts';
  import { feed } from './feed.svelte.ts';
  import { storyArt } from './art.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Name from '../looks/Name.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import { shortAddress } from '../../services/explorer.ts';

  let { post }: { post: Post } = $props();
  const f = feed();
  const data = $derived(post.data ?? {});
  const miners = $derived(Array.isArray(data.miners) ? data.miners : []);
  const image = $derived(storyArt(post.kind));
</script>

<div class="story">
  {#if image}<img src={image} alt="" loading="lazy"/>{/if}
  <div class="inside">
    {#if post.kind === 'record'}
      <h2>{data.miners} miners paid this hour</h2>
      <p>A new record at checkpoint {data.epoch}. The previous record was {data.before}.</p>
    {:else if post.kind === 'welcome'}
      {@const count = data.count ?? miners.length}
      <div class="line">
        {#each miners.slice(0,5) as miner}
          {#if miner.name}
            <button aria-label={miner.name} onclick={() => f.profile(miner.name!)}><Avatar name={miner.name} file={miner.picture} look={lookOf(miner)} load={f.picture} size={35}/></button>
          {:else}<Avatar kind="room" name="Orien" size={35}/>{/if}
        {/each}
        {#if count > 5}<strong>+{count - 5}</strong>{/if}
      </div>
      <h2>{count} new {count === 1 ? 'miner' : 'miners'} in the last six hours</h2>
      {#each miners.filter(m => m.name).slice(0,3) as m}
        <button class="name" onclick={() => f.profile(m.name!)}><Name name={'@' + m.name} look={lookOf(m)}/></button>
      {/each}
      <p>First ORN paid between checkpoints {data.from} and {data.epoch}.</p>
    {:else if post.kind === 'milestone' || post.kind === 'streak'}
      {#if post.subject}
        <button class="line name" onclick={() => f.profile(post.subject!.name)}>
          <Avatar name={post.subject.name} id={post.subject.id} file={post.subject.picture} look={lookOf(post.subject)} load={f.picture}/><Name name={post.subject.name} look={lookOf(post.subject)}/>
        </button>
      {/if}
      {#if post.kind === 'milestone'}
        <h2>{data.orn === 1 ? 'First ORN mined' : data.orn?.toLocaleString() + ' ORN mined'}</h2>
        <p>Checkpoint {data.epoch}</p>
      {:else}
        <h2>{data.hours} hours in a row</h2><p>Paid at every checkpoint for {data.hours} hours.</p>
      {/if}
    {:else if post.kind === 'top_day'}
      {#if data.miner?.name}
        <button class="line name" onclick={() => f.profile(data.miner!.name!)}>
          <Avatar name={data.miner.name} file={data.miner.picture} look={lookOf(data.miner)} load={f.picture}/><Name name={data.miner.name} look={lookOf(data.miner)}/>
        </button>
      {:else if data.miner?.address}{shortAddress(data.miner.address)}{/if}
      <h2>{units(data.mined)} ORN mined</h2>
      <p>Most among members on {data.day}. The network paid {units(data.total)} ORN to {data.miners} miners that day.</p>
    {:else if post.kind === 'supply'}
      <h2>{data.orn?.toLocaleString()} ORN mined</h2>
      <p>{data.share}% of the total supply. Mining releases a little less ORN each hour.</p>
    {:else if post.kind === 'validator'}
      <h2>A new validator took a seat</h2>
      <p>The network now has {data.seats} validators.</p>
      <button class="action tiny" onclick={() => f.run('map', async () => { await f.call({kind:'open', url:'https://explorer.orien.network/map/?view=details'}); })}>See the network</button>
    {/if}
  </div>
</div>

<style>
  .story { position: relative; background: var(--surface); color: var(--ink); border: 1px solid var(--divider); border-radius: 12px; overflow: hidden; margin-top: 10px; isolation: isolate; }
  /* The art fades into the card on the left and at the foot, where the words are. */
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; z-index: -1; opacity: .5;
    -webkit-mask-image: linear-gradient(90deg, transparent 10%, #000 95%), linear-gradient(#000 40%, transparent);
    -webkit-mask-composite: source-in;
    mask-image: linear-gradient(90deg, transparent 10%, #000 95%), linear-gradient(#000 40%, transparent);
    mask-composite: intersect; }
  .inside { padding: 16px 18px 18px; display: flex; flex-direction: column; justify-content: end; align-items: start; gap: 4px; }
  .story h2 { font-size: calc(19px * var(--chat-text, 1)); font-weight: 650; letter-spacing: -.02em; line-height: 1.2; }
  p { font-size: calc(13px * var(--chat-text, 1)); max-width: 46ch; color: var(--dim); }
  .line.name { font-size: calc(13px * var(--chat-text, 1)); font-weight: 600; margin-bottom: 4px; }
  .action { margin-top: 7px; }
</style>
