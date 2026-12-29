<script lang="ts">
  import { useProfiles } from '../activity/profiles.ts';
  import UserLabel from '../messages/UserLabel.svelte';
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Blocks from '@lucide/svelte/icons/blocks';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import Gamepad from '@lucide/svelte/icons/gamepad-2';
  import Library from './Library.svelte';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import Share from '@lucide/svelte/icons/share-2';
  import ShareApp from './ShareApp.svelte';
  import { sharing } from '../collectables/share.ts';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { asset, issue, type Action, type AppsClient, type Installed, type Listing, type Said } from '../../services/apps.ts';

  let { menu, banner, client, exit }: {
    menu: Snippet; banner?: Snippet<[boolean?, boolean?]>; client: AppsClient; exit: () => void;
  } = $props();
  const { t, tr, format, settings } = display();
  const profiles = useProfiles();
  const scope = sharing();
  let passing = $state.raw<Listing>();
  // Where a page opened from a shared app's card goes back to.
  let origin: (() => void) | undefined;
  type Tab = 'My Apps' | 'Discover' | 'In development';
  type App = Installed | Listing;
  let tab = $state<Tab>('My Apps');
  let installed = $state.raw<Installed[]>([]);
  let listings = $state.raw<Listing[]>([]);
  let developer = $state(false);
  let libraryError = $state('');
  let storeError = $state('');
  let failure = $state('');
  let loading = $state(true);
  let fetching = $state(false);
  let fetched = false;
  // What the makers wrote, in the wallet's language, by the words themselves:
  // an edited description is asked for again. The original shows until then.
  let said = $state<Said>({});
  const asked = new Map<string, number>();
  const slot = (id: string, text: string) => settings.language + ' ' + id + ' ' + text;
  const spoken = (id: string, text: string) => (translating() && said[slot(id, text)]) || text;
  function translating() {
    try { return localStorage.getItem('translate') !== 'off'; } catch { return true; }
  }
  function due(id: string, text?: string) {
    if (!text || slot(id, text) in said || Date.now() - (asked.get(slot(id, text)) ?? 0) < 60_000) return false;
    asked.set(slot(id, text), Date.now());
    return true;
  }
  async function translate(apps: Listing[], about?: Listing) {
    if (!translating()) return;
    const lang = settings.language;
    const wanted = apps.filter(a => due(a.id, a.description)).slice(0, 100);
    const page = about && due(about.id, about.about) ? about : undefined;
    if (!wanted.length && !page) return;
    const names = new Map(wanted.map(a => [a.id, slot(a.id, a.description)]));
    const long = page && slot(page.id, page.about);
    try {
      const answer = await client.words(lang, [...names.keys()], page?.id);
      const found: Said = {};
      for (const [id, name] of names) if (id in answer.descriptions) found[name] = answer.descriptions[id]!;
      if (page && long && page.id in answer.about) found[long] = answer.about[page.id]!;
      said = { ...said, ...found };
    } catch { /* An older Market or host, or offline: the original stays. */ }
  }
  let pending = $state<{ kind: Action | 'folder'; id?: string }>();
  let detail = $state<string>();
  let confirming = $state(false);
  let editing = $state(false);
  let removing = $state<Installed>();
  let ordering = $state(false);
  let query = $state('');
  // Keep server IDs for filtering, even when the display language changes.
  const categoryLabels = ['Games', 'Entertainment', 'Tools', 'Finance', 'Social', 'Education'] as const;
  function categoryName(id: string) {
    const key = categoryLabels.find(label => label.toLowerCase() === id.toLowerCase());
    return key ? t(key) : id;
  }
  let category = $state('');
  let search = $state<HTMLInputElement>();
  let scroller = $state<HTMLDivElement>();
  let position = 0;
  let revision = 0;
  const mine = $derived(new Map(installed.map(a => [a.id, a])));
  const store = $derived(new Map(listings.map(a => [a.id, a])));
  const dev = $derived(developer || installed.some(a => a.dev));
  const tabs = $derived<Tab[]>(dev ? ['My Apps', 'Discover', 'In development'] : ['My Apps', 'Discover']);
  const discover = $derived(tab === 'Discover');
  const list = $derived<App[]>(discover ? listings : installed.filter(a => a.dev === (tab === 'In development')));
  const categories = $derived([...new Set(listings.map(a => a.category).filter(Boolean))].sort());
  const results = $derived(list.filter(a => {
    if (category && 'category' in a && a.category !== category) return false;
    const name = 'developer' in a ? a.developer?.name : '';
    return [a.name, a.description, spoken(a.id, a.description), name].join(' ').toLowerCase().includes(query.trim().toLowerCase());
  }));
  const library = $derived(results.filter((a): a is Installed => 'icon_data' in a));
  const selected = $derived(detail ? (discover ? store.get(detail) : mine.get(detail)) : undefined);
  const busy = $derived(loading || ordering || !!pending || (discover && fetching));
  $effect(() => {
    const apps = listings;
    const about = detail ? store.get(detail) : undefined;
    void settings.language;
    untrack(() => { void translate(apps); if (about) void translate([], about); });
  });
  const error = $derived(failure || libraryError || (discover ? storeError : ''));

  async function readLibrary() {
    const turn = ++revision;
    try {
      const value = await client.library();
      if (revision !== turn) return;
      installed = value.apps;
      if (removing && !mine.has(removing.id)) removing = undefined;
      if (!library.length) editing = false;
      developer = value.developer;
      libraryError = '';
      if (!dev && tab === 'In development') home();
      // A shared app's page waits for Discover.
      if (detail && !selected && !(discover && fetching)) detail = undefined;
    } catch (e) { if (revision === turn) libraryError = issue(e); }
    finally { if (revision === turn) loading = false; }
  }

  async function catalog() {
    if (fetching) return;
    fetching = true;
    storeError = '';
    try {
      listings = await client.discover();
      fetched = true;
      if (!categories.includes(category)) category = '';
    } catch (e) { storeError = issue(e); fetched = false; }
    finally { fetching = false; }
  }

  async function sync() {
    // A failed or offline sync must never prevent launching a local app.
    try { if (await client.sync()) await readLibrary(); } catch { /* Retry on refresh. */ }
  }

  async function move(from: string, to: string) {
    if (busy || !editing || removing || from === to) return;
    const visible = library.slice();
    const a = visible.findIndex(app => app.id === from);
    const b = visible.findIndex(app => app.id === to);
    if (a < 0 || b < 0) return;
    const previous = installed;
    const moved = new Set(visible.map(app => app.id));
    visible.splice(b, 0, ...visible.splice(a, 1));
    // Search results occupy only their original slots. Hidden apps keep theirs.
    let index = 0;
    installed = installed.map(app => moved.has(app.id) ? visible[index++]! : app);
    failure = '';
    ordering = true;
    try {
      await client.reorder(installed.map(app => app.id));
      void sync();
    } catch (error) {
      installed = previous;
      failure = issue(error);
    } finally { ordering = false; }
  }

  export async function refresh() {
    if (pending || ordering) return;
    loading = true;
    failure = '';
    if (discover || fetched) void catalog();
    await readLibrary();
    if (!libraryError) void sync();
  }
  onMount(() => { void refresh(); });

  function switchTo(next: Tab) {
    origin = undefined;
    editing = false;
    removing = undefined;
    tab = next;
    query = category = failure = '';
    detail = undefined;
    confirming = false;
    if (scroller) scroller.scrollTop = 0;
    if (next === 'Discover' && !fetched) void catalog();
  }
  export function home() { switchTo('My Apps'); }
  /** An app's page in Discover, from a card that shares it. `leave` goes back there. */
  export function show(id: string, leave: () => void) {
    switchTo('Discover');
    inspect(id);
    origin = leave;
  }
  function inspect(id: string) {
    origin = undefined;
    position = scroller?.scrollTop ?? 0;
    detail = id;
    failure = '';
    confirming = false;
    if (scroller) scroller.scrollTop = 0;
    if (!id.endsWith('_dev') && !fetched) void catalog();
  }
  async function back() {
    const leave = origin;
    origin = undefined;
    if (leave) { leave(); return; }
    detail = undefined;
    confirming = false;
    failure = '';
    await tick();
    if (scroller) scroller.scrollTop = position;
  }
  export function keyboard(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      if (removing) removing = undefined;
      else if (editing) editing = false;
      else if (confirming) confirming = false;
      else if (selected) void back();
      else if (query) query = '';
      else exit();
    } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k' && search) {
      event.preventDefault();
      search.focus();
    }
  }

  async function act(kind: Action | 'folder', id?: string) {
    if (pending || ordering) return;
    pending = { kind, id };
    failure = '';
    try {
      if (kind === 'folder') {
        const loaded = await client.folder();
        if (!loaded) return;
        await readLibrary();
        switchTo('In development');
        inspect(loaded);
      } else if (id) {
        await client.manage(kind, id);
        if (kind === 'open') return;
        if (kind === 'remove' && detail === id) await back();
        await readLibrary();
        if (!id.endsWith('_dev')) void sync();
      }
    } catch (e) { failure = issue(e); }
    finally { pending = undefined; confirming = false; removing = undefined; }
  }

  // Share the same request between a card and its detail page. Keep the
  // cache scoped to Apps, and let failed requests retry on the next visit.
  const images = new Map<string, Promise<string>>();
  function loadImage(node: HTMLImageElement, path: string) {
    const source = asset(path);
    if (!source) { node.closest('.shot')?.setAttribute('hidden', ''); return; }
    let active = true;
    async function load() {
      if (!source || !active) return;
      let pending = images.get(source.path);
      if (!pending) {
        pending = client.artwork(source.path);
        images.set(source.path, pending);
        if (images.size > 32) images.delete(images.keys().next().value!);
      }
      try {
        const data = await pending;
        if (active) node.src = data;
      } catch {
        // Older Live hosts can still use the public catalog URL.
        if (images.get(source.path) === pending) images.delete(source.path);
        if (active) node.src = source.url;
      }
      if (!active) return;
      try {
        await node.decode();
      } catch {
        if (!node.naturalWidth) {
          if (active) node.closest('.shot')?.setAttribute('hidden', '');
          return;
        }
      }
      if (active) node.dataset.ready = 'true';
    }
    const observer = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting)) return;
      observer.disconnect();
      void load();
    }, { rootMargin: '200px' });
    observer.observe(node);
    return { destroy() { active = false; observer.disconnect(); } };
  }
  const removal = (app: Installed) =>
    format(app.dev ? 'Remove {0}? Your folder will stay intact.' : 'Remove {0}? Local app data may be lost.', app.name);
  function permission(key: string) {
    switch (key) {
      case 'folder': return t('Read a folder you choose');
      case 'pet': return t('See your Oriens and their names');
      case 'leaderboard': return t('Post your scores');
      case 'pay': return t('Ask you to pay with Rays or ORN');
      case 'signIn': return t('Wallet sign-in · unavailable in this build');
      default: return key;
    }
  }
