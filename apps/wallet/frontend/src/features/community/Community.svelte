<script lang="ts">
  import Pieces from './Pieces.svelte';
  import { flushSync, onMount, untrack, type Snippet } from 'svelte';
  import SearchIcon from '@lucide/svelte/icons/search';
  import { phone } from '../../platform.ts';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Notices from './Notices.svelte';
  import Languages from '@lucide/svelte/icons/languages';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import Users from '@lucide/svelte/icons/users-round';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { setupRobots } from '../../services/robots.ts';
  import { cursor, type CommunityClient, type MessageTarget } from '../../services/community.ts';
  import type { Tip } from './tips.ts';
  import { FeedState, setFeed, type FeedMemory } from './feed.svelte.ts';
  import Avatar from '../messages/Avatar.svelte';

  import Sign from '../looks/Sign.svelte';
  import Effect from '../looks/Effect.svelte';
  import { effectOf, frameOf, named } from '../looks/looks.ts';
  import Shop from './Shop.svelte';
  import RaysPop from './RaysPop.svelte';
  import Toast from '../../components/Toast.svelte';
  import Picture from '../messages/Picture.svelte';
  import Search from './Search.svelte';
  import Rail from './Rail.svelte';
  import Composer from './Composer.svelte';
  import Post from './Post.svelte';
  import Dialog from './Dialog.svelte';
  import HoverCard from './HoverCard.svelte';
  import Profile from './Profile.svelte';
  import Loading from '../../components/Loading.svelte';
  import './community.css';

  let { menu, banner, client, memory, initialPost, exit, message, explore, tip, crews }: {
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>; client: CommunityClient;
    memory: FeedMemory; initialPost?: number; exit: () => void;
    message: (target: MessageTarget) => void; explore: (address: string) => void; tip?: Tip;
    /** Opens the Crew page. */
    crews?: () => void;
  } = $props();
  const { settings, t, tr, format } = display();
  const clearRobots = setupRobots();
  const f = setFeed(untrack(() => new FeedState(client, memory, { message, explorer: explore, tip }, settings.language)));
  f.say = format;
  const v = $derived(f.view);
  let search = $state<Search>();
  let width = $state(900);
  let bannerWidth = $state(560);
  const portraitSize = $derived(v.profile?.account.banner
    ? Math.min(122, Math.round(bannerWidth * 0.224))
    : Math.max(56, Math.min(76, Math.round(bannerWidth * 0.14))));
  const nameSize = $derived(v.profile?.account.banner
    ? Math.max(21, Math.min(42, Math.round(bannerWidth * 0.072)))
    : Math.max(22, Math.min(28, Math.round(bannerWidth * 0.05))));
  let up = $state(false);
  // On the iPhone the search field opens full width over the navigation bar.
  let searching = $state(false);
  function openSearch() { flushSync(() => searching = true); search?.focus(); }
  const narrow = $derived(width < 790);
  const side = $derived(narrow && f.explore);
  const about = $derived(narrow && v.about);
  // Someone's collectables, shown in place of their posts.
  let pieces = $state(false);
  $effect(() => { v.query.about; pieces = false; });
  const filters = $derived(v.query.about ? ['people', 'network'] as const : ['foryou', 'people', 'following', 'network'] as const);
  $effect(() => { if (!narrow) { f.explore = false; v.about = false; } });

  export function refresh() { return f.refresh(); }
  export function post(id: number) { f.post(id); }
  export function home() { if (f.board) f.home(); }
  // Asked for from another page: shown once the feed has its first board.
  let wanted = $state<string>();
  export function profile(name: string) { if (f.board) f.profile(name); else wanted = name; }
  $effect(() => { if (f.board && wanted) { f.profile(wanted); wanted = undefined; } });
  // The Rays shop on one of its tabs, asked for from another page (a chat's effect picker).
  let wantedTab = $state<string>();
  export function shop(tab: string) { if (f.board) f.openShop(undefined, tab); else wantedTab = tab; }
  $effect(() => { if (f.board && wantedTab) { f.openShop(undefined, wantedTab); wantedTab = undefined; } });
  export function keyboard(event: KeyboardEvent) {
    if (f.dialog) return;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      search?.focus();
    } else if (event.key === 'Escape') {
      if (search?.escape()) return;
      if (searching) { searching = false; return; }
      if (about) v.about = false;
      else if (!f.back()) exit();
    }
  }
  function scroll() {
    const box = f.scroller;
    if (!box) return;
    up = box.scrollTop > box.clientHeight;
    if (v.more && !about && !side && !v.olderError && box.scrollTop + box.clientHeight >= box.scrollHeight - 700) void f.load(true);
  }
  onMount(() => {
    void f.refresh(initialPost);
    const timer = setInterval(() => void f.poll(), 30_000);
    return () => { clearInterval(timer); f.dispose(); clearRobots(); };
  });
