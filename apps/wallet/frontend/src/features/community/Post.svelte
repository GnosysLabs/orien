<script lang="ts">
  import { tick } from 'svelte';
  import Coins from '@lucide/svelte/icons/coins';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import Repeat from '@lucide/svelte/icons/repeat-2';
  import { repostAnchor } from './repostAnchor.ts';
  import Reply from '@lucide/svelte/icons/reply';
  import Share from '@lucide/svelte/icons/share';
  import Smile from '@lucide/svelte/icons/smile-plus';
  import Sun from '@lucide/svelte/icons/sun';
  import Ray from '../../components/Ray.svelte';
  import Trash from '@lucide/svelte/icons/trash-2';
  import { display } from '../../preferences.svelte.ts';
  import { arrange, headlines, units, type Post } from '../../services/community.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import { frameOf, named } from '../looks/looks.ts';
  import { rests } from '../looks/rest.ts';
  import Sign from '../looks/Sign.svelte';
  import { feed } from './feed.svelte.ts';
  import Composer from './Composer.svelte';
  import Story from './Story.svelte';
  import Content from './Content.svelte';
  import { phone, portal } from '../../platform.ts';
  import { superBurst } from '../../components/superBurst.ts';
  import { superChip, superTitle } from '../looks/supers.svelte.ts';
  import { countdown } from './spotlight.ts';

  /** `spotlit`: shown on top of People, paid for with Rays, with its time left. */
  let { post, spotlit = false }: { post: Post; spotlit?: boolean } = $props();
  const f = feed();
  const { t, format, settings } = display();
  const thread = $derived(f.replies[post.id]);
  const reposts = $derived(post.reposters?.people ?? (post.reposted_by ? [post.reposted_by] : []));
  let article: HTMLElement;
  const relative = $derived(new Intl.RelativeTimeFormat(settings.language, { numeric: 'auto', style: 'short' }));
  function when(created: number) {
    const seconds = Math.max(0, f.now - created);
    if (seconds < 60) return relative.format(0, 'second');
    if (seconds < 3600) return relative.format(-Math.floor(seconds / 60), 'minute');
    if (seconds < 86400) return relative.format(-Math.floor(seconds / 3600), 'hour');
    if (seconds < 604800) return relative.format(-Math.floor(seconds / 86400), 'day');
    return new Date(created * 1000).toLocaleDateString(settings.language, {month:'short', day:'numeric', year:'numeric'});
  }
  /** Tells the feed once the post was in view for a second: half of it, or a good part of the screen. */
  function watched(node: HTMLElement) {
    let timer: ReturnType<typeof setInterval> | undefined;
    const stop = () => { clearInterval(timer); timer = undefined; };
    const observer = new IntersectionObserver(entries => {
      const { isIntersecting, intersectionRatio, intersectionRect, rootBounds } = entries[entries.length - 1]!;
      const read = isIntersecting && (intersectionRatio >= .5 || intersectionRect.height >= (rootBounds?.height ?? innerHeight) * .4);
      if (!read) stop();
      else timer ??= setInterval(() => {
        if (document.hidden) return;
        stop();
        observer.disconnect();
        f.saw(post);
      }, 1000);
    }, { threshold: [0, .1, .2, .3, .4, .5, .75, 1] });
    observer.observe(node);
    return { destroy: () => { stop(); observer.disconnect(); } };
  }
  function toggle() {
    f.toggleReplies(post);
    if (thread?.open) void tick().then(() => article.querySelector('textarea')?.focus({preventScroll:true}));
  }
  function hold(button: HTMLButtonElement, names: string) {
    let timer: ReturnType<typeof setTimeout>;
    let held = false;
    function start(e: PointerEvent) {
      held = false;
      if (names && e.pointerType !== 'mouse') timer = setTimeout(() => { held = true; f.toast(names); }, 450);
    }
    function stop() { clearTimeout(timer); }
    function click(e: MouseEvent) {
      if (held) { e.preventDefault(); e.stopImmediatePropagation(); held = false; }
    }
    button.addEventListener('pointerdown',start);
    button.addEventListener('pointerup',stop);
    button.addEventListener('pointercancel',stop);
    button.addEventListener('click',click,true);
    return { update: (value: string) => names = value, destroy: stop };
  }
