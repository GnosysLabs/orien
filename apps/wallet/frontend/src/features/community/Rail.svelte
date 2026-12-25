<script lang="ts">
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import Clock from '@lucide/svelte/icons/clock';
  import Mark from '../../components/Mark.svelte';
  import Ray from '../../components/Ray.svelte';
  import Store from '@lucide/svelte/icons/store';
  import Trophy from '@lucide/svelte/icons/trophy';
  import { display } from '../../preferences.svelte.ts';
  import { units } from '../../services/community.ts';
  import { shortAddress } from '../../services/explorer.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import { named } from '../looks/looks.ts';
  import Sign from '../looks/Sign.svelte';
  import { feed } from './feed.svelte.ts';
  import People from './People.svelte';
  import { tip } from '../battle/tip.ts';
  import Flag from '@lucide/svelte/icons/flag';
  import { onMount } from 'svelte';
  import GalleryMedia from '../collectables/GalleryMedia.svelte';
  import Viewer from '../collectables/Viewer.svelte';
  import { catalog, refreshCatalog } from '../collectables/catalog.svelte.ts';
  import { pieceName } from '../collectables/collections.ts';
  import Emblem from '../crew/Emblem.svelte';
  import type { CrewBoardRow } from '../../services/community.ts';

  // Opens the Crew page, where the wallet has one.
  let { crews }: { crews?: () => void } = $props();

  const f = feed();
  $effect(() => { void refreshCatalog(f.client, f.you?.id); });
  const { t, tr, format } = display();
  const miners = $derived(f.board?.board?.miners ?? []);
  const rays = $derived(f.rays);
  let top = $state<CrewBoardRow[]>([]);
  // The collectable you show on your profile sits under your details here too.
  let shown = $state<{ collection: string; n: number }>();
  let look = $state<number>();
  $effect(() => {
    const me = f.you;
    if (!me) { shown = undefined; return; }
    f.client.request(me.id, { kind: 'profile', name: me.name }).then(p => { if (f.you?.id === me.id) shown = p.featured; }).catch(() => {});
  });
  const piece = $derived.by(() => {
    const found = shown && catalog.entries.find(c => c.id === shown!.collection);
    return shown && found ? { collection: found, n: shown.n } : undefined;
  });
  onMount(() => {
    // The board ranks every crew, those with no hours yet included; `top`
    // from older Markets leaves those out.
    if (crews) f.client.request(f.you?.id ?? null, { kind: 'crews', term: '' }).then(list => top = (list.board ?? list.top).slice(0, 5)).catch(() => {});
  });
</script>

