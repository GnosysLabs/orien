<script lang="ts">
  import { postingTip } from '../../services/posting.ts';
  import { onDestroy } from 'svelte';
  import Share from '@lucide/svelte/icons/share';
  import { phone } from '../../platform.ts';
  import type { PhoneVillage } from './phone.ts';
  import X from '@lucide/svelte/icons/x';
  import Check from '@lucide/svelte/icons/check';
  import Download from '@lucide/svelte/icons/download';
  import Globe from '@lucide/svelte/icons/globe';
  import Send from '@lucide/svelte/icons/send';
  import Mail from '@lucide/svelte/icons/mail';
  import Stars from '@lucide/svelte/icons/sparkles';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem as communityProblem, type CommunityClient } from '../../services/community.ts';
  import type { Attachment, Messenger } from '../../services/messages.ts';
  import { deliver, problem as chatProblem } from '../messages/model.ts';
  import { postcard, type Frame, type Snapshot } from './postcard.ts';

  let { shot, line, viewer, legacy, chat, community, close }: {
    legacy?: PhoneVillage; shot: Snapshot; line: string; viewer?: number; chat?: Messenger; community?: CommunityClient; close: () => void;
  } = $props();
  const shareSheet = $derived(legacy?.shareSheet ?? (phone && !!chat?.savePostcard));
  const { t, tr } = display();
  let style = $state<Frame>('airmail');
  let caption = $state('');
  let busy = $state<'chat' | 'community' | 'save'>();
  let error = $state('');
  let sent = $state(false);
  let consolidate = $state(false);
  let posted = $state(false);
  let saved = $state<Frame>();
  let alive = true;
  onDestroy(() => alive = false);
  const card = $derived.by(() => {
    try {
      const image = postcard(shot, style, line);
      const png = image.toDataURL('image/png');
      if (png.startsWith('data:image/png;base64,')) return { image, png };
    } catch { /* Keep the dialog dismissible if the canvas is out of memory. */ }
  });
  // The two destinations use separate uploads. Keep successful uploads for
  // retries without changing any draft already open in Messages or Community.
  let photo: Attachment | undefined;
  let picture: string | undefined;
  function choose(frame: Frame) {
    if (busy || frame === style) return;
    style = frame;
    error = '';
    photo = picture = undefined;
  }

  async function download() {
    if (!card || busy) return;
    busy = 'save';
    error = '';
    try {
      if (legacy) {
        if (!await legacy.save(card.png)) return;
      } else if (chat?.savePostcard) {
        if (!await chat.savePostcard(card.png)) return;
      } else {
        const link = document.createElement('a');
        link.href = card.png;
        link.download = 'Orienverse-' + shot.date.getTime() + '.png';
        link.click();
      }
      if (!shareSheet) saved = style;
    } catch { error = t('Couldn’t save the postcard. Try again.'); }
    finally { busy = undefined; }
  }

  async function share(to: 'chat' | 'community') {
    if (!card || busy || (to === 'chat' ? sent : posted)) return;
    if (!viewer) { error = t('Sign in to Orien Network first.'); return; }
    busy = to;
    error = '';
    const id = viewer;
    const current = () => alive && viewer === id;
    const body = caption.trim();
    try {
      if (legacy) {
        const you = await legacy.check(to);
        if (!current() || you?.id !== id) throw 'account-changed';
        if (to === 'chat' && you.banned) { error = t('Banned from the group chat'); return; }
        if (!you.verified) {
          error = t(to === 'chat' ? 'Link one of your wallets to chat, reply or react.' : 'Link one of your wallets to your Orien Network profile to post, reply and react.');
          return;
        }
        const cached = to === 'chat' ? photo?.uploaded : picture;
        const name = cached || await legacy.upload(card.png);
        if (!current() || !name) throw 'unconfirmed';
        if (to === 'chat') photo = { data: card.png, uploaded: name };
        else picture = name;
        consolidate = await legacy.post(to, body, name);
        if (to === 'chat') sent = true; else posted = true;
      } else if (to === 'chat' && chat) {
        const room = { kind: 'room' } as const;
        const { you } = await chat.thread(id, room);
        if (!current() || you?.id !== id) throw 'account-changed';
        if (you.banned) { error = t('Banned from the group chat'); return; }
        if (!you.verified) { error = t('Link one of your wallets to chat, reply or react.'); return; }
        // The chat bridge takes JPEG. Downloads and Community keep the PNG.
        photo ??= { data: card.image.toDataURL('image/jpeg', .94) };
        await deliver(chat, id, room, { body, photos: [photo] }, current, (_, _bot, _id, receipt) => {
          sent = true;
          consolidate = receipt.consolidate === true;
        });
      } else if (to === 'community' && community) {
        const { you } = await community.request(id, { kind: 'board' });
        if (!current() || you?.id !== id) throw 'account-changed';
        if (!you.verified) { error = t('Link one of your wallets to your Orien Network profile to post, reply and react.'); return; }
        picture ??= (await community.request(id, { kind: 'upload', data: card.png })).name;
        if (!picture) throw 'unconfirmed';
        if (!current()) throw 'account-changed';
        const receipt = await community.request(id, { kind: 'publish', post: { body, pictures: [picture] } });
        if (!receipt.id) throw 'unconfirmed';
        posted = true;
        consolidate = receipt.consolidate === true;
      }
    } catch (e) {
      error = tr(to === 'chat' ? chatProblem(e) : communityProblem(e));
    } finally { busy = undefined; }
  }
