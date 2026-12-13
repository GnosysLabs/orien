<script lang="ts">
  import { autoGrow } from '../../components/autoGrow.ts';
  import { onMount, tick } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import type { Act, Action, Draft, Messenger, Person, Result, Thread, ThreadRow } from '../../services/messages.ts';
  import { problem, resetEdit, type Panel } from './model.ts';
  import Avatar from './Avatar.svelte';
  import Groups from './Groups.svelte';
  import Picture from './Picture.svelte';
  import Picker from './Picker.svelte';
  import Rewards from './Rewards.svelte';

  let { names = {}, panel, active, page, viewer, owner, client, act, picture, close, open, changed, compose, draft, focus }: {
    names?: Record<string, string>; panel: Panel; active?: ThreadRow; page?: Thread; viewer: number | null; owner: string;
    client: Messenger; act: Act; picture: Messenger['picture']; close: () => void; open: (panel: Panel) => void;
    changed: (remove?: boolean, created?: ThreadRow, changedId?: number) => Promise<void>; compose: (person: Person) => void;
    draft?: Draft; focus: () => void;
  } = $props();
  const { t } = display();
  let dialog: HTMLDivElement;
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
  const direct = $derived(page?.conversation);
  const room = $derived(active?.chat.kind === 'room');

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
      if (action.kind === 'remove' && draft) {
        if (draft.edit?.id === action.id) resetEdit(draft);
        if (draft.reply?.id === action.id) draft.reply = undefined;
      }
      if (action.kind === 'block' && draft) { draft.reply = undefined; resetEdit(draft); }
      close();
      await changed(remove, undefined, action.kind === 'remove' || action.kind === 'react' ? action.id : undefined);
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
    if (!['gift','envelope','wheel'].includes(panel.kind)) initialize();
    (dialog.querySelector('input') ?? dialog).focus();
    return () => { if (previous instanceof HTMLElement) previous.focus({ preventScroll: true }); };
  });

  function keyboard(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      if (!busy) close();
    }
    if (event.key === 'Tab') {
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
  function edit(id: number, body: string) {
    if (!draft || draft.sending) return;
    resetEdit(draft);
    draft.edit = { id, original: draft.body };
    draft.reply = undefined;
    draft.body = body;
    draft.issue = '';
    close();
    void tick().then(focus);
  }
</script>

<svelte:window onkeydown={keyboard}/>
<div class="overlay">
  <button class="veil" tabindex="-1" aria-label={t('Cancel')} disabled={busy} onclick={close}></button>
  <div role="dialog" aria-modal="true" aria-label={t('Messages')} bind:this={dialog} tabindex="-1" class="dialog" class:large={panel.kind === 'photo'} class:wide={panel.kind === 'wheel'}>
    <div class="bar"><small>{t('Messages')}</small>
      <button class="icon" disabled={busy} aria-label={t('Close')} onclick={close}><X size={16}/></button>
    </div>
    {#if busy}<small role="status">{t('Loading…')}</small>{/if}
    {#if issue}<p role="alert">{issue}</p>{/if}
    {#if reported}
      <p role="status">Report sent. Thanks for letting us know.</p>
    {:else if reporting}
      <h3>{t('Report')}</h3>
      <textarea use:autoGrow={reason} aria-label={t('Report')} rows="4" maxlength="1000" disabled={busy} bind:value={reason} placeholder="What happened?"></textarea>
      <button class="action primary" disabled={busy || !reason.trim()} onclick={() => run(async () => {
        if (panel.kind === 'message') await act({ kind: 'report', target: 'room', id: panel.message.id, reason });
        else await act({ kind: 'report', target: 'account', id: panel.kind === 'profile' ? panel.person.id : direct!.with, reason });
        reported = true;
      })}>{t('Send report')}</button>
    {:else if (panel.kind === 'members' || panel.kind === 'create') && viewer}
      <h3>{t(panel.kind === 'create' ? 'New group' : 'Group members')}</h3>
      <Groups {page} {viewer} {client} {act} {picture} {run} {busy} {close} {changed} create={panel.kind === 'create'} profile={showPerson}/>
    {:else if panel.kind === 'details' && direct}
      <h3>{direct.with_name}</h3>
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
      <div class="line"><Avatar name={p.name} file={p.picture} load={picture} size={46}/><h3>@{p.name}</h3></div>
      {#if p.bio}<p>{p.bio}</p>{/if}
      {#if profile}
        <small>{profile.wallets?.length ? 'Verified wallet · ' : ''}{profile.swaps_done ?? 0} swaps</small>
        {#if viewer && viewer !== p.id}
          {#if room && page?.you?.verified && !page.you.banned && draft && !draft.edit && !draft.sending}
            <button class="action" onclick={() => {
              draft!.body += (draft!.body && !/\s$/.test(draft!.body) ? ' ' : '') + '@' + p.name + ' ';
              close();
              void tick().then(focus);
            }}>Mention @{p.name}</button>
          {/if}
          {#if profile.takes_messages}<button class="action primary" onclick={() => { close(); compose(p); }}>{t('Message')}</button>
          {:else}<small>This member isn’t accepting new messages.</small>{/if}
          <button class="action" onclick={() => reporting = true}>{t('Report')}</button>
        {/if}
      {/if}
    {:else if panel.kind === 'here'}
      <h3>{t('Here now')} · {page?.here?.count ?? 0}</h3>
      {#each page?.here?.people ?? [] as p}
        <button class="person" onclick={() => showPerson(p)}><Avatar name={p.name} file={p.picture} load={picture}/>{p.name}{p.moderator ? ' · ' + t('Moderator') : ''}</button>
      {:else}<small>{t('Nothing here yet.')}</small>{/each}
    {:else if panel.kind === 'bans' && bans}
      <h3>{t('Banned from the group chat')}</h3>
      {#each bans as ban}
        <div class="line">{ban.name}<button class="action" disabled={busy} onclick={() => update({ kind: 'ban', id: ban.account, on: false })}>{t('Unban')}</button></div>
      {:else}<small>{t('Nothing here yet.')}</small>{/each}
    {:else if panel.kind === 'message' && active}
      {@const m = panel.message}
      {@const mine = m.mine ?? (m.sender === viewer)}
      {@const person = m.author}
      {@const can = !room || (page?.you?.verified && !page.you.banned)}
      {#if can}
        <h3>{t('React')}</h3>
        <Picker {act} {picture} {busy} react={emoji => update({ kind: 'react', chat: active!.chat, id: m.id, emoji })}/>
        {#if mine && m.body && !m.envelope && !m.wheel && !m.post && !m.rays && (room || m.kind === 'text')}
          <button class="action" disabled={busy || draft?.sending} onclick={() => edit(m.id, m.body)}>{t('Edit')}</button>
        {/if}
        {#if (mine || page?.you?.moderator || page?.group?.admin) && !m.envelope && !m.wheel}
          <button class="action" disabled={busy} onclick={() => update({ kind: 'remove', chat: active!.chat, id: m.id }, 'delete')}>
            {armed === 'delete' ? 'Delete this message for everyone?' : t('Delete')}
          </button>
        {/if}
      {/if}
      {#if !mine && room}
        <button class="action" disabled={busy} onclick={() => reporting = true}>{t('Report')}</button>
        {#if page?.you?.moderator && person && !person.moderator && !person.bot}
          <button class="action" disabled={busy} onclick={() => update({ kind: 'ban', id: person.id, on: !person.banned }, person.banned ? '' : 'ban')}>
            {armed === 'ban' ? 'Confirm ban' : t(person.banned ? 'Unban' : 'Ban')} · {person.name}
          </button>
        {/if}
      {/if}
    {:else if panel.kind === 'photo'}
      {@const files = panel.files}
      {@const index = panel.index}
      <div class="media"><Picture file={files[index]!} label={t('Photos')} load={picture}/></div>
      {#if files.length > 1}
        <div class="line">{#each files as file, i}
          <button class="thumbnail" aria-label={t('Photos') + ' ' + (i+1)} aria-pressed={index === i} onclick={() => open({ kind: 'photo', files, index: i })}>
            <Picture {file} load={picture}/>
          </button>
        {/each}</div>
      {/if}
    {:else if panel.kind === 'link'}
      {@const url = panel.url}
      <h3>Open external link?</h3>
      <p dir="ltr">{url}</p>
      <button class="action primary" disabled={busy} onclick={() => update({ kind: 'link', url })}>{t('Open')}</button>
    {:else if panel.kind === 'post' && post}
      <h3>{t('Community')} · {post.post.author?.name ?? 'Orien Network'}</h3>
      {#each [post.post, ...post.replies] as entry, i}
        <p>{#if i}<strong>{entry.author?.name}</strong> {/if}{entry.body ?? ''}</p>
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
      <Picker {act} {picture} {busy} gif={item => {
        draft!.gif = item;
        draft!.photos = [];
        close();
        void tick().then(focus);
      }}/>
    {:else if active && page && ['gift','envelope','wheel'].includes(panel.kind)}
      <Rewards {names} {panel} {act} {active} {owner} {client} {viewer} {run} {busy} {close} {changed}/>
    {/if}
  </div>
</div>

<style>
  .overlay { position: fixed; inset: 0; z-index: 12; display: grid; place-items: center; }
  .veil { position: absolute; inset: 0; background: #0007; width: 100%; height: 100%; }
  .dialog { position: relative; outline: none; background: var(--panel); padding: 15px 20px 21px; width: min(430px, 94vw); max-height: 86vh;
    border-radius: 15px; border: 1px solid var(--stroke); box-shadow: 0 18px 58px #0004; overflow: auto; display: grid; grid-template-columns: minmax(0,1fr); gap: 11px; font-size: 13px; }
  .large { width: min(86vw, 860px); }
  .wide { width: min(720px, 94vw); padding: 15px 28px 26px; }
  .media { height: 58vh; --fit: contain; }
  .thumbnail { height: 58px; width: 58px; border-radius: 6px; overflow: hidden; }
  .thumbnail[aria-pressed=true] { outline: 2px solid var(--accent); }
  .bar, .dialog :global(.line), .dialog :global(.person) { display: flex; align-items: center; gap: 7px; }
  .bar { justify-content: space-between; }
  .dialog :global(.line) { flex-wrap: wrap; }
  .dialog :global(.person) { flex: 1; border-radius: 6px; padding: 6px; text-align: left; width: 100%; }
  .dialog :global(.person:hover) { background: var(--selected); }
  .dialog :global(.primary) { background: var(--ink); color: var(--background); }
  .dialog :global(.primary:enabled:hover) { background: var(--accent); color: var(--background); }
  .dialog :global(small) { color: var(--dim); font-size: 12px; }
  .dialog :global(p) { white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
  .dialog :global(input), textarea { flex: 1; min-width: 0; width: 100%; padding: 9px; border: 1px solid var(--stroke); border-radius: 7px; background: var(--surface); color: var(--ink); font: inherit; }
</style>
