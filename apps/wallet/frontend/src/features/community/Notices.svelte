<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Stamp from '@lucide/svelte/icons/stamp';
  import { passport, stampActivity } from '../passport/context.ts';
  import Bell from '@lucide/svelte/icons/bell';
  import ShieldUser from '@lucide/svelte/icons/shield-user';
  import { lift, popup } from '../../components/popup.ts';
  import { display } from '../../preferences.svelte.ts';
  import { headlines, problem, units, type CommunityClient, type MessageTarget, type Notice } from '../../services/community.ts';
  import { named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sign from '../looks/Sign.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import Face from '../staking/Face.svelte';
  import Phrase from '../../components/Phrase.svelte';
  import { stoppedLabel } from '../../services/staking.ts';
  import { phone } from '../../platform.ts';

  let { client, viewer, picture, message, profile, post, video, trade, stake, disabled = false }: {
    client: CommunityClient; viewer: number; picture: CommunityClient['picture']; disabled?: boolean;
    message: (target: MessageTarget) => void; profile: (name: string) => void; post: (id: number) => void;
    /** Plays an OrienTube video. Without it, this app has none to announce. */
    video?: (id: string) => void;
    /** Opens the Exchange. Without it, this app has none, and trades aren't listed. */
    trade?: () => void;
    /** Opens the Staking page at a validator. Without it, this app has none, and stopped validators aren't listed. */
    stake?: (validator: string) => void;
  } = $props();

  const { t, tr, format, settings } = display();
  const activity = stampActivity();
  const openPassport = passport();
  const awards = $derived(activity?.forViewer(viewer) ?? []);
  let trigger = $state<HTMLButtonElement>();
  let layer = $state<HTMLDivElement>();
  let visible = $state(false);
  let unread = $state(false);
  let items = $state.raw<Notice[]>();
  let issue = $state('');
  let revision = 0;

  async function refresh(opening = false) {
    const request = ++revision;
    try {
      const answer = await client.request(viewer, { kind: 'notices' });
      if (request !== revision) return;
      const notices = answer.notices.filter(n => (video || n.kind !== 'video') && (trade || n.kind !== 'trade') && (stake || n.kind !== 'validator'));
      items = notices;
      // Direct messages already have a separate unread indicator in the sidebar.
      unread = notices.some(n => n.unseen && n.kind !== 'message');
      if (!opening || !notices.some(n => n.unseen)) return;
      await tick();
      if (request !== revision || !visible) return;
      await client.request(viewer, { kind: 'seen' });
      if (request === revision) unread = false;
    } catch (error) {
      if (request === revision && opening && visible) issue = problem(error);
    }
  }

  onMount(() => {
    void refresh();
    const timer = setInterval(() => {
      if (!visible && !document.hidden && document.hasFocus()) void refresh();
    }, 30_000);
    return () => { revision++; clearInterval(timer); };
  });

  function position(panel: HTMLElement, button: HTMLElement) {
    const rect = button.getBoundingClientRect();
    panel.style.setProperty('--bell-left', Math.round(rect.left) + 'px');
    panel.style.setProperty('--bell-top', Math.round(rect.bottom + 10) + 'px');
  }
  function close() { visible = false; }
  async function show() {
    issue = '';
    visible = true;
    void refresh(true);
    await tick();
    layer?.focus({ preventScroll: true });
  }
  function follow(n: Notice) {
    close();
    if (n.kind === 'message' && n.conversation) message({ conversation: n.conversation });
    else if (n.kind.startsWith('room_')) message({ room: n.message ?? 0 });
    else if (n.kind === 'follow' && n.people?.[0]) profile(n.people[0].name);
    else if (n.kind === 'trade') trade?.();
    else if (n.kind === 'validator') stake?.(n.validator ?? '');
    else if (n.kind === 'video' && n.video) video?.(n.video);
    else if (n.post) post(n.post);
  }
  function ago(time: number) {
    const elapsed = Date.now() / 1000 - time;
    if (elapsed < 60) return 'just now';
    if (elapsed < 3600) return Math.floor(elapsed / 60) + ' min ago';
    if (elapsed < 86400) return Math.floor(elapsed / 3600) + ' h ago';
    return new Date(time * 1000).toLocaleDateString(settings.language, { month: 'short', day: 'numeric' });
  }
  function action(n: Notice) {
    const theirs = n.post_kind && n.post_kind !== 'post' ? 'the network’s post about you' : n.reply ? 'your reply' : 'your post';
    const emoji = n.emojis?.join(' ') || '';
    // A super reaction says so, in the person's language.
    if (n.super && n.kind === 'react') return format(n.post_kind && n.post_kind !== 'post' ? 'super reacted {0} to the network’s post about you'
      : n.reply ? 'super reacted {0} to your reply' : 'super reacted {0} to your post', emoji);
    if (n.super && n.kind === 'room_react') return format('super reacted {0} to your message in the Orien group chat', emoji);
    switch (n.kind) {
      case 'reply': return 'replied to ' + theirs;
      case 'also': return 'also replied to a post you replied to';
      case 'react': return 'reacted ' + emoji + ' to ' + theirs;
      case 'message': return n.listing ? 'wrote to you about ' + n.listing : 'wrote to you';
      case 'room_reply': return 'replied to you in the Orien group chat';
      case 'room_react': return 'reacted ' + emoji + ' to your message in the Orien group chat';
      case 'room_mention': return 'mentioned you in the Orien group chat';
      case 'mention': return n.reply ? 'mentioned you in a reply' : 'mentioned you in a post';
      case 'repost': return 'reposted ' + theirs;
      case 'quote': return 'quoted your post';
      case 'follow': return 'followed you';
      case 'video': return 'posted a new video';
      case 'trade': {
        const btc = n.coin === 'btc';
        const paid = ((n.amount ?? 0) / (btc ? 1e8 : 1e9)).toLocaleString(undefined, { maximumFractionDigits: btc ? 8 : 4 }) + (btc ? ' BTC' : ' SOL');
        return format(n.side === 'buy' ? 'sold {0} ORN to your buy order for {1}'
          : n.state === 'done' ? 'bought your {0} ORN for {1}' : 'took your offer: {0} ORN for {1}', units(n.orn), paid);
      }
      case 'tip': return 'tipped you ' + units(n.orn) + ' ORN for your post';
      default: return '';
    }
  }
</script>

<svelte:window onresize={close}/>
<button bind:this={trigger} class="icon bell" {disabled} title={t('Notifications')} aria-label={t('Notifications')}
  aria-haspopup="dialog" aria-expanded={visible} onclick={() => visible ? close() : show()}>
  <Bell size={16}/>{#if unread || awards.length}<i></i>{/if}
</button>
<!-- At the wallet's root, not in the page's top bar: a page's own button and text styles must not reach it. -->
{#if visible && trigger}
  <div class="mount"><div class="layer" role="dialog" aria-label={t('Notifications')} tabindex="-1" bind:this={layer} use:lift use:popup={{ trigger, close, position }}>
    <button class="dismiss" tabindex="-1" aria-label={t('Close')} onclick={close}></button>
    <div class="sheet">
      {#if phone}
        <div class="bar"><h2>{t('Notifications')}</h2><button class="done" onclick={close}>{t('Done')}</button></div>
      {:else}
        <h2>{t('Notifications')}</h2>
      {/if}
      <div class="list">
        {#each awards as award (award.key)}
          <button class="entry unseen" onclick={() => { close(); openPassport?.(undefined, false, award.key); }}>
            <span class="validator"><Stamp size={20}/></span>
            <span class="body">{t('Passport stamp earned')}<br/><b>{tr(award.title)}</b></span>
          </button>
        {/each}
        {#if issue}<p role="alert">{issue}</p>{/if}
        {#if !awards.length && !items && !issue}
          <p>{t('Loading…')}</p>
        {:else if !awards.length && !items?.length && !issue}
          <p>{t('Nothing yet. Replies, reactions and messages show up here.')}</p>
        {/if}
        {#each items ?? [] as n}
          {@const people = n.people?.length ? n.people : [{ name: n.name || 'Someone', picture: n.picture }]}
          <button class="entry" class:unseen={n.unseen} onclick={() => follow(n)}>
            <span class="faces">
              {#if n.kind === 'network'}
                <Avatar name="Orien Network" kind="room" size={40}/>
              {:else if n.kind === 'validator'}
                <span class="validator">{#if n.name}<Face name={n.name} file={n.picture} load={picture} size={40}/>{:else}<ShieldUser size={20}/>{/if}</span>
              {:else}
                {#each people.slice(0, 2) as person, i}
                  {#if i}
                    <span class="second"><span><Avatar name={person.name} file={person.picture} look={n.people?.length ? undefined : null} load={picture} size={22}/></span></span>
                  {:else}
                    <span><Avatar name={person.name} file={person.picture} look={n.people?.length ? undefined : null} load={picture} size={40}/></span>
                  {/if}
                {/each}
              {/if}
            </span>
            <span class="body">
              {#if n.kind === 'network'}
                <b>Orien Network</b> posted about you: <b>{headlines[n.post_kind ?? ''] || 'news'}</b>
              {:else if n.kind === 'validator'}
                <Phrase text={t(stoppedLabel(n.why, !!n.name))} values={[n.name ?? '']} bold={[0]}/>
              {:else}
                {#each people as person, i}
                  {#if i}{i === people.length - 1 && !n.others ? ' and ' : ', '}{/if}{#if n.people?.length}<b use:named={lookOf(person)}>{person.name}</b><Sign look={lookOf(person)} size={13}/>{:else}<b>{person.name}</b>{/if}
                {/each}{#if n.others}{' and ' + n.others} {n.others === 1 ? 'other' : 'others'}{/if}
                {#if n.super}<span class="super-mark" aria-hidden="true"></span>{/if}
                {action(n)}
              {/if}
              {#if n.text}<span class="excerpt">{n.text}</span>{/if}
              <time>{ago(n.time)}</time>
            </span>
          </button>
        {/each}
      </div>
    </div>
  </div></div>
{/if}

<style>
  .mount { display: contents; }
  .bell { position: relative; }
  .bell i { position: absolute; right: 4px; top: 5px; width: 7px; height: 7px; border-radius: 50%; background: var(--accent); }
  .layer { position: fixed; inset: 0; z-index: 55; }
  .dismiss { position: absolute; inset: 0; width: 100%; height: 100%; cursor: default; }
  .sheet {
    position: absolute; top: var(--bell-top); left: clamp(12px, var(--bell-left), 100vw - 412px);
    width: min(400px, 100vw - 24px); max-height: min(70vh, 560px, 100vh - var(--bell-top) - 12px);
    display: flex; flex-direction: column; overflow: hidden; border-radius: 20px;
    background: var(--surface); border: 1px solid var(--stroke); color: var(--ink);
    box-shadow: 0 24px 60px #0008, 0 2px 8px #0004;
  }
  .sheet h2 { padding: 16px 20px; font-size: 16px; font-weight: 700; border-bottom: 1px solid var(--stroke); }
  .list { overflow-y: auto; overscroll-behavior: contain; padding: 6px; }
  .list p { padding: 34px 20px; text-align: center; font-size: 13px; color: var(--dim); }
  .entry { display: grid; grid-template-columns: 40px minmax(0, 1fr); gap: 12px; align-items: start;
    width: 100%; padding: 12px 14px; text-align: left; border-radius: 14px; }
  .entry + .entry { margin-top: 2px; }
  .unseen, .entry:is(:hover, :focus-visible) { background: var(--selected); }
  .entry:is(:hover, :focus-visible) { box-shadow: inset 0 0 0 1px var(--stroke); }
  .faces { position: relative; }
  .validator { display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; color: var(--quiet);
    box-shadow: 0 0 0 1px var(--stroke); }
  /* The second face sits small on the first one's corner, in a ring of the
     sheet's colour. Its frame is drawn at that size, whole: its horns, ears,
     hat or wings may rest on the first face (as in the phone app). */
  .second { position: absolute; bottom: -8px; right: -8px; z-index: 2; display: grid; padding: 2px; border-radius: 50%; background: var(--surface); }
  .second > span { display: grid; border-radius: 50%; clip-path: circle(50%); }
  .second > span:has(> :global(.look-frame)) { clip-path: none; }
  .body { font-size: 13.5px; color: var(--quiet); }
  .body b { color: var(--ink); font-weight: 600; }
  .body .super-mark { vertical-align: -.12em; margin-inline: 1px 0; }
  .excerpt { display: block; margin-top: 3px; font-size: 13px; color: var(--dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .body time { display: block; margin-top: 4px; font-size: 11.5px; color: var(--dim); }
  /* iPhone: a full-height sheet over the page and tab bar, with a Done button. */
  :global(.phone) .layer { background: #0008; }
  :global(.phone) .sheet {
    inset: calc(env(safe-area-inset-top) + 10px) 0 0; width: auto; max-height: none;
    border-radius: 14px 14px 0 0; border-width: 0; box-shadow: 0 -10px 40px #0006;
  }
  :global(.phone) .bar { display: flex; align-items: center; min-height: 52px; padding: 0 8px 0 16px; border-bottom: 1px solid var(--stroke); }
  :global(.phone) .bar h2 { flex: 1; padding: 0; border: 0; font-size: 1.0625rem; font-weight: 600; }
  :global(.phone) .done { min-height: 44px; padding: 0 8px; color: var(--accent); font-size: 1.0625rem; font-weight: 600; }
  :global(.phone) .list { flex: 1; padding: 0 0 calc(12px + env(safe-area-inset-bottom)); }
  :global(.phone) .entry { padding: 12px 16px; border-radius: 0; }
  :global(.phone) .entry + .entry { margin-top: 0; }
  :global(.phone) .entry:is(:hover, :focus-visible) { box-shadow: none; }
</style>
