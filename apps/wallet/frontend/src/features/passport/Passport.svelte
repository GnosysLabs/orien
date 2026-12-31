<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import Stamp from '@lucide/svelte/icons/stamp';
  import StampCreator from './StampCreator.svelte';
  import { readDesign, type Design } from './personal.ts';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import X from '@lucide/svelte/icons/x';
  import Book from '@lucide/svelte/icons/book-open';
  import Modal from '../../components/Modal.svelte';
  import Mark from '../../components/Mark.svelte';
  import IdentityPage from './IdentityPage.svelte';
  import { setupRobots } from '../../services/robots.ts';
  import Seal from './Seal.svelte';
  import AchievementSeal from './AchievementSeal.svelte';
  import { pages } from './samples.ts';
  import { achievements, collections } from './achievements.ts';
  import { bindings, coverFor, covers } from './context.ts';
  import Cover from './Cover.svelte';
  import type { CommunityClient, Person } from '../../services/community.ts';

  let { name, viewer, member, client, exchange = false, close }: {
    name: string; viewer?: number; member?: Person; client?: CommunityClient; exchange?: boolean; close(): void;
  } = $props();
  onDestroy(setupRobots());

  const visitor = $derived(member && member.id !== viewer ? member.name : undefined);
  // Desktop remounts Passport when the signed-in account changes.
  let personal = $state.raw(untrack(() => viewer && !visitor ? readDesign(viewer) : undefined));
  let editing = $state(false);
  let stampButton = $state<HTMLButtonElement>();
  function back() {
    editing = false;
    void tick().then(() => stampButton?.focus({ preventScroll: true }));
  }
  function applyStamp(design: Design) {
    personal = design;
    showCollection(hasProfile ? 'profile' : 'sample');
    current = 0;
    back();
  }
  let loaded = $state.raw<Person>();
  let failed = $state(false);
  const person = $derived(member ?? loaded);
  const earned = $derived(person ? achievements(person) : []);
  let preview = $state.raw<typeof collections[number]>();
  const stamps = $derived(preview?.stamps ?? earned);
  const pageTitle = $derived(preview?.title ?? 'Achievements');
  let selected = $state(0);
  const achievement = $derived(stamps[selected]);
  const sampleDate = $derived(preview && achievement && 'sampleDate' in achievement ? achievement.sampleDate : undefined);
  const dateFormat = new Intl.DateTimeFormat('en-GB', {
    day: '2-digit', month: 'short', year: 'numeric', timeZone: 'UTC'
  });
  let examples = $state(false);
  const hasProfile = $derived(!!member || !!viewer);
  const samples = $derived(!preview && (examples || !hasProfile));
  let received = $state(false);
  const bindingId = $derived((received ? viewer : member?.id ?? viewer) ?? 0);
  const binding = $derived(coverFor(bindingId));
  async function loadProfile() {
    if (!viewer || !client || member) return;
    failed = false;
    try {
      const profile = await client.request(viewer, { kind: 'profile', name });
      if (profile.account.id !== viewer) throw new Error('Account changed');
      loaded = profile.account;
    } catch { failed = true; }
  }
  function toggleExamples() {
    preview = undefined;
    examples = !examples;
    received = offer = zoom = pressed = false;
    current = selected = 0;
    chosen = japan;
  }
  function showCollection(value: string) {
    preview = collections.find(collection => collection.id === value);
    examples = value === 'sample';
    received = offer = zoom = pressed = cover = false;
    selected = 0;
    current = samples ? 0 : 1;
    chosen = japan;
  }
  let cover = $state(false);
  let compact = $state(false);
  let current = $state(0);
  let reverse = $state(false);
  let chosen = $state.raw(pages[0]!.stamps[8]!);
  const japan = pages[0]!.stamps[8]!;
  let offer = $state(false);
  let pressed = $state(false);
  let zoom = $state(false);
  const owner = $derived(received ? name : visitor || name);
  const count = $derived(compact ? 1 : 2);
  const start = $derived(current - current % count);
  const visible = $derived(samples ? pages.slice(start, start + count)
    : ['Membership', pageTitle].slice(start, start + count).map(title => ({ title, stamps: [] })));
  const total = $derived(samples ? pages.length : 2);
  const number = (n: number) => String(n + 1).padStart(2, '0');
  let touch: Touch | undefined;

  function turn(direction: number) {
    const next = start + count * direction;
    if (next < 0 || next >= total) return;
    reverse = direction < 0;
    current = next;
    if (samples) chosen = pages[next]!.stamps[0]!;
    pressed = false;
    offer = false;
    zoom = false;
  }
  function previewOffer() {
    current = 0;
    chosen = japan;
    offer = true;
    pressed = false;
    cover = false;
    zoom = false;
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
    if (exchange) { examples = true; previewOffer(); }
    else void loadProfile();
    const query = matchMedia('(max-width: 690px)');
    function resize() { compact = query.matches; }
    resize();
    function keyboard(event: KeyboardEvent) {
      if (editing || event.metaKey || event.altKey || event.ctrlKey || cover || event.target instanceof HTMLSelectElement) return;
      if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
        event.preventDefault();
        event.stopPropagation();
        turn(event.key === 'ArrowRight' ? 1 : -1);
      }
    }
    query.addEventListener('change', resize);
    document.addEventListener('keydown', keyboard, true);
    return () => {
      query.removeEventListener('change', resize);
      document.removeEventListener('keydown', keyboard, true);
    };
  });
