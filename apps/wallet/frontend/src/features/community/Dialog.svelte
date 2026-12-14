<script lang="ts">
  import UserLabel from '../messages/UserLabel.svelte';
  import { useWalletSettings } from '../settings/navigation.ts';
  import { autoGrow } from '../../components/autoGrow.ts';
  import { onMount, tick } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Repeat from '@lucide/svelte/icons/repeat-2';
  import QuoteIcon from '@lucide/svelte/icons/quote';
  import { repostAnchor } from './repostAnchor.ts';
  import Tip from './Tip.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem, shareText, type Post } from '../../services/community.ts';
  import { feed, type Dialog } from './feed.svelte.ts';
  import Profile from './Profile.svelte';
  import Quote from './Quote.svelte';
  import People from './People.svelte';
  import Rays from './Rays.svelte';
  import Emoji from './Emoji.svelte';
  import Gifs from './Gifs.svelte';

  let { dialog }: { dialog: Dialog } = $props();
  const { t } = display();
  const manageWallets = useWalletSettings();
  const f = feed();
  const title = $derived({
    photo:t('Photos'), emoji:t('React'), gif:t('Add a GIF'), delete:t('Delete'), tip:t('Tip'), share:t('Share'),
    repost:t('Repost'), moderate:t('More'), rays:'Rays', blocked:t('Manage blocks'),
    join:t(f.you ? 'Link a wallet' : 'Sign in'), card:t('Community'),
    list:dialog.kind === 'list' && dialog.which === 'following' ? t('Following') : t('Followers'),
  }[dialog.kind]);
  const pending = $derived(!!f.pending.dialog);
  let box: HTMLDivElement;
  // Repost is a small popover right at the button that was clicked, flipped
  // above it or pulled in from the edge to stay on screen.
  const popover = dialog.kind === 'repost';
  let place = $state<{ top: number; left: number }>();
  function position() {
    const rect = repostAnchor.rect;
    if (!popover || !box) return;
    const gap = 8, width = box.offsetWidth, height = box.offsetHeight;
    if (!rect) { place = { top: (innerHeight - height) / 2, left: (innerWidth - width) / 2 }; return; }
    const left = Math.min(Math.max(gap, rect.left), innerWidth - width - gap);
    const below = rect.bottom + 6;
    place = { left, top: below + height > innerHeight - gap ? Math.max(gap, rect.top - height - 6) : below };
  }
  let body = $state('');
  let sharing = $state(false);
  let action = $state<'block'|'report'>();
  function close() { if (!pending) f.dialog = undefined; }
  function keyboard(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault(); event.stopPropagation();
      close();
    } else if (event.key === 'Tab') {
      const items = [...box.querySelectorAll<HTMLElement>('button:enabled, input:enabled, textarea:enabled, summary, [tabindex="0"]')];
      const first = items[0], last = items[items.length-1];
      if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last?.focus(); }
      else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first?.focus(); }
    }
  }
  onMount(() => {
    const before = document.activeElement;
    f.issue = '';
    document.addEventListener('keydown',keyboard,true);
    position();
    addEventListener('resize', position);
    (box.querySelector<HTMLElement>('input,textarea') ?? box.querySelector('button'))?.focus({preventScroll:true});
    return () => {
      document.removeEventListener('keydown',keyboard,true);
      removeEventListener('resize', position);
      if (before instanceof HTMLElement && before.isConnected) before.focus({preventScroll:true});
    };
  });

  function perform(task: () => Promise<void>) {
    void f.run('dialog', async () => {
      await task();
      f.dialog = undefined;
    });
  }
  async function remove(p: Post) {
    await f.call({kind:'delete',id:p.id});
    if (p.parent) { await f.thread(p.parent); return; }
    for (const v of [...f.history,f.view]) {
      v.posts = v.posts.filter(row => row.id !== p.id);
      for (const row of v.posts) if (row.quote && !row.quote.gone && row.quote.id === p.id) row.quote = {gone:true};
    }
    if (f.view.id) { f.dialog = undefined; if (!f.back()) f.home(); }
    void f.updateRays();
  }
  async function repost(p: Post) {
    const result = await f.call({kind:'repost',id:p.id});
    f.patch(p.id, { reposted:result.reposted, reposts:Math.max(0,(p.reposts || 0) + (result.reposted ? 1 : -1)) });
    if (!f.view.id) void f.load();
    void f.updateRays();
  }
  async function copy(p: Post) {
    try { await navigator.clipboard.writeText(shareText(p)); f.toast(t('Copied')); }
    catch { f.toast('Couldn’t copy this post.'); }
    close();
  }
  async function share(p: Post) {
    const sent = await f.call({kind:'share',id:p.id,body:body.trim()});
    if (!sent.id) throw 'unconfirmed';
    f.actions.message({room:sent.id});
  }

  async function profile(name: string) {
    const data = await f.call({kind:'profile',name});
    return { profile:data, social:await f.call({kind:'social',id:data.account.id}) };
  }
