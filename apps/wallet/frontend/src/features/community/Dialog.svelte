<script lang="ts">
  import UserLabel from '../messages/UserLabel.svelte';
  import { useWalletSettings } from '../settings/navigation.ts';
  import { autoGrow } from '../../components/autoGrow.ts';
  import { onMount, tick } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Flag from '@lucide/svelte/icons/flag';
  import Ban from '@lucide/svelte/icons/ban';
  import Copy from '@lucide/svelte/icons/copy';
  import Chat from '@lucide/svelte/icons/message-circle';
  import Modal from '../../components/Modal.svelte';
  import Repeat from '@lucide/svelte/icons/repeat-2';
  import QuoteIcon from '@lucide/svelte/icons/quote';
  import { repostAnchor } from './repostAnchor.ts';
  import Tip from './Tip.svelte';
  import Spotlight from './Spotlight.svelte';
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
  const { t, tr } = display();
  const manageWallets = useWalletSettings();
  const f = feed();
  let action = $state<'block'|'report' | undefined>(dialog.kind === 'moderate' ? dialog.action : undefined);
  const title = $derived({
    photo:t('Photos'), emoji:t('React'), gif:t('Add a GIF'), delete:t('Delete'), tip:t('Tip'), share:t('Share'),
    repost:t('Repost'), moderate:t(action === 'report' ? 'Report' : action === 'block' ? 'Block' : 'More'), rays:'Rays', blocked:t('Manage blocks'), spotlight:t('Spotlight this post'),
    join:t(f.you ? 'Link a wallet' : 'Sign in'), card:t('Community'),
    list:dialog.kind === 'list' && dialog.which === 'following' ? t('Following') : t('Followers'),
  }[dialog.kind]);
  const subtitle = $derived<string | undefined>({
    delete: 'This can’t be undone.', share: 'Send this post to someone.', join: undefined, moderate: undefined,
    blocked: 'People you’ve blocked can’t see your posts.', emoji: undefined,
  }[dialog.kind as string]);
  const pending = $derived(!!f.pending.dialog);
  let box = $state<HTMLDivElement>();
  const popover = $derived(dialog.kind === 'repost');
  const rewards = $derived(dialog.kind === 'rays' && !!f.rays);
  const lightbox = $derived(dialog.kind === 'photo');
  const card = $derived(dialog.kind === 'card');
  let body = $state('');
  let sharing = $state(false);
  const footed = $derived(!!action || sharing || dialog.kind === 'delete' || dialog.kind === 'join');
  function close() { if (!pending) f.dialog = undefined; }
  onMount(() => { f.issue = ''; });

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
      v.spotlight = v.spotlight?.filter(row => row.id !== p.id);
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