</script>

<Modal bare size="fit" title={editing ? 'Personal stamp' : 'Passport preview'} z={24} close={editing ? back : close}>
  {#if editing}
    <StampCreator {name} {viewer} saved={personal} {back} apply={applyStamp}/>
  {:else}
  <div class="reader" style:--leather={binding.color}>
    <div class="toolbar">
      <div class="owner">
        <div class="title">{owner}’s passport</div>
        <div class="sub">{preview ? 'Art preview · All 9 designs' : samples ? 'Live preview · Sample stamps' : 'Live preview · Profile stamps'}</div>
      </div>
      {#if !visitor && !offer}
        <button class="action create" bind:this={stampButton} onclick={() => editing = true}>
          <Stamp size={15}/>My stamp
        </button>
      {/if}
      {#if !cover && !offer}
        <select class="catalogue" aria-label="Stamp collection" value={preview?.id ?? (samples ? 'sample' : 'profile')}
          onchange={event => showCollection(event.currentTarget.value)}>
          {#if hasProfile}<option value="profile">Profile stamps</option>{/if}
          {#each collections as collection}
            <option value={collection.id}>{collection.title}</option>
          {/each}
          <option value="sample">Sample pages</option>
        </select>
      {/if}
      <button class="icon" aria-label="Close passport" onclick={close}><X size={18}/></button>
    </div>
    {#if cover}
      <div class="bindings">
        <Cover name={owner} color={binding.color} open={() => cover = false}/>
        {#if bindingId === (viewer ?? 0)}
        <div class="swatches" aria-label="Cover colour">
          {#each bindings as b}
            <button style:--tone={b.color} aria-label={b.name} title={b.name} aria-pressed={binding.color === b.color} onclick={() => covers.set(bindingId, b)}></button>
          {/each}
        </div>
        {/if}
        <button class="action" onclick={() => cover = false}><Book size={15}/>Open passport</button>
      </div>
    {:else}
      <div class="book" role="group" aria-label="Passport pages" class:compact ontouchstart={e => touch = e.touches[0]} ontouchend={swipe}>
        {#key (preview?.id ?? (samples ? 'sample' : 'profile')) + start}
          <div class="spread" class:reverse>
            {#each visible as page, k}
              <section class="paper" aria-label={page.title}>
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
                {#if samples || start + k > 0}
                  <div class="heading">{page.title}<Mark size={18}/></div>
                  <div class="folio"><span>Vol. I &nbsp; ✦ &nbsp; {samples || preview ? 'Sample' : 'Orien Network'}</span><span>{number(start + k)}</span></div>
                {/if}
                {#if !samples && start + k === 0}
                  <IdentityPage {person} name={owner} load={client?.picture} design={visitor ? undefined : personal}/>
                {:else if !samples}
                  {#each stamps as stamp, i}
                    <button class="seal" aria-label={stamp.title} aria-pressed={selected === i}
                      style:left="{stamp.x}%" style:top="{stamp.y}%" style:width="{stamp.width}%" style:--tilt="{stamp.tilt}deg"
                      onclick={() => { current = 1; selected = i; zoom = false; }}><AchievementSeal {stamp}/></button>
                  {:else}
                    <div class="identity">
                      <span>{failed ? 'Profile unavailable' : person ? 'No stamps yet' : 'Loading profile…'}</span>
                      {#if failed}<button class="text" onclick={loadProfile}>Try again</button>{/if}
                    </div>
                  {/each}
                {:else}
                {#each page.stamps as stamp}
                  <button class="seal" class:pending={offer && stamp === japan} class:pressed={pressed && stamp === japan}
                    aria-label={offer && stamp === japan ? 'Pending stamp' : stamp.title}
                    aria-pressed={chosen === stamp} style:left="{stamp.x}%" style:top="{stamp.y}%"
                    style:width="{stamp.width}%" style:--tilt="{stamp.tilt}deg"
                    onclick={() => { current = start + k; chosen = stamp; pressed = false; offer = offer && stamp === japan; zoom = false; }}>
                    {#if offer && stamp === japan}<span>＋</span>{:else}<Seal {stamp}/>{/if}
                  </button>
                {/each}
                {/if}
              </section>
            {/each}
          </div>
        {/key}
        {#if zoom}
          <button class="inspect" aria-label="Close enlarged stamp" onclick={() => zoom = false}>
            <span>{#if samples}<Seal stamp={chosen}/>{:else if achievement}<AchievementSeal stamp={achievement}/>{/if}</span>
          </button>
        {/if}
      </div>
      <div class="tools">
        <button class="text" onclick={() => { zoom = false; cover = true; }}>Cover</button>
        {#if samples || compact}
        <div class="turns">
          <button class="icon" disabled={start === 0} aria-label="Previous page" onclick={() => turn(-1)}><ChevronLeft size={18}/></button>
          <span>{number(start)}{compact ? ' / ' + number(total - 1) : ' – ' + number(start + 1)}</span>
          <button class="icon" disabled={start + count >= total} aria-label="Next page" onclick={() => turn(1)}><ChevronRight size={18}/></button>
        </div>
        {:else}
          <div class="turns">{stamps.length} {stamps.length === 1 ? 'stamp' : 'stamps'}</div>
        {/if}
        {#if samples}
          <button class="text" onclick={previewOffer}>Try exchange</button>
        {:else if preview}
          <button class="text" onclick={() => showCollection(hasProfile ? 'profile' : 'sample')}>Exit preview</button>
        {:else}
          <button class="text" onclick={toggleExamples}>Sample pages</button>
        {/if}
      </div>
      {#if !samples}
        {#if compact && start === 0}
          <button class="action" onclick={() => turn(1)}>{pageTitle} · {stamps.length} {stamps.length === 1 ? 'stamp' : 'stamps'} <ChevronRight size={16}/></button>
        {:else if achievement}
          <div class="detail" aria-live="polite">
            <button class="enlarged" aria-label="Enlarge stamp" aria-pressed={zoom} onclick={() => { current = 1; zoom = !zoom; }}><AchievementSeal stamp={achievement}/></button>
            <div class="copy">
              <strong>{achievement.title}</strong>
              {#if sampleDate}
                <div class="date">Earned <time datetime={sampleDate}>{dateFormat.format(new Date(sampleDate)).toUpperCase()}</time> · Sample</div>
              {/if}
              <p>{achievement.story}</p>
            </div>
          </div>
        {/if}
      {:else}
      <div class="detail" aria-live="polite">
        <button class="enlarged" aria-label="Enlarge stamp" aria-pressed={zoom} onclick={() => zoom = !zoom}><Seal stamp={chosen}/></button>
        <div class="copy">
          {#if offer}
            <strong>Exchange a sample stamp{visitor ? ' with ' + visitor : ''}?</strong>
            <p>Canada for Japan. This demo stays on your Mac. Nobody will be contacted.</p>
            <div class="choices">
              <button class="action primary" onclick={() => { offer = false; zoom = false; pressed = true; received = true; }}>Stamp my page</button>
              <button class="text" onclick={() => { offer = false; zoom = false; }}>Cancel</button>
            </div>
          {:else}
            <strong>{received && visitor && chosen === japan ? 'Japan · ' + visitor : chosen.title}</strong>
            <div class="date">{chosen.date}</div>
            <p>{received && visitor && chosen === japan ? 'Sample exchange complete. This stamp is only in your preview.' : chosen.story}</p>
          {/if}
          {#if hasProfile}<button class="text" onclick={toggleExamples}>Back to profile stamps</button>{/if}
        </div>
      </div>
      {/if}
    {/if}
  </div>
  {/if}
</Modal>

<style>
  .reader { width:min(780px, calc(100vw - 38px), max(645px, 155vh - 404px)); padding:18px 22px; overflow-y:auto; overscroll-behavior:contain; }
  .reader button:focus-visible { outline:2px solid var(--ink); outline-offset:2px; }
  .toolbar, .tools, .turns, .detail, .swatches, .choices { display:flex; align-items:center; }
  .toolbar,.tools { justify-content:space-between; gap:8px; }
  .toolbar { margin-bottom:14px; }
  .create { margin-left:auto; flex:none; }
  .create + .catalogue { margin-left:0; }
  .owner { min-width:0; }
  .catalogue { margin-left:auto; flex:none; font:500 13px system-ui; background:var(--surface); color:var(--ink);
    padding:6px 9px; border:1px solid var(--stroke); border-radius:8px; cursor:pointer; }
  .title { font:24px/1.2 Georgia,serif; letter-spacing:-.5px; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
  .sub,.date { color:var(--dim); font-size:12px; margin-top:3px; }
  .date,.turns { font:12px ui-monospace,monospace; letter-spacing:.06em; }
  .date time { color:var(--ink); white-space:nowrap; }
  .book { background:repeating-linear-gradient(38deg,#ffffff06 0 1px,transparent 1px 3px),var(--leather);
    border-radius:16px; position:relative; box-shadow:0 7px 12px -7px #181c25aa,inset 0 1px 3px #ffffff4d; }
  .book { padding:11px 12px 15px; touch-action:pan-y; }
  .book::before { content:''; position:absolute; inset:5px; border:1px dashed #c7a97593; border-radius:13px; pointer-events:none; }
  .spread { display:flex; border-radius:9px; box-shadow:0 1px #a29b8a,0 2px #e2d9bf,0 3px #a49c86,0 4px #ebe6d8,0 5px 5px #0005; }
  .paper { width:50%; aspect-ratio:.865; position:relative; isolation:isolate; overflow:hidden; border-radius:9px 2px 2px 9px; background:#fcf5df; color:#334e59; }
  .paper + .paper { border-radius:2px 9px 9px 2px; }
  .compact .paper { width:100%; border-radius:9px; }
  .identity { position:absolute; inset:13% 8%; display:flex; flex-direction:column; align-items:center; justify-content:center; gap:12px; text-align:center; }
  .identity span { font:12px ui-monospace,monospace; }
  .paper::after { content:''; position:absolute; inset:0; pointer-events:none;
    background:linear-gradient(90deg,#b9944b14,transparent 5%,transparent 84%,#8061340e 91%,#5c432743 98.8%,#3c281765); }
  .paper + .paper::after,.compact .paper::after { transform:scaleX(-1); }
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
  .paper .seal { position:absolute; transform:rotate(var(--tilt)); background:none; padding:0; border:0; aspect-ratio:1; mix-blend-mode:multiply; border-radius:22%; }
  .paper .seal:focus-visible { z-index:2; outline:2px dashed #345866; }
  @media (hover:hover) {
    .paper .seal:hover { transform:rotate(0deg) scale(1.04); z-index:2; }
  }
  .seal.pending span { position:absolute; inset:13% 8%; display:grid; place-items:center; font-size:24px; color:#866849; border:1.5px dashed; border-radius:15px; }
  .tools { min-height:48px; display:grid; grid-template-columns:1fr auto 1fr; }
  .turns { gap:9px; }
  .text { background:transparent; color:var(--ink); padding:0 4px; height:40px; font:500 13px system-ui; justify-self:start; }
  .text:last-child { justify-self:end; }
  .text:hover { text-decoration:underline; }
  .detail { gap:16px; border-top:1px solid var(--stroke); padding-top:12px; }
  .enlarged { width:116px; flex:none; padding:4px; background:#fcf5df; border-radius:10px; cursor:zoom-in; }
  .inspect { position:absolute; inset:0; display:grid; place-items:center; border-radius:inherit; background:#07131eab; cursor:zoom-out; }
  .inspect span { display:block; width:min(70%,300px); background:#fcf5df; border-radius:12px; padding:12px; box-shadow:0 8px 24px #0004; }
  .copy { min-width:0; overflow-wrap:anywhere; }
  .copy strong { font-size:16px; font-weight:600; }
  .copy p { margin:5px 0 0; font-size:13px; color:var(--dim); line-height:1.45; }
  .choices { gap:12px; flex-wrap:wrap; margin-top:8px; }
  .bindings { display:grid; justify-items:center; gap:14px; padding:6px 0 10px; }
  .swatches { gap:10px; }
  .swatches button { width:32px; height:32px; background:var(--tone); border:1px solid #ffffff50; border-radius:50%; }
  .swatches button[aria-pressed=true] { outline:2px solid var(--ink); outline-offset:2px; }
  @media (max-width:690px) {
    .title { font-size:19px; white-space:normal; overflow-wrap:anywhere; }
    .catalogue { font-size:12px; min-height:34px; }
    .reader { width:min(100vw - 36px,435px); padding:15px 12px 22px; }
    .turns { gap:0; font-size:11px; }
    .text { font-size:12px; padding:0; }
    .enlarged { width:95px; }
    .detail { gap:10px; }
    .heading { font-size:10px; }
  }
  @media (max-width:560px) {
    .reader { width:100%; padding-bottom:calc(18px + env(safe-area-inset-bottom)); }
    .book { max-width:390px; margin:auto; }
  }
  @media (max-width:690px) {
    .toolbar { flex-wrap:wrap; }
    .owner { flex:1; }
    .catalogue { order:1; width:100%; height:36px; }
  }
  @media (prefers-reduced-motion:no-preference) {
    .seal { transition:transform .16s; }
    .pressed { animation:press .42s ease-out; }
    .spread { animation:turn .28s ease-out; transform-origin:left center; }
    .spread.reverse { transform-origin:right center; }
    @keyframes press { 0% { opacity:0; transform:scale(1.65) rotate(var(--tilt)); } 45% { opacity:1; transform:scale(.92) rotate(var(--tilt)); } }
    @keyframes turn { from { transform:perspective(800px) rotateY(-9deg); opacity:.5; } }
  }
</style>