<!-- An icon and its figure. What it is shows on hover, or on a tap. -->
{#snippet stat(Icon: typeof Pickaxe | typeof Mark, value: string, says: string)}
  <span class="ui-chip" role="img" aria-label={says} tabindex="-1" use:tip={says}><Icon size={12}/><b>{value}</b></span>
{/snippet}

<section class="group">
  {#if f.you}
    {@const you = f.you}
    <button class="line name" onclick={() => f.profile(you.name)}>
      <Avatar name={you.name} file={you.picture} look={you.look} load={f.picture} size={38}/>
      <div><strong use:named={you.look}>{you.name}</strong><Sign look={you.look}/><div class="muted">{you.verified ? t('Your profile') : 'No linked wallet yet'}</div></div>
    </button>
    <People person={you} counts={you.social}/>
    {#if you.stats}
      {@const mined = Number(you.stats.mined || 0) / 1e9}
      <div class="chip-row stats">
        {@render stat(Pickaxe, '#' + you.stats.rank, format('Mining rank: #{0}', String(you.stats.rank)))}
        {@render stat(Mark, mined.toLocaleString(undefined, { notation: 'compact', maximumFractionDigits: mined < 1000 ? 0 : 1 }), format('{0} ORN mined', units(you.stats.mined)))}
        {#if you.stats.streak}{@render stat(Clock, you.stats.streak + 'h', format('Mining streak: {0} h', String(you.stats.streak)))}{/if}
      </div>
    {/if}
    {#if !you.verified}<button class="action tiny" onclick={() => f.dialog = {kind:'join'}}>{t('Link a wallet')}</button>{/if}
  {:else}
    <h3>New here?</h3><p>Sign in to Orien Network to post and react.</p>
    <button class="action" onclick={() => f.dialog = {kind:'join'}}>{t('Sign in')}</button>
  {/if}
</section>
{#if f.you && piece}
  <section class="group featured"><h3>{t('Favorite Collectable')}</h3>
    <button class="open" aria-label={piece.collection.name + ' · ' + pieceName(piece.collection, piece.n)} onclick={() => look = 0}>
      <GalleryMedia autoplay collection={piece.collection.id} n={piece.n} label={piece.collection.name + ' · ' + pieceName(piece.collection, piece.n)}/>
    </button>
    <small>{pieceName(piece.collection, piece.n)} · {piece.collection.name}</small>
  </section>
  <Viewer list={[{ collection: piece.collection.id, n: piece.n }]} bind:index={look} client={f.client} viewer={f.you?.id} tip={f.actions.tip}/>
{/if}
{#if f.railIssue}
  <div class="group"><p role="alert">{f.railIssue}</p><button class="action" onclick={() => f.loadRail(true)}>{t('Try again')}</button></div>
{/if}
{#if rays?.active}
  {@const balance = Math.round(rays.balance * 100) / 100}
  <section class="group">
    <button class="total" onclick={() => f.dialog = {kind:'rays'}} aria-label={format('{0} Rays', balance)}>
      <Ray size={34}/><strong>{balance}</strong><span>{t('Rays')}</span>
    </button>
    {#if rays.reason}<p>{tr(rays.reason)}</p>{/if}
    <div class="line muted streak">{t('Streak')} {#each rays.streak as lit}<i class:lit></i>{/each}</div>
    {#if rays.today >= rays.daily_cap}<p>{t('Full sun today. Back tomorrow.')}</p>{/if}
    <button class="action primary shop" onclick={() => f.openShop()}><Store size={18}/>{t('Shop')}</button>
  </section>
{/if}
{#if f.people.length}
  <section class="group">
    <h3>{t('Who to follow')}</h3><People people={f.people}/>
  </section>
{/if}
{#if crews && top.length}
  <section class="group">
    <h3 class="line"><Flag size={15}/>{t('Top crews')}</h3>
    {#each top as crew, i (crew.id)}
      <button class="row" onclick={crews}>
        <small>{i + 1}</small>
        <Emblem emblem={crew.emblem} colour={crew.colour} size={24} animated={crew.animated}/>
        <div class="grow crop">{crew.name}<div class="muted">{format('{0} of {1} seats', crew.members, crew.seats)}</div></div>
        <small>{format('{0} h', crew.hours)}</small>
      </button>
    {/each}
    <button class="link muted" onclick={crews}>{t('See all crews')}</button>
  </section>
{/if}
<section class="group">
  <h3 class="line"><Trophy size={15}/>{t('Top miners')}</h3>
  {#each miners.slice(0, f.expanded ? miners.length : 5) as miner}
    {@const name = miner.name || shortAddress(miner.address ?? '')}
    <button class="row" disabled={!miner.name} onclick={() => f.profile(name)}>
      <small>{['🥇','🥈','🥉'][miner.rank-1] ?? miner.rank}</small>
      <Avatar {name} file={miner.picture} look={miner.name ? lookOf(miner.name) : null} load={f.picture} size={26}/>
      <div class="grow crop"><span use:named={miner.name ? lookOf(miner.name) : undefined}>{name}</span>{#if miner.streak}<div class="muted">{miner.streak}h streak</div>{/if}</div>
      <small>{units(miner.mined)} ORN</small>
    </button>
  {:else}
    <p>Nobody with a linked wallet has been paid for mining yet.</p>
  {/each}
  {#if miners.length > 5}
    <button class="link muted" onclick={() => f.expanded = !f.expanded}>{t(f.expanded ? 'Show less' : 'Show more')}</button>
  {/if}
  <p>Members with linked wallets, ranked by ORN mined.</p>
</section>
{#if f.tags.length}
  <section class="group">
    <h3>{t('Trending')}</h3>
    {#each f.tags as tag, i}
      <button class="row" onclick={() => f.tag(tag.tag)}><small>{i+1}</small>
        <strong class="grow crop">#{tag.tag}</strong><small>{tag.posts} {tag.posts === 1 ? 'post' : 'posts'}</small>
      </button>
    {/each}
  </section>
{/if}

<style>
  .featured { display: grid; gap: 12px; }
  .featured h3 { margin: 0; }
  .featured :global(.clip) { border-radius: 12px; border: 1px solid var(--stroke); }
  .featured .open { display: block; padding: 0; width: 100%; text-align: left; border-radius: 12px; }
  .featured small { color: var(--dim); font-size: 12px; }
  .total { display: flex; align-items: center; gap: 12px; padding: 4px 0 8px; text-align: left; }
  .total strong { font-size: 40px; font-weight: 620; letter-spacing: -.04em; line-height: 1; font-variant-numeric: tabular-nums; }
  .total span { color: var(--dim); font-size: 16px; font-weight: 600; align-self: flex-end; padding-bottom: 5px; }
  .shop { width: 100%; height: 46px; justify-content: center; gap: 9px; font-size: 15px; margin-top: 14px; border-radius: 12px; }
  .streak { margin-top: 9px; }
  .stats { margin: 0 0 6px; }
  /* One row always, at every column width: icons and compact figures only. */
  .stats { flex-wrap: nowrap; }
  .stats .ui-chip { flex: 0 1 auto; min-height: 30px; padding: 5px 12px; gap: 4px; color: var(--dim); white-space: nowrap; }
  i { width: 8px; height: 8px; border-radius: 50%; background: var(--selected); }
  i.lit { background: #db9a3c; }
</style>