</script>

{#snippet dismiss()}
  <button class="icon" aria-label={t('Close')} disabled={pending} onclick={close}><X size={17}/></button>
{/snippet}

<button class="shade" class:clear={popover} tabindex="-1" aria-label={t('Close')} onclick={close}></button>
<div class="modal" class:pop={popover} class:lightbox={dialog.kind === 'photo'} class:rewards={dialog.kind === 'rays' && !!f.rays} class:minicard={dialog.kind === 'card'}
  style:top={place ? place.top + 'px' : undefined} style:left={place ? place.left + 'px' : undefined}
  style:visibility={popover && !place ? 'hidden' : undefined}
  role="dialog" aria-modal="true" aria-label={title} bind:this={box}>
  {#if dialog.kind === 'card'}
    <div class="closer">{@render dismiss()}</div>
  {:else if !popover && (dialog.kind !== 'rays' || !f.rays)}
    <div class="line heading">
      <h2 class="grow">{title}</h2>
      {@render dismiss()}
    </div>
  {/if}
  {#if f.issue}<div class="notice" role="alert">{f.issue}</div>{/if}
  {#if dialog.kind === 'photo'}
    {#await f.picture(dialog.file)}
      <p class="notice">{t('Loading…')}</p>
    {:then src}
      <button class="photo" onclick={close}><img {src} alt={t('Photos')}/></button>
    {:catch}<div class="notice">{t('Not available')}</div>{/await}
  {:else if dialog.kind === 'emoji'}
    <Emoji post={dialog.post}/>
  {:else if dialog.kind === 'gif'}
    <Gifs draft={dialog.draft}/>
  {:else if dialog.kind === 'rays' && f.rays}
    <Rays rays={f.rays} {dismiss}/>
  {:else if dialog.kind === 'card'}
    {#await profile(dialog.name)}
      <p class="notice">{t('Loading…')}</p>
    {:then data}
      <Profile {...data} mini/>
    {:catch e}<p role="alert">{problem(e)}</p>{/await}
  {:else if dialog.kind === 'list' || dialog.kind === 'blocked'}
    {#await dialog.kind === 'list'
      ? f.call({kind:'list', id:dialog.person.id, which:dialog.which}).then(r => r.people)
      : f.call({kind:'blocked'}).then(r => r.blocked)}
      <p class="notice">{t('Loading…')}</p>
    {:then people}
      <People {people} blocked={dialog.kind === 'blocked'}/>
      {#if !people.length}<p class="notice">{t('Nothing here yet.')}</p>{/if}
    {:catch e}<p role="alert">{problem(e)}</p>{/await}
  {:else if dialog.kind === 'join'}
    <p>{t(f.you ? 'Link one of your wallets to your Orien Network profile to post, reply and react.' : 'Sign in to Orien Network to link a wallet.')}</p>
    <button class="action primary" onclick={() => { close(); manageWallets(); }}>{t(f.you ? 'Link a wallet' : 'Sign in')}</button>
  {:else if dialog.kind === 'moderate'}
    {@const person = dialog.person}
    {@const post = dialog.post}
    <strong><UserLabel {person} load={f.picture} size={30}/></strong>
    {#if action === 'report'}
      <textarea use:autoGrow={body} class="field" bind:value={body} rows="4" maxlength="1000" placeholder="What is wrong?"></textarea>
      <button class="action primary" disabled={pending || !body.trim()} onclick={() => perform(async () => {
        await f.call({kind:'report',target:post ? 'post':'account',id:post?.id ?? person.id,reason:body.trim()});
        f.toast('Report sent for review.');
      })}>{t('Send report')}</button>
    {:else if action === 'block'}
      <p>Block {person.name}? You won’t see each other’s posts or messages.</p>
      <button class="action primary" disabled={pending} onclick={() => perform(async () => {
        await f.call({kind:'block',id:person.id,block:true});
        f.replies = {}; f.home(); void f.loadRail(true);
      })}>{t('Block')} {person.name}</button>
    {:else}
      <button class="row" onclick={() => { if (f.verify(false)) action = 'report'; }}>{t('Report')} {post ? t('Post') : person.name}</button>
      <button class="row" onclick={() => { if (f.verify(false)) action = 'block'; }}>{t('Block')} {person.name}</button>
    {/if}
  {:else if dialog.kind === 'delete'}
    {@const post = dialog.post}
    <p>Delete this {post.parent ? 'reply' : 'post'}?</p>
    <button class="action primary" disabled={pending} onclick={() => perform(() => remove(post))}>{t('Delete')}</button>
  {:else if dialog.kind === 'repost'}
    {@const post = dialog.post}
    <button class="choice" disabled={pending} onclick={() => perform(() => repost(post))}>
      <Repeat size={18}/>{t(post.reposted ? 'Undo repost' : 'Repost')}
    </button>
    <button class="choice" disabled={pending || f.memory.drafts.main?.sending} onclick={() => f.quote(post)}>
      <QuoteIcon size={18}/>{t('Quote')}
    </button>
  {:else if dialog.kind === 'share'}
    {@const post = dialog.post}
    {#if sharing}
      <textarea use:autoGrow={body} class="field" bind:value={body} rows="3" maxlength="500" placeholder="Add a message (optional)"></textarea>
      <Quote {post} picture={f.picture}/>
      <button class="action primary" disabled={pending} onclick={() => perform(() => share(post))}>{t('Share')} · {t('Orien Group Chat')}</button>
    {:else}
      <button class="row" onclick={() => copy(post)}>{t('Copy')} · Text and link</button>
      <button class="row" onclick={() => { if (f.verify()) { sharing = true; void tick().then(() => box.querySelector('textarea')?.focus()); } }}>{t('Orien Group Chat')}</button>
    {/if}
  {:else if dialog.kind === 'tip'}
    <Tip {dialog}/>
  {/if}
  {#if pending}<p class="muted" role="status">{t('Loading…')}</p>{/if}
  {#if action || sharing || dialog.kind === 'delete' || dialog.kind === 'tip'}
    <button class="action" disabled={pending} onclick={close}>{t('Cancel')}</button>
  {/if}
</div>

<style>
  .shade { position: fixed; inset: 0; background: #0008; z-index: 5; cursor: default; }
  .modal { position: fixed; left: 50%; top: 50%; transform: translate(-50%,-50%); z-index: 6; width: min(430px,94vw);
    padding: 16px 20px 20px; overflow-y: auto; max-height: 86vh; border: 1px solid var(--stroke); background: var(--rail);
    border-radius: 12px; box-shadow: 0 14px 50px #0005; overscroll-behavior: contain; }
  .shade.clear { background: transparent; }
  .pop { transform: none; width: max-content; min-width: 190px; max-width: calc(100vw - 16px); padding: 6px; max-height: none;
    overflow: visible; border-radius: 14px; box-shadow: 0 8px 30px #0004; }
  .choice { display: flex; align-items: center; gap: 11px; width: 100%; padding: 10px 14px; border: 0; border-radius: 9px;
    background: transparent; color: inherit; font: inherit; font-weight: 600; text-align: left; cursor: pointer; white-space: nowrap; }
  .choice:hover:enabled, .choice:focus-visible { background: var(--selected); }
  .choice:disabled { opacity: .55; cursor: default; }
  .rewards { display: flex; flex-direction: column; width: min(464px, 94vw); max-height: min(640px, 86vh);
    padding: 0; border-radius: 18px; overflow: hidden; }
  .minicard { width: min(340px,94vw); padding: 0; border-radius: 16px; }
  .minicard > :global(p) { margin: 16px; }
  .closer { position: absolute; right: 8px; top: 8px; z-index: 2; }
  .closer :global(.icon) { background: #0009; color: #fff; }
  .heading { margin-bottom: 9px; }
  p { margin: 9px 0; line-height: 1.55; }
  .modal > .action { margin: 11px 5px 0 0; }
  .lightbox { width: fit-content; max-width: 95vw; max-height: 93vh; }
  .photo, img { display: block; max-width: 85vw; max-height: 75vh; object-fit: contain; }
</style>
