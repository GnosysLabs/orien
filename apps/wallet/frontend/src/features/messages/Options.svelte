<script lang="ts">
  import SaveImage from '../../components/SaveImage.svelte';
  import UserLabel from './UserLabel.svelte';
  import { photoGestures } from '../../components/photoGestures.ts';
  import { autoGrow } from '../../components/autoGrow.ts';
  import { onMount, tick } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Modal from '../../components/Modal.svelte';
  import Left from '@lucide/svelte/icons/chevron-left';
  import Right from '@lucide/svelte/icons/chevron-right';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import { moderatorTag, type Act, type Action, type Draft, type Messenger, type Person, type Result, type Thread, type ThreadRow } from '../../services/messages.ts';
  import { problem, resetEdit, type Panel } from './model.ts';
  import Avatar from './Avatar.svelte';
  import Orien from '../pets/Orien.svelte';
  import { named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sign from '../looks/Sign.svelte';
  import Groups from './Groups.svelte';
  import Picture from './Picture.svelte';
  import Picker from './Picker.svelte';
  import Stickers from './Stickers.svelte';
  import type { StickerMood } from '../pets/stickers.ts';
  import type { PetSummary } from '../../services/pets.ts';
  import Rewards from './Rewards.svelte';

  let { names = {}, panel, active, page, viewer, owner, client, act, picture, close, open, changed, compose, draft, focus, pet, sticker, shop, adopt }: {
    names?: Record<string, string>; panel: Panel; active?: ThreadRow; page?: Thread; viewer: number | null; owner: string;
    client: Messenger; act: Act; picture: Messenger['picture']; close: () => void; open: (panel: Panel) => void;
    changed: (remove?: boolean, created?: ThreadRow, changedId?: number) => Promise<void>; compose: (person: Person) => void;
    draft?: Draft; focus: () => void;
    /** Stickers: your Orien as the chats list knows it, sending one, and the ways to get the pack or an Orien. */
    pet?: PetSummary | null; sticker?: (mood: StickerMood) => void; shop?: () => void; adopt?: () => void;
  } = $props();
  const { t } = display();
  let dialog = $state<HTMLDivElement>();
  let frame = $state<HTMLDivElement>();
  let busy = $state(false);
  let issue = $state('');
  let armed = $state('');
  let reporting = $state(false);
  let reported = $state(false);
  let reason = $state('');
  let profile = $state.raw<Result<'profile'>>();
  let bans = $state.raw<Result<'bans'>['bans']>();
  let post = $state.raw<Result<'post'>>();
  let listing = $state.raw<Result<'listing'>['listing']>();
  let index = $derived(panel.kind === 'photo' ? panel.index : 0);
  const direct = $derived(page?.conversation);
  const envelope = $derived(panel.kind === 'gift' || panel.kind === 'envelope');
  // The skin an envelope's card in this chat shows, so its dialog opens in it.
  const skin = $derived.by(() => {
    const id = panel.kind === 'envelope' ? panel.id : undefined;
    return id ? page?.messages.find(m => m.envelope?.id === id)?.envelope?.skin : undefined;
  });
  const room = $derived(active?.chat.kind === 'room');
  const heading = $derived.by(() => {
    if (reported) return t('Report');
    if (reporting || panel.kind === 'report') return t('Report');
    switch (panel.kind) {
      case 'members': return t('Group members');
      case 'create': return t('New group');
      case 'details': return direct?.with_name ?? t('Messages');
      case 'profile': return '@' + (profile?.account ?? panel.person).name;
      case 'here': return t('Here now') + ' · ' + Math.max(page?.here?.count ?? 0, page?.here?.people?.length ?? 0);
      case 'bans': return t('Banned from the group chat');
      case 'link': return 'Open external link?';
      case 'post': return t('Community');
      case 'gifs': return t('Add a GIF');
      case 'stickers': return t('Stickers');
      case 'gift': case 'envelope': return t('Red envelope');
      case 'wheel': return t('Lucky wheel');
      default: return t('Messages');
    }
  });
  const detail = $derived.by(() => {
    if (reported) return undefined;
    if (reporting || panel.kind === 'report') return 'Tell us what happened. Reports go to the moderators.';
    if (panel.kind === 'details') return t('Messages');
    if (panel.kind === 'link') return 'You’re leaving Orien.';
    if (panel.kind === 'stickers' && draft?.reply) return t('Replying to') + ' ' + draft.reply.author;
    return undefined;
  });

  async function run(fn: () => Promise<void>) {
    if (busy) return;
    busy = true;
    issue = '';
    try { await fn(); }
    catch (error) { issue = problem(error); }
    finally { busy = false; }
  }

  function update(action: Action, confirm = '', remove = false) {
    if (confirm && armed !== confirm) { armed = confirm; return; }
    void run(async () => {
      await act(action);
      if (action.kind === 'block' && draft) { draft.reply = undefined; resetEdit(draft); }
      close();
      await changed(remove);
    });
  }

  function initialize() {
    const target = panel;
    void run(async () => {
      if (target.kind === 'profile') profile = await act({ kind: 'profile', id: target.person.id });
      else if (target.kind === 'bans') bans = (await act({ kind: 'bans' })).bans;
      else if (target.kind === 'post') post = await act({ kind: 'post', id: target.id });
      else if (target.kind === 'details' && direct?.listing) listing = (await act({ kind: 'listing', id: direct.listing })).listing;
    });
  }
  onMount(() => {
    const previous = document.activeElement;
    if (!['gift','envelope','wheel','photo','stickers'].includes(panel.kind)) initialize();
    if (panel.kind === 'photo') dialog?.focus();
    return () => { if (previous instanceof HTMLElement) previous.focus({ preventScroll: true }); };
  });

  function step(delta: number) {
    if (panel.kind !== 'photo') return;
    const length = panel.files.length;
    index = (index + delta + length) % length;
  }

  function keyboard(event: KeyboardEvent) {
    if (panel.kind !== 'photo') return; // Modal handles Esc, Tab and Enter for every other panel.
    if (panel.kind === 'photo' && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
      event.preventDefault();
      step(event.key === 'ArrowLeft' ? -1 : 1);
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      if (!busy) close();
    }
    if (event.key === 'Tab' && dialog) {
      const buttons = dialog.querySelectorAll<HTMLElement>('button:enabled, input:enabled, textarea:enabled');
      const first = buttons[0], last = buttons[buttons.length - 1];
      if (event.shiftKey && (document.activeElement === first || document.activeElement === dialog)) {
        event.preventDefault(); last?.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault(); first?.focus();
      }
    }
  }
  function showPerson(person: Person) { open({ kind: 'profile', person }); }
</script>

<svelte:window onkeydown={keyboard}/>
{#if panel.kind === 'photo'}
  <div class="overlay viewer" role="dialog" aria-modal="true" aria-label={t('Photos')} bind:this={dialog} tabindex="-1">
    {#key panel.files[index]}
      {#await picture?.(panel.files[index]!)}
        <button class="zoom" onclick={close}>{t('Loading…')}</button>
      {:then src}
        <button class="zoom" use:photoGestures={close} aria-label={t('Close')} onclick={close}>
          {#if src}<img {src} alt={t('Photos') + ' ' + (index + 1)}/>{:else}{t('Not available')}{/if}
        </button>
        {#if src}<SaveImage {src}/>{/if}
      {:catch}
        <button class="zoom" onclick={close}>{t('Not available')}</button>
      {/await}
    {/key}
    {#if panel.files.length > 1}
      <button class="previous" aria-label="Previous photo" onclick={() => step(-1)}><Left size={20}/></button>
      <button class="next" aria-label="Next photo" onclick={() => step(1)}><Right size={20}/></button>
    {/if}
  </div>
{:else}
{#snippet corner()}<div class="bar"><button class="icon" disabled={busy} aria-label={t('Close')} onclick={close}><X size={16}/></button></div>{/snippet}
<Modal title={heading} subtitle={detail} {close} {busy} bare={envelope} size={panel.kind === 'wheel' ? 'xl' : envelope ? 'fit' : 'md'} label={t(envelope ? 'Red envelope' : 'Messages')} header={envelope ? corner : undefined} bind:frame={frame}>
  <div class="content" class:envelope>
    {#if busy && !envelope && panel.kind !== 'wheel' && panel.kind !== 'members'}<small role="status">{t('Loading…')}</small>{/if}
    {#if issue && !envelope}<p class="alert" role="alert">{issue}</p>{/if}
    {#if reported}
      <p role="status">Report sent. Thanks for letting us know.</p>
    {:else if reporting || panel.kind === 'report'}
      <textarea use:autoGrow={reason} aria-label={t('Report')} rows="4" maxlength="1000" disabled={busy} bind:value={reason} placeholder="What happened?"></textarea>
      <button class="action primary" disabled={busy || !reason.trim()} onclick={() => run(async () => {
        if (panel.kind === 'report') await act({ kind: 'report', target: 'room', id: panel.id, reason });
        else await act({ kind: 'report', target: 'account', id: panel.kind === 'profile' ? panel.person.id : direct!.with, reason });
        reported = true;
      })}>{t('Send report')}</button>
    {:else if (panel.kind === 'members' || panel.kind === 'create') && viewer}
      <Groups {page} {viewer} {client} {act} {picture} {run} {busy} {close} {changed} create={panel.kind === 'create'} profile={showPerson}/>
    {:else if panel.kind === 'details' && direct}
      {#if direct.listing}
        <strong>{direct.listing_title} · {direct.price ? orn(direct.price) + ' ORN' : ''}</strong>
        {#if listing}
          <p>{listing.description}</p>
          <div class="line">
            {#each listing.pictures ?? [] as file, index}
              <button class="thumbnail" aria-label={t('Photos')} onclick={() => open({ kind: 'photo', files: listing!.pictures!, index })}><Picture {file} load={picture}/></button>
            {/each}
          </div>
        {/if}
      {/if}
      <button class="action" disabled={busy} onclick={() => update({ kind: 'block', id: direct!.id, on: !direct!.blocked }, direct!.blocked ? '' : 'block')}>
        {armed === 'block' ? 'Block this person? They won’t be able to message you.' : t(direct.blocked ? 'Unblock' : 'Block')}
      </button>
      <button class="action" disabled={busy} onclick={() => reporting = true}>{t('Report')}</button>
      <button class="action" disabled={busy} onclick={() => update({ kind: 'clear', id: direct!.id }, 'clear', true)}>
        {armed === 'clear' ? 'Delete only your copy? Click again to confirm.' : t('Delete conversation')}
      </button>
    {:else if panel.kind === 'profile'}
      {@const p = profile?.account ?? panel.person}
      <!-- OrienBot wears the Orien mark and an Orien its own face, as on their messages.
           An @mention may not say which it is; their messages in this chat do. -->
      {@const seen = page?.messages.find(m => m.author?.id === p.id)?.author}
      {@const bot = !!(p.bot || panel.person.bot || seen?.bot)}
      {@const pet = p.pet ?? panel.person.pet ?? seen?.pet}
      <div class="line" style:justify-content={pet ? 'center' : undefined}>
        {#if pet}
          <Orien seed={pet.seed} stage={pet.stage} evo={pet.evo} outfit={pet.outfit} portrait size={212} label={p.name}/>
        {:else}
          <Avatar name={p.name} id={p.id} file={p.picture} kind={bot ? 'room' : 'direct'} load={picture} size={56}/>
          {#if !bot}<Sign look={lookOf(p)} size={22}/>{/if}
        {/if}
      </div>
      {#if p.bio}<p>{p.bio}</p>{/if}
      {#if profile}
        {#if !bot && !pet}<small>{profile.wallets?.length ? t('Linked wallet') + ' · ' : ''}{profile.swaps_done ?? 0} swaps</small>{/if}
        {#if viewer && viewer !== p.id}
          {#if (active?.chat.kind === 'group' || (room && page?.you?.verified && !page.you.banned)) && draft && !draft.edit && !draft.sending}
            <button class="action" onclick={() => {
              draft!.body += (draft!.body && !/\s$/.test(draft!.body) ? ' ' : '') + '@' + p.name + ' ';
              close();
              void tick().then(focus);
            }}>Mention @{p.name}</button>
          {/if}
          {#if profile.takes_messages}<button class="action primary" onclick={() => { close(); compose(p); }}>{t('Message')}</button>
          {:else if !bot && !pet}<small>This member isn’t accepting new messages.</small>{/if}
          <button class="action" onclick={() => reporting = true}>{t('Report')}</button>
        {/if}
      {/if}
    {:else if panel.kind === 'here'}
      {#each page?.here?.people ?? [] as p}
        {@const tag = moderatorTag(p)}
        <button class="person" onclick={() => showPerson(p)}><Avatar name={p.name} id={p.id} file={p.picture} look={p.look} load={picture}/><span class="who"><span class="name" use:named={lookOf(p)}>{p.name}</span><Sign look={lookOf(p)} size={14}/></span>{tag ? ' · ' + t(tag) : ''}</button>
      {:else}<small>{t('Nothing here yet.')}</small>{/each}
    {:else if panel.kind === 'bans' && bans}
      {#each bans as ban}
        <div class="line"><UserLabel person={ban} load={picture} size={24}/><button class="action" disabled={busy} onclick={() => update({ kind: 'ban', id: ban.account, on: false })}>{t('Unban')}</button></div>
      {:else}<small>{t('Nothing here yet.')}</small>{/each}
    {:else if panel.kind === 'link'}
      {@const url = panel.url}
      <p dir="ltr">{url}</p>
      <button class="action primary" disabled={busy} onclick={() => update({ kind: 'link', url })}>{t('Open')}</button>
    {:else if panel.kind === 'post' && post}
      {#each [post.post, ...post.replies] as entry, i}
        <p>{#if i && entry.author}<strong><UserLabel person={entry.author} load={picture}/></strong> {/if}{entry.body ?? ''}</p>
        {@const files = entry.gif ? [entry.gif.url] : entry.pictures?.map(p => p.name) ?? []}
        {#if files.length}
          <div class="line">
            {#each files as file, index}
              <button class="thumbnail" aria-label={t('Photos')} onclick={() => open({ kind: 'photo', files, index })}><Picture {file} load={picture}/></button>
            {/each}
          </div>
        {/if}
      {/each}
    {:else if panel.kind === 'gifs' && draft}
      <Picker {act} {client} gif={item => {
        draft!.gif = item;
        draft!.photos = [];
        close();
        void tick().then(focus);
      }}/>
    {:else if panel.kind === 'stickers' && draft && sticker}
      <Stickers {pet} pick={mood => { close(); sticker(mood); }} {shop} {adopt}/>
    {:else if active && page && ['gift','envelope','wheel'].includes(panel.kind)}
      <Rewards {names} {panel} {act} {active} {owner} {client} {viewer} {run} {busy} {close} {changed} {skin} issue={envelope ? issue : ''}/>
    {/if}
  </div>
</Modal>
{/if}

<style>
  .overlay { position: fixed; inset: 0; z-index: 20; display: grid; place-items: center; }
  .viewer { color: white; background: rgba(0,0,0,.85); }
  .viewer .zoom { touch-action: none; overflow: hidden; width: 100%; height: 100%; position: absolute; inset: 0; cursor: zoom-out; }
  .viewer .zoom:active { opacity: 1; }
  .zoom img { -webkit-touch-callout: default; display: block; margin: auto; max-width: calc(100vw - 64px); max-height: calc(100vh - 64px - env(safe-area-inset-top) - env(safe-area-inset-bottom));
    border-radius: 14px; object-fit: contain; }
  .previous, .next { position: absolute; width: 36px; height: 36px; border-radius: 50%; background: #0007; display: grid; place-items: center; }
  .previous { left: 14px; }
  .next { right: 14px; }
  .viewer :is(.previous, .next):is(:hover, :focus-visible) { background: #444; }
  @media (prefers-reduced-motion: no-preference) {
    .viewer { animation: reveal .2s ease; }
  }
  @keyframes reveal { from { opacity: 0; } }
  .content { display: grid; grid-template-columns: minmax(0,1fr); gap: 12px; }
  .content.envelope { display: flex; flex-direction: column; flex: 1 1 auto; min-height: 0; padding: 0; gap: 0; }
  /* The close button sits on the envelope's top: a soft dark disc keeps it
     seen on the red and on a skin's paper, which can be light. */
  .bar { position: absolute; top: 12px; right: 12px; z-index: 3; }
  .bar .icon { width: 30px; height: 30px; min-height: 30px; border-radius: 50%; color: #fff3d6; background: #0000003a; }
  .bar .icon:enabled:hover { color: #fff; background: #00000066; }
  .thumbnail { height: 58px; width: 58px; border-radius: 10px; overflow: hidden; }
  .content :global(.line), .content :global(.person) { display: flex; align-items: center; gap: 8px; }
  .content :global(.line) { flex-wrap: wrap; }
  .content :global(.person) { flex: 1; border-radius: 12px; padding: 9px 10px; text-align: left; width: 100%; }
  .content :global(.person:hover) { background: var(--selected); }
  .content :global(small) { color: var(--dim); font-size: 12px; }
  .content :global(p) { white-space: pre-wrap; user-select: text; -webkit-user-select: text; line-height: 1.55; }
  .content :global(input), textarea { flex: 1; min-width: 0; width: 100%; padding: 12px 14px; border: 1px solid var(--stroke); border-radius: 12px; background: var(--surface); color: var(--ink); font: inherit; line-height: 1.5; }
  .content > :global(.action) { min-height: 46px; border-radius: 13px; font-size: 14px; font-weight: 540; justify-content: flex-start; padding: 0 16px; }
  .content > :global(.action.primary) { justify-content: center; background: var(--ink); color: var(--background); border-color: transparent; font-weight: 580; }
  .content :global(.primary) { background: var(--ink); color: var(--background); }
  .content :global(.primary:enabled:hover) { background: var(--accent); color: var(--background); }
  .who { display: inline-flex; align-items: center; min-width: 0; }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .alert { padding: 11px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); }
</style>
