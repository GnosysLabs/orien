<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import Stamp from '@lucide/svelte/icons/stamp';
  import Imprint from './Imprint.svelte';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import StampCreator from './StampCreator.svelte';
  import StampExchange from './StampExchange.svelte';
  import PersonalSeal from './PersonalSeal.svelte';
  import ExchangeRecord from './ExchangeRecord.svelte';
  import { region, type Encounter, type Journal, type StampChange } from './exchange.ts';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import { inks, regionNames, readDesign, validDesign, type Design } from './personal.ts';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import X from '@lucide/svelte/icons/x';
  import Book from '@lucide/svelte/icons/book-open';
  import Modal from '../../components/Modal.svelte';
  import Mark from '../../components/Mark.svelte';
  import IdentityPage from './IdentityPage.svelte';
  import { setupRobots } from '../../services/robots.ts';
  import type { Identity } from '../account/account.svelte.ts';
  import AchievementSeal from './AchievementSeal.svelte';
  import StampRegister from './StampRegister.svelte';
  import { dateFormatter, type ProgressText, achievements, arrange, discoveryRegister, lifeRegister, makerRegister, orienverseRegister } from './achievements.ts';
  import { bindingFor, bindings, covers, stampActivity } from './context.ts';
  import Cover from './Cover.svelte';
  import { problem, type CommunityClient, type Person } from '../../services/community.ts';

  const { t, format, tr, settings } = display();

  let { name, viewer, identity, member, client, phone = false, exchange = false, stamp: requested, viewProfile, close }: {
    identity?: Identity | null; phone?: boolean;
    name: string; viewer?: number; member?: Person; client?: CommunityClient; exchange?: boolean; stamp?: string; viewProfile?(name: string): void; close(): void;
  } = $props();
  onDestroy(setupRobots());

  // The host remounts this view on account changes. Never render my history in another member's book.
  const activity = stampActivity();
  let strike = $state<string>();
  let ownBook = $state(false);
  const profileMember = $derived(ownBook ? undefined : member);
  const visitor = $derived(profileMember && profileMember.id !== viewer ? profileMember.name : undefined);
  const localDesign = untrack(() => viewer ? readDesign(viewer) : undefined);
  let journal = $state.raw<Journal>();
  const personal = $derived(journal?.settings?.design ?? localDesign);
  const published = $derived(visitor ? profileMember?.passportPages : undefined);
  function isPrivateRecord(item: Pick<Encounter, 'time' | 'theirs'>): item is Encounter {
    return 'mine' in item && 'profile' in item;
  }
  const history = $derived(visitor
    ? (published?.received ?? []).filter(({ stamp }) => validDesign(stamp.design)).map(({ stamp, day }, i) => ({
        time: day * 1000, theirs: { ...stamp, key: 'received:' + i, note: '' },
      }))
    : journal?.history ?? []);
  const incoming = $derived(journal?.requests.filter(r => r.incoming).length ?? 0);
  let exchanging = $state(untrack(() => exchange));
  let pressed = $state(false);
  let failure = $state('');
  let writing = $state(false);
  let revision = 0;
  async function sync(change?: StampChange): Promise<Journal | undefined> {
    if (!client || !viewer || writing) return;
    const version = ++revision;
    if (change) {
      writing = true;
      failure = '';
    }
    try {
      const result = await client.request(viewer, { kind: 'passport', change });
      if (version !== revision) return;
      if (result.viewer !== viewer) throw 'account-changed';
      if (result.settings) {
        if (result.settings.design && !validDesign(result.settings.design)) throw 'invalid';
        if (profileMember?.id === viewer) covers.set(viewer, bindingFor(result.settings.cover));
      }
      failure = '';
      journal = result;
      activity?.receive({ ...result, count: result.requests.filter(r => r.incoming).length });
      if (current >= book.length) goTo(0);
      return result;
    } catch (err) {
      if (version !== revision) return;
      if (err === 'signed-out' || err === 'account-changed') {
        goTo(0);
        journal = undefined;
        failure = 'Sign in again to see your stamp swaps.';
      } else if (/unknown variant|invalid args/i.test(String(err))) {
        failure = 'Open the updated wallet to swap stamps.';
      } else if (err === 'stamp-pause') {
        failure = 'This swap is already pending or on a cooldown.';
      } else if (err === 'stamp-stale' && (change?.action === 'save_design' || change?.action === 'cover')) {
        // Keep the open draft. Re-read first, then require a deliberate retry.
        writing = false;
        const latest = await sync();
        if (latest?.settings && revision === version + 1) {
          editorRevision = latest.settings.revision;
          failure = change.action === 'cover'
            ? 'Your passport changed on another device. Choose your cover again.'
            : 'Your passport changed on another device. Save again to replace that stamp or cancel to keep it.';
        }
      } else if (err === 'stamp-stale') {
        failure = 'That request is no longer pending.';
      } else if (err === 'declined') {
        failure = 'This member isn’t taking stamp requests right now.';
      } else if (err === 'slow-down') {
        failure = 'You can send up to 20 requests in 24 hours. Try again later.';
      } else if (err === 'checks-down') {
        failure = 'Stamp checks are temporarily unavailable. Nothing was sent.';
      } else {
        failure = change ? problem(err) : 'Couldn’t load stamp swaps. Check your connection and try again.';
      }
    } finally {
      if (version === revision && change) writing = false;
    }
  }
  function startExchange() {
    strike = undefined;
    zoom = false;
    exchanging = true;
    void sync();
  }
  function showEncounter(index: number, fresh = false) {
    if (visitor) {
      ownBook = true;
      void loadProfile();
    }
    exchanging = false;
    goTo(firstEncounter + 2 * Math.floor(index / 9) + 1);
    selected = index % 9;
    pressed = fresh;
  }
  function dismissExchange() {
    if (writing) return;
    exchanging = false;
    if (exchange && !ownBook) close();
  }
  let editing = $state(false);
  let editorRevision = 0;
  function editStamp() {
    if (writing || !journal?.settings) return;
    editorRevision = journal.settings.revision;
    failure = '';
    strike = undefined;
    editing = true;
  }
  let stampButton = $state<HTMLButtonElement>();
  function back() {
    if (writing) return;
    editing = false;
    failure = '';
    void tick().then(() => stampButton?.focus({ preventScroll: true }));
  }
  async function openJournal() {
    const result = await sync();
    // Older designs are private to the device. Only report that a saved
    // design exists, with no invented creation date or unshared artwork.
    if (personal && result?.discoveries && result.discoveries.awards.signature === undefined) {
      await sync({ action: 'saved_seal', existing: true });
    }
  }
  async function applyStamp(design: Design) {
    if (!journal?.settings || writing) return;
    const result = await sync({ action: 'save_design', design, revision: editorRevision, existing: !!personal, publish: true });
    if (!result?.settings?.design) return;
    if (result.unreadStamps?.includes('signature')) showAward('signature');
    else goTo(0);
    back();
  }
  function chooseCover(cover: string) {
    if (!journal?.settings || writing || cover === journal.settings.cover) return;
    void sync({ action: 'cover', cover, revision: journal.settings.revision });
  }
  let loaded = $state.raw<Person>();
  let failed = $state(false);
  const person = $derived(visitor ? profileMember : loaded ?? profileMember);
  const publicStamp = $derived(validDesign(person?.passportStamp ?? null) ? person?.passportStamp : undefined);
  const earned = $derived(person ? achievements(person, visitor ? published?.achievements : journal?.achievements) : []);
  const hasProfile = $derived(!!profileMember || !!viewer);
  const privateBook = $derived(!!viewer && !visitor);
  // A direct swap needs the journal too. It determines which form to show.
  let opening = $state(untrack(() => !!viewer && !!client && (!visitor || exchange)));
  const portrait = $derived(identity?.src && identity.id === person?.id && identity.picture === person.picture
    ? identity.src : undefined);
  const fresh = $derived(privateBook ? activity?.forViewer(viewer) ?? [] : []);
  const regions = $derived(regionNames(settings.language));
  const dates = $derived(dateFormatter(settings.language));
  const day = (seconds: number) => dates.format(seconds * 1000).toLocaleUpperCase(settings.language);
  const progress: ProgressText = (value, goal, unit) => settings.language === 'en'
    ? value + ' / ' + goal + ' ' + unit.toLowerCase()
    : tr(unit) + ' · ' + value + '/' + goal;
  const registers = $derived(published ? [
    lifeRegister(published.awards),
    makerRegister(published),
    discoveryRegister(published),
    orienverseRegister(published),
  ] : privateBook ? [
    lifeRegister(journal?.life),
    makerRegister(journal?.makers, person?.created, progress, time => format('Available from {0}', day(time))),
    discoveryRegister(journal?.discoveries, progress),
    orienverseRegister(journal?.orienverse, progress),
  ] : []);
  const firstEncounter = $derived((hasProfile ? 2 : 0) + registers.length * 2);
  const sheets = $derived.by(() => {
    return Array.from({length: Math.ceil(history.length / 9)}, (_, i) => {
      const entries = history.slice(i * 9, i * 9 + 9);
      return [
        { kind: 'record' as const, title: 'Swap record', sheet: i, entries },
        { kind: 'encounters' as const, title: 'Encounters', sheet: i, entries,
          stamps: arrange(entries.map(item => item.theirs)) },
      ];
    }).flat();
  });
  const indexPage = $derived(firstEncounter + sheets.length);
  const book = $derived([
    ...(hasProfile ? [
      { kind: 'member' as const, title: 'Membership' },
      { kind: 'earned' as const, title: 'Achievements', stamps: earned },
    ] : []),
    ...registers.flatMap(series => [
      { kind: 'register' as const, title: 'Stamp register', series },
      { kind: 'collection' as const, title: series.title, series },
    ]),
    ...sheets,
    ...(registers.length ? [{ kind: 'index' as const, title: 'Stamp index' }] : []),
  ]);
  let current = $state(0);
  let selected = $state(0);
  let cover = $state(false);
  let compact = $state(false);
  let reverse = $state(false);
  let zoom = $state(false);
  const count = $derived(compact ? 1 : 2);
  const start = $derived(current - current % count);
  const visible = $derived(book.slice(start, start + count));
  const active = $derived.by(() => {
    const page = book[current] ?? book[0]!;
    return !compact && page.kind === 'member' ? book[1]! : page;
  });
  const encounter = $derived(active.kind === 'encounters' || active.kind === 'record' ? active.entries[selected] : undefined);
  const impression = $derived(encounter?.theirs);
  const currentSeries = $derived('series' in active ? active.series : undefined);
  const registerEntry = $derived(currentSeries?.loaded ? currentSeries.entries[selected] : undefined);
  const achievement = $derived(registerEntry ?? (active.kind === 'earned' ? active.stamps[selected] : undefined));
  // Page turns select an entry for the desktop sidebar. Only a tap opens the phone sheet.
  let detailTrigger = $state<HTMLButtonElement>();
  let detailClose = $state<HTMLButtonElement>();
  const showingDetails = $derived(!!detailTrigger && !!(achievement || impression));
  function selectStamp(leaf: number, index: number, button: HTMLButtonElement) {
    current = leaf;
    selected = index;
    zoom = false;
    if (!phone) return;
    detailTrigger = button;
    void tick().then(() => detailClose?.focus({ preventScroll: true }));
  }
  function dismissDetails() {
    const button = detailTrigger;
    detailTrigger = undefined;
    zoom = false;
    void tick().then(() => button?.focus({ preventScroll: true }));
  }
  const owner = $derived(visitor || name);
  const binding = $derived(bindingFor((!visitor && journal?.settings?.cover) || person?.passportCover));
  const number = (n: number) => String(n + 1).padStart(2, '0');
  let touch: Touch | undefined;
  async function loadProfile(refresh = false) {
    if (!viewer || !client || visitor || (profileMember && !refresh)) return;
    failed = false;
    try {
      const profile = await client.request(viewer, { kind: 'profile', name });
      if (profile.account.id !== viewer) throw new Error('Account changed');
      loaded = profile.account;
    } catch { failed = true; }
  }
  function locationOf(key: string) {
    for (const [page, leaf] of book.entries()) {
      if (leaf.kind === 'earned') {
        const index = leaf.stamps.findIndex(item => item.key === key);
        if (index >= 0) return { page, index };
      } else if (leaf.kind === 'collection') {
        const entry = leaf.series.stamps.find(item => item.key === key);
        if (entry) return { page, index: entry.index };
      }
    }
  }
  function showAward(key: string) {
    if (!privateBook) return;
    const spot = locationOf(key);
    if (!spot) return;
    goTo(spot.page, { key, ...spot });
  }
  async function openAward(key: string) {
    if (!locationOf(key)) {
      // A new stamp can arrive while the book is already open.
      await Promise.all([sync(), loadProfile(true)]);
    }
    showAward(key);
  }
  function finishAward(key: string) {
    if (strike !== key) return;
    strike = undefined;
    if (viewer && client && privateBook && !editing && !exchanging && !cover && !zoom && !document.hidden) void activity?.viewed(client, viewer, key);
  }
  function goTo(page: number, award?: { key: string; page: number; index: number }) {
    if (page < 0 || page >= book.length) return;
    if (detailTrigger) dismissDetails();
    const previous = book[current];
    const target = book[page]!;
    // Keep the selected stamp when turning to its notes in the single-page layout.
    if ('sheet' in target) {
      if (!previous || !('sheet' in previous) || previous.sheet !== target.sheet) selected = target.entries.length - 1;
    } else if ('series' in target) {
      if (currentSeries !== target.series) selected = target.series.stamps[0]?.index ?? 0;
    } else selected = 0;
    reverse = page < current;
    current = page;
    pressed = zoom = cover = false;
    strike = undefined;
    // A manual turn can reveal a new seal on either leaf of a spread.
    // Keep the original turn direction even when selecting the right leaf.
    if (privateBook && !award) {
      for (const { key } of fresh) {
        const spot = locationOf(key);
        if (spot && spot.page >= start && spot.page < start + count) {
          award = { key, ...spot };
          break;
        }
      }
    }
    if (award) {
      current = award.page;
      selected = award.index;
      strike = award.key;
    }
  }
  function turn(direction: number) {
    goTo(start + count * direction);
  }
  function flip(_node: Element, { side, enter }: { side: number; enter: boolean }) {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return { duration: 0 };
    // Only the top sheet moves. The two animations can start a frame apart,
    // so keep the whole page underneath visible throughout the turn.
    if (compact) {
      const top = enter === reverse;
      return {
        duration: 240,
        easing: cubicOut,
        css: (t: number) => top
          ? `z-index:2;transform:translate3d(${(t - 1) * 100}%,0,0);box-shadow:4px 0 12px #39291138`
          : 'z-index:1'
      };
    }
    // On a two-page spread both sides of the leaf turn around the spine.
    const left = side === 0;
    const turns = left === (enter !== reverse);
    const angle = left ? 90 : -90;
    return {
      duration: 340,
      css: (t: number) => {
        if (!turns) return `z-index:${enter ? 1 : 2}`;
        const rotation = angle * (1 - Math.max(0, t * 2 - 1));
        return `z-index:3;transform-origin:${left ? 'right' : 'left'} center;
          transform:perspective(1100px) rotateY(${rotation}deg);
          opacity:${t <= .5 ? 0 : 1};filter:brightness(${.64 + .36*t})`;
      }
    };
  }
  function swipe(event: TouchEvent) {
    const end = event.changedTouches[0];
    if (end && touch) {
      const dx = end.clientX - touch.clientX;
      if (Math.abs(dx) > 46 && Math.abs(dx) > 1.5 * Math.abs(end.clientY - touch.clientY)) turn(dx < 0 ? 1 : -1);
    }
    touch = undefined;
  }
  onMount(() => {
    const award = requested;
    void Promise.all([!visitor || exchanging ? openJournal() : undefined, loadProfile(!!award)]).then(() => {
      if (!visitor && !exchanging && !editing && award && journal && current === 0) showAward(award);
      opening = false;
    });
    const query = matchMedia('(max-width: 690px)');
    function resize() { compact = query.matches; }
    resize();
    function keyboard(event: KeyboardEvent) {
      if (opening || editing || exchanging || showingDetails || event.metaKey || event.altKey || event.ctrlKey || cover || event.target instanceof HTMLSelectElement) return;
      if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
        event.preventDefault();
        event.stopPropagation();
        turn(event.key === 'ArrowRight' ? 1 : -1);
      }
    }
    function refreshSettings() {
      if (!opening && privateBook && !writing && !editing && !exchanging && !failure) void sync();
    }
    window.addEventListener('focus', refreshSettings);
    query.addEventListener('change', resize);
    document.addEventListener('keydown', keyboard, true);
    return () => {
      revision++;
      window.removeEventListener('focus', refreshSettings);
      query.removeEventListener('change', resize);
      document.removeEventListener('keydown', keyboard, true);
    };
  });