</script>

<Modal title={t('Postcard')} size="wide" bare {close} busy={!!busy}>
  <div class="studio">
    <div class="stage">
      {#if card}
        <img src={card.png} alt={t('Orienverse') + ' · ' + line} />
      {:else}
        <span role="alert">{t('Couldn’t create the postcard. Try again.')}</span>
      {/if}
    </div>
    <div class="options">
      <header>
        <h2>{t('Postcard')}</h2>
        <button class="icon" disabled={!!busy} aria-label={t('Close')} onclick={close}><X size={18}/></button>
      </header>
      <div class="styles">
        <button disabled={!!busy} aria-pressed={style === 'airmail'} onclick={() => choose('airmail')}>
          <Mail size={16}/>{t('Airmail')}
        </button>
        <button disabled={!!busy} aria-pressed={style === 'starlight'} onclick={() => choose('starlight')}>
          <Stars size={16}/>{t('Starlight')}
        </button>
      </div>
      <button class="action download" disabled={!!busy || !card} onclick={download}>
        {#if shareSheet}<Share size={17}/>{t('Share')}{:else if saved === style}<Check size={17}/>{t('Saved')}{:else}<Download size={17}/>{t('Download PNG')}{/if}
      </button>
      {#if legacy || chat || community}
        <div class="label"><Globe size={14}/>{t('Public')} · {t('Orien Network')}</div>
        <textarea rows="2" maxlength="500" placeholder={t('Add a caption (optional)')} aria-label={t('Add a caption (optional)')}
          disabled={!!busy || (sent && posted)} bind:value={caption}></textarea>
        {#if legacy || chat}
          <button class="action send" disabled={!card || !!busy || sent} onclick={() => share('chat')}>
            {#if sent}<Check size={16}/>{t('Sent')} · {t('Orien Group Chat')}
            {:else}<Send size={16}/>{busy === 'chat' ? t('Sending…') : t('Send to group chat')}{/if}
          </button>
        {/if}
        {#if legacy || community}
          <button class="action publish" disabled={!card || !!busy || posted} onclick={() => share('community')}>
            {#if posted}<Check size={16}/>{t('Posted to Community')}
            {:else}<Globe size={16}/>{busy === 'community' ? t('Posting') : t('Post to Community')}{/if}
          </button>
        {/if}
      {/if}
      {#if error}<p role="alert">{error}</p>{:else if consolidate}<p role="status">{t(postingTip)}</p>{/if}
    </div>
  </div>
</Modal>

<style>
  .studio { display: grid; grid-template-columns: minmax(0,1fr) clamp(260px,28vw,306px); overflow-y:auto; min-height:0; }
  .stage {
    display:grid; place-items:center; min-width:0; padding:clamp(18px,3vw,38px); color:#fff0d2;
    background: radial-gradient(circle,#ffefcb21 1px,transparent 1.5px) 0 0 / 17px 17px,
      radial-gradient(ellipse at top left,#504063,#271f3b 65%,#1e192c);
  }
  img { display:block; width:100%; max-height:min(62vh,570px); object-fit:contain; transform:rotate(-1.4deg); filter:drop-shadow(0 13px 14px #10091f99); }
  .options { display:flex; flex-direction:column; gap:11px; padding:22px; justify-content:center; min-width:0; }
  header, .label, .styles button, .options .action { display:flex; align-items:center; gap:8px; }
  header { justify-content:space-between; margin-bottom:3px; }
  h2 { margin:0; font-size:20px; letter-spacing:-.03em; }
  header .icon { background:var(--surface); border-radius:50%; color:var(--dim); }
  .styles { display:grid; grid-template-columns:1fr 1fr; gap:5px; padding:4px; background:var(--surface); border-radius:13px; }
  .styles button { justify-content:center; border-radius:10px; min-height:36px; padding:5px; font-size:12px; font-weight:600; color:var(--dim); }
  .styles button[aria-pressed=true] { background:#fff0cd; color:#593c3b; box-shadow:0 2px 6px #160c2540; }
  .styles button:last-child[aria-pressed=true] { background:#41345f; color:#ffe6a3; }
  .options .action { justify-content:center; width:100%; min-height:41px; padding:8px 12px; border-radius:12px; font-size:13px; font-weight:600; }
  .options .send { background:#ffe388; color:#322334; border-color:transparent; }
  .options .publish { background:#d5c6ff; color:#342349; border-color:transparent; }
  .options .action:enabled:hover { filter:brightness(1.07); }
  .label { margin-top:6px; padding-top:16px; border-top:1px solid var(--stroke); font-size:12px; color:var(--dim); }
  textarea { resize:none; width:100%; padding:11px; font:inherit; line-height:1.4; border-radius:11px; border:1px solid var(--stroke); color:inherit; background:var(--surface); }
  p { margin:0; font-size:12px; color:var(--ink); }
  @media(prefers-reduced-motion:no-preference) {
    img { animation:develop .46s ease-out both; }
    @keyframes develop { from { opacity:.35; transform:translateY(12px) rotate(2deg) scale(.97); } }
  }
  @media (max-width: 640px) and (orientation:portrait) {
    .studio { display:flex; flex-direction:column; overscroll-behavior:contain; }
    .stage { padding:14px; flex:none; }
    img { height:min(31dvh,290px); }
    .options { padding:12px 16px max(16px,var(--safe-bottom,env(safe-area-inset-bottom))); gap:8px; flex:none; }
    .options .action, .styles button, header .icon { min-height:44px; }
    header .icon { width:44px; }
    .label { margin:0; padding-top:8px; }
    textarea { font-size:16px; padding:8px 10px; height:58px; }
  }
  @media (orientation:portrait) and (max-height:680px) {
    .stage { padding:8px; }
    img { height:clamp(100px,calc(100dvh - 440px),194px); }
    .options { padding-top:4px; gap:5px; }
    textarea { height:44px; }
  }
  @media (orientation:landscape) and (max-height:520px) {
    .studio { overscroll-behavior:contain; }
    .options { gap:5px; padding:8px 14px max(10px,var(--safe-bottom,env(safe-area-inset-bottom))); justify-content:flex-start; }
    .options .action, .styles button { min-height:44px; }
    .label { margin:0; padding-top:5px; }
    textarea { height:44px; padding:8px; }
    .stage { position:sticky; top:0; height:calc(100dvh - 44px); }
    textarea { font-size:16px; }
  }
</style>
