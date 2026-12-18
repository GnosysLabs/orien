<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import Send from '@lucide/svelte/icons/send-horizontal';
  import Expand from '@lucide/svelte/icons/maximize-2';
  import Avatar from '../messages/Avatar.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Message, Messenger } from '../../services/messages.ts';

  // The crew's own group chat beside its page: words only. Photos, GIFs and
  // reactions are a click away in Messages.
  let { chat, viewer, group, name, open }: {
    chat: Messenger; viewer: number; group: number; name: string; open: () => void;
  } = $props();
  const { t, format, settings } = display();
  let messages = $state.raw<Message[]>([]);
  let draft = $state('');
  let sending = $state(false);
  let problem = $state('');
  let list = $state<HTMLDivElement>();
  let timer: ReturnType<typeof setInterval>;
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));

  async function load(scroll = false) {
    try {
      const page = await chat.thread(viewer, { kind: 'group', id: group }, undefined, undefined, true);
      const near = !list || list.scrollHeight - list.scrollTop - list.clientHeight < 80;
      messages = page.messages.slice(-60);
      problem = '';
      if (scroll || near) { await tick(); list?.scrollTo({ top: list.scrollHeight }); }
    } catch { problem = t('Couldn’t load the crew chat.'); }
  }
  onMount(() => { void load(true); timer = setInterval(() => { if (!document.hidden) void load(); }, 6000); });
  onDestroy(() => clearInterval(timer));

  async function send(event: Event) {
    event.preventDefault();
    const body = draft.trim();
    if (!body || sending) return;
    sending = true;
    try {
      await chat.send({ viewer, chat: { kind: 'group', id: group }, body });
      draft = '';
      await load(true);
    } catch { problem = t('Couldn’t send. Try again.'); }
    finally { sending = false; }
  }
</script>

<aside>
  <header>
    <h2>{t('Crew chat')}</h2>
    <button class="icon" title={t('Open in Messages')} aria-label={t('Open in Messages')} onclick={open}><Expand size={15}/></button>
  </header>
  <div class="list" bind:this={list}>
    {#each messages as m (m.id)}
      {#if m.kind === 'system' || !m.author}
        <p class="system">{m.body}</p>
      {:else}
        <div class="line" class:mine={m.mine}>
          {#if !m.mine}<Avatar name={m.author.name} file={m.author.picture} id={m.author.id} load={chat.picture} size={28}/>{/if}
          <div>
            <small><b>{m.mine ? t('You') : m.author.name}</b> {clock.format(new Date(m.created * 1000))}</small>
            <p class="bubble selectable" dir="auto">{m.kind === 'deleted' ? t('message removed') : m.kind === 'photo' ? t('Photo') : m.kind === 'gif' ? 'GIF' : m.body}</p>
          </div>
        </div>
      {/if}
    {/each}
  </div>
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  <form onsubmit={send}>
    <input bind:value={draft} maxlength="2000" placeholder={format('Message {0}', name)} aria-label={format('Message {0}', name)}/>
    <button class="icon" type="submit" disabled={!draft.trim() || sending} aria-label={t('Send')}><Send size={16}/></button>
  </form>
</aside>

<style>
  aside { display: flex; flex-direction: column; min-height: 0; height: 100%; border-left: 1px solid var(--stroke); }
  header { display: flex; align-items: center; justify-content: space-between; height: 56px; padding: 0 18px; border-bottom: 1px solid var(--stroke); flex: none; }
  h2 { font-size: 14px; font-weight: 600; }
  .list { flex: 1; min-height: 0; overflow: auto; padding: 14px 18px; display: flex; flex-direction: column; gap: 12px; }
  .system { align-self: center; text-align: center; font-size: 12px; color: var(--dim); max-width: 92%; }
  .line { display: flex; gap: 9px; align-items: flex-start; max-width: 92%; }
  .line.mine { align-self: flex-end; text-align: right; }
  small { display: block; font-size: 11.5px; color: var(--dim); margin-bottom: 3px; }
  small b { color: var(--ink); font-weight: 600; margin-right: 4px; }
  .bubble { display: inline-block; text-align: left; padding: 8px 12px; border-radius: 14px; background: var(--surface); font-size: 13px; line-height: 1.4; overflow-wrap: anywhere; white-space: pre-wrap; }
  .mine .bubble { background: var(--panel); border: 1px solid var(--stroke); }
  .problem { padding: 6px 18px; font-size: 12px; color: var(--dim); }
  form { display: flex; gap: 6px; align-items: center; margin: 10px 14px 14px; padding: 4px 4px 4px 14px; border: 1px solid var(--stroke); border-radius: 12px; flex: none; }
  input { flex: 1; min-width: 0; font-size: 13px; color: var(--ink); background: none; min-height: 32px; }
</style>
