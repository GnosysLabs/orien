<script lang="ts">
  import Blocks from '@lucide/svelte/icons/blocks';
  import Monitor from '@lucide/svelte/icons/monitor';
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { asset, type Listing } from '../../services/apps.ts';
  import { sharing } from '../collectables/share.ts';
  import type { MessageTarget } from '../messages/mailbox.svelte.ts';
  import { direct } from '../orienverse/market.ts';
  import { describe, findApp, marketApps } from './share.ts';

  // A mini app shared in a post or a chat, as Discover lists it now. Its button opens the app's page
  // in Apps, where it can be added; nothing is added or opened from here.
  let { id, chat, sample }: {
    id: string; /** The chat it's shared in, which Back returns to. */ chat?: MessageTarget;
    /** In the share sheet: this app, drawn the way everyone else will see it. */ sample?: Listing;
  } = $props();
  const { t, settings } = display();
  const scope = sharing();
  const source = untrack(() => scope?.apps) ?? marketApps(direct);
  let read = $state.raw<Listing>();
  let status = $state<'reading' | 'gone' | 'unread'>('reading');
  let near = $state(false);
  let icon = $state('');
  let description = $state('');
  const app = $derived(sample ?? read);
  function observe(node: HTMLElement) {
    const observer = new IntersectionObserver(entries => {
      if (entries.some(e => e.isIntersecting)) { near = true; observer.disconnect(); }
    }, { rootMargin: '300px' });
    observer.observe(node);
    return () => observer.disconnect();
  }
  $effect(() => {
    const wanted = id;
    read = undefined;
    status = 'reading';
    if (!near || sample) return;
    let live = true;
    findApp(source, wanted).then(found => { if (live) { read = found; if (!found) status = 'gone'; } }, () => { if (live) status = 'unread'; });
    return () => { live = false; };
  });
  $effect(() => {
    const path = app?.icon;
    icon = '';
    if (!path) return;
    let live = true;
    source.artwork(path).then(url => { if (live) icon = url; }, () => { if (live) icon = asset(path)?.url ?? ''; });
    return () => { live = false; };
  });
  $effect(() => {
    const shown = app, lang = settings.language;
    description = shown?.description ?? '';
    if (!shown?.description) return;
    let live = true;
    void describe(source, lang, shown).then(said => { if (live && said) description = said; });
    return () => { live = false; };
  });
  const view = $derived(sample ? () => {} : scope?.openApp);
</script>

<div class="app-card" class:gone={status === 'gone'} inert={!!sample} {@attach observe}>
  <div class="app-top">
    <span class="app-icon"><Blocks size={24}/>{#if icon}<img src={icon} alt="" draggable="false" onerror={() => icon = ''}/>{/if}</span>
    <span class="app-words">
      <small>{t('Apps')}{app?.developer ? ' · ' + app.developer.name : ''}</small>
      <strong dir="auto">{app ? app.name : t(status === 'reading' ? 'Loading…' : 'Not available')}</strong>
      {#if description}<span dir="auto">{description}</span>{/if}
    </span>
  </div>
  {#if status !== 'gone' && (view || status !== 'unread')}
    <div class="app-act">
      {#if view}<button type="button" onclick={() => view(id, chat)}>{t('View app')}</button>
      {:else}<div class="app-desk"><Monitor size={15}/><span>{t('Open on desktop')}</span></div>{/if}
    </div>
  {/if}
</div>

<style>
  /* The same frame as a shared collectable, video or offer. */
  .app-card { box-sizing: border-box; width: 100%; min-width: min(290px, 100%); max-width: 420px; margin-top: 7px; border: 1px solid var(--stroke); border-radius: 15px; overflow: hidden;
    color: var(--ink); background: var(--surface); line-height: 1.4; text-align: left; overflow-wrap: anywhere; }
  .app-top { display: flex; align-items: center; gap: 13px; padding: 14px 15px; }
  .app-icon { position: relative; display: grid; place-items: center; flex: none; width: 60px; height: 60px; border-radius: 14px; overflow: hidden; background: var(--panel); color: var(--dim); }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .app-words { display: grid; gap: 3px; min-width: 0; }
  small, .app-words span { color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); }
  strong { font-size: calc(17px * var(--chat-text, 1)); font-weight: 600; line-height: 1.3; }
  .gone strong { color: var(--dim); }
  .app-act { padding: 12px 15px; border-top: 1px solid var(--stroke); }
  button { display: block; width: 100%; min-height: 40px; padding: 8px 12px; border: 0; border-radius: 9px; background: var(--ink); color: var(--background); font: inherit; font-size: calc(14px * var(--chat-text, 1)); font-weight: 600; cursor: pointer; }
  button:hover { filter: brightness(1.07); }
  button:focus-visible { outline: 2px solid var(--ink); outline-offset: 2px; }
  .app-desk { display: flex; align-items: center; justify-content: center; gap: 8px; min-height: 22px; font-size: calc(14px * var(--chat-text, 1)); font-weight: 560; }
  .app-desk :global(svg) { flex: none; color: var(--dim); }
</style>
