<script lang="ts">
  import { postingTip } from '../../services/posting.ts';
  import { onDestroy, tick, untrack } from 'svelte';
  import Up from '@lucide/svelte/icons/arrow-up';
  import X from '@lucide/svelte/icons/x';
  import Plus from '@lucide/svelte/icons/plus';
  import Photo from '@lucide/svelte/icons/image';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Shop from '@lucide/svelte/icons/arrow-up-right';
  import Check from '@lucide/svelte/icons/check';
  import Megaphone from '@lucide/svelte/icons/megaphone';
  import StickerIcon from '@lucide/svelte/icons/sticker';
  import { display } from '../../preferences.svelte.ts';
  import { submitOnEnter, type Act, type Draft, type Message, type Messenger, type Person, type ShoutInfo, type ThreadRow } from '../../services/messages.ts';
  import { mentionChoices, problem, resetEdit, validDraft, type Effects, type Panel } from './model.ts';
  import { SHOUT_MINUTES, SHOUT_RAYS, shoutClock, shoutPrice, shoutProblem, shoutRays } from './shout.ts';
  import Avatar from './Avatar.svelte';
  import { named, sendItems, sendOf } from '../looks/looks.ts';
  import SendMotif from '../looks/SendMotif.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import Picture from './Picture.svelte';
  import { haptic, phone, portal } from '../../platform.ts';
  import { lift, popup } from '../../components/popup.ts';

  let { active, draft = $bindable(), replyText, replyAuthor, viewer, client, picture, act, send, open, due, members, shoutCost, live, effects }: {
    replyText?: string; replyAuthor?: Person;
    /** The group chat: what a shout costs you (0 when free), for the + menu. */
    shoutCost?: number;
    /** The shout on top of the group chat now, and its seconds left. */
    live?: { id: number; left: number };
    /** Send effects from the Rays shop: without them there's no Send with effect. */
    effects?: Effects;
    /** A group's members, whom @ offers there without asking the server. */
    members?: Person[];
    active: ThreadRow; draft: Draft; viewer: number; client: Messenger; picture: Messenger['picture'];
    act: Act; send: () => void; open: (panel: Panel) => void; due: boolean;
  } = $props();
  const { t, tr, format, settings, lookName } = display();
  const room = $derived(active.chat.kind === 'room');
  const group = $derived(active.chat.kind === 'group');
  // Orien Announcements takes words and photos only, and shows no typing.
  const channel = $derived(active.chat.kind === 'announcements');
  const limit = $derived(room ? 500 : 2000);
  const count = $derived(Array.from(draft.body.trim()).length);
  let compose: HTMLTextAreaElement;
  let file: HTMLInputElement;
  let picking = $state(false);
  const ready = $derived(validDraft(draft, room) && !picking);
  let plus = $state(false);
  let alive = true;
  let found = $state.raw<Person[]>([]);
  let mention = $state<{ start: number; end: number; term: string }>();
  let highlighted = $state(0);
  // The group chat asks the server whom @ can name; a group offers its own members at once.
  const choices = $derived(room ? found : group && mention ? mentionChoices(members ?? [], mention.term, viewer) : []);
  let ping = 0;
  let idle: ReturnType<typeof setTimeout>;

  // Send with effect: the picker shows the shop's send effects side by side.
  // One you own is armed for the next message (a chip by the box says so, and
  // takes it off); one you don't have yet opens the Rays shop on Send effects.
  // Not where nothing can carry one: Orien Announcements, edits.
  let choosing = $state(false);
  let offered = $state.raw<Awaited<ReturnType<Effects['owned']>>>();
  let effectsIssue = $state(false);
  const effectful = $derived(!!effects && !channel);
  const armed = $derived(draft.edit ? undefined : sendOf(draft.effect));
  async function pickEffect() {
    plus = false;
    choosing = true;
    effectsIssue = false;
    try {
      const list = await effects!.owned();
      if (alive) offered = list;
    } catch { if (alive) effectsIssue = true; }
  }
  function arm(id: string) {
    haptic('select');
    draft.effect = draft.effect === id ? undefined : id;
    choosing = false;
    if (!phone) focus();
  }

  // Shout mode: the next message glows on top of the group chat. An edit is never a shout.
  const shouting = $derived(room && !!draft.shout && !draft.edit);
  let checking = $state(false);
  // Why you can't shout now. Someone else's shout counts down until it ends,
  // with the bar above when that's the one it shows, and goes when that does.
  let refusal = $state.raw<{ text?: string; why?: ShoutInfo['why']; reason?: string | null; wait?: number; need?: number; at: number;
    shout?: number; shown?: boolean }>();
  let now = $state(Date.now());
  const busyFor = $derived(refusal?.why === 'busy' && (refusal.wait ?? 0) > 0);
  $effect(() => {
    if (!busyFor) return;
    now = Date.now();
    const timer = setInterval(() => now = Date.now(), 500);
    return () => clearInterval(timer);
  });
  const waitLeft = $derived(!busyFor || !refusal ? 0 : live && live.id === refusal.shout ? live.left
    : (refusal.wait ?? 0) - (now - refusal.at) / 1000);
  $effect(() => {
    const id = live?.id;
    untrack(() => {
      if (refusal?.why !== 'busy' || refusal.shout == null) return;
      if (id === refusal.shout) refusal.shown = true;
      else if (refusal.shown) refusal = undefined;
    });
  });
  const refused = $derived(room && refusal && !(busyFor && waitLeft <= 0) ? refusal : undefined);
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  const refusalText = $derived.by(() => {
    if (!refused) return '';
    if (refused.text) return tr(refused.text);
    if (refused.why === 'busy') return busyFor ? format('Someone is shouting right now. Free again in {0}', shoutClock(waitLeft))
      : tr(refused.reason || problem('shout-busy'));
    if (refused.why === 'short' && refused.need) return format('You need {0} more Rays to shout', numbers.format(refused.need));
    return tr(refused.reason || problem(refused.why === 'short' ? 'shout-short' : 'refused'));
  });

  // The strip above the box changes once, from one answer to the next, so the
  // chat above doesn't jump while the Market answers.
  async function startShout() {
    plus = false;
    if (checking || draft.sending) return;
    draft.issue = '';
    checking = true;
    try {
      const info = await act({ kind: 'shout' });
      if (!alive) return;
      if (info.can) {
        refusal = undefined;
        draft.shout = { rays: shoutRays(info), minutes: info.minutes || SHOUT_MINUTES };
        focus();
      } else refusal = { why: info.why, reason: info.reason, wait: info.wait, need: info.need, at: Date.now(), shout: info.shout?.id,
        shown: info.shout != null && info.shout.id === live?.id };
    } catch (error) {
      if (alive) refusal = { text: shoutProblem(error), at: Date.now() };
    } finally { checking = false; }
  }

  export function focus() { compose?.focus(); }
  export async function edit(message: Message) {
    if (draft.sending) return;
    stop();
    plus = false;
    mention = undefined;
    resetEdit(draft);
    draft.edit = { id: message.id, original: draft.body };
    draft.reply = undefined;
    draft.body = message.body;
    draft.issue = '';
    await tick();
    focus();
    compose?.setSelectionRange(message.body.length, message.body.length);
  }
  export function escape() {
    if (mention) mention = undefined;
    else if (choosing) choosing = false;
    else if (plus) plus = false;
    else if (draft.sending) return false;
    else if (draft.edit) resetEdit(draft);
    else if (draft.reply) draft.reply = undefined;
    else if (shouting) draft.shout = undefined;
    else if (refused) refusal = undefined;
    else return false;
    return true;
  }

  function stop() {
    clearTimeout(idle);
    if (ping) void client.action(viewer, { kind: 'typing', chat: active.chat, on: false }).catch(() => {});
    ping = 0;
  }
  function input() {
    draft.consolidate = false;
    look();
    if (draft.edit || active.chat.kind === 'person' || channel || !compose.value.trim()) { stop(); return; }
    if (Date.now() - ping >= 3000) {
      ping = Date.now();
      void act({ kind: 'typing', chat: active.chat, on: true }).catch(() => {});
    }
    clearTimeout(idle);
    idle = setTimeout(stop, 5000);
  }
  onDestroy(() => { alive = false; stop(); });
  function look() {
    if (!room && !group) return;
    const end = compose.selectionStart;
    const match = /(?:^|\s)@([a-zA-Z0-9_]{0,20})$/.exec(compose.value.slice(0, end));
    const term = match?.[1];
    mention = term == null ? undefined : { start: end - term.length - 1, end, term };
  }
  function pick(person: Person) {
    if (!mention) return;
    const insertion = '@' + person.name + ' ';
    const { start, end } = mention;
    draft.body = draft.body.slice(0, start) + insertion + draft.body.slice(end);
    mention = undefined;
    void tick().then(() => { focus(); compose?.setSelectionRange(start + insertion.length, start + insertion.length); });
  }
  $effect(() => {
    found = [];
    highlighted = 0;
    if (!mention || !room) return;
    const { term } = mention;
    let canceled = false;
    const timer = setTimeout(() => {
      void client.people(viewer, term, true).then(result => {
        if (!canceled) found = result.people;
      }).catch(() => {});
    }, 150);
    return () => { canceled = true; clearTimeout(timer); };
  });
  $effect(() => {
    const text = draft.body;
    void settings.chatText; // Larger words need a taller box.
    if (compose) {
      compose.style.height = 'auto';
      if (text) compose.style.height = compose.scrollHeight + 'px';
    }
  });

  function submit() {
    if (!ready) return;
    plus = false;
    choosing = false;
    mention = undefined;
    refusal = undefined;
    stop();
    send();
    focus();
  }
  function keydown(event: KeyboardEvent) {
    if (event.isComposing || event.keyCode === 229) return;
    if (mention && choices.length && ['ArrowUp', 'ArrowDown', 'Enter', 'Tab'].includes(event.key) && !event.shiftKey) {
      event.preventDefault();
      if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
        highlighted = (highlighted + (event.key === 'ArrowUp' ? -1 : 1) + choices.length) % choices.length;
        compose.parentElement?.parentElement?.querySelector('.highlight')?.scrollIntoView({ block: 'nearest' });
      } else pick(choices[highlighted] ?? choices[0]!);
    } else if (submitOnEnter(event)) {
      event.preventDefault();
      if (!event.repeat) submit();
    }
  }

  // Decode locally, strip EXIF and cap both the upload size and decoded dimensions.
  async function attach(files: File[]) {
    if (!files.length || picking || draft.sending || draft.edit) return;
    plus = false;
    draft.issue = '';
    if (files.length + (draft.photos?.length ?? 0) > 4) { draft.issue = 'Choose up to four photos.'; return; }
    picking = true;
    try {
      for (const source of files) {
        if (!/^image\/(png|jpeg|webp|gif)$/i.test(source.type) || source.size > 8 * 1024 * 1024) throw 'invalid';
        const img = new Image();
        const url = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result));
          reader.onerror = reject;
          reader.readAsDataURL(source);
        });
        // A GIF goes up as it is, so it keeps moving; the server cuts it to size and checks it.
        if (/^image\/gif$/i.test(source.type)) {
          draft.gif = undefined;
          draft.photos = [...(draft.photos ?? []), { data: url }];
          continue;
        }
        img.src = url;
        await img.decode();
        if (!alive) return;
        const ratio = Math.min(1, 1920 / Math.max(img.width, img.height));
        const canvas = document.createElement('canvas');
        canvas.width = Math.max(1, Math.round(img.width * ratio));
        canvas.height = Math.max(1, Math.round(img.height * ratio));
        const context = canvas.getContext('2d');
        if (!context) throw 'invalid';
        context.fillStyle = '#fff';
        context.fillRect(0, 0, canvas.width, canvas.height);
        context.drawImage(img, 0, 0, canvas.width, canvas.height);
        draft.gif = undefined;
        draft.photos = [...(draft.photos ?? []), { data: canvas.toDataURL('image/jpeg', .88) }];
      }
    } catch { draft.issue = 'Choose a JPEG, PNG, WebP or GIF image under 8 MB.'; }
    finally { picking = false; if (file) file.value = ''; }
  }

  function tool(kind: 'gifs' | 'stickers' | 'gift' | 'wheel') {
    plus = false;
    open({ kind });
  }

  // iPhone: + opens a tray of tiles in place of the keyboard, as Messages
  // does; tapping + again, a tile or anywhere else closes it.
  let shell = $state<HTMLDivElement>();
  let plusButton = $state<HTMLButtonElement>();
  function togglePlus() {
    plus = !plus;
    if (!phone) return;
    haptic();
    if (plus) compose?.blur();
  }
  $effect(() => {
    if (!phone || !plus) return;
    const away = (event: PointerEvent) => {
      if (!(event.target instanceof Node) || !shell?.contains(event.target)) plus = false;
    };
    window.addEventListener('pointerdown', away, true);
    return () => window.removeEventListener('pointerdown', away, true);
  });
