<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { words } from './words.svelte.ts';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ThumbsUp from '@lucide/svelte/icons/thumbs-up';
  import Dropdown from '../../components/Dropdown.svelte';
  import Sort from '@lucide/svelte/icons/arrow-down-wide-narrow';
  import Flag from '@lucide/svelte/icons/flag';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import Avatar from '../messages/Avatar.svelte';
  import { age } from './share.ts';
  import CommentComposer from './CommentComposer.svelte';

  type Profile = { name: string; picture: string | null };
  type Comment = Profile & {
    id: number; author: number; body: string; created: number; creator: boolean;
    /** The viewer's own. Missing from a Market that takes no reports yet. */
    mine?: boolean;
    canDelete: boolean; likes: number; liked: boolean; replies: number;
    children?: Comment[]; expanded?: boolean; replying?: boolean;
  };
  type Page = { items: Comment[]; total: number; count: number; me: Profile };
  type Action = { action: 'list'; newest: boolean; offset: number; parent?: number }
    | { action: 'post'; body: string; parent?: number }
    | { action: 'delete'; comment: number }
    | { action: 'like'; comment: number; liked: boolean }
    | { action: 'translate'; lang: string; ids: number[] };

  let { viewer, picture, request, reason, report }: {
    report?: (comment: number, about: string) => void;
    viewer: number; picture?: (file: string) => Promise<string>;
    request: <T>(payload: Action) => Promise<T>; reason: (error: unknown) => string;
  } = $props();
  const say = display();
  const { t, format, settings } = say;
  let me = $state<Profile>();
  let roots = $state<Comment[]>([]);
  let total = $state(0);
  let count = $state(0);
  let newest = $state(false);
  let busy = $state(false);
  let confirming = $state<number>();
  let failure = $state<{ id?: number; message: string }>();

  // Comments can't be edited, so a translation stays right for as long as it's shown.
  let translations = $state<Record<number, string | null>>({});
  let originals = $state<Record<number, boolean>>({});
  const attempted = new Map<number, number>();
  let translating = false;
  async function translate() {
    if (!words.on || translating) return;
    const ids = roots.flatMap(c => [c, ...c.children ?? []]).map(c => c.id)
      .filter(id => !(id in translations) && Date.now() - (attempted.get(id) ?? 0) >= 60_000).slice(0, 40);
    if (!ids.length) return;
    translating = true;
    for (const id of ids) attempted.set(id, Date.now());
    try { Object.assign(translations, (await request<{ translations: typeof translations }>({ action: 'translate', lang: settings.language, ids })).translations); }
    catch { /* The original stays readable. */ }
    finally { translating = false; }
    void translate();
  }
  $effect(() => {
    if (words.on && roots.length + roots.reduce((n, c) => n + (c.children?.length ?? 0), 0)) untrack(() => void translate());
  });

  // Keep one request in flight, so a stale page cannot undo a like or a deletion.
  async function run(id: number | undefined, task: () => Promise<void>) {
    if (busy) return false;
    failure = undefined;
    busy = true;
    try { await task(); return true; }
    catch (e) { failure = { id, message: reason(e) }; return false; }
    finally { busy = false; }
  }

  async function list(parent?: Comment, more = false, recent = newest) {
    const previous = more ? (parent ? parent.children ?? [] : roots) : [];
    const page = await request<Page>({ action: 'list', newest: recent, offset: previous.length, parent: parent?.id });
    const seen = new Set(previous.map(c => c.id));
    const items = previous.concat(page.items.filter(c => !seen.has(c.id)));
    me = page.me;
    total = page.total;
    if (parent) {
      parent.children = items;
      parent.replies = page.count;
      parent.expanded = true;
    } else {
      if (!more) {
        const drafts = new Set(roots.filter(c => c.replying).map(c => c.id));
        for (const item of items) item.replying = drafts.has(item.id);
        confirming = undefined;
      }
      roots = items;
      count = page.count;
      newest = recent;
    }
  }

  function refresh(recent = newest) {
    return run(undefined, () => list(undefined, false, recent));
  }
  onMount(() => { void refresh(); });

  function post(body: string, parent?: Comment) {
    return run(parent?.id, async () => {
      await request({ action: 'post', body, parent: parent?.id });
      // A successful post must not be submitted twice if the subsequent read fails.
      try { await list(parent, false, true); }
      catch { failure = { id: parent?.id, message: t('Posted. Refresh comments to see it.') }; }
    });
  }

  function like(item: Comment) {
    return run(item.id, async () => {
      const result = await request<{ likes: number; liked: boolean }>({ action: 'like', comment: item.id, liked: !item.liked });
      item.liked = result.liked;
      item.likes = result.likes;
    });
  }

  function remove(item: Comment, parent?: Comment) {
    return run(item.id, async () => {
      await request({ action: 'delete', comment: item.id });
      confirming = undefined;
      total = Math.max(0, total - 1 - item.replies);
      if (parent) {
        parent.children = parent.children?.filter(c => c.id !== item.id);
        parent.replies--;
      } else {
        roots = roots.filter(c => c.id !== item.id);
        count--;
      }
    });
  }
</script>

