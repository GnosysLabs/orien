<script lang="ts">
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import Search from '@lucide/svelte/icons/search';
  import Check from '@lucide/svelte/icons/check';
  import Globe from '@lucide/svelte/icons/globe';
  import Send from '@lucide/svelte/icons/send';
  import X from '@lucide/svelte/icons/x';
  import { tick, type Snippet } from 'svelte';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem } from '../../services/community.ts';
  import type { Person } from '../../services/messages.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { problem as refused } from '../messages/model.ts';
  import { named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sign from '../looks/Sign.svelte';
  import { sharing, type Destination } from './share.ts';

  // Sends a link with an optional caption to the group chat, Community or people's direct messages. Collectables
  // and OrienTube videos use it with their picture, 16:9, as `preview`; an Exchange offer's preview is its card,
  // which needs no name under it. `line` goes above the link, for apps that can't draw the card.
  // A `picture` (a JPEG data URL) goes as a picture in place of a link.
  // A Community post is already there, so it has no `community`, and `room` puts it in the group chat its own way.
  let { viewer, url, picture, line, name, title, preview, community = true, room, close }: {
    viewer: number; url?: string; picture?: string; line?: string; name?: string; title?: string; preview: Snippet;
    community?: boolean; room?: (caption: string) => Promise<unknown>; close: () => void;
  } = $props();
  const scope = sharing();
  const { t, tr } = display();
  let caption = $state('');
  let busy = $state<'community' | 'room' | number>();
  let sent = $state(false);
  let posted = $state(false);
  let error = $state('');
  // One id per place and words, so trying again never sends the same thing twice.
  const ids = new Map<string, string>();
  function idFor(key: string) {
    let id = ids.get(key);
    if (!id) ids.set(key, id = Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, '0')).join(''));
    return id;
  }

  // Picking who gets it as a direct message.
  let choosing = $state(false);
  let query = $state('');
  let people = $state.raw<Person[]>([]);
  let looking = $state(false);
  let missing = $state(false);
  let got = $state<number[]>([]);
  let field = $state<HTMLInputElement>();
  let direct = $state<HTMLButtonElement>();
  const term = $derived(query.trim().replace(/^@/, '').toLowerCase());
  $effect(() => {
    const wanted = term, find = scope?.people;
    if (!choosing || !find) return;
    missing = false;
    if (!/^[a-z0-9_]{0,20}$/.test(wanted)) { people = []; looking = false; return; }
    looking = true;
    let live = true;
    const timer = setTimeout(() => {
      find(wanted).then(found => { if (live) people = found; }, () => { if (live) { people = []; missing = true; } })
        .finally(() => { if (live) looking = false; });
    }, wanted ? 250 : 0);
    return () => { live = false; clearTimeout(timer); };
  });
  async function pick(open: boolean) {
    choosing = open;
    error = query = '';
    await tick();
    (open ? field : direct)?.focus();
  }

  async function send(destination: Destination) {
    const person = typeof destination === 'string' ? undefined : destination;
    const done = person ? got.includes(person.id) : destination === 'room' ? sent : posted;
    if (busy !== undefined || !(url || picture) || !scope?.send || scope.viewer !== viewer || done) return;
    const body = [caption.trim(), line, url].filter(Boolean).join('\n');
    busy = person ? person.id : destination as 'community' | 'room';
    error = '';
    try {
      if (destination === 'room' && room) await room(caption.trim());
      else await scope.send(destination, body, idFor((person?.id ?? destination) + '\n' + body), picture);
      if (person) got = [...got, person.id];
      else if (destination === 'room') sent = true;
      else posted = true;
    } catch (e) { error = tr(person ? refused(e) : problem(e)); }
    finally { busy = undefined; }
  }
</script>