</script>

<Modal bare size="fit" title={exchanging ? t('Swap stamps') : editing ? t('Personal stamp') : t('Passport')} z={24}
  preparing={opening ? (exchanging ? t('Opening swap…') : t('Opening passport…')) : undefined}
  close={exchanging ? dismissExchange : editing ? back : showingDetails ? dismissDetails : close}>
  {#if exchanging}
    {#if viewer && client}
      <StampExchange {viewer} {client} {name} {personal} {journal} {sync} failure={tr(failure)} {writing}
        partner={visitor ? member : undefined} close={dismissExchange} revisit={showEncounter}/>
    {:else}
      <div lang={settings.language} class="reader"><p>{t('Sign in to Orien Network to swap stamps.')}</p><button class="action" onclick={dismissExchange}>{t('Close')}</button></div>
    {/if}
  {:else if !hasProfile}
    <div lang={settings.language} class="reader"><p>{t('Sign in to Orien Network to open your passport.')}</p><button class="action" onclick={close}>{t('Close')}</button></div>
  {:else if editing}
    <StampCreator {name} saved={personal} {back} {writing} failure={tr(failure)} apply={applyStamp}/>
  {:else}
  <div lang={settings.language} class="reader" class:reading={!cover} style:--leather={binding.color} inert={showingDetails}>
    <div class="toolbar">
      <div class="owner">
        <div class="title">{format('{0}’s passport', owner)}</div>
        {#if fresh.length && !cover}
          <button class="new-stamp" disabled={writing || !!strike} onclick={() => openAward(fresh[0]!.key)}>
            <Stamp size={13}/>{fresh.length === 1 ? t('New stamp') : format('{0} new stamps', fresh.length)} · {tr(fresh[0]!.title)}<ChevronRight size={13}/>
          </button>
        {:else}
        <div class="sub">{currentSeries ? tr(currentSeries.title) + ' · ' + currentSeries.tally : failure && !visitor ? t('Passport sync unavailable') : encounter ? t('Personal swap') : active.kind === 'index' ? t('Stamp index') : t('Profile stamps')}</div>
        {/if}
      </div>
      {#if !visitor}
        <div class="actions">
          <button class="action" bind:this={stampButton} disabled={!journal?.settings || writing} onclick={editStamp}>
            <Stamp size={15}/>{t('My stamp')}
          </button>
          {#if viewer && client}
            <button class="action" disabled={writing} onclick={startExchange}><ArrowLeftRight size={15}/>{t('Swap')}{incoming ? ' · ' + incoming : ''}</button>
          {/if}
        </div>
      {/if}
      <button class="icon" aria-label={t('Close passport')} onclick={close}><X size={18}/></button>
    </div>
    {#if privateBook && failure}
      <div class="notice" role="alert">{tr(failure)} <button class="text" onclick={() => openJournal()}>{t('Refresh')}</button></div>
    {:else if privateBook && !cover && start === 0 && localDesign && journal?.settings && !journal.settings.design}
      <div class="notice">{t('Your stamp is on this device. To sync it, open My stamp and choose Save stamp.')}</div>
    {/if}
    {#if cover}
      <div class="bindings">
        <Cover name={owner} color={binding.color} fresh={fresh.length} open={() => fresh[0] ? openAward(fresh[0].key) : cover = false}/>
        {#if privateBook}
        <div class="swatches" aria-label={t('Cover colour')}>
          {#each bindings as b}
            <button style:--tone={b.color} aria-label={tr(b.name)} title={tr(b.name)} aria-pressed={binding.color === b.color} disabled={!journal?.settings || writing} onclick={() => chooseCover(b.name)}></button>
          {/each}
        </div>
        <div class="sub" role="status">{writing ? t('Saving…') : t('Cover colour appears on your profile.')}</div>
        {/if}
        <button class="action" onclick={() => fresh[0] ? openAward(fresh[0].key) : cover = false}><Book size={15}/>{t('Open passport')}</button>
      </div>
    {:else}
      <div class="book" role="group" aria-label={t('Passport pages')} class:compact
        ontouchstart={e => touch = e.touches.length === 1 ? e.touches[0] : undefined}
        ontouchcancel={() => touch = undefined} ontouchend={swipe}>
        <div class="spread">
          {#each visible as page, k ('sheet' in page ? page.kind + page.sheet : 'series' in page ? page.kind + page.series.title : page.title)}
            {@const leaf = start + k}
            <section class="paper" class:right={k === 1} aria-label={tr(page.title)} in:flip={{side:k, enter:true}} out:flip={{side:k, enter:false}}>
              <svg class="print" viewBox="0 0 300 345" preserveAspectRatio="none" fill="none" aria-hidden="true">
                <g stroke="#498788" stroke-opacity=".18" stroke-width=".6">
                  {#each Array(66) as _, i}
                    <path d="M-20 {12+i*5}q90 {65*Math.sin(i*.14)} 170 0t170 0"/>
                  {/each}
                </g>
                <g stroke="#bc8542" stroke-opacity=".2" stroke-width=".6">
                  {#each Array(28) as _, i}
                    <path d="M-10 {207+i*3} Q150 {75 - i*4} 310 {207+i*3}"/>
                  {/each}
                </g>
              </svg>
              <div class="watermark" aria-hidden="true"></div>
              {#if page.kind !== 'member'}
                <div class="heading">{tr(page.title)}<Mark size={18}/></div>
                <div class="folio"><span>{t('Vol. I')} &nbsp; ✦ &nbsp; {'series' in page ? tr(page.series.title) : page.kind === 'earned' ? 'Orien Network' : 'sheet' in page ? t('Personal swap') : t('Index')}</span><span>{number(leaf)}</span></div>
              {/if}
              {#if page.kind === 'member'}
                <IdentityPage {person} {portrait} name={owner} load={client?.picture} design={visitor ? publicStamp : personal ?? publicStamp}/>
              {:else if page.kind === 'index'}
                <nav aria-label={t('Stamp index')}>
                  {#if registers.length}
                    <button class="journal" onclick={() => goTo(1)}>{t('Milestones')}<span></span>02</button>
                    {#each registers as series, i}
                      {@const leafIndex = 2 + i * 2}
                      <button class="journal" onclick={() => goTo(leafIndex)}>{tr(series.title)} · {series.tally}<span></span>{number(leafIndex)}</button>
                    {/each}
                  {/if}
                  {#if sheets.length}
                    <button class="journal" onclick={() => visitor ? goTo(indexPage - 1) : showEncounter(history.length - 1)}>{t('Personal swaps')} · {history.length}<span></span>{number(firstEncounter)}</button>
                  {/if}
                </nav>
              {:else if 'series' in page}
                {#if !page.series.loaded}
                  <div class="identity">
                    <span>{tr(failure) || (journal ? format('{0} is unavailable.', tr(page.series.title)) : t('Loading stamps…'))}</span>
                    {#if (failure || journal) && (compact || page.kind === 'register')}
                      <button class="text" onclick={() => sync()}>{t('Try again')}</button>
                    {/if}
                  </div>
                {:else if page.kind === 'register'}
                  <StampRegister entries={page.series.entries} count={page.series.stamps.length} {selected} {phone}
                    choose={(index, button) => selectStamp(leaf, index, button)}/>
                {:else}
                  {#each page.series.stamps as stamp (stamp.key)}
                    {@const landing = strike === stamp.key && current === leaf}
                    <button class="seal" class:landing aria-label={tr(stamp.title)} aria-pressed={selected === stamp.index} aria-haspopup={phone ? 'dialog' : undefined}
                      style:left="{stamp.x}%" style:top="{stamp.y}%" style:width="{stamp.width}%" style:--tilt="{stamp.tilt}deg"
                      onclick={event => selectStamp(leaf, stamp.index, event.currentTarget)}>
                      {#if landing}
                        <Imprint ink={stamp.ink} finish={() => finishAward(stamp.key)}><AchievementSeal {stamp}/></Imprint>
                      {:else}<AchievementSeal {stamp}/>{/if}
                    </button>
                  {:else}
                    <div class="identity"><span>{visitor ? t('No stamps yet') : t('Your first stamp will appear here.')}</span></div>
                  {/each}
                {/if}
              {:else if page.kind === 'record'}
                {@const item = page.entries[selected] ?? page.entries[0]!}
                {#if isPrivateRecord(item)}
                  <ExchangeRecord encounter={item} date={dates.format(item.time).toLocaleUpperCase(settings.language)}
                    inspect={phone ? button => selectStamp(leaf, selected, button) : undefined}/>
                {:else}
                  <nav class="received" aria-label={t('Personal swaps')}>
                    {#each page.entries as entry, i}
                      <button aria-pressed={selected === i} onclick={event => selectStamp(leaf, i, event.currentTarget)}>
                        <b dir="auto">{entry.theirs.name}</b><span></span>{day(entry.time / 1000)}
                      </button>
                    {/each}
                  </nav>
                {/if}
              {:else if page.kind === 'encounters'}
                {#each page.stamps as stamp, i}
                  {@const landing = pressed && leaf === current && i === selected}
                  <button class="seal" class:landing
                    aria-label={stamp.name} aria-pressed={impression?.key === stamp.key && selected === i} aria-haspopup={phone ? 'dialog' : undefined}
                    style:left="{stamp.x}%" style:top="{stamp.y}%" style:width="{stamp.width}%" style:--tilt="{stamp.tilt}deg"
                    onclick={event => { pressed = false; selectStamp(leaf, i, event.currentTarget); }}>
                    {#if landing}
                      <Imprint ink={inks[stamp.design.ink]} finish={() => pressed = false}><PersonalSeal name={stamp.name} design={stamp.design}/></Imprint>
                    {:else}<PersonalSeal name={stamp.name} design={stamp.design}/>{/if}
                  </button>
                {/each}
              {:else}
                {#each page.stamps as stamp, i (stamp.key)}
                  {@const landing = strike === stamp.key && current === leaf}
                  <button class="seal" class:landing aria-label={tr(stamp.title)} aria-pressed={stamp === achievement} aria-haspopup={phone ? 'dialog' : undefined}
                    style:left="{stamp.x}%" style:top="{stamp.y}%" style:width="{stamp.width}%" style:--tilt="{stamp.tilt}deg"
                    onclick={event => selectStamp(leaf, i, event.currentTarget)}>
                    {#if landing}
                      <Imprint ink={stamp.ink} finish={() => finishAward(stamp.key)}><AchievementSeal {stamp}/></Imprint>
                    {:else}<AchievementSeal {stamp}/>{/if}
                  </button>
                {:else}
                  <div class="identity">
                    <span>{failed ? t('Profile unavailable') : person ? t('No stamps yet') : t('Loading profile…')}</span>
                    {#if failed}<button class="text" onclick={() => loadProfile()}>{t('Try again')}</button>{/if}
                  </div>
                {/each}
              {/if}
            </section>
          {/each}
          {#if !compact && visible.length === 1}
            <div class="inside-cover" aria-hidden="true"><div class="watermark"></div></div>
          {/if}
        </div>
        {#if zoom && !phone}
          <button class="inspect" aria-label={t('Close enlarged stamp')} onclick={() => zoom = false}>
            <span>{#if impression}<PersonalSeal name={impression.name} design={impression.design} proof/>{:else if achievement}<AchievementSeal stamp={achievement}/>{/if}</span>
          </button>
        {/if}
      </div>
      <div class="tools">
        <button class="text" onclick={() => { strike = undefined; zoom = false; cover = true; }}>{t('Cover')}</button>
        <div class="turns">
          {#if book.length > count}<button class="icon" disabled={start === 0} aria-label={t('Previous page')} onclick={() => turn(-1)}><ChevronLeft size={18}/></button>{/if}
          <span aria-live="polite">{number(start)}{visible.length === 2 ? '–' + number(start + 1) : ''} / {number(book.length - 1)}</span>
          {#if book.length > count}<button class="icon" disabled={start + count >= book.length} aria-label={t('Next page')} onclick={() => turn(1)}><ChevronRight size={18}/></button>{/if}
        </div>
        {#if registers.length && start === indexPage}
          <button class="text" onclick={() => goTo(0)}>{t('Profile')}</button>
        {:else if registers.length}
          <button class="text" onclick={() => goTo(indexPage)}>{t('Index')}</button>
        {/if}
      </div>
      {#if active.kind === 'index' && !compact && !phone}
        <div class="detail summary">
          <Cover small name={owner} color={binding.color} open={() => goTo(0)}/>
          {#if person && registers.every(series => series.loaded)}
            {@const total = earned.length + registers.reduce((sum, series) => sum + series.stamps.length, 0)}
            <div class="copy">
              <strong>{t('Stamps earned')} · {total}</strong>
              {#if history.length}<p>{t('Personal swaps')} · {history.length}</p>{/if}
            </div>
          {/if}
        </div>
      {:else if !phone}
        {@render stampDetails()}
      {/if}
    {/if}
  </div>
  {#if showingDetails}
    <div class="stamp-overlay" lang={settings.language}>
      <button class="scrim" tabindex="-1" aria-label={t('Close')} onclick={dismissDetails}></button>
      <div class="stamp-sheet" role="dialog" aria-modal="true"
        aria-label={impression?.name ?? (registerEntry?.hidden ? t('Secret stamp') : tr(achievement!.title))}>
        <button class="icon dismiss" bind:this={detailClose} aria-label={t('Close')} onclick={dismissDetails}><X size={20}/></button>
        {@render stampDetails()}
      </div>
    </div>
  {/if}
  {/if}
</Modal>

{#snippet stampDetails()}
  {#if achievement}
    <div class="detail" aria-live="polite">
      {#if registerEntry?.hidden}
        <span class="mystery" aria-hidden="true">✦</span>
      {:else}
        <button class="enlarged" aria-label={phone && zoom ? t('Close enlarged stamp') : t('Enlarge stamp')} aria-pressed={zoom} onclick={() => zoom = !zoom}><AchievementSeal stamp={achievement}/></button>
      {/if}
      <div class="copy">
        <strong>{registerEntry?.hidden ? t('Secret stamp') : tr(achievement.title)}</strong>
        {#if privateBook && (!registerEntry || registerEntry.earnedAt !== undefined)}
          <button class="replay" title={t('Replay stamp')} aria-label={t('Replay stamp')} disabled={!!strike}
            onclick={() => achievement && showAward(achievement.key)}><RotateCcw size={14}/></button>
        {/if}
        {#if registerEntry}
          <div class="date">
            {#if registerEntry.hidden}{t('Hint')}
            {:else if registerEntry.earnedAt === undefined}{t('How to earn')}
            {:else if registerEntry.earnedAt === null}{t('Stamp earned')} · {t('Original date unavailable')}
            {:else}{t('Stamp earned')} <time datetime={new Date(registerEntry.earnedAt * 1000).toISOString()}>{day(registerEntry.earnedAt)}</time>
            {/if}
          </div>
        {/if}
        <p>{registerEntry?.hidden ? t('Look above the village observatory after nightfall.') : tr(achievement.story)}</p>
        {#if currentSeries && compact}
          <button class="text" onclick={() => goTo(current + (active.kind === 'register' ? 1 : -1))}>{active.kind === 'register' ? t('See stamps') : t('See register')}</button>
        {/if}
      </div>
    </div>
  {:else if impression}
    <div class="detail" aria-live="polite">
      <button class="enlarged" aria-label={phone && zoom ? t('Close enlarged stamp') : t('Enlarge stamp')} aria-pressed={zoom} onclick={() => zoom = !zoom}>
        <PersonalSeal name={impression.name} design={impression.design} proof={phone && zoom}/>
      </button>
      <div class="copy">
        <strong>{impression.name}{region(impression, regions) ? ' · ' + region(impression, regions) : ''}</strong>
        {#if encounter}
          <div class="date">{pressed ? t('Stamp received') : t('Swapped')} · {dates.format(encounter.time).toLocaleUpperCase(settings.language)}</div>
          {#if impression.note}<p class="hand" dir="auto">{impression.note}</p>{/if}
          {#if compact}
            <button class="text" onclick={() => goTo(current + (active.kind === 'record' ? 1 : -1))}>
              {active.kind === 'record' ? t('See stamps') : visitor ? t('Swap record') : t('See both notes')}
            </button>
          {/if}
          {#if viewProfile && isPrivateRecord(encounter) && impression.key.startsWith('member:')}
            {@const profile = encounter.profile}
            <button class="text" onclick={() => viewProfile?.(profile)}>{t('View profile')}</button>
          {/if}
        {/if}
      </div>
    </div>
  {/if}
{/snippet}

<style>
  .reader { width:min(710px, 100vw - 38px); padding:18px 22px; overflow-y:auto; overscroll-behavior:contain; }
  .reader button:focus-visible { outline:2px solid var(--ink); outline-offset:2px; }
  .toolbar, .tools, .turns, .detail, .swatches, .actions { display:flex; align-items:center; }
  .toolbar,.tools { justify-content:space-between; gap:8px; }
  .toolbar { margin-bottom:14px; }
  .new-stamp { display:flex; align-items:center; gap:5px; padding:0; margin-top:3px; background:none;
    color:var(--accent); font:600 12px/1.3 system-ui; text-align:left; }
  .new-stamp:hover { text-decoration:underline; }
  .replay { display:inline-grid; place-items:center; vertical-align:middle; width:28px; height:26px; background:none; color:var(--dim); }
  .replay:hover { color:var(--ink); }
  .paper .seal.landing { z-index:3; pointer-events:none; mix-blend-mode:normal; }
  @media (prefers-reduced-motion:reduce) { .replay { display:none; } }
  .actions { margin-left:auto; gap:8px; flex:none; white-space:nowrap; }
  .owner { min-width:0; }
  .title { font:24px/1.2 Georgia,serif; letter-spacing:-.5px; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
  .sub,.date { color:var(--dim); font-size:12px; margin-top:3px; }
  .date,.turns { font:12px ui-monospace,monospace; letter-spacing:.06em; }
  .date time { color:var(--ink); white-space:nowrap; }
  .book { background:repeating-linear-gradient(38deg,#ffffff06 0 1px,transparent 1px 3px),var(--leather);
    border-radius:16px; position:relative; box-shadow:0 7px 12px -7px #181c25aa,inset 0 1px 3px #ffffff4d; }
  .book { padding:11px 12px 15px; touch-action:pan-y; }
  .book::before { content:''; position:absolute; inset:5px; border:1px dashed #c7a97593; border-radius:13px; pointer-events:none; }
  .spread { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); border-radius:9px; box-shadow:0 1px #a29b8a,0 2px #e2d9bf,0 3px #a49c86,0 4px #ebe6d8,0 5px 5px #0005; }
  .paper { grid-area:1 / 1; width:100%; aspect-ratio:.865; position:relative; isolation:isolate; overflow:hidden; border-radius:9px 2px 2px 9px; background:#fcf5df; color:#334e59; }
  .paper.right { grid-column:2; border-radius:2px 9px 9px 2px; }
  .inside-cover { grid-area:1 / 2; position:relative; border-radius:2px 9px 9px 2px;
    background:linear-gradient(90deg,#0006,transparent 11%),var(--leather); box-shadow:inset 0 0 0 1px #c7a97570; }
  .inside-cover .watermark { inset:24%; z-index:0; background:#c7a97555; }
  .compact .spread { grid-template-columns:minmax(0,1fr); overflow:hidden; isolation:isolate; background:#fcf5df; }
  .compact .paper { grid-column:1; border-radius:9px; }
  .identity { position:absolute; inset:13% 8%; display:flex; flex-direction:column; align-items:center; justify-content:center; gap:12px; text-align:center; }
  .identity span { font:12px ui-monospace,monospace; }
  .paper::after { content:''; position:absolute; inset:0; pointer-events:none;
    background:linear-gradient(90deg,#b9944b14,transparent 5%,transparent 84%,#8061340e 91%,#5c432743 98.8%,#3c281765); }
  .paper.right::after,.compact .paper::after { transform:scaleX(-1); }
  .print { position:absolute; inset:0; width:100%; height:100%; z-index:-1; }
  .watermark { position:absolute; inset:0; z-index:-1;
    background:repeating-linear-gradient(-28deg,#37757b3d 0 1px,#50817a0e 1px 3px);
    -webkit-mask:url('../../../../ui/mark.svg') center / 96% auto no-repeat;
    mask:url('../../../../ui/mark.svg') center / 96% auto no-repeat; }
  .heading,.folio { position:absolute; left:7%; right:7%; display:flex; align-items:center; gap:10px;
    font:600 12px/1.2 ui-monospace,monospace; letter-spacing:.14em; text-transform:uppercase; }
  .heading { top:5.2%; transform:translateY(-50%); }
  .heading :global(span) { order:2; }
  .heading::after { content:''; order:1; height:3px; border-block:1px solid #697c8066; flex:1; }
  .folio { justify-content:space-between; bottom:2.7%; font-size:10px; color:#526c71; }
  nav { position:absolute; inset:10% 7% 8%; display:grid; grid-auto-rows:1fr; align-items:stretch; container-type:inline-size; }
  .notice { font:13px/1.5 system-ui; color:var(--dim); margin:0 0 14px; }
  nav button { display:flex; align-items:center; gap:8px; padding:0; background:none; color:#1d3848; font:500 4.6cqw system-ui; }
  nav button span { flex:1; border-bottom:1px dotted #38556399; margin-top:.6em; }
  nav.received { grid-template-rows:repeat(9,1fr); }
  nav.received button { font-size:3.9cqw; white-space:nowrap; }
  nav.received b { max-width:55%; overflow:hidden; text-overflow:ellipsis; }
  nav.received button[aria-pressed=true] { color:#923217; }
  :global(.phone) nav.received { inset:36px 5% 28px; }
  nav button:hover { color:#923217; }
  .reader nav button:focus-visible { outline-color:#345866; }
  .paper .seal { position:absolute; transform:rotate(var(--tilt)); background:none; padding:0; border:0; aspect-ratio:1; mix-blend-mode:multiply; border-radius:22%; }
  .paper .seal:focus-visible { z-index:2; outline:2px dashed #345866; }
  @media (hover:hover) {
    .paper .seal:hover { transform:rotate(0deg) scale(1.04); z-index:2; }
  }
  .tools { min-height:48px; display:grid; grid-template-columns:1fr auto 1fr; }
  .turns { gap:9px; }
  .text { background:transparent; color:var(--ink); padding:0 4px; height:40px; font:500 13px system-ui; justify-self:start; }
  .text:last-child { justify-self:end; }
  .text:hover { text-decoration:underline; }
  .detail { gap:16px; border-top:1px solid var(--stroke); padding-top:12px; }
  .mystery { display:grid; place-items:center; width:88px; aspect-ratio:1; color:#ffe1a2; border:3px double #bb985f;
    background:radial-gradient(circle,#474074,#161536); border-radius:50%; font:46px Georgia,serif; }
  .enlarged { width:116px; flex:none; padding:4px; background:#fcf5df; border-radius:10px; cursor:zoom-in; }
  .inspect { z-index:4; position:absolute; inset:0; display:grid; place-items:center; border-radius:inherit; background:#07131eab; cursor:zoom-out; }
  .inspect span { display:block; width:min(70%,300px); background:#fcf5df; border-radius:12px; padding:12px; box-shadow:0 8px 24px #0004; }
  .copy { min-width:0; overflow-wrap:anywhere; }
  .copy strong { font-size:16px; font-weight:600; }
  .copy p { margin:5px 0 0; font-size:13px; color:var(--dim); line-height:1.45; }
  .copy p.hand { font:500 21px/1.1 'Orien Caveat',cursive; color:var(--ink); }
  nav .journal { font-weight:650; }
  .bindings { display:grid; justify-items:center; gap:14px; padding:6px 0 10px; }
  .swatches { gap:10px; }
  .swatches button { width:32px; height:32px; background:var(--tone); border:1px solid #ffffff50; border-radius:50%; }
  .swatches button[aria-pressed=true] { outline:2px solid var(--ink); outline-offset:2px; }
  .notice .text { height:auto; min-height:24px; }
  .bindings :global(.leather) { width:min(320px,85%,max(160px,76dvh - 234px)); }

  /* Fit two portrait leaves beside the selection. Keep a real overflow
     fallback for very short windows and increased text sizes. */
  @media (min-width:691px) {
    .reading {
      --side:clamp(190px,22vw,280px);
      --gap:clamp(14px,2vw,28px);
      --notice-height:0px;
      --leaf:clamp(220px,100dvh - 220px - var(--notice-height),490px);
      --spread-width:calc(var(--leaf) * 2 * .865 + 24px);
      display:grid;
      width:min(100vw - 38px, var(--spread-width) + var(--gap) + var(--side) + 44px);
      grid-template-columns:minmax(0,1fr) var(--side);
      grid-template-rows:auto auto auto auto;
      column-gap:var(--gap);
    }
    .reading:has(.notice) { --notice-height:38px; }
    .reading .toolbar { grid-area:1 / 1 / 2 / -1; }
    .reading .notice { grid-area:2 / 1 / 3 / -1; }
    .book { grid-area:3 / 1; align-self:center; }
    .tools { grid-area:4 / 1; }
    .detail {
      grid-area:3 / 2; flex-direction:column; justify-content:center; text-align:center;
      border:0; border-left:1px solid var(--stroke); padding:0 0 0 var(--gap);
      gap:20px; min-width:0;
    }
    .enlarged { width:min(80%, 29dvh, 210px); padding:8px; border-radius:12px; }
    .copy strong { font:normal 22px/1.2 Georgia,serif; letter-spacing:-.35px; }
    .copy p { font-size:14px; margin-top:10px; text-wrap:pretty; }
    .copy .date { margin-top:8px; line-height:1.5; }
    .replay { margin-left:3px; }
    .inspect span { width:min(65%, var(--leaf) - 15px, 355px); }
    .paper { container-type:inline-size; }
    .heading { font-size:min(12px,3.65cqw); }
    .folio { font-size:min(10px,3cqw); }
    .reading:not(:has(.detail)) { grid-template-columns:minmax(0,1fr); width:min(100vw - 38px,var(--spread-width) + 44px); }
  }
  @media (min-width:691px) and (max-width:890px), (min-width:691px) and (max-height:580px) {
    .reading { padding:12px 14px; }
    .toolbar { margin-bottom:10px; }
    .detail { gap:12px; }
    .copy strong { font-size:18px; }
    .copy p { font-size:13px; }
    .copy p.hand { font-size:18px; }
    .enlarged { width:min(70%,24dvh); }
  }
  @media (max-width:690px) {
    .title { font-size:19px; white-space:normal; overflow-wrap:anywhere; }
    .reader { width:min(100vw - 36px,435px); padding:15px 12px 22px; }
    .reading { padding-top:10px; }
    .reading .toolbar { margin-bottom:10px; }
    .book { width:100%; max-width:clamp(235px,86.5dvh - 343px,390px); margin:auto; }
    .turns { gap:0; font-size:11px; }
    .text { font-size:12px; padding:0; }
    .enlarged { width:95px; }
    .detail { gap:10px; padding-top:8px; }
    .heading { font-size:10px; }
  }
  @media (max-width:560px) {
    .reader { width:100%; padding-bottom:calc(18px + env(safe-area-inset-bottom)); }
  }
  @media (max-width:690px) {
    .toolbar { flex-wrap:wrap; }
    .owner { flex:1; }
    .actions { order:1; width:100%; }
    .actions button { flex:1; }
  }
  @media (prefers-reduced-motion:no-preference) {
    .seal { transition:transform .16s; }
  }

  /* A finger targets the whole control, even when the printed glyph stays small. */
  :global(.phone) .reader button { min-width:44px; min-height:44px; }
  :global(.phone) .new-stamp { text-align:left; margin:0; }
  :global(.phone) .tools { grid-template-columns:minmax(44px,1fr) auto minmax(44px,1fr); }
  :global(.phone) .tools .text { height:auto; max-width:100%; overflow-wrap:anywhere; }
  :global(.phone) .swatches button { width:44px; height:44px; }
  /* Keep every page and the navigation at the same height, including the nine 44px rows. */
  :global(.phone) .book.compact { max-width:390px; }
  :global(.phone) .paper { min-height:488px; }
  :global(.phone) .reader nav { gap:0; }

  .stamp-overlay { position:absolute; inset:0; z-index:5; display:grid; grid-template-rows:minmax(0,1fr); place-items:end center; }
  .scrim { position:absolute; inset:0; background:#08070680; width:100%; height:100%; }
  .stamp-sheet {
    position:relative; width:min(100%,460px); max-height:calc(100% - 12px); overflow-y:auto; overscroll-behavior:contain;
    background:var(--panel); border:1px solid var(--stroke); border-bottom:0; border-radius:24px 24px 0 0;
    padding:24px 22px calc(22px + var(--safe-bottom, env(safe-area-inset-bottom))); box-shadow:0 -8px 44px #0003;
  }
  .stamp-sheet button { min-width:44px; min-height:44px; }
  .stamp-sheet .dismiss { position:absolute; top:8px; right:8px; background:var(--selected); border-radius:50%; }
  .stamp-sheet .detail { padding:0; border:0; flex-direction:column; gap:14px; text-align:center; }
  .stamp-sheet .enlarged { width:min(44vw,22dvh,180px); padding:8px; border-radius:12px; }
  .stamp-sheet .enlarged[aria-pressed=true] { width:min(100%,54dvh,300px); cursor:zoom-out; }
  .stamp-sheet .copy { width:100%; }
  .stamp-sheet .copy strong { font:normal 24px/1.2 Georgia,serif; letter-spacing:-.4px; }
  .stamp-sheet .date { margin-top:6px; line-height:1.5; color:var(--accent); }
  .stamp-sheet .copy p { margin:10px auto 0; max-width:35ch; text-wrap:pretty; }
  .stamp-sheet .copy p:not(.hand) { font-size:15px; }
  .stamp-sheet .text { border:1px solid var(--stroke); border-radius:10px; padding:8px 16px; margin:16px 4px 0; font-size:14px; height:auto; max-width:100%; }
  @media (prefers-reduced-motion:no-preference) {
    .stamp-sheet { animation:reveal .2s cubic-bezier(.2,.8,.2,1) both; }
    .scrim { animation:dim .18s ease-out both; }
  }
  @keyframes reveal { from { opacity:0; transform:translateY(24px); } }
  @keyframes dim { from { opacity:0; } }
</style>