</script>

{#snippet artwork(path: string, alt = '')}
  {#key path}
    <img class="remote" {alt} use:loadImage={path} referrerpolicy="no-referrer" decoding="async"/>
  {/key}
{/snippet}

{#snippet icon(app: App)}
  {@const local = mine.get(app.id)?.icon_data}
  {@const remote = store.get(app.id)?.icon}
  <span class="art">
    <Blocks size={22}/>
    {#if local && (!discover || !remote)}
      <img alt="" src={local}/>
    {:else if remote}
      {@render artwork(remote)}
    {/if}
  </span>
{/snippet}

{#snippet actions(app: App, full = false)}
  {@const local = mine.get(app.id)}
  {@const offered = store.get(app.id)}
  {@const update = !!local && !!offered && local.version !== offered.version}
  {@const active = pending?.id === app.id}
  {#if !local || (update && (full || discover))}
    <button class="action primary" disabled={!!pending || !!libraryError || loading} onclick={() => act('add', app.id)}>
      {active && pending?.kind === 'add' ? t('Loading…') : update ? t('Update') : t('Add')}
    </button>
  {/if}
  {#if local && (!update || full || !discover)}
    <button class="action" disabled={!!pending} onclick={() => act('open', app.id)}>
      {active && pending?.kind === 'open' ? t('Loading…') : t('Open')}<ArrowUpRight size={14}/>
    </button>
  {/if}
{/snippet}

<div class="apps">
  <header data-tauri-drag-region>
    {@render menu()}
    {#if selected}<button class="icon" aria-label={t('Back')} onclick={back}><ArrowLeft size={16}/></button>{/if}
    <h1><Blocks size={17}/>{t('Apps')}</h1>
    <span class="drag" data-tauri-drag-region></span>
    {#if !banner}<button class="icon" aria-label={t('Refresh')} disabled={busy} onclick={refresh}><Refresh size={15}/></button>{/if}
    {@render banner?.(busy, true)}
  </header>
  <div class="body">
    <nav aria-label={t('Apps')}>
      {#each tabs as section}
        <button aria-pressed={tab === section} onclick={() => switchTo(section)}>{t(section)}</button>
      {/each}
      <span class="grow"></span>
      {#if editing}
        {#if removing}
          {@const app = removing}
          <span class="question">{removal(app)}</span>
          <button class="action" disabled={busy} onclick={() => removing = undefined}>{t('Cancel')}</button>
          <button class="action danger" disabled={busy} onclick={() => act('remove', app.id)}>{t('Remove')}</button>
        {:else}
          <span class="question">{t('Drag an app to move it.')}</span>
          <button class="action primary" onclick={() => editing = false}>{t('Done')}</button>
        {/if}
      {:else if !selected && tab === 'In development' && developer}
        <button class="action" disabled={!!pending} onclick={() => act('folder')}><FolderOpen size={15}/>{t('Load a folder')}</button>
      {:else if !selected && (discover || list.length > 6 || query)}
        <label class="search"><Search size={15}/><input bind:this={search} bind:value={query} placeholder={t('Search apps')} aria-label={t('Search apps')}/>
          {#if query}<button class="icon" aria-label={t('Close')} onclick={() => query = ''}><X size={13}/></button>{/if}
        </label>
      {/if}
    </nav>
    {#if error}
      <div class="notice" role="alert">
        <span class="grow">{tr(error)}</span>
        {#if failure}<button class="icon" aria-label={t('Close')} onclick={() => failure = ''}><X size={15}/></button>
        {:else}<button class="action" disabled={busy} onclick={refresh}>{t('Try again')}</button>{/if}
      </div>
    {/if}
    <div class="scroll" bind:this={scroller}>
      {#if selected}
        {@const app = selected}
        {@const local = mine.get(app.id)}
        {@const listing = store.get(app.id)}
        <article>
          <div class="summary">
            {@render icon(app)}
            <div class="grow">
              <h2>{app.name}</h2>
              <p class="meta chip-row">
                {#if listing?.developer}
                  {@const developer = listing.developer}
                  <UserLabel person={{ name: developer.name, picture: developer.picture?.replace('/api/market/images/', '') }} load={profiles().picture} size={20}/>
                {:else}{local?.dev ? t('In development') : t('Apps')}{/if}
                {#if app.version}<span class="ui-chip">v{app.version}</span>{/if}
                {#if listing?.category}<span class="category ui-chip">{categoryName(listing.category)}</span>{/if}
              </p>
            </div>
            {#if listing && !local?.dev && scope?.viewer && scope.send}<button class="action" onclick={() => passing = listing}><Share size={14}/>{t('Share')}</button>{/if}
            {@render actions(app, true)}
          </div>
          {#if listing?.screenshots?.length}
            <div class="shots" aria-label={t('Screenshots')}>
              {#each listing.screenshots as shot, i}
                {#key shot}
                  <div class="shot">{@render artwork(shot, app.name + ' ' + (i + 1))}</div>
                {/key}
              {/each}
            </div>
          {/if}
          <div class="details">
            <div>
              <h3>{t('About')}</h3>
              <p class="about">{listing?.about ? spoken(app.id, listing.about) : app.description ? spoken(app.id, app.description) : app.name}</p>
              {#if app.bestWithController}<p class="controller"><Gamepad size={16}/>{t('Best with controller')}</p>{/if}
            </div>
            <div class="access">
              {#if listing && local && listing.version !== local.version}
                <h3>{t('Update')}</h3><p>v{local.version} → v{listing.version}</p>
              {/if}
              <h3>{t('Permissions')}</h3>
              {#each app.permissions as key}<p>{permission(key)}</p>{:else}<p>{t('None requested')}</p>{/each}
              {#if app.servers.length}
                <h3>{t('Servers')}</h3>
                {#each app.servers as server}<p>{server}</p>{/each}
              {/if}
              {#if local}
                <div class="remove">
                  {#if confirming}
                    <p>{removal(local)}</p>
                    <button class="action" disabled={!!pending} onclick={() => confirming = false}>{t('Cancel')}</button>
                    <button class="action" disabled={!!pending} onclick={() => act('remove', app.id)}>{t('Remove')}</button>
                  {:else}
                    <button class="action" disabled={!!pending} onclick={() => confirming = true}>{t('Remove')}</button>
                  {/if}
                </div>
              {/if}
            </div>
          </div>
        </article>
      {:else}
        {#if discover && categories.length > 1}
          <div class="filters">
            {#each ['', ...categories] as value}
              <button class="category ui-chip" aria-pressed={category === value} onclick={() => category = value}>{value ? categoryName(value) : t('All')}</button>
            {/each}
          </div>
        {/if}
        {#if library.length}
          <Library apps={library} bind:editing busy={busy || !!removing} {move} {inspect}
            launch={id => act('open', id)} remove={app => removing = app}/>
        {:else if results.length}
          <div class="grid catalog">
            {#each results as app (app.id)}
              <div class="item">
                {#if discover && 'screenshots' in app}
                  <div class="cover" aria-hidden="true">
                    <Blocks size={32}/>
                    {#if app.screenshots?.[0]}{@render artwork(app.screenshots[0])}{/if}
                  </div>
                {/if}
                <button class="identity" aria-label={t('About') + ' ' + app.name} onclick={() => inspect(app.id)}>
                  {@render icon(app)}
                  <span class="grow">
                    <strong>{app.name}</strong>
                    <span class="description">{spoken(app.id, app.description)}</span>
                  </span>
                </button>
                {@render actions(app)}
              </div>
            {/each}
          </div>
        {:else if busy}
          <div class="empty" role="status">{t('Loading…')}</div>
        {:else if !error}
          <div class="empty">
            {#if query || category}{t('No results')}
            {:else if discover}{t("No apps yet. They'll show here as they arrive.")}
            {:else if tab === 'My Apps'}
              <Blocks size={28}/>
              <p>{t('Apps you add will appear here.')}</p>
              <button class="action" onclick={() => switchTo('Discover')}>{t('Explore Discover')}</button>
            {:else}
              <FolderOpen size={26}/>
              <p>{t('Load a project folder with index.html and orien-app.json.')}</p>
            {/if}
          </div>
        {/if}
      {/if}
    </div>
  </div>
</div>

{#if passing}<ShareApp app={passing} close={() => passing = undefined}/>{/if}

<style>
  .apps, .body { display: flex; flex-direction: column; min-height: 0; height: 100%; }
  header, h1, nav, .search, .filters, .item, .identity, .summary, .controller, .notice {
    display: flex; align-items: center; gap: 8px;
  }
  header { flex: none; height: 50px; padding: 0 20px 0 var(--traffic, 26px); border-bottom: 1px solid var(--stroke); }
  h1 { font-size: 13px; font-weight: 540; }
  .drag { flex: 1; align-self: stretch; }
  .body { margin-left: var(--inset, 0px); flex: 1; --pad: clamp(22px, 2.6vw, 40px); }
  .grow { flex: 1; min-width: 0; }
  nav { flex: none; height: 56px; padding: 0 var(--pad); gap: 21px; border-bottom: 1px solid var(--stroke); }
  nav > button:not(.action) { height: 100%; font-size: 13px; font-weight: 520; padding: 2px 1px 0; color: var(--dim); border-bottom: 2px solid transparent; }
  nav > button[aria-pressed=true] { color: var(--ink); border-color: var(--accent); }
  nav > button:hover, .filters button:hover, .identity:hover strong { color: var(--accent); }
  .apps button:focus-visible { box-shadow: inset 0 0 0 1px var(--accent); }
  .search { width: clamp(160px, 17vw, 260px); min-height: 31px; color: var(--dim); border: 1px solid var(--stroke); border-radius: 6px; padding-left: 9px; }
  .search input { color: var(--ink); font-size: 12.5px; flex: 1; min-width: 0; }
  .search input::placeholder { color: var(--dim); }
  .search .icon { min-height: 28px; }
  .notice { padding: 9px var(--pad); background: var(--surface); font-size: 13px; }
  .scroll { flex: 1; min-height: 0; overflow: auto; padding: 0 var(--pad) 36px; }
  .empty { height: 75%; text-align: center; }
  .filters { padding: 18px 0 2px; gap: 6px; flex-wrap: wrap; color: var(--dim); font-size: 12.5px; }
  .filters [aria-pressed=true] { color: var(--ink); font-weight: 550; }
  .question { color: var(--quiet); font-size: 12.5px; overflow-wrap: anywhere; }
  .danger { background: #c9393d; color: white; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 330px), 1fr)); column-gap: clamp(24px, 3vw, 56px); }
  .item { min-width: 0; min-height: 96px; border-bottom: 1px solid var(--divider); }
  .identity { text-align: left; flex: 1; gap: 14px; min-width: 0; padding: 14px 0; }
  .art { display: grid; place-items: center; width: 54px; height: 54px; flex: none; border-radius: 12px; overflow: hidden; position: relative; background: var(--surface); color: var(--dim); }
  /* WKWebView paints a broken-image outline even before lazy images get a src. */
  .remote { opacity: 0; color: transparent; transition: opacity .2s ease; }
  .remote:global([data-ready]) { opacity: 1; }
  @media (prefers-reduced-motion: reduce) { .remote { transition: none; } }
  .art img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; background: var(--panel); }
  strong { display: block; }
  strong { font-size: 14px; font-weight: 550; }
  .meta { font-size: 12px; color: var(--dim); margin-top: 4px; }
  .catalog { grid-template-columns: repeat(auto-fill, minmax(min(100%, 320px), 1fr)); gap: 18px; padding-top: 18px; }
  .catalog .item {
    position: relative; display: grid; grid-template-columns: minmax(0, 1fr) auto;
    grid-template-rows: auto 1fr; gap: 0 12px; overflow: hidden;
    border: 1px solid var(--stroke); border-radius: 12px; background: var(--panel);
  }
  .cover {
    grid-column: 1 / -1; position: relative; display: grid; place-items: center; width: 100%; aspect-ratio: 16 / 9;
    border-bottom: 1px solid var(--stroke); background: var(--surface); color: var(--dim);
  }
  .cover img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; background: var(--surface); }
  .catalog .identity { padding: 16px 0 16px 16px; gap: 12px; }
  .catalog .identity::after { content: ''; position: absolute; inset: 0; border-radius: 11px; }
  .catalog .identity:focus-visible { box-shadow: none; }
  .catalog .identity:focus-visible::after { box-shadow: inset 0 0 0 2px var(--accent); }
  .catalog .action { position: relative; margin-right: 16px; }
  .catalog strong { font-size: 15px; line-height: 1.3; }
  .description { display: block; margin-top: 4px; color: var(--dim); font-size: 12.5px; line-height: 1.4; }
  .primary { color: var(--background); background: var(--ink); border-color: transparent; min-width: 64px; }
  .primary:enabled:hover { color: var(--background); background: var(--quiet); }
  .summary { gap: 12px; padding: 30px 0; }
  .summary .art { width: 82px; height: 82px; border-radius: 18px; margin-right: 6px; }
  h2 { font-size: 22px; font-weight: 590; letter-spacing: -.025em; }
  h3 { font-size: 14px; font-weight: 550; margin: 0 0 10px; }
  .shots { display: flex; overflow-x: auto; gap: 14px; margin-bottom: 26px; scroll-snap-type: x proximity; }
  .shot {
    position: relative; flex: none; width: min(100%, clamp(329px, 51.56vh, 604px)); aspect-ratio: 16 / 9;
    border-radius: 9px; scroll-snap-align: start; overflow: hidden; background: var(--surface);
  }
  .shot img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; background: var(--panel); }
  .details { display: grid; grid-template-columns: minmax(0, 1fr) minmax(230px, 30%); gap: 7%; padding-top: 24px; border-top: 1px solid var(--stroke); margin-inline: calc(var(--pad) * -1); padding-inline: var(--pad); }
  article p { color: var(--quiet); font-size: 13px; line-height: 1.6; }
  .about { white-space: pre-line; max-width: 78ch; }
  .controller { margin-top: 18px; }
  .access p { font-size: 12.5px; }
  .access h3:not(:first-child), .remove { margin-top: 24px; }
  .remove p { margin: 0 0 10px; }
  .remove button { margin-right: 5px; }
  @media(max-width: 800px) {
    nav { gap: 11px; }
    .details { grid-template-columns: 1fr; gap: 24px; }
    .summary { flex-wrap: wrap; }
  }
</style>
