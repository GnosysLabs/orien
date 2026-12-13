<script lang="ts">
  import Ray from '../../components/Ray.svelte';
  import Gift from '@lucide/svelte/icons/gift';
  import Globe from '@lucide/svelte/icons/globe';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import { messageText, type Message, type Messenger } from '../../services/messages.ts';
  import { emojiCount, type Panel } from './model.ts';
  import Picture from './Picture.svelte';

  let { message, translation, picture, open }: {
    message: Message; translation?: string | null; picture: Messenger['picture']; open: (panel: Panel) => void;
  } = $props();
  const { t } = display();
  let original = $state(false);
  const files = $derived((message.pictures ?? []).map(p => p.name));
  const envelope = $derived(message.envelope);
  const gif = $derived(message.gif);
  const text = $derived(translation && !original ? translation : message.body);
  const words = $derived(text?.split(/(https?:\/\/[^\s<>"']+|@[A-Za-z0-9_]{1,20})/gi) ?? []);
  const big = $derived(!message.reply_to && (!message.kind || message.kind === 'text') ? emojiCount(message.body) : 0);
</script>

{#if message.kind === 'deleted'}
  {t('message removed')}
{:else if envelope}
  <button class="card red" onclick={() => open({ kind: 'envelope', id: envelope.id })}>
    <Gift size={19}/><strong>{t('Red envelope')} · {orn(envelope.orn)} ORN</strong>
    <small>{envelope.mine != null ? 'You got ' + orn(envelope.mine) + ' ORN' :
      envelope.state === 'open' ? envelope.left + ' of ' + envelope.shares + ' left' :
      envelope.state === 'done' ? 'All opened' : envelope.state}</small>
  </button>
{:else if message.wheel}
  {@const jackpot = (message.wheel.slot ?? message.wheel.turn) === 5}
  <button class="wheel-card" class:jackpot onclick={() => open({ kind: 'wheel' })}>
    <span class="mini" aria-hidden="true">{#if jackpot}🏆{:else}<svg viewBox="-52 -52 104 104"><circle r="49" fill="#2a1d06"/><circle r="45.5" fill="none" stroke="#f2c94c" stroke-width="7"/><path d="M0 0L0 -40A40 40 0 0 1 34.64 -20Z" fill="#f2c94c"/><path d="M0 0L34.64 -20A40 40 0 0 1 34.64 20Z" fill="#e8404a"/><path d="M0 0L34.64 20A40 40 0 0 1 0 40Z" fill="#4f8cff"/><path d="M0 0L0 40A40 40 0 0 1 -34.64 20Z" fill="#3fbf7f"/><path d="M0 0L-34.64 20A40 40 0 0 1 -34.64 -20Z" fill="#a66bff"/><path d="M0 0L-34.64 -20A40 40 0 0 1 0 -40Z" fill="#0d0904"/><circle r="40" fill="none" stroke="#f7d774" stroke-width="1.5"/><circle r="9" fill="#f2c94c" stroke="#7a4f0e" stroke-width="1.5"/></svg>{/if}</span>
    <span><b>{jackpot ? 'JACKPOT! ' : ''}Won {message.wheel.orn} ORN</b><small>on the lucky wheel. Spin yours</small></span>
  </button>
{:else if message.rays}
  <strong><Ray size={17}/> {message.rays.people} people earned {message.rays.orn} ORN in Rays this week.</strong>
  <small>{message.rays.top?.map(p => p.name).join(' · ')}</small>
{:else if message.kind === 'request' || message.kind === 'paid'}
  <span>{messageText(message, t)}{message.amount != null ? ' · ' + orn(message.amount) + ' ORN' : ''}</span>
{:else}
  {#if text && !message.post_only && !(message.kind === 'gif' && gif) && !(message.kind === 'photo' && files.length)}
    <span class="body" class:e1={big === 1} class:e2={big === 2} class:e3={big === 3} dir="auto">{#each words as word}
      {@const person = word.startsWith('@') && message.mentions?.find(p => p.name.toLowerCase() === word.slice(1).toLowerCase())}
      {#if person}<button class="link" onclick={() => open({ kind: 'profile', person })}>{word}</button>{:else if /^https?:\/\//i.test(word)}<button class="link" onclick={() => open({ kind: 'link', url: word })}>{word}</button>{:else}{word}{/if}
    {/each}</span>
    {#if translation}
      <button class="translate" onclick={() => original = !original}><Globe size={11}/>{#if original}<span>{t('Show translation')}</span>{:else}<span>{t('Translated')}</span><span class="dot">·</span><span>{t('Show original')}</span>{/if}</button>
    {/if}
  {:else if !gif && !files.length && !message.post}{messageText(message, t)}{/if}
  {#if message.post}
    {@const post = message.post}
    <button class="card" disabled={post.gone} onclick={() => open({ kind: 'post', id: post.id })}>
      <small>{t('Community')} · {post.author?.name ?? 'Orien Network'}</small>
      {post.gone ? t('Not available') : post.body || message.body}
      {#if post.pictures?.[0]}
        {@const photo = post.pictures[0]}
        <span class="photo" style:aspect-ratio={photo.width + ' / ' + photo.height}>
          <Picture file={photo.name} load={picture} label={t('Photos')}/>
        </span>
      {/if}
      <small>{post.replies ?? 0} replies · {post.reposts ?? 0} reposts</small>
    </button>
  {/if}
  {#each message.pictures ?? [] as file, i}
    <button class="photo" style:aspect-ratio={file.width + ' / ' + file.height} aria-label={t('Photos')}
      onclick={() => open({ kind: 'photo', files, index: i })}><Picture file={file.name} load={picture} label={t('Photos')}/></button>
  {/each}
  {#if gif}
    <button class="photo" style:aspect-ratio={gif.width + ' / ' + gif.height} aria-label="GIF"
      onclick={() => open({ kind: 'photo', files: [gif.url], index: 0 })}><Picture file={gif.url} load={picture} label="GIF"/></button>
    <small>KLIPY</small>
  {/if}
  {#if message.link?.url && /^https?:\/\//i.test(message.link.url)}
    {@const link = message.link}
    <button class="card" onclick={() => open({ kind: 'link', url: link.url })}>
      {#if link.image?.name}
        <span class="photo" style:aspect-ratio={link.image.width + ' / ' + link.image.height}>
          <Picture file={link.image.name} load={picture} label={t('Photos')}/>
        </span>
      {/if}
      {#if link.site}<small>{link.site}</small>{/if}
      <strong>{link.title || link.url}</strong><small>{link.description || link.url}</small>
    </button>
  {/if}
{/if}

<style>
  .body { white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
  .e1 { font-size: 52px; line-height: 1.15; letter-spacing: .04em; }
  .e2 { font-size: 42px; line-height: 1.15; letter-spacing: .04em; }
  .e3 { font-size: 34px; line-height: 1.15; letter-spacing: .04em; }
  .link { color: var(--accent); text-align: left; }
  .link:hover { text-decoration: underline; }
  .translate { display: flex; align-items: center; gap: 5px; width: fit-content; height: 22px; margin-top: 6px; padding: 0 9px; white-space: nowrap;
    border: 1px solid color-mix(in srgb, currentColor 30%, transparent); border-radius: 999px; background: none; color: inherit; opacity: .75; font: inherit; font-size: 11.5px; cursor: pointer; }
  .translate :global(svg) { flex: none; }
  .translate .dot { opacity: .6; }
  .translate:hover { opacity: 1; background: color-mix(in srgb, currentColor 8%, transparent); }
  strong, small { display: block; }
  strong { font-weight: 560; }
  small { color: var(--quiet); font-size: 11px; }
  .photo { display: block; width: min(310px, 44vw); max-width: 100%; max-height: 290px; min-height: 64px; margin: 4px 0; border-radius: 8px; overflow: hidden; }
  .card { display: grid; gap: 5px; text-align: left; padding: 11px; margin: 5px 0; background: var(--panel); border-radius: 8px; }
  .card:hover { outline: 1px solid var(--accent); }
  .wheel-card { display: flex; align-items: center; gap: 12px; width: min(260px, 100%); margin: 6px 0 2px; padding: 12px 16px 12px 12px; border: 0; border-radius: 16px;
    background: linear-gradient(135deg, #f2c94c, #d4932a); color: #3a2604; font: inherit; text-align: left; cursor: pointer; }
  .wheel-card.jackpot { background: linear-gradient(135deg, #2a1d06, #0d0904); color: #ffd75e; box-shadow: inset 0 0 0 1.5px #f2c94c, 0 0 18px rgba(242,201,76,.3); }
  .wheel-card .mini { display: grid; place-items: center; width: 30px; height: 30px; font-size: 26px; line-height: 1; flex: none; }
  .wheel-card .mini svg { width: 30px; height: 30px; display: block; }
  .wheel-card b { display: block; font-size: 14px; font-weight: 650; }
  .wheel-card small { display: block; margin-top: 2px; font-size: 12px; color: inherit; opacity: .8; }
  .wheel-card:hover { filter: brightness(1.06); outline: none; }
  .red { background: linear-gradient(130deg, #b2353e, #85202d); color: #fff2db; }
  .red small { color: #fff2db; }
</style>
