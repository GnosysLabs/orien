<script lang="ts">
  import Gift from '@lucide/svelte/icons/gift';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import { messageText, type Message, type Messenger } from '../../services/messages.ts';
  import type { Panel } from './model.ts';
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
  const large = $derived(/^(?:\p{Extended_Pictographic}[\uFE0F\p{Emoji_Modifier}]*\s*){1,3}$/u.test(text));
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
  <button class="card" onclick={() => open({ kind: 'wheel' })}>🎉 {t('Lucky wheel')} · {message.wheel.orn} ORN</button>
{:else if message.rays}
  <strong>☀ {message.rays.people} people earned {message.rays.orn} ORN in Rays this week.</strong>
  <small>{message.rays.top?.map(p => p.name).join(' · ')}</small>
{:else if message.kind === 'request' || message.kind === 'paid'}
  <span>{messageText(message, t)}{message.amount != null ? ' · ' + orn(message.amount) + ' ORN' : ''}</span>
{:else}
  {#if text && !message.post_only && !(message.kind === 'gif' && gif) && !(message.kind === 'photo' && files.length)}
    <span class="body" class:large dir="auto">{#each words as word}
      {@const person = word.startsWith('@') && message.mentions?.find(p => p.name.toLowerCase() === word.slice(1).toLowerCase())}
      {#if person}<button class="link" onclick={() => open({ kind: 'profile', person })}>{word}</button>{:else if /^https?:\/\//i.test(word)}<button class="link" onclick={() => open({ kind: 'link', url: word })}>{word}</button>{:else}{word}{/if}
    {/each}</span>
    {#if translation}
      <button class="translate" onclick={() => original = !original}>{original ? t('Show translation') : t('Translated') + ' · ' + t('Show original')}</button>
    {/if}
  {:else if !gif && !files.length && !message.post}{messageText(message, t)}{/if}
  {#if message.post}
    {@const post = message.post}
    <button class="card" disabled={post.gone} onclick={() => open({ kind: 'post', id: post.id })}>
      <small>{t('Community')} · {post.author?.name ?? 'Orien Network'}</small>
      {post.gone ? t('Not available') : post.body || message.body}
      {#if post.pictures?.[0]}<span class="photo"><Picture file={post.pictures[0].name} load={picture} label={t('Photos')}/></span>{/if}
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
  .large { font-size: 34px; }
  .link, .translate { color: var(--accent); text-align: left; }
  .link:hover, .translate:hover { text-decoration: underline; }
  .translate { display: block; font-size: 11px; margin-top: 5px; }
  strong, small { display: block; }
  strong { font-weight: 560; }
  small { color: var(--quiet); font-size: 11px; }
  .photo { display: block; width: min(310px, 44vw); max-width: 100%; max-height: 290px; min-height: 64px; margin: 4px 0; border-radius: 8px; overflow: hidden; }
  .card { display: grid; gap: 5px; text-align: left; padding: 11px; margin: 5px 0; background: var(--panel); border-radius: 8px; }
  .card:hover { outline: 1px solid var(--accent); }
  .red { background: linear-gradient(130deg, #b2353e, #85202d); color: #fff2db; }
  .red small { color: #fff2db; }
</style>
