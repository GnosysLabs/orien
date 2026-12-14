<script lang="ts">
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { problem, visible, type Search as Results } from '../../services/community.ts';
  import { feed } from './feed.svelte.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Name from '../looks/Name.svelte';
  import { lookOf } from '../looks/known.svelte.ts';

  let { picked }: { picked?: () => void } = $props();
  const f = feed();
  const { t } = display();
  let input: HTMLInputElement;
  let term = $state('');
  let showing = $state(false);
  let issue = $state('');
  let results = $state.raw<Results>();
  const query = $derived(term.trim());

  export function focus() { input.focus(); input.select(); }
  export function escape() {
    if (!showing && !term) return false;
    term = '';
    showing = false;
    input.blur();
    return true;
  }
  $effect(() => {
    const q = query;
    issue = '';
    results = undefined;
    if (q.length < 2) return;
    let active = true;
    const timer = setTimeout(() => {
      void f.call({ kind: 'search', term: q }).then(r => {
        if (active) results = r;
      }).catch(e => { if (active) issue = problem(e); });
    }, 200);
    return () => { active = false; clearTimeout(timer); };
  });
</script>

<div class="search line" role="search" onfocusin={() => showing = true}
  onfocusout={e => { if (!e.currentTarget.contains(e.relatedTarget as Node)) showing = false; }}>
  <Search size={14}/>
  <input bind:this={input} bind:value={term} maxlength="100" aria-label={t('Search')} placeholder={t('Search people, posts and #tags')}
    oninput={() => showing = true} autocomplete="off" spellcheck="false"/>
  {#if term}
    <button class="icon" aria-label={t('Clear')} onclick={() => { term = ''; focus(); }}><X size={14}/></button>
  {:else}<kbd>{navigator.platform.includes('Mac') ? '⌘' : 'Ctrl'} K</kbd>{/if}
  {#if showing && query.length >= 2}
    <div class="results" role="region" aria-label={t('Search')} onpointerdown={e => { if (e.pointerType === 'mouse') e.preventDefault(); }}>
      {#if issue}<p role="alert">{issue}</p>
      {:else if !results}<p role="status">{t('Loading…')}</p>
      {:else}
        {#if results.people.length}<h3>{t('People')}</h3>{/if}
        {#each results.people as person}
          <button class="row" onclick={() => { escape(); f.profile(person.name); picked?.(); }}>
            <Avatar name={person.name} file={person.picture} look={lookOf(person)} load={f.picture} size={27}/><Name name={person.name} look={lookOf(person)}/>
          </button>
        {/each}
        {#if results.tags.length}<h3>Tags</h3>{/if}
        {#each results.tags as item}
          <button class="row" onclick={() => { escape(); f.tag(item.tag); picked?.(); }}>#{item.tag}<small>{item.posts}</small></button>
        {/each}
        {#if results.posts.length}<h3>Posts</h3>{/if}
        {#each results.posts.filter(visible) as post}
          <button class="row" onclick={() => { escape(); f.post(post.id); picked?.(); }}>
            <Avatar name={post.author?.name ?? 'Orien'} id={post.author?.id} look={post.author ? post.author.look : null} load={f.picture} file={post.author?.picture} size={27}/>
            <div class="grow"><strong>{#if post.author}<Name name={post.author.name} look={lookOf(post.author)} sign={13}/>{/if}</strong><div class="crop">{post.body || t('Post')}</div></div>
          </button>
        {/each}
        {#if !results.people.length && !results.tags.length && !results.posts.length}<p>{t('No results')}</p>{/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .search { position: relative; border: 1px solid var(--stroke); border-radius: 6px; padding: 0 5px 0 10px; height: 32px; font-size: 12.5px; color: var(--dim); }
  .search:focus-within { border-color: var(--accent); }
  input, input:focus-visible { width: min(210px, 25vw); min-width: 0; color: var(--ink); outline: none; }
  kbd { border: 1px solid var(--stroke); padding: 2px 4px; border-radius: 4px; font: 10px system-ui; white-space: nowrap; }
  .results { position: absolute; z-index: 2; right: 0; top: 38px; max-height: 65vh; width: min(365px, 65vw); overflow-y: auto;
    background: var(--rail); color: var(--ink); border: 1px solid var(--stroke); padding: 9px 15px; border-radius: 9px; box-shadow: 0 10px 32px #0004; }
  h3, p { margin: 9px 0; color: var(--dim); }
  @media (max-width: 740px) {
    .search, input { flex: 1; }
    .results { position: fixed; left: 10px; right: 10px; width: auto; top: 49px; }
    kbd { display: none; }
  }
  /* iPhone: a full-width field in the navigation bar, results in a panel under it. */
  :global(.phone) .search { position: static; flex: 1; height: 36px; border-radius: 10px; padding: 0 4px 0 10px; gap: 6px; background: var(--surface); border-color: transparent; }
  :global(.phone) .search:focus-within { border-color: var(--accent); }
  :global(.phone) input { flex: 1; width: auto; }
  :global(.phone) .search > .icon { min-width: 32px; min-height: 32px; }
  :global(.phone) .results { position: absolute; left: 0; right: 0; top: 100%; width: auto; max-height: min(70vh, 560px);
    padding: 4px 16px 12px; border-width: 0 0 1px; border-radius: 0 0 14px 14px; box-shadow: 0 16px 32px #0006; }
  :global(.phone) .results .row { min-height: 44px; }
</style>