{#snippet row(item: Comment, parent?: Comment)}
  <article>
    <Avatar name={item.name} id={item.author} file={item.picture} load={picture} size={parent ? 28 : 36}/>
    <div class="content">
      <div class="byline">
        <strong>{item.name}</strong>
        {#if item.creator}<span class="creator">{t('Creator')}</span>{/if}
        <time datetime={new Date(item.created * 1000).toISOString()} title={new Date(item.created * 1000).toLocaleString(settings.language)}>{age(item.created, say)}</time>
      </div>
      <p dir="auto">{(words.on && !originals[item.id] && translations[item.id]) || item.body}</p>
      <div class="actions">
        <button disabled={busy} aria-label={t('Like')} aria-pressed={item.liked}
          onclick={() => like(item)}><ThumbsUp size={15} fill={item.liked ? 'currentColor' : 'none'}/>{item.likes || ''}</button>
        {#if !parent && !item.replying}
          <button disabled={busy} onclick={() => item.replying = true}>{t('Reply')}</button>
        {/if}
        {#if words.on && translations[item.id]}
          <button onclick={() => originals[item.id] = !originals[item.id]}>{t(originals[item.id] ? 'Show translation' : 'Show original')}</button>
        {/if}
        {#if report && item.mine === false}<button class="flag" aria-label={t('Report')} title={t('Report')} onclick={() => report(item.id, item.body)}><Flag size={14}/></button>{/if}
        {#if item.canDelete}
          {#if confirming === item.id}
            <span>{t(parent ? 'Delete reply?' : 'Delete comment and any replies?')}</span>
            <button disabled={busy} onclick={() => confirming = undefined}>{t('Cancel')}</button>
            <button class="delete" disabled={busy} onclick={() => remove(item, parent)}>{t('Delete')}</button>
          {:else}
            <button class="trash" aria-label={t('Delete')} disabled={busy} onclick={() => confirming = item.id}><Trash size={14}/></button>
          {/if}
        {/if}
      </div>
      {#if item.replying && me}
        <CommentComposer {viewer} {me} {picture} {busy} submit={body => post(body, item)} cancelReply={() => item.replying = false}/>
      {/if}
      {#if failure && failure.id === item.id}<p role="alert">{failure.message}</p>{/if}
      {#if item.replies}
        <button class="replies" disabled={busy} aria-expanded={!!item.expanded}
          onclick={() => item.expanded ? item.expanded = false : run(item.id, () => list(item))}>
          <ChevronDown size={16}/>{item.replies === 1 ? t('1 reply') : format('{0} replies', item.replies)}
        </button>
        {#if item.expanded && item.children}
          {#each item.children as child (child.id)}{@render row(child, item)}{/each}
          {#if item.children.length < item.replies}
            <button disabled={busy} onclick={() => run(item.id, () => list(item, true))}>{t('Show more')}</button>
          {/if}
        {/if}
      {/if}
    </div>
  </article>
{/snippet}

<section aria-label={t('Comments')}>
  <div class="heading">
    <h3>{!me ? t('Comments') : total === 1 ? t('1 comment') : format('{0} comments', total)}</h3>
    <Dropdown variant="compact" label={t('Sort comments')} icon={Sort} disabled={busy} value={newest} onchange={value => refresh(value)}
      options={[{ value: false, label: t('Top comments') }, { value: true, label: t('Newest first') }]}/>
    <button class="refresh" disabled={busy} aria-label={t('Refresh')} onclick={() => refresh()}><Refresh size={15}/></button>
  </div>
  {#if me}
    <CommentComposer {viewer} {me} {picture} {busy} submit={body => post(body)}/>
  {:else if busy}
    <p role="status">{t('Loading…')}</p>
  {/if}
  {#if failure && !failure.id}<p role="alert">{failure.message}</p>{/if}
  {#each roots as root (root.id)}{@render row(root)}{/each}
  {#if roots.length < count}
    <button class="more" disabled={busy} onclick={() => run(undefined, () => list(undefined, true))}>{t('Show more')}</button>
  {/if}
</section>

<style>
  section {
    --avatar-gap:clamp(16px,2cqi,20px);
    /* --tube-side: 0 where a column stands on the right, so the line ends before it. */
    margin:clamp(26px,3.5cqi,36px) calc(0px - var(--tube-side, var(--tube-gutter))) 0 calc(0px - var(--tube-gutter));
    padding:clamp(22px,3cqi,32px) var(--tube-side, var(--tube-gutter)) 0 var(--tube-gutter);
    border-top:1px solid var(--stroke);
  }
  .heading, .byline, .actions, button { display:flex; align-items:center; gap:6px; flex-wrap:wrap; }
  .heading { gap:10px 18px; }
  h3 { margin:0; font-size:19px; letter-spacing:-.025em; font-weight:620; }
  button { background:transparent; border:0; cursor:pointer; font:inherit; font-size:13px; color:var(--ink); font-weight:540; }
  button { padding:7px 10px; border-radius:18px; min-height:32px; box-sizing:border-box; }
  button:enabled:hover, .creator, .more { background:var(--selected); }
  button:disabled { cursor:default; }
  .refresh, .trash, .flag { margin-left:auto; color:var(--quiet); }
  .flag + .trash { margin-left:0; }
  article { display:flex; align-items:flex-start; margin-top:32px; gap:var(--avatar-gap); }
  article article { margin-top:22px; }
  .content { flex:1; min-width:0; overflow-wrap:anywhere; }
  .byline, .actions { font-size:13px; gap:8px; }
  strong { font-weight:600; }
  time, [role=status] { color:var(--quiet); font-size:12px; }
  .creator { border-radius:5px; padding:2px 6px; font-size:11px; }
  p { margin:8px 0; line-height:1.5; white-space:pre-wrap; user-select:text; -webkit-user-select:text; }
  .actions, .replies { margin-left:-10px; }
  .actions { gap:8px; }
  .delete, [role=alert] { color:var(--danger); }
  .replies[aria-expanded=true] :global(svg) { transform:rotate(180deg); }
  .more { margin:16px auto; padding-inline:18px; }
</style>