{#snippet foot()}
  {#if dialog.kind === 'join'}
    <button class="action primary" onclick={() => { close(); manageWallets(); }}>{t(f.you ? 'Link a wallet' : 'Sign in')}</button>
    <button class="action" onclick={close}>{t('Cancel')}</button>
  {:else if dialog.kind === 'delete'}
    {@const post = dialog.post}
    <button class="action primary danger" disabled={pending} onclick={() => perform(() => remove(post))}>{t('Delete')}</button>
    <button class="action" disabled={pending} onclick={close}>{t('Cancel')}</button>
  {:else if dialog.kind === 'moderate' && action === 'report'}
    {@const person = dialog.person}
    {@const post = dialog.post}
    <button class="action primary" disabled={pending || !body.trim()} onclick={() => perform(async () => {
      await f.call({kind:'report',target:post ? 'post':'account',id:post?.id ?? person.id,reason:body.trim()});
      f.toast('Report sent for review.');
    })}>{t('Send report')}</button>
    <button class="action" disabled={pending} onclick={close}>{t('Cancel')}</button>
  {:else if dialog.kind === 'moderate' && action === 'block'}
    {@const person = dialog.person}
    <button class="action primary danger" disabled={pending} onclick={() => perform(async () => {
      await f.call({kind:'block',id:person.id,block:true});
      f.replies = {}; f.home(); void f.loadRail(true);
    })}>{t('Block')} {person.name}</button>
    <button class="action" disabled={pending} onclick={close}>{t('Cancel')}</button>
  {:else if dialog.kind === 'share' && sharing}
    {@const post = dialog.post}
    <button class="action primary" disabled={pending} onclick={() => perform(() => share(post))}>{t('Share')} · {t('Orien Group Chat')}</button>
    <button class="action" disabled={pending} onclick={close}>{t('Cancel')}</button>
  {/if}
{/snippet}

{#if dialog.kind === 'tip'}
  <Tip {dialog}/>
{:else if dialog.kind === 'spotlight'}
  <Spotlight post={dialog.post}/>
{:else}
<Modal z={6} {title} {subtitle} {close} busy={pending} {popover} anchor={repostAnchor.rect} bare={lightbox || rewards || card}
  size={lightbox ? 'fit' : card ? 'sm' : 'md'}
  footer={footed ? foot : undefined} bind:frame={box}>
  {#if f.issue}<div class="notice" role="alert">{tr(f.issue)}</div>{/if}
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
    <div class="closer">{@render dismiss()}</div>
    <div class="minicard">
      {#await profile(dialog.name)}
        <p class="notice">{t('Loading…')}</p>
      {:then data}
        <Profile {...data} mini/>
      {:catch e}<p role="alert">{problem(e)}</p>{/await}
    </div>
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
    <p class="lede">{t(f.you ? 'Link one of your wallets to your Orien Network profile to post, reply and react.' : 'Sign in to Orien Network to link a wallet.')}</p>
  {:else if dialog.kind === 'moderate'}
    {@const person = dialog.person}
    {@const post = dialog.post}
    <div class="who"><UserLabel {person} load={f.picture} size={36}/></div>
    {#if action === 'report'}
      <textarea use:autoGrow={body} class="field" bind:value={body} rows="4" maxlength="1000" placeholder="What is wrong?" aria-label={t('Report')}></textarea>
    {:else if action === 'block'}
      <p class="lede">Block {person.name}? You won’t see each other’s posts or messages.</p>
    {:else}
      <div class="options">
        <button class="option" onclick={() => { if (f.verify(false)) action = 'report'; }}><Flag size={17}/>{t('Report')} {post ? t('Post') : person.name}</button>
        <button class="option" onclick={() => { if (f.verify(false)) action = 'block'; }}><Ban size={17}/>{t('Block')} {person.name}</button>
      </div>
    {/if}
  {:else if dialog.kind === 'delete'}
    {@const post = dialog.post}
    <p class="lede">Delete this {post.parent ? 'reply' : 'post'}?</p>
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
      <textarea use:autoGrow={body} class="field" bind:value={body} rows="3" maxlength="500" placeholder="Add a message (optional)" aria-label="Message"></textarea>
      <Quote {post} picture={f.picture}/>
    {:else}
      <div class="options">
        <button class="option" onclick={() => copy(post)}><Copy size={17}/><span>{t('Copy')}<small>Text and link</small></span></button>
        <button class="option" onclick={() => { if (f.verify()) { sharing = true; void tick().then(() => box?.querySelector('textarea')?.focus()); } }}><Chat size={17}/>{t('Orien Group Chat')}</button>
      </div>
    {/if}
  {/if}
  {#if pending}<p class="muted" role="status">{t('Loading…')}</p>{/if}
</Modal>
{/if}

<style>
  .lede { line-height: 1.55; color: var(--quiet); font-size: 14px; }
  .who { display: flex; font-weight: 600; font-size: 15px; }
  .options { display: grid; gap: 8px; }
  .option { display: flex; align-items: center; gap: 13px; width: 100%; min-height: 52px; padding: 0 16px; border-radius: 14px; text-align: left;
    background: var(--surface); border: 1px solid var(--divider); font-size: 14px; font-weight: 540; transition: background .15s, border-color .15s; }
  .option:enabled:hover, .option:focus-visible { background: var(--selected); border-color: var(--stroke); }
  .option span { display: grid; }
  .option small { color: var(--dim); font-size: 12px; font-weight: 400; }
  .choice { display: flex; align-items: center; gap: 11px; width: 100%; padding: 10px 14px; border: 0; border-radius: 10px;
    background: transparent; color: inherit; font: inherit; font-weight: 600; text-align: left; cursor: pointer; white-space: nowrap; }
  .choice:hover:enabled, .choice:focus-visible { background: var(--selected); }
  .choice:disabled { opacity: .55; cursor: default; }
  .danger { background: #c4372f !important; color: #fff !important; }
  .danger:enabled:hover { background: #d9453c !important; }
  .photo, img { display: block; max-width: 85vw; max-height: 75vh; object-fit: contain; border-radius: 18px; }
  .notice { color: var(--dim); }
  .minicard { --card-corner: 21px; }
  .minicard > p { margin: 0; padding: 20px 16px 20px 60px; }
  /* The mini profile card does not clip: a Rays shop frame's wings or tail can stand out past
     its edge. Its banner rounds its own corners instead (Profile.svelte). */
  :global(.frame.bare:has(> .body > .minicard)), :global(.frame.bare:has(> .body > .minicard) > .body) { overflow: visible; }
  .closer { position: absolute; left: 8px; top: 8px; z-index: 2; }
  .closer :global(.icon) { width: 32px; height: 32px; border-radius: 50%; background: #0009; color: #fff; }
  @media (pointer: coarse) { .closer :global(.icon) { width: 44px; height: 44px; } }
  .field { width: 100%; padding: 12px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); color: var(--ink); font: inherit; line-height: 1.5; }
</style>