</script>

{#snippet wheel()}<svg viewBox="-52 -52 104 104"><circle r="49" fill="#2a1d06"/><circle r="45.5" fill="none" stroke="#f2c94c" stroke-width="7"/><path d="M0 0L0 -40A40 40 0 0 1 34.64 -20Z" fill="#f2c94c"/><path d="M0 0L34.64 -20A40 40 0 0 1 34.64 20Z" fill="#e8404a"/><path d="M0 0L34.64 20A40 40 0 0 1 0 40Z" fill="#4f8cff"/><path d="M0 0L0 40A40 40 0 0 1 -34.64 20Z" fill="#3fbf7f"/><path d="M0 0L-34.64 20A40 40 0 0 1 -34.64 -20Z" fill="#a66bff"/><path d="M0 0L-34.64 -20A40 40 0 0 1 0 -40Z" fill="#0d0904"/><circle r="40" fill="none" stroke="#f7d774" stroke-width="1.5"/><circle r="9" fill="#f2c94c" stroke="#7a4f0e" stroke-width="1.5"/></svg>{/snippet}

<div class="composer" bind:this={shell}>
  {#if draft.issue}<p role="alert">{tr(draft.issue)}</p>
  {:else if draft.consolidate}<p role="status">{t(postingTip)}</p>{/if}
  {#if shouting && draft.shout}
    <div class="shouting" role="status">
      <span class="mark" aria-hidden="true"><Megaphone size={15} strokeWidth={2.2}/></span>
      <span class="words"><b>{t('Shout')}</b> · {shoutPrice(draft.shout.rays, t, format)} · {format('Your message glows on top of the group chat for {0} minutes', draft.shout.minutes)}</span>
      <button class="icon" disabled={draft.sending} aria-label={t('Cancel')} title={t('Cancel')} onclick={() => { draft.shout = undefined; focus(); }}><X size={14}/></button>
    </div>
  {:else if refused}
    <div class="shouting refused" role="alert">
      <span class="mark" aria-hidden="true"><Megaphone size={15} strokeWidth={2.2}/></span>
      <span class="words">{refusalText}</span>
      <button class="icon" aria-label={t('Close')} title={t('Close')} onclick={() => refusal = undefined}><X size={14}/></button>
    </div>
  {/if}
  {#if draft.reply || draft.edit}
    <div class="quote">
      {#if !draft.edit && replyAuthor}
        <Avatar name={replyAuthor.name} id={replyAuthor.id} file={replyAuthor.picture} kind={replyAuthor.bot ? 'room' : 'direct'} look={replyAuthor.bot ? null : lookOf(replyAuthor)} load={picture} size={22} pet={replyAuthor.pet}/>
      {/if}
      <span title={replyText}>{#if draft.edit}<b>{t('Editing your message')}</b>{:else}{t('Replying to')} <b use:named={replyAuthor && !replyAuthor.bot ? lookOf(replyAuthor) : undefined}>{draft.reply!.author}</b>{/if}</span>
      <button class="icon" disabled={draft.sending} aria-label={t('Cancel')} onclick={() => { if (draft.edit) resetEdit(draft); else draft.reply = undefined; }}><X size={14}/></button>
    </div>
  {/if}
  {#if !draft.edit && (draft.photos?.length || draft.gif || picking)}
    <div class="attachments">
      {#each draft.photos ?? [] as photo, i}
        <button disabled={draft.sending} aria-label={t('Remove')} onclick={() => draft.photos?.splice(i, 1)}>
          <img src={photo.data} alt={t('Photos')}/><X size={15}/>
        </button>
      {/each}
      {#if draft.gif}
        <button disabled={draft.sending} aria-label={t('Remove')} onclick={() => draft.gif = undefined}>
          <Picture file={draft.gif.preview} load={picture} label="GIF"/><X size={15}/>
        </button>
      {/if}
      {#if picking}{t('Loading…')}{/if}
    </div>
  {/if}
  {#if plus && phone}
    <div class="tray" role="group" aria-label={t('More')} style:--tiles={room ? 5 : 4}>
      <button onclick={() => { plus = false; file.click(); }}><span class="tile"><Photo size={25} strokeWidth={1.8}/></span>{t('Photos')}</button>
      <button onclick={() => tool('gifs')}><span class="tile gif">GIF</span>GIF</button>
      <!-- Your own Orien in eight moods, from the Rays shop's sticker pack. -->
      <button onclick={() => tool('stickers')}><span class="tile"><StickerIcon size={25} strokeWidth={1.8}/></span>{t('Stickers')}</button>
      {#if room || active.chat.kind === 'direct'}
        {#if !portal}<button onclick={() => tool('gift')}><span class="tile"><span class="packet" aria-hidden="true"></span></span>{t('Red envelope')}</button>{/if}
      {/if}
      {#if room}
        <button class:due onclick={() => tool('wheel')}><span class="tile" aria-hidden="true">{@render wheel()}</span>{t('Lucky wheel')}</button>
        <button disabled={checking} onclick={startShout}><span class="tile shout-tile" aria-hidden="true"><Megaphone size={26} strokeWidth={1.8}/></span>{t('Shout')}<small>{shoutPrice(shoutCost ?? SHOUT_RAYS, t, format)}</small></button>
      {/if}
      {#if effectful}
        <button onclick={pickEffect}><span class="tile"><Sparkles size={25} strokeWidth={1.8}/></span>{t('Send with effect')}</button>
      {/if}
    </div>
  {:else if plus && plusButton}
    <!-- Desktop: as in v1, + opens a small menu floating above it, each row
         named on the left with its picture on the right. Nothing in the chat
         moves, and a click anywhere else, Escape or + again closes it. -->
    <div class="dropdown attach" role="menu" aria-label={t('More')} use:lift use:popup={{ trigger: plusButton, close: () => plus = false }}>
      <button role="menuitem" onclick={() => { plus = false; file.click(); }}><span>{t('Photos')}</span><span class="glyph"><Photo size={16}/></span></button>
      <button role="menuitem" onclick={() => tool('gifs')}><span>GIF</span><span class="glyph gif-mark" aria-hidden="true">GIF</span></button>
      <button role="menuitem" onclick={() => tool('stickers')}><span>{t('Stickers')}</span><span class="glyph" aria-hidden="true"><StickerIcon size={16}/></span></button>
      {#if room || active.chat.kind === 'direct'}
        {#if !portal}<button role="menuitem" onclick={() => tool('gift')}><span>{t('Red envelope')}</span><span class="glyph" aria-hidden="true"><span class="packet small"></span></span></button>{/if}
      {/if}
      {#if room}
        <button role="menuitem" class:due onclick={() => tool('wheel')}><span>{t('Lucky wheel')}</span><span class="glyph" aria-hidden="true">{@render wheel()}</span></button>
        <button role="menuitem" class="shout-item" disabled={checking} onclick={startShout}>
          <span>{t('Shout')}<small>{shoutPrice(shoutCost ?? SHOUT_RAYS, t, format)}</small></span><span class="glyph shout-glyph" aria-hidden="true"><Megaphone size={16}/></span>
        </button>
      {/if}
      {#if effectful}
        <button role="menuitem" onclick={pickEffect}><span>{t('Send with effect')}</span><span class="glyph" aria-hidden="true"><Sparkles size={16}/></span></button>
      {/if}
    </div>
  {/if}
  {#if choosing && effectful && !draft.edit}
    <!-- The three effects side by side, split by hairlines that run across the chat. -->
    <div class="effects" role="group" aria-label={t('Send with effect')}>
      <div class="effects-head">
        <span><b>{t('Send with effect')}</b>{effectsIssue ? '' : ' · ' + t('Plays for everyone in the chat as your message lands.')}</span>
        {#if effectsIssue}
          <span class="issue" role="alert">{t('Couldn’t reach Orien Network. Try again.')}</span>
          <button class="action tiny" onclick={pickEffect}>{t('Try again')}</button>
        {/if}
        <button class="icon" aria-label={t('Close')} title={t('Close')} onclick={() => choosing = false}><X size={14}/></button>
      </div>
      <div class="effects-row">
        {#each sendItems as item (item.id)}
          {@const sold = offered?.find(effect => effect.id === item.id)}
          {#if !offered || sold}
            {@const on = draft.effect === item.id}
            <button class="effect" aria-pressed={sold?.owned ? on : undefined} disabled={!sold || (!sold.owned && !effects?.shop)}
              title={sold && !sold.owned ? t('Rays shop') : undefined}
              onclick={() => sold?.owned ? arm(item.id) : effects?.shop?.()}>
              <span class="swatch"><SendMotif kind={item.send!}/></span>
              <span class="what">
                <b>{lookName(item.label)}</b>
                <small>{!sold ? t('Loading…') : sold.owned ? t('Yours') : format('{0} Rays', sold.price)}</small>
              </span>
              {#if sold && !sold.owned}<span class="fx-mark"><Shop size={14}/></span>{:else if on}<span class="fx-mark"><Check size={14}/></span>{/if}
            </button>
          {/if}
        {/each}
        {#if offered && !offered.length}<p class="none">{t('Not available')}</p>{/if}
      </div>
    </div>
  {/if}
  {#if mention && choices.length}
    <div class="mentions">
      {#each choices as person, i}
        <button class:highlight={highlighted === i} onmousedown={event => event.preventDefault()} onclick={() => pick(person)}>
          <Avatar name={person.name} id={person.id} file={person.picture} kind={person.bot ? 'room' : 'direct'} size={22} load={picture} pet={person.pet}/><span class="who"><span use:named={person.bot ? undefined : lookOf(person)}>@{person.name}</span></span>{person.bot ? ' · Bot' : ''}
        </button>
      {/each}
    </div>
  {/if}
  {#if armed && effectful}
    <!-- Armed: the next message carries this effect. Its name opens the picker again. -->
    <div class="armed">
      <span class="ui-chip">
        <button class="armed-name" disabled={draft.sending} onclick={pickEffect}><Sparkles size={12}/>{format('Sends with {0}', lookName(armed.label))}</button>
        <button class="armed-off" aria-label={t('Remove')} title={t('Remove')} disabled={draft.sending} onclick={() => draft.effect = undefined}><X size={12}/></button>
      </span>
    </div>
  {/if}
  <div class="editor" class:shout={shouting}>
    <input hidden bind:this={file} type="file" multiple accept="image/jpeg,image/png,image/webp,image/gif"
      onchange={() => attach(Array.from(file.files ?? []))}/>
    {#if !draft.edit}
      {#if channel}
        <button class="icon plus" aria-label={t('Photos')} title={t('Photos')} disabled={draft.sending || picking}
          onclick={() => file.click()}><Photo size={phone ? 22 : 17}/></button>
      {:else}
        <button bind:this={plusButton} class="icon plus" class:due class:open={plus} aria-label={t('More')} aria-haspopup={phone ? undefined : 'menu'} aria-expanded={plus} disabled={draft.sending || picking}
          onclick={togglePlus}><Plus size={phone ? 22 : 17}/></button>
      {/if}
    {/if}
    <textarea bind:this={compose} bind:value={draft.body} readonly={draft.sending} aria-label={t('Message')}
      placeholder={room ? t('Message everyone') : channel ? t('Announce to everyone') : t('Message') + ' ' + active.name} rows="1"
      oninput={input} onclick={look} onkeydown={keydown}
      onpaste={event => {
        if (event.clipboardData?.files.length) {
          event.preventDefault();
          void attach(Array.from(event.clipboardData.files));
        }
      }}></textarea>
    {#if count > limit - 100}<small class:over={count > limit}>{count}/{limit}</small>{/if}
    <button class="send" aria-label={t(draft.edit ? 'Save' : 'Send')} title={t(draft.edit ? 'Save' : 'Send') + ' (↵)'} aria-busy={!!draft.sending}
      disabled={!ready} onpointerdown={event => event.preventDefault()} onclick={submit}>
      {#if draft.sending}…{:else}<Up size={17}/>{/if}
    </button>
  </div>
</div>

<style>
  .composer { position: relative; }
  p { color: var(--quiet); font-size: calc(12px * var(--chat-text, 1)); margin-bottom: 8px; }
  .editor, .quote, .attachments, .mentions button { display: flex; align-items: center; gap: 7px; }
  .attachments { flex-wrap: wrap; padding-bottom: 9px; }
  /* + turns into × while its menu (desktop) or tray (iPhone) is open, as in v1. */
  .plus :global(svg) { transition: transform .2s ease; }
  .plus.open :global(svg) { transform: rotate(45deg); }
  .editor > .plus.open { color: var(--ink); background: var(--selected); }
  /* Today's lucky wheel spin is waiting: a red dot on +, gone while it's open. */
  .editor > .plus { position: relative; }
  .editor > .plus.due::after { content: ''; position: absolute; top: 3px; right: 3px; width: 7px; height: 7px; border-radius: 50%;
    background: #e8404a; box-shadow: 0 0 0 2px var(--panel); }
  .editor > .plus.open.due::after { display: none; }
  /* Desktop: + opens a small menu, as in v1. Each row has its name on the
     left and its picture on the right, with a hairline between rows. */
  .attach { min-width: 210px; transform-origin: bottom left; animation: attach-in .16s cubic-bezier(.2, .9, .3, 1.2); }
  @keyframes attach-in { from { opacity: 0; transform: scale(.92); } }
  @media (prefers-reduced-motion: reduce) { .attach { animation: none; } }
  .attach > button { position: relative; justify-content: space-between; }
  .attach > button + button::before { content: ''; position: absolute; top: 0; left: 10px; right: 10px; height: 1px; background: var(--stroke); }
  .attach > button:is(:hover, :focus-visible)::before, .attach > button:is(:hover, :focus-visible) + button::before { opacity: 0; }
  .attach .due > span:first-child::after { content: ''; display: inline-block; width: 6px; height: 6px; margin-left: 8px; vertical-align: 2px;
    border-radius: 50%; background: #e8404a; }
  .glyph { display: grid; place-items: center; flex: none; width: 18px; height: 18px; color: var(--dim); }
  .glyph svg { width: 18px; height: 18px; }
  .gif-mark { font-size: calc(9.5px * var(--chat-text, 1)); font-weight: 800; letter-spacing: .02em; }
  .attachments button { position: relative; width: 68px; height: 60px; border-radius: 8px; overflow: hidden; }
  img { width: 100%; height: 100%; object-fit: cover; }
  .attachments :global(svg) { position: absolute; top: 2px; right: 2px; color: white; background: #161718bb; border-radius: 50%; }
  .mentions { position: absolute; bottom: 100%; z-index: 1; overflow: auto; max-height: 215px; background: var(--panel); padding: 6px; border: 1px solid var(--stroke); border-radius: 10px; }
  .mentions button { width: 100%; padding: 7px 12px; font-size: calc(12px * var(--chat-text, 1)); border-radius: 6px; }
  /* A glowing name (neon and the like) takes room around whatever holds it, with
     padding and a negative margin (looks.css). This span holds it, so the row's
     own padding and width stay, and every face lines up. */
  .who { min-width: 0; }
  .mentions button:hover, .highlight { background: var(--selected); }
  .quote { padding: 4px 6px 4px 14px; margin-bottom: 8px; border-radius: 12px; background: var(--surface); color: var(--dim); font-size: calc(12.5px * var(--chat-text, 1)); }
  .quote b { color: var(--ink); font-weight: 600; }
  .quote span { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .editor { align-items: end; padding: 8px 9px; background: var(--panel); border: 1px solid var(--stroke); border-radius: 13px; }
  .editor:focus-within { border-color: var(--accent); }
  textarea { flex: 1; background: transparent; outline: none; border: none; font: inherit; font-size: calc(13.5px * var(--chat-text, 1)); line-height: calc(20px * var(--chat-text, 1));
    color: var(--ink); min-width: 0; padding: 5px 0; margin: 0; max-height: calc(130px * var(--chat-text, 1)); resize: none; }
  textarea::placeholder { color: var(--dim); }
  .send { display: grid; place-items: center; height: 30px; width: 30px; border-radius: 50%; color: var(--background); background: var(--ink); }
  .send:disabled { color: var(--dim); background: var(--selected); opacity: 1; }
  .editor small { line-height: 30px; color: var(--dim); }
  .editor .over { color: var(--ink); }
  /* iPhone: the lucky wheel's dot is a badge on the + button, not a stray dot beside it. */
  :global(.phone) .editor > .icon { position: relative; color: var(--quiet); }
  :global(.phone) .editor > .icon.due::after { position: absolute; top: 9px; right: 8px; width: 8px; height: 8px; background: #ff3b30; box-shadow: 0 0 0 2px var(--panel); }
  /* iPhone: the box lights up only while typing, not when + is tapped. */
  :global(.phone) .editor:focus-within:not(:has(textarea:focus)) { border-color: var(--stroke); }
  :global(.phone) .editor { padding: 4px 5px 4px 2px; border-radius: 22px; }
  :global(.phone) .editor textarea { padding: 10px 0; }
  :global(.phone) .send { width: 34px; height: 34px; margin: 0 0 5px; }
  :global(.phone) .editor > .plus { background: none; }
  /* The tray: one row of tiles with their names, edge to edge above the box. */
  .tray { display: grid; grid-template-columns: repeat(var(--tiles, 4), minmax(0, 1fr)); padding: 4px 0 14px; }
  .tray button { display: flex; flex-direction: column; align-items: center; gap: 7px; min-width: 0; padding: 4px 2px;
    font-size: calc(.75rem * var(--chat-text, 1)); font-weight: 500; color: var(--quiet); position: relative; }
  .tray button:active { opacity: .6; }
  .tile { display: grid; place-items: center; width: 58px; height: 58px; border-radius: 17px; background: var(--surface);
    border: 1px solid var(--stroke); color: var(--ink); }
  .tile svg { width: 34px; height: 34px; }
  .gif { font-size: calc(.9375rem * var(--chat-text, 1)); font-weight: 750; letter-spacing: .02em; }
  .packet { width: 26px; height: 32px; border-radius: 4px; box-shadow: 0 2px 6px #0005;
    background: radial-gradient(circle at 50% 42%, #ffdb87 4px, #c9952f 4.5px, transparent 5px), linear-gradient(170deg, #eb4635 38%, #b50f21 39%); }
  .packet.small { width: 14px; height: 18px; border-radius: 2.5px; box-shadow: 0 1px 2px #0004;
    background: radial-gradient(circle at 50% 42%, #ffdb87 2.2px, #c9952f 2.6px, transparent 3px), linear-gradient(170deg, #eb4635 38%, #b50f21 39%); }
  /* Send with effect: a strip laid over the foot of the chat, so nothing in
     it moves. Its hairlines run edge to edge across the chat (--composer-gutter
     and --composer-top are the footer's padding); the three effects sit side
     by side, the armed one underlined like a tab. */
  .effects { position: absolute; z-index: 3; left: calc(var(--composer-gutter, 0px) * -1); right: calc(var(--composer-gutter, 0px) * -1);
    bottom: calc(100% + var(--composer-top, 0px)); background: var(--background); border-block: 1px solid var(--divider);
    animation: effects-in .16s ease-out; }
  @keyframes effects-in { from { opacity: 0; transform: translateY(4px); } }
  @media (prefers-reduced-motion: reduce) { .effects { animation: none; } }
  .effects-head { display: flex; align-items: center; gap: 8px; min-height: 34px; font-size: calc(12px * var(--chat-text, 1)); color: var(--dim);
    padding: 0 max(4px, calc(var(--composer-gutter, 0px) - 8px)) 0 var(--composer-gutter, 0px); border-bottom: 1px solid var(--divider); }
  .effects-head > span:first-child { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .effects-head b { color: var(--ink); font-weight: 560; }
  .effects-head .issue { color: var(--quiet); }
  .effects-row { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .effect { display: flex; align-items: center; gap: 10px; min-width: 0; padding: 10px 12px; text-align: left; color: var(--dim);
    box-shadow: inset 0 -2px 0 transparent; }
  .effect:first-child { padding-left: max(12px, var(--composer-gutter, 0px)); }
  .effect + .effect { border-left: 1px solid var(--divider); }
  .effect:enabled:hover { background: color-mix(in oklab, var(--surface) 55%, transparent); color: var(--ink); }
  .effect:disabled { opacity: 1; cursor: default; }
  .effect[aria-pressed=true] { color: var(--accent); background: color-mix(in oklab, var(--accent) 7%, transparent); box-shadow: inset 0 -2px 0 var(--accent); }
  .effect { position: relative; }
  .fx-mark { flex: none; display: grid; }
  .swatch { flex: none; width: 34px; height: 34px; border-radius: 4px; overflow: hidden;
    background: linear-gradient(160deg, color-mix(in oklab, var(--accent) 18%, #0b1512), #050a08); }
  .what { flex: 1; display: grid; min-width: 0; }
  .what b, .what small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what b { font-size: calc(13px * var(--chat-text, 1)); font-weight: 560; color: var(--ink); }
  .what small { font-size: calc(11.5px * var(--chat-text, 1)); color: var(--dim); font-variant-numeric: tabular-nums; }
  .effect[aria-pressed=true] small { color: var(--accent); }
  .none { grid-column: 1 / -1; margin: 0; padding: 12px var(--composer-gutter, 12px); }
  /* Armed: a chip above the send button. */
  .armed { display: flex; justify-content: flex-end; margin-bottom: 8px; }
  .armed .ui-chip { gap: 2px; padding: 0 3px 0 0; color: var(--accent); background: color-mix(in srgb, var(--accent) 14%, transparent); }
  .armed button { display: inline-flex; align-items: center; gap: 5px; min-height: 26px; color: inherit; font: inherit; }
  .armed-name { padding: 0 4px 0 10px; font-weight: 560; }
  .armed-off { justify-content: center; width: 22px; border-radius: 50%; }
  .armed-off:hover { background: color-mix(in srgb, var(--accent) 18%, transparent); }
  :global(.phone) .armed button { min-height: 34px; }
  :global(.phone) .armed-off { width: 30px; }
  /* iPhone: each third is narrow, so the drawing sits above its name. */
  :global(.phone) .effect { flex-direction: column; align-items: flex-start; gap: 7px; padding-block: 12px; }
  :global(.phone) .fx-mark { position: absolute; top: 12px; right: 10px; }
  /* Shout: the warm gold of Rays, on the + menu, the strip above the box and the box itself. */
  /* The + menu is lifted out of the composer, so it carries the colours too. */
  .composer, .attach { --gold: #ffbd50; --gold-ink: #edc07a; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) :is(.composer, .attach) {
    --gold-ink: #864d06;
  }
  .attach .shout-item > span:first-child { display: inline-flex; align-items: baseline; gap: 8px; }
  .attach small, .tray small { color: var(--dim); font-size: calc(11.5px * var(--chat-text, 1)); font-weight: 450; }
  .tray small { margin-top: -5px; font-size: calc(.6875rem * var(--chat-text, 1)); }
  .shout-glyph, .shout-tile { color: var(--gold-ink); }
  /* A hairline strip edge to edge above the box, its words never cut short. */
  .shouting { display: flex; align-items: center; gap: 9px; margin: -4px calc(var(--gutter, 0px) * -1) 10px; padding: 7px var(--gutter, 0px);
    border-block: 1px solid color-mix(in oklab, var(--gold) 34%, var(--stroke)); font-size: calc(12.5px * var(--chat-text, 1)); line-height: 1.45; color: var(--quiet);
    background: linear-gradient(100deg, color-mix(in oklab, var(--gold) 11%, transparent), transparent 70%); }
  .shouting .mark { display: grid; flex: none; color: var(--gold-ink); }
  .shouting .words { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .shouting b { color: var(--gold-ink); font-weight: 650; }
  .shouting .icon { flex: none; width: 26px; height: 26px; min-height: 26px; margin-block: -4px; }
  .shouting.refused { border-color: var(--stroke); background: none; }
  .shouting.refused .mark { color: var(--dim); }
  /* In shout mode the box itself glows, one smooth breath in and out. */
  .editor.shout, .editor.shout:focus-within { border-color: color-mix(in oklab, var(--gold) 78%, transparent);
    animation: shout-box 2.6s ease-in-out infinite alternate; }
  .editor.shout .send:enabled { background: var(--gold); color: #2a1d06; }
  @keyframes shout-box {
    from { box-shadow: 0 0 0 1px color-mix(in oklab, var(--gold) 18%, transparent), 0 0 10px -4px color-mix(in oklab, var(--gold) 50%, transparent); }
    to { box-shadow: 0 0 0 1px color-mix(in oklab, var(--gold) 34%, transparent), 0 0 22px -3px color-mix(in oklab, var(--gold) 70%, transparent); }
  }
  @media (prefers-reduced-motion: reduce) {
    .editor.shout { animation: none; box-shadow: 0 0 0 1px color-mix(in oklab, var(--gold) 26%, transparent), 0 0 16px -4px color-mix(in oklab, var(--gold) 60%, transparent); }
  }
  .tray .due::after { content: ''; position: absolute; top: 2px; left: calc(50% + 22px); width: 10px; height: 10px; border-radius: 50%;
    background: #ff3b30; box-shadow: 0 0 0 2px var(--background); }
</style>