<Modal title={t('Share')} z={42} size="wide" bare busy={busy !== undefined} close={() => choosing ? void pick(false) : close()}>
  <div class="studio">
    <figure>
      <div class="preview" class:picture={!!title}>
        {@render preview()}
      </div>
      {#if title}
        <figcaption>
          <small>{name}</small>
          <strong>{title}</strong>
        </figcaption>
      {/if}
    </figure>
    <div class="options" class:choosing>
      <h2>{#if choosing}<button type="button" class="back" disabled={busy !== undefined} aria-label={t('Back')} title={t('Back')} onclick={() => pick(false)}><ArrowLeft size={18}/></button>{/if}{t(choosing ? 'Send in DM' : 'Share')}</h2>
      <button type="button" class="dismiss" data-autofocus disabled={busy !== undefined} aria-label={t('Close')} onclick={close}><X size={18}/></button>
      {#if choosing}
        <label class="find"><Search size={15}/><input bind:this={field} bind:value={query} type="search" maxlength="21" autocomplete="off" autocapitalize="off" spellcheck="false" placeholder={t('Find members')} aria-label={t('Find members')}/></label>
        <ul aria-busy={looking}>
          {#each people as person (person.id)}
            {@const look = lookOf(person)}
            {@const has = got.includes(person.id)}
            <li>
              <Avatar name={person.name} id={person.id} file={person.picture} {look} size={36} load={scope?.client?.picture}/>
              <span class="who"><b use:named={look}>{person.name}</b><Sign {look} size={13}/></span>
              <button type="button" class:has disabled={busy !== undefined || has} aria-label={t(has ? 'Sent' : 'Send') + ': ' + person.name} onclick={() => send(person)}>
                {#if has}<Check size={14}/>{t('Sent')}{:else}{t(busy === person.id ? 'Sending…' : 'Send')}{/if}
              </button>
            </li>
          {:else}<li class="none" role="status">{t(looking ? 'Loading…' : missing ? 'Not available' : term ? 'No results' : 'Find members')}</li>{/each}
        </ul>
      {:else}
      <textarea rows="3" maxlength="360" placeholder={t('Add a caption (optional)')} aria-label={t('Add a caption (optional)')}
        disabled={busy !== undefined} bind:value={caption}></textarea>
      <button type="button" class="send" disabled={busy !== undefined || sent} onclick={() => send('room')}>
        {#if sent}<Check size={16}/>{t('Sent')} · {t('Orien Group Chat')}
        {:else}<Send size={16}/>{busy === 'room' ? t('Sending…') : t('Send to group chat')}{/if}
      </button>
      {#if scope?.people}
        <button type="button" class="send" bind:this={direct} disabled={busy !== undefined} onclick={() => pick(true)}><MessageCircle size={16}/>{t('Send in DM')}</button>
      {/if}
      {#if community}<button type="button" class="publish" disabled={busy !== undefined || posted} onclick={() => send('community')}>
        {#if posted}<Check size={16}/>{t('Posted to Community')}
        {:else}<Globe size={16}/>{busy === 'community' ? t('Posting') : t('Post to Community')}{/if}
      </button>{/if}
      {/if}
      {#if error}<p role="alert">{error}</p>{/if}
    </div>
  </div>
</Modal>

<style>
  .studio { display: grid; grid-template-columns: minmax(0, 1fr) clamp(272px, 30vw, 324px); overflow-y: auto; min-height: 0; overscroll-behavior: contain; }
  figure { display: grid; align-content: center; margin: 0; min-width: 0; background: var(--surface); }
  .preview { position: relative; min-width: 0; }
  .picture :global(img) { display: block; width: 100%; aspect-ratio: 16 / 9; object-fit: cover; }
  figcaption { display: grid; gap: 4px; padding: 18px 22px 22px; overflow-wrap: anywhere; }
  small { color: var(--dim); font-size: 11.5px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; }
  strong { color: var(--ink); font-size: clamp(20px, 2.3vw, 28px); font-weight: 620; letter-spacing: -.03em; line-height: 1.15; }
  .options { display: flex; flex-direction: column; justify-content: center; gap: 11px; min-width: 0; padding: 22px; }
  h2 { margin: 0 38px 3px 0; min-height: 34px; display: flex; align-items: center; font-size: 20px; font-weight: 650; letter-spacing: -.03em; }
  .options button { display: flex; align-items: center; gap: 8px; justify-content: center; border: 0; border-radius: 12px; min-height: 42px; padding: 8px 12px; font-size: 13px; line-height: 1.35; font-weight: 600; }
  .options button:enabled:hover { background: var(--selected); color: var(--ink); }
  .options button:disabled { opacity: .62; cursor: default; }
  .options .dismiss { position: absolute; top: 12px; right: 12px; z-index: 1; width: 34px; min-height: 34px; border-radius: 50%; padding: 0; background: var(--surface); color: var(--dim); }
  .options .send { border: 1px solid var(--stroke); color: var(--ink); background: var(--surface); }
  .options .publish { background: var(--ink); color: var(--background); }
  .options .publish:enabled:hover { background: var(--accent); color: var(--background); }
  .options.choosing { justify-content: flex-start; }
  .options .back { width: 34px; min-height: 34px; margin-left: -8px; padding: 0; background: none; color: var(--ink); }
  .find { flex: none; display: flex; align-items: center; gap: 8px; min-height: 40px; padding: 0 12px; border: 1px solid var(--stroke); border-radius: 11px; background: var(--surface); color: var(--dim); }
  .find:focus-within { border-color: var(--ink); }
  .find input { flex: 1; min-width: 0; padding: 0; border: 0; outline: none; background: none; color: var(--ink); font: inherit; font-size: 13px; }
  /* The list scrolls in the height the picture gives the dialog. */
  ul { flex: 1 1 220px; min-height: 160px; max-height: 340px; margin: 0 -8px; padding: 0; overflow-y: auto; overscroll-behavior: contain; list-style: none; }
  li { display: flex; align-items: center; gap: 10px; padding: 6px 8px; }
  li.none { justify-content: center; padding: 28px 8px; color: var(--dim); font-size: 13px; }
  .who { flex: 1; min-width: 0; display: flex; align-items: center; gap: 4px; font-size: 13.5px; }
  .who b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 580; }
  .options li button { flex: none; min-height: 32px; padding: 4px 14px; border-radius: 16px; background: var(--ink); color: var(--background); }
  .options li button:enabled:hover { background: var(--accent); color: var(--background); }
  .options li .has { gap: 5px; background: none; color: var(--dim); }
  textarea { resize: none; width: 100%; padding: 11px; font: inherit; line-height: 1.4; border-radius: 11px; border: 1px solid var(--stroke); color: inherit; background: var(--surface); }
  p { margin: 0; font-size: 12px; color: var(--ink); }
  @media (max-width: 680px) and (orientation: portrait) {
    .studio { grid-template-columns: minmax(0, 1fr); }
    figcaption { padding: 14px 16px; }
    .options { padding: 12px 16px max(16px, var(--safe-bottom, env(safe-area-inset-bottom))); gap: 8px; }
    .options button { min-height: 44px; }
    h2 { margin-right: 0; min-height: 0; }
    .options .dismiss { width: 44px; min-height: 44px; background: rgba(0,0,0,.45); color: white; border: 1px solid rgba(255,255,255,.14); backdrop-filter: blur(10px); }
    .find input { font-size: 16px; }
    ul { max-height: 38vh; }
    textarea { font-size: 16px; padding: 8px 10px; height: 60px; }
  }
  @media (max-height: 650px) {
    .picture :global(img) { max-height: max(140px, calc(100dvh - 116px)); }
    .picture :global(img), .picture :global(video) { object-fit: contain; }
    figcaption { padding: 10px 16px; }
    .options { gap: 6px; padding: 10px 14px; }
    textarea { height: 50px; }
  }
</style>
