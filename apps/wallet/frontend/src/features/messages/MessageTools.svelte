<script lang="ts">
  import Smile from '@lucide/svelte/icons/smile';
  import Reply from '@lucide/svelte/icons/reply';
  import Flag from '@lucide/svelte/icons/flag';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Trash from '@lucide/svelte/icons/trash';
  import Check from '@lucide/svelte/icons/check';
  import Ban from '@lucide/svelte/icons/ban';
  import Unban from '@lucide/svelte/icons/user-check';
  import Megaphone from '@lucide/svelte/icons/megaphone';
  import { display } from '../../preferences.svelte.ts';
  import type { Message } from '../../services/messages.ts';
  import ReactionPicker from './ReactionPicker.svelte';

  let { message, own, room, group, moderator, protectedShout = false, admin, allowed, sending, busy, quick,
    edit, reply, react, remove, report, ban, shout, shoutLabel = '' }: {
    message: Message; own: boolean; room: boolean; group: boolean; moderator: boolean; protectedShout?: boolean; admin: boolean;
    allowed: boolean; sending: boolean; busy: boolean; quick?: string[];
    edit: () => void; reply: () => void; react: (emoji: string, boost: boolean) => void; remove: () => void;
    report: () => void; ban: (id: number, on: boolean) => void;
    /** Shout this message of yours in the group chat ("Shout · 50 Rays"). */
    shout?: () => void; shoutLabel?: string;
  } = $props();
  const { t } = display();
  const person = $derived(message.author);
  // A sticker's words are only for apps that can't draw it, so it isn't edited.
  const editable = $derived(own && message.body && !message.envelope && !message.wheel && !message.wheel_rays && !message.post &&
    !message.rays && !message.sticker && (room || message.kind === 'text'));
  const deletable = $derived(!message.envelope && !message.wheel && !message.wheel_rays && (room ? own || (moderator && !protectedShout) : group ? own || admin :
    own && ['text', 'gif', 'photo', 'sticker'].includes(message.kind ?? '')));
  let toolbar: HTMLDivElement;
  let trigger = $state<HTMLButtonElement>();
  let armed = $state<'remove' | 'ban'>();
  const deleteTitle = $derived(armed === 'remove' ? t('Tap again to delete') : t('Delete'));
  const banTitle = $derived(person?.banned ? t('Unban') : armed === 'ban' ? t('Tap again to ban') : t('Ban'));

  // Only a second click on the same control within four seconds confirms it.
  function confirm(kind: 'remove' | 'ban', run: () => void) {
    if (armed !== kind) { armed = kind; return; }
    armed = undefined;
    run();
  }
  $effect(() => {
    if (!armed) return;
    const cancel = () => { armed = undefined; };
    const timer = setTimeout(cancel, 4000);
    function outside(event: PointerEvent) {
      if (!(event.target instanceof Node && toolbar.querySelector('[data-armed]')?.contains(event.target))) cancel();
    }
    function escape(event: KeyboardEvent) {
      if (event.key === 'Escape') { event.preventDefault(); cancel(); }
    }
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('keydown', escape, true);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('keydown', escape, true);
    };
  });
</script>

<div class="tools" bind:this={toolbar} class:direct={!room && !group} class:own class:picking={!!trigger}>
  {#if allowed}
    <button title={t('React')} aria-label={t('React')} aria-expanded={!!trigger} aria-haspopup="dialog" disabled={busy}
      onclick={e => { armed = undefined; trigger = trigger ? undefined : e.currentTarget; }}><Smile size={16}/></button>
    <button title={t('Reply')} aria-label={t('Reply')} disabled={sending} onclick={reply}><Reply size={16}/></button>
  {/if}
  {#if room && !own}
    <button title={t('Report')} aria-label={t('Report')} onclick={report}><Flag size={16}/></button>
  {/if}
  {#if allowed && room && own && shout}
    <button class="shout" title={shoutLabel} aria-label={shoutLabel} disabled={busy || sending} onclick={shout}><Megaphone size={16}/></button>
  {/if}
  {#if allowed && editable}
    <button title={t('Edit')} aria-label={t('Edit')} disabled={sending || busy} onclick={edit}><Pencil size={16}/></button>
  {/if}
  {#if allowed && deletable}
    <button class="danger" title={deleteTitle} aria-label={deleteTitle} disabled={busy || sending}
      data-armed={armed === 'remove' ? '' : undefined} onclick={() => confirm('remove', remove)}>
      {#if armed === 'remove'}<Check size={16}/>{:else}<Trash size={16}/>{/if}
    </button>
  {/if}
  {#if room && moderator && !own && person && !person.moderator && !person.bot}
    {@const target = person}
    <button class:danger={!target.banned} title={banTitle + ' · ' + target.name} aria-label={banTitle}
      data-armed={armed === 'ban' ? '' : undefined} disabled={busy}
      onclick={() => target.banned ? ban(target.id, false) : confirm('ban', () => ban(target.id, true))}>
      {#if target.banned}<Unban size={16}/>{:else if armed === 'ban'}<Check size={16}/>{:else}<Ban size={16}/>{/if}
    </button>
  {/if}
  {#if trigger && allowed}
    <ReactionPicker {trigger} {quick} {react} supers close={() => trigger = undefined}/>
  {/if}
</div>

<style>
  .tools { position: absolute; top: -30px; left: 37px; z-index: 5; display: flex; gap: 2px; padding: 3px;
    border: 1px solid var(--stroke); border-radius: 12px; background: var(--surface); box-shadow: 0 6px 18px #0004;
    opacity: 0; pointer-events: none; }
  .tools.own { left: auto; right: 10px; }
  .tools.direct { top: calc(50% - 18px); left: calc(100% + 6px); right: auto; box-shadow: none; }
  .tools.direct.own { left: auto; right: calc(100% + 6px); }
  .tools.picking { z-index: 10; }
  .tools.picking, .tools:focus-within, :global(article.tapped) .tools { opacity: 1; pointer-events: auto; }
  @media (hover: hover) {
    :global(.byline) .tools { position: relative; inset: auto; margin: -14px 0 -5px 2px; }
    :global(.byline) .tools.own { margin: -14px 2px -5px 0; }
    :global(article:hover) .tools { opacity: 1; pointer-events: auto; }
    .tools > button:enabled:hover { background: var(--selected); color: var(--ink); }
  }
  .tools > button { width: 30px; height: 28px; border-radius: 8px; display: grid; place-items: center; color: var(--dim); }
  .tools > button :global(svg) { stroke-width: 2; }
  .tools > button:is(:focus-visible, [aria-expanded=true], [data-armed]) { background: var(--selected); color: var(--ink); }
  .tools > button.danger, .tools > button.danger:is(:enabled:hover, [data-armed], :focus-visible) { color: var(--danger, #ff7b72); }
  /* Shout: in the warm gold of Rays. */
  .tools > button.shout, .tools > button.shout:is(:enabled:hover, :focus-visible) { color: #edc07a; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) .tools > button.shout {
    color: #864d06;
  }
  @media (hover: none) {
    .tools, .tools.direct, .tools.direct.own { top: -44px; left: 0; right: auto; gap: 4px; padding: 4px; }
    .tools.own, .tools.direct.own { left: auto; right: 0; }
    .tools > button { width: 42px; height: 38px; }
    .tools > button :global(svg) { width: 19px; height: 19px; }
  }
</style>