</script>

<div class="community">
  <header data-tauri-drag-region class:searching>
    {#if searching && f.board}
      {#key f.you?.id}<Search bind:this={search} picked={() => searching = false}/>{/key}
      <button class="cancel" onclick={() => { search?.escape(); searching = false; }}>{t('Cancel')}</button>
    {:else}
    {@render menu()}
    {#if f.nested}
      <button class="icon" aria-label={t('Back')} onclick={() => f.back()}><ArrowLeft size={16}/></button>
    {/if}
    <h1><Users size={17}/>{f.shopping ? t('Rays shop') : v.id ? t('Post') : t('Community')}</h1>
    <div class="drag" data-tauri-drag-region></div>
    {#if f.board}
      {#if phone}
        <button class="icon" aria-label={t('Search')} onclick={openSearch}><SearchIcon size={17}/></button>
      {:else}
        {#key f.you?.id}<Search bind:this={search}/>{/key}
      {/if}
      <button class="icon" aria-label="Translate posts" title="Translate posts" aria-pressed={f.translating}
        disabled={f.pending.translate} onclick={() => f.toggleTranslation()}><Languages size={16}/></button>
      <!-- In the wallet the page's top bar (banner) carries the bell, beside the profile menu. -->
      {#if f.you && (phone || !banner)}
        {#key f.you.id}
          <Notices {client} viewer={f.you.id} picture={f.picture} {message} profile={name => f.profile(name)} post={id => f.post(id)}/>
        {/key}
      {/if}
    {/if}
    <!-- On the iPhone the page's own toolbar (banner) already has Refresh. -->
    {#if phone ? !banner : client.offline || !banner}
      <button class="icon" aria-label={t('Refresh')} disabled={f.busy} onclick={refresh}><Refresh size={15}/></button>
    {/if}
    {@render banner?.(f.busy || f.older, true)}
    {/if}
  </header>
  {#if f.issue && !f.dialog}
    <div role="alert" class="notice">{tr(f.issue)}
      <button class="action" disabled={f.busy} onclick={refresh}>{t('Try again')}</button>
      {#if f.board}<button class="icon" aria-label={t('Close')} onclick={() => f.issue = ''}><X size={14}/></button>{/if}
    </div>
  {/if}
  {#if f.status}<Toast><div class="toast" role="status">{tr(f.status)}</div></Toast>{/if}
  <RaysPop/>
  <div class="region" bind:clientWidth={width}>
    {#if f.board}
      {#if f.shopping}
        {#key f.you?.id}<Shop {narrow} startTab={f.shopping.tab}/>{/key}
      {:else}
      {#if narrow && !v.query.about && !v.id}
        <div class="tabs mobile">
          <button aria-pressed={!side} onclick={() => f.explore = false}>{t('Community')}</button>
          <button aria-pressed={side} onclick={() => f.explore = true}>{t('Explore')}</button>
        </div>
      {/if}
      {#key f.you?.id}
      <div class="layout" class:narrow>
        <main bind:this={f.scroller} onscroll={scroll} hidden={side}>
          {#if v.profile}
            {@const person = v.profile.account}
            <div class="identity" class:hasBanner={!!person.banner} class:reach={frameOf(person.look)?.reach} bind:clientWidth={bannerWidth}
              style:--banner-width="{bannerWidth}px" style:--portrait="{portraitSize}px">
              {#if person.banner}
                {@const file = person.banner}
                <button class="cover" aria-label="View full banner" onclick={() => f.dialog = {kind:'photo', file}}>
                  <Picture {file} load={f.picture}/>
                </button>
              {/if}
              {#if effectOf(person.look)}<Effect item={effectOf(person.look)!}/>{/if}
              <div class="portrait look-seat">
                <Avatar name={person.name} file={person.picture} look={person.look} size={portraitSize} load={f.picture}/>
              </div>
              <h2 style:font-size="{nameSize}px">
                <span use:named={person.look}>{person.name}</span>
                <Sign look={person.look} size={nameSize}/>
              </h2>
            </div>
          {/if}
          <div class="stream">
            {#if narrow && v.profile}<Profile profile={v.profile} social={v.social}/>{/if}
            {#if !v.id}
              <div class="tabs chip-row" class:profileTabs={!!v.query.about}>
                {#each filters as only}
                  <button class="ui-chip" aria-pressed={!about && !pieces && v.query.only === only} onclick={() => { pieces = false; f.filter(only); }}>
                    {only === 'people' ? t(v.query.about ? 'Posts' : 'Latest') : t(only === 'foryou' ? 'For you' : only === 'following' ? 'Following' : 'Network')}
                  </button>
                {/each}
                {#if v.query.about && v.profile?.collectables?.length}
                  <button class="ui-chip" aria-pressed={pieces} onclick={() => { pieces = true; if (v) v.about = false; }}>{t('Collectables')}</button>
                {/if}
                {#if narrow && v.query.about}
                  <button class="ui-chip" aria-pressed={!!about} onclick={() => v.about = true}>{t('About')}</button>
                {/if}
              </div>
            {/if}
            {#if about && v.profile}
              <Profile profile={v.profile} social={v.social} details/>
            {:else if pieces && v.profile?.collectables}
              <Pieces owned={v.profile.collectables}/>
            {:else}
              {#if v.query.tag}
                <div class="notice"><strong>#{v.query.tag}</strong> Posts with this tag
                  <button class="icon" aria-label={t('Clear')} onclick={() => f.back()}><X size={15}/></button>
                </div>
              {/if}
              {#if !v.id && !v.query.about}
                {#if f.you?.verified}
                  <Composer/>
                {:else}
                  <div class="notice join">
                    {f.you ? 'Link a wallet' : 'Sign in to Orien Network'} to post, reply and react.
                    <button class="action" onclick={() => f.dialog = {kind: 'join'}}>{t(f.you ? 'Link a wallet' : 'Sign in')}</button>
                  </div>
                {/if}
              {/if}
              {#if f.fresh.length}
                <div class="fresh">
                  <button class="action primary" onclick={() => { f.top(); void f.load(); }}>
                    <ArrowUp size={15}/>
                    {#each f.fresh.slice(0,3) as row}
                      {@const person = row.reposted_by ?? row.author}
                      <Avatar name={person?.name ?? 'Orien'} kind={person ? 'direct' : 'room'} id={person?.id} file={person?.picture} look={person?.look} load={f.picture} size={19}/>
                    {/each}
                    {t('New posts')}
                  </button>
                </div>
              {/if}
              {#if v.issue}
                <div class="notice" role="alert">{v.issue}<button class="action" onclick={() => f.load()}>{t('Try again')}</button></div>
              {/if}
              {#each f.spotlit as post (post.id)}
                <Post {post} spotlit/>
              {/each}
              {#each f.posts as post (cursor(post))}
                <Post {post}/>
              {:else}
                {#if !v.issue && !v.more}
                  <div class="empty" role="status">
                    {#if f.busy}<Loading/>
                    {:else if v.query.only === 'following'}{f.you ? 'Follow people to see their posts here.' : 'Sign in to Orien Network to follow people.'}
                    {:else if v.query.about}{v.query.only === 'people' ? v.query.about + ' hasn’t posted yet.' : 'No network posts about this member yet.'}
                    {:else}{t('Nothing here yet.')}{/if}
                  </div>
                {/if}
              {/each}
              {#if v.more}
                <div class="notice">
                  {v.olderError ?? ''}
                  <button class="action" disabled={f.busy || f.older} onclick={() => f.load(true)}>{t(f.older ? 'Loading…' : v.olderError ? 'Try again' : 'Show more')}</button>
                </div>
              {/if}
            {/if}
          </div>
        </main>
        {#if !narrow || side}
          <aside>
            {#if v.profile}
              <Profile profile={v.profile} social={v.social}/>
              <Profile profile={v.profile} social={v.social} details/>
            {:else if !v.query.about}
              <Rail {crews}/>
            {/if}
          </aside>
        {/if}
        {#if up && !side && !phone}
          <button class="action up" title={t('Back to top')} aria-label={t('Back to top')} onclick={() => f.top()}><ArrowUp size={18}/></button>
        {/if}
      </div>
      {/key}
      {/if}
    {:else if !f.issue}
      <div class="empty"><Loading/></div>
    {/if}
  </div>
  {#if f.dialog}
    {#key f.dialog}<Dialog dialog={f.dialog}/>{/key}
  {/if}
  <HoverCard/>
</div>

<style>
  .community { height: 100%; display: flex; flex-direction: column; position: relative; }
  header, h1 { display: flex; align-items: center; gap: 8px; }
  header { min-height: 50px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); }
  h1 { font-size: 13px; font-weight: 540; }
  .drag { flex: 1; align-self: stretch; }
  .region { margin-left: var(--inset, 0px); flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .layout { display: grid; position: relative; flex: 1; min-height: 0; grid-template-columns: minmax(0, 1fr) clamp(280px, 25vw, 340px); }
  .narrow { grid-template-columns: minmax(0, 1fr); }
  main, aside { overflow-y: auto; overscroll-behavior: contain; min-width: 0; }
  /* The feed runs edge to edge: dividers, tabs and the composer reach both column borders, text keeps the gutter. */
  .stream { --gutter: 26px; padding: 0 var(--gutter) 60px; }
  .stream > .tabs, .stream > :global(article), .stream > :global(.hero), .stream > :global(section.group) {
    margin-inline: calc(var(--gutter) * -1); padding-inline: var(--gutter);
  }
  aside { padding: 0 22px 32px; border-left: 1px solid var(--stroke); background: var(--panel); }
  .identity {
    position: relative; isolation: isolate; display: flex; align-items: center; gap: 18px;
    padding: 24px 26px 10px;
  }
  /* Ears, hats and wings reach up to 44% past the portrait; the scroll box would cut
     them at its top and left edge, so a header wearing one makes room. */
  .identity.reach { padding-top: max(24px, calc(var(--portrait) * .44 + 4px)); padding-left: max(26px, calc(var(--portrait) * .43 + 4px)); }
  .identity h2 { min-width: 0; line-height: 1.1; letter-spacing: -.025em; display: flex; align-items: center; gap: 10px; }
  /* Over the profile effect, which sits on the banner behind them. */
  .identity .portrait, .identity h2 { position: relative; }
  .hasBanner h2 :global(.look-gradient) { filter: drop-shadow(0 1px 4px #000a); }
  .hasBanner {
    /* Keep the 3:1 cover unless the portrait or a wrapped name needs more room. */
    width: 100%; min-height: clamp(128px, calc(var(--banner-width) / 3), 280px);
    padding-block: 18px; background: var(--panel); border-bottom: 1px solid var(--stroke);
  }
  .cover { position: absolute; inset: 0; width: 100%; height: 100%; overflow: hidden; cursor: zoom-in; }
  .cover::after { content: ''; position: absolute; inset: 0; background: linear-gradient(90deg, #08090cbe, #08090c70 42%, transparent 90%); }
  .hasBanner .portrait, .hasBanner h2 { position: relative; pointer-events: none; }
  .hasBanner .portrait { border-radius: 50%; box-shadow: 0 0 0 3px #ffffff24; }
  .hasBanner h2 { color: white; text-wrap: balance; text-shadow: 0 1px 6px #000a; }
  .join { justify-content: space-between; }
  .tabs { padding-block: 9px; border-bottom: 1px solid var(--stroke); }
  .profileTabs .ui-chip { white-space: nowrap; padding-inline: clamp(4px, 6vw - 15px, 10px); }
  .mobile { justify-content: center; }
  .toast, .fresh { width: fit-content; z-index: 1; }
  .toast { border: 1px solid var(--stroke); background: var(--rail); box-shadow: 0 4px 15px #0003; border-radius: 7px; padding: 9px 14px; }
  .fresh { position: sticky; margin: 0 auto; top: 8px; height: 0; }
  .fresh button { border-radius: 99px; margin-top: 8px; box-shadow: 0 3px 14px #0003; }
  .up { position: absolute; bottom: 14px; right: calc(clamp(280px, 25vw, 340px) + 22px); background: var(--rail); border-radius: 50%; height: 38px; width: 38px; box-shadow: 0 2px 8px #0003; }
  .narrow .up { right: 14px; }
  @media (max-width: 740px) {
    header { gap: 2px; padding: 0 8px; }
    .stream { --gutter: 15px; }
    h1 { display: none; }
    .drag { flex: 0; }
  }
  /* iPhone: a navigation bar with the title and a few bar buttons; search
     opens full width with Cancel. 16 pt side margins throughout. */
  :global(.phone) header { gap: 0; padding: 0 6px 0 16px; min-height: 50px; }
  :global(.phone) header:has(> .icon:first-child) { padding-left: 4px; }
  :global(.phone) header.searching { position: relative; z-index: 4; gap: 8px; padding: 0 8px 0 16px; }
  :global(.phone) h1 { display: flex; min-width: 0; white-space: nowrap; }
  :global(.phone) .drag { flex: 1; }
  .cancel { min-height: 44px; padding: 0 8px; color: var(--accent); font-size: 1.0625rem; }
  :global(.phone) .stream { --gutter: 16px; }
  :global(.phone) aside { padding: 0 16px 32px; border-left: 0; }
  :global(.phone) .identity { padding: 20px 16px 8px; }
  :global(.phone) .hasBanner { padding-block: 16px; }
  :global(.phone) .identity.reach { padding-top: max(20px, calc(var(--portrait) * .44 + 4px)); padding-left: max(16px, calc(var(--portrait) * .43 + 4px)); }
  /* The Community / Explore switch is a segmented control, as on iOS. */
  :global(.phone) .mobile { gap: 0; margin: 8px 16px; padding: 2px; border: 0; border-radius: 9px; background: var(--surface); }
  :global(.phone) .mobile button { flex: 1; min-height: 32px; padding: 0; border: 0; border-radius: 7px; font-size: 13px; }
  :global(.phone) .mobile button[aria-pressed=true] { background: var(--selected); box-shadow: 0 1px 3px #0003; }
  /* Toasts sit above the tab bar, clear of the navigation. */
  :global(.phone) .toast { position: absolute; bottom: 16px; left: 16px; right: 16px; margin: 0 auto; text-align: center; border-radius: 12px; padding: 10px 16px; z-index: 3; }
</style>
