<script lang="ts">
  import { untrack } from 'svelte';
  import Dropdown from '../../components/Dropdown.svelte';
  import Link from '@lucide/svelte/icons/external-link';
  import { live } from './live.svelte.ts';
  import type { NexusSession } from './session.svelte.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  let {
    session,
    kind,
    full,
    now,
    snapshot,
    visit,
  }: {
    session: NexusSession;
    kind: 'bookmarks' | 'rss' | 'countdowns' | 'hacker' | 'goals';
    full: boolean;
    now: number;
    snapshot: Snapshot;
    visit: (url: string) => void;
  } = $props();
  type Item = { name: string; value: string; staked: boolean };
  type Story = { title: string; url: string };
  let items = $state.raw(untrack(() => session.local<Item[]>(kind, [])));
  let chosen = $state(0);
  let name = $state(''),
    value = $state(''),
    staked = $state(false);
  let index = $state(-1);
  let error = $state('');
  const url = $derived(items[chosen]?.value);
  const web = $derived(kind === 'rss' || kind === 'bookmarks');
  const news = live<Story[]>(
    () => session,
    () => (kind === 'hacker' ? { kind: 'hacker' } : kind === 'rss' && url ? { kind: 'rss', url } : undefined),
    600000
  );
  function edit(i = -1) {
    index = i;
    name = items[i]?.name ?? '';
    value = items[i]?.value ?? '';
    staked = items[i]?.staked ?? false;
    error = '';
  }
  function save(next: Item[], selected = 0) {
    items = next;
    chosen = selected;
    session.store(kind, next);
    edit();
  }
  function add() {
    let target = value.trim();
    if (!name.trim()) {
      error = 'Enter a name.';
      return;
    }
    if (web) {
      try {
        const link = new URL(target);
        if (
          link.protocol !== 'https:' ||
          link.username ||
          link.password ||
          link.href.length > 2048 ||
          (kind === 'rss' && (link.port || !link.hostname.includes('.')))
        )
          throw Error();
        target = link.href;
      } catch {
        error = 'Enter a public HTTPS link without credentials.';
        return;
      }
    } else if (kind === 'goals') {
      if (!/^\d+(\.\d{1,9})?$/.test(target) || !Number.isFinite(+target) || +target <= 0) {
        error = 'Enter a positive ORN amount.';
        return;
      }
    } else if (!Number.isFinite(Date.parse(target))) {
      error = 'Choose a date and time.';
      return;
    }
    const next = items.slice();
    const i = index < 0 ? items.length : index;
    next[i] = { name: name.trim(), value: target, staked };
    save(next, i);
  }
  function remaining(date: string) {
    const min = Math.ceil((Date.parse(date) - now) / 60000);
    if (min <= 0) return 'Reached';
    return (min >= 1440 ? Math.floor(min / 1440) + 'd ' : '') + Math.floor((min % 1440) / 60) + 'h ' + (min % 60) + 'm';
  }
</script>

{#if full && kind!=='hacker'}
  <form onsubmit={e=>{e.preventDefault();add();}}>
    <input class="nx-field" required maxlength="72" placeholder="Name" aria-label="Name" bind:value={name}/>
    {#if kind==='countdowns'}
      <input class="nx-field" type="datetime-local" required aria-label="Local date and time" bind:value={value}/>
    {:else if kind==='goals'}
      <Dropdown label="Goal type" value={staked} onchange={value=>staked=value} options={[{value:false,label:'Available ORN'},{value:true,label:'Staked ORN'}]}/>
      <input class="nx-field" required maxlength="22" inputmode="decimal" aria-label="Target ORN" placeholder="Target ORN" bind:value={value}/>
    {:else}
      <input class="nx-field" required maxlength="2048" type="url" aria-label="HTTPS link" placeholder={kind==='rss'?'https://site.com/feed.xml':'https://'} bind:value={value}/>
    {/if}
    <button class="action primary" type="submit">{index>=0?'Save':'Add'}</button>
    {#if index>=0}<button class="action" type="button" onclick={()=>edit()}>Cancel</button>{/if}
  </form>
  {#if error}<p role="alert">{error}</p>{/if}
  <p>Saved on this device only.{kind==='rss'?' Feeds are fetched directly from the publisher. Use the final RSS or Atom address.':kind==='countdowns'?' Dates follow device local time.':''}</p>
{/if}
{#if kind!=='hacker' && (full || kind!=='rss')}
  {#each items.slice(0,full?items.length:3) as item,i}
    <div class="line item">
      {#if kind==='goals'}
        {@const source=item.staked?snapshot.overview.staked:snapshot.overview.balance}
        {@const n=source?Number(source.replaceAll(',','')):NaN}
        <div><b>{item.name}</b>
          <small>{source??'—'} / {item.value} ORN {item.staked?'staked':'available'}</small>
          {#if Number.isFinite(n)}<progress aria-label={item.name} max={+item.value} value={n}></progress>{/if}
        </div>
      {:else if kind==='countdowns'}
        <div><b>{item.name} · {remaining(item.value)}</b><small>{new Date(item.value).toLocaleString()}</small></div>
      {:else}
        <button class:chosen={kind==='rss' && i===chosen} disabled={!full} onclick={()=>kind==='rss'?chosen=i:visit(item.value)}>
          {#if kind==='bookmarks'}<Link size={14}/>{/if} {item.name}<small>{new URL(item.value).hostname}</small>
        </button>
      {/if}
      {#if full}
        <button class="action" onclick={()=>edit(i)}>Edit</button>
        <button class="action" onclick={()=>save(items.filter((_,j)=>i!==j))}>Remove</button>
      {/if}
    </div>
  {/each}
{/if}
{#if !items.length && kind!=='hacker'}
  <p>{kind==='rss'?'Add a feed to follow its stories.':kind==='bookmarks'?'Add a shortcut to a favorite site.':kind==='goals'?'Set an ORN balance or staking goal.':'Add a date to start counting down.'}</p>
{:else if kind==='hacker'||kind==='rss'}
  {#if kind==='rss'}<p>{items[chosen]?.name}</p>{/if}
  {#each news.data?.slice(0,full?25:3)??[] as story}
    <button class="line story" disabled={!full} onclick={()=>visit(story.url)}>
      <b>{story.title}</b><small>{new URL(story.url).hostname}</small>
    </button>
  {/each}
  {#if news.failed}<p>Couldn’t update this feed.</p>{#if full}<button class="action" onclick={news.retry}>Retry</button>{/if}
  {:else if !news.data}<p>Loading stories…</p>{/if}
{/if}

<style>
  form{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
  form .nx-field{flex:1 1 160px}
  .item>:first-child{text-align:left;flex:1;min-width:0;overflow-wrap:anywhere}
  .item small{display:block;margin:5px 0;overflow-wrap:anywhere}
  .chosen{color:var(--accent)}
  button:disabled{opacity:1;pointer-events:none}
  progress{width:100%;height:8px;accent-color:var(--accent)}
</style>