</script>

{#snippet head(p: Post, small = false)}
  {@const person = p.author}
  {@const name = person?.name ?? 'Orien Network'}
  <div class="line heading">
    {#if person}
      <button aria-label={name} data-mp-name={name} data-mp-id={person.id} onclick={() => f.dialog = {kind:'card', name, person}}>
        <Avatar {name} file={person.picture} look={person.look} load={f.picture} size={small ? 26 : 35}/>
      </button>
      <button class="name signed" data-mp-name={name} data-mp-id={person.id} onclick={() => f.profile(name)}><span class="crop" use:named={person.look}>{name}</span><Sign look={person.look} size={16}/></button>
    {:else}
      <Avatar {name} kind="room"/>
      <div><strong>{headlines[p.kind] || name}</strong><div class="muted">{name}</div></div>
    {/if}
    <button class="muted" title={new Date(p.created * 1000).toLocaleString()} onclick={() => f.post(p.parent ?? p.id)}>
      <time datetime={new Date(p.created * 1000).toISOString()}>{when(p.created)}</time>
    </button>
    <div class="grow"></div>
    {#if p.mine && p.kind === 'post' && !p.parent && !p.reposted_by}
      <button class="icon" title={t('Spotlight this post')} aria-label={t('Spotlight this post')}
        onclick={() => { if (f.verify()) f.dialog = {kind:'spotlight',post:p}; }}><Sun size={16}/></button>
    {/if}
    {#if p.mine}
      <button class="icon" title={t('Delete')} aria-label={t('Delete')} onclick={() => f.dialog = {kind:'delete',post:p}}><Trash size={15}/></button>
    {:else if person}
      <button class="icon" title={t('More')} aria-label={t('More')} onclick={() => f.dialog = {kind:'moderate',person,post:p}}><Ellipsis size={17}/></button>
    {/if}
  </div>
{/snippet}

{#snippet actions(p: Post, answerable = false)}
  <div class="line wrap actions">
    {#if !p.parent}
      <button class="icon" title={t('Reply')} aria-label={t('Reply')} aria-expanded={!!thread?.open}
        aria-pressed={!!thread?.open} onclick={toggle}><MessageCircle size={15}/>{p.replies || ''}</button>
      <button class="icon" title={t('Repost')} aria-label={t('Repost')} aria-pressed={!!p.reposted}
        onclick={event => { if (f.verify()) { repostAnchor.rect = event.currentTarget.getBoundingClientRect(); f.dialog = { kind:'repost',post:p }; } }}><Repeat size={16}/>{p.reposts || ''}</button>
    {/if}
    {#each p.reactions ?? [] as reaction (reaction.emoji)}
      {@const names = reaction.names ?? []}
      {@const who = [...names, ...(reaction.count > names.length && names.length ? [reaction.count - names.length + ' more'] : [])].join(', ')}
      {@const supers = superTitle(reaction, format, t)}
      <!-- A super reaction's chip has a prismatic edge and bursts when one is new.
           Yours stays: clicking it plays its burst again instead of taking it back. -->
      <button class="icon chip" class:super-chip={!!reaction.super} title={supers}
        aria-label={[who ? reaction.emoji + ' · ' + who : reaction.emoji, supers].filter(Boolean).join(' · ')}
        data-zoom-emoji={reaction.emoji} data-zoom-who={who} data-post-chip={p.id} use:hold={who} aria-pressed={reaction.me}
        use:superChip={{ place: 'post', id: p.id, emoji: reaction.emoji, super: reaction.super, super_at: reaction.super_at }}
        disabled={f.pending['react'+p.id] && !reaction.super_me}
        onclick={event => reaction.super_me ? superBurst(event.currentTarget) : f.react(p,reaction.emoji)}>
        {#if reaction.super}<span class="super-mark" aria-hidden="true"></span>{/if}{reaction.emoji} {reaction.count}</button>
    {/each}
    <button class="icon" title={t('React')} aria-label={t('React')} disabled={f.pending['react'+p.id]}
      onclick={() => { if (f.verify()) f.dialog = { kind:'emoji',post:p }; }}><Smile size={16}/></button>
    {#if answerable && thread}
      <button class="icon" onclick={() => { if (f.verify()) thread.answer = thread.answer === p.id ? undefined : p.id; }}><Reply size={14}/>{t('Reply')}</button>
    {/if}
    {#if !portal && !p.mine && p.author?.tip_to}
      <button class="icon" aria-label={t('Tip')} title={t('Tip')} onclick={() => {
        if (p.author?.tip_to && f.verify(false)) f.dialog = { kind:'tip', post:p, name:p.author.name, to:p.author.tip_to };
      }}><Coins size={15}/>{phone ? '' : t('Tip')}</button>
    {/if}
    {#if p.tips?.count}
      <span class="muted" title={p.tips.count + (p.tips.count === 1 ? ' tip' : ' tips')}>{units(p.tips.orn)} ORN · {p.tips.count} {p.tips.count === 1 ? 'tip' : 'tips'}</span>
    {/if}
    {#if p.rays}
      <button class="line sun" aria-label={'+' + p.rays + ' Rays'} onclick={() => f.rays?.active ? f.dialog = {kind:'rays'} : f.toast('Rays earned by the author')}>
        <Ray size={14}/>+{p.rays}{phone ? '' : ' Rays'}
      </button>
    {/if}
    {#if !p.parent}
      <button class="icon share" title={t('Share')} aria-label={t('Share')} onclick={() => { if (f.verify(false)) f.dialog = {kind:'share',post:p}; }}><Share size={15}/></button>
    {/if}
  </div>
{/snippet}

{#snippet comment(p: Post)}
  <div class="comment">
    {@render head(p,true)}
    <div class="body"><Content post={p}/>{@render actions(p,true)}</div>
  </div>
{/snippet}

<article bind:this={article} use:rests use:watched class:spotlit class:tall={!!frameOf(lookOf(post.author))?.reach}>
  {#if spotlit && post.spotlight}
    <div class="line sun lit"><Sun size={14}/>{countdown(post.spotlight.ends, f.now, format)}</div>
  {/if}
  {#if reposts.length}
    <div class="line wrap muted repost">
      <Repeat size={14}/> Reposted by
      {#each reposts as person}
        <button class="line" onclick={() => f.profile(person.name)}>
          <Avatar name={person.name} id={person.id} file={person.picture} look={lookOf(person)} size={18} load={f.picture}/><span use:named={lookOf(person)}>{person.you || person.id === f.you?.id ? t('You') : person.name}</span>
        </button>
      {/each}
      {#if post.reposters && post.reposters.count > reposts.length}and {post.reposters.count - reposts.length} others{/if}
    </div>
  {/if}
  {@render head(post)}
  <div class="main">
    {#if post.kind === 'post'}<Content {post}/>{:else}<Story {post}/>{/if}
    {@render actions(post)}
  </div>
  {#if thread?.open}
    <div class="thread">
      {#if thread.busy && !thread.items.length}<p class="notice" role="status">{t('Loading…')}</p>{/if}
      {#if thread.error}<div class="notice" role="alert">{thread.error}<button class="action" onclick={() => f.thread(post.id)}>{t('Try again')}</button></div>{/if}
      {#each arrange(thread.items) as row (row.root.id)}
        {@render comment(row.root)}
        {@const target = thread.answer === row.root.id ? row.root : row.children.find(c => c.id === thread.answer)}
        {#if row.children.length || target}
          <div class="children">
            {#each row.children as child (child.id)}{@render comment(child)}{/each}
            {#if target && f.you?.verified}
              <!-- Replies to a reply stay one level down, under the top comment, with an @mention. -->
              {#key target.id}<Composer parent={post.id} reply={row.root.id} to={target.id !== row.root.id ? target.id : undefined}
                name={target.author?.name} mention={target.id !== row.root.id ? target.author?.name : undefined}/>{/key}
            {/if}
          </div>
        {/if}
      {/each}
      {#if !f.you?.verified}
        <button class="action" onclick={() => f.dialog = {kind:'join'}}>{t(f.you ? 'Link a wallet' : 'Sign in')} to reply</button>
      {:else if !thread.answer}
        <Composer parent={post.id}/>
      {/if}
    </div>
  {/if}
</article>

<style>
  article { position: relative; isolation: isolate; padding: 18px 0 13px; border-bottom: 1px solid var(--divider); }
  .main, .thread { margin-left: 44px; }
  .thread { border-top: 1px solid var(--divider); padding-top: 6px; margin-top: 10px; }
  .comment { padding: 10px 0 3px; font-size: 13px; }
  .comment .body { margin-left: 35px; }
  .children { padding-left: 15px; margin-left: 12px; border-left: 1px solid var(--stroke); }
  .actions { gap: 4px; margin-top: 10px; margin-left: -6px; }
  .actions .icon { font-size: 12px; min-height: 26px; gap: 5px; }
  .heading .muted { flex: none; }
  /* The name crops before its star sign does. */
  .signed { display: inline-flex; align-items: center; min-width: 0; }
  .comment .actions { margin-top: 5px; }
  .share { margin-left: auto; }
  .chip { border: 1px solid var(--stroke); padding-inline: 7px; border-radius: 99px; }
  /* A super reaction: the prismatic edge (super.css) around the feed's own colour. */
  .chip.super-chip { --super-fill: var(--background); gap: 4px; }
  .chip .super-mark { font-size: 11px; margin-right: -1px; }
  .actions [aria-pressed=true] { color: var(--accent); }
  .repost { margin-bottom: 10px; }
  /* In the spotlight: a thin prism line along the top edge, running the full width. */
  .spotlit::before { content: ''; position: absolute; top: -1px; left: 0; right: 0; height: 2px; z-index: 1; pointer-events: none;
    background: linear-gradient(90deg, #f4b6d4, #b8c7ff, #d3b6ff, #a6ead6, #f9dda4, #f4b6d4) 0 0 / 200% 100%; }
  @media (prefers-reduced-motion: no-preference) {
    .spotlit::before { animation: prism 6s linear infinite; }
  }
  @keyframes prism { to { background-position: -200% 0; } }
  .line.lit { gap: 6px; margin-bottom: 12px; font-weight: 550; }
  /* A hat or ears stand up to 44% above the picture. */
  .tall > :is(.lit, .repost) { margin-bottom: 26px; }
  .repost button, .sun { gap: 4px; }
  @media (max-width: 600px) {
    .main, .thread, .comment .body { margin-left: 0; }
    .actions .icon { min-height: 32px; }
  }
  /* iPhone: one tidy row of 44 pt targets; glyphs line up with the text edges. */
  :global(.phone) article { padding: 16px 0 8px; }
  :global(.phone) .heading > .icon:last-child { margin-right: -12px; }
  :global(.phone) .actions { gap: 0; margin: 6px -12px 0 -12px; }
  :global(.phone) .actions .icon { min-width: 40px; min-height: 44px; padding-inline: 10px; gap: 5px; }
  :global(.phone) .actions .chip { min-height: 30px; padding-inline: 9px; margin-inline: 3px; }
  /* A reaction you've given: tinted and outlined, so it reads at a glance. */
  .actions .chip[aria-pressed="true"] { background: color-mix(in oklab, var(--accent) 26%, transparent);
    border-color: var(--accent); color: var(--accent); font-weight: 600; }
  :global(.phone) .actions .sun { min-height: 44px; padding-inline: 8px; }
  :global(.phone) .actions > .muted { padding-inline: 6px; }
  :global(.phone) .comment .actions { margin-top: 2px; }
  :global(.phone) .repost button { min-height: 32px; }
</style>
