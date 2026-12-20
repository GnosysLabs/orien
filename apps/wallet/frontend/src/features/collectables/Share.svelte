<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import Gem from '@lucide/svelte/icons/gem';
  import Globe from '@lucide/svelte/icons/globe';
  import Send from '@lucide/svelte/icons/send';
  import X from '@lucide/svelte/icons/x';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem } from '../../services/community.ts';
  import { clipUrl, numbered, posterUrl, stillUrl } from './collections.ts';
  import { sharing } from './share.ts';

  let { viewer, collection, n, name, title, close }: {
    viewer: number; collection: string; n: number; name: string; title: string; close: () => void;
  } = $props();
  const scope = sharing();
  const { t, tr } = display();
  let caption = $state('');
  let busy = $state<'community' | 'room'>();
  let sent = $state(false);
  let posted = $state(false);
  let error = $state('');
  let lastBody = '';
  let clientId = '';

  async function send(destination: 'community' | 'room') {
    const url = clipUrl(collection, n);
    if (busy || !url || !scope?.send || scope.viewer !== viewer || (destination === 'room' ? sent : posted)) return;
    const body = [caption.trim(), url].filter(Boolean).join('\n');
    if (destination === 'room' && body !== lastBody) {
      lastBody = body;
      clientId = Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, '0')).join('');
    }
    busy = destination;
    error = '';
    try {
      await scope.send(destination, body, clientId);
      if (destination === 'room') sent = true;
      else posted = true;
    } catch (e) { error = tr(problem(e)); }
    finally { busy = undefined; }
  }
</script>

<Modal title={t('Share')} z={42} size="wide" bare busy={!!busy} {close}>
  <div class="studio">
    <div class="stage">
      <figure>
        <div class="art">
          <img src={posterUrl(collection, n, false)} alt={title} draggable="false" onerror={e => {
            const fallback = stillUrl(collection, n);
            if (e.currentTarget.getAttribute('src') !== fallback) e.currentTarget.setAttribute('src', fallback);
          }}/>
        </div>
        <figcaption>
          <div class="identity">
            <small>{name} · #{numbered(n)}</small>
            <strong>{title}</strong>
          </div>
          <div class="stamp" aria-hidden="true">
            <Gem size={26} strokeWidth={1.5}/>
            <span>ORIEN</span>
          </div>
        </figcaption>
      </figure>
    </div>
    <div class="options">
      <div class="heading">
        <h2>{t('Share')}</h2>
        <button type="button" class="dismiss" data-autofocus disabled={!!busy} aria-label={t('Close')} onclick={close}><X size={18}/></button>
      </div>
      <div class="label"><Globe size={14}/>{t('Public')} · {t('Orien Network')}</div>
      <textarea rows="3" maxlength="360" placeholder={t('Add a caption (optional)')} aria-label={t('Add a caption (optional)')}
        disabled={!!busy || (sent && posted)} bind:value={caption}></textarea>
      <button type="button" class="send" disabled={!!busy || sent} onclick={() => send('room')}>
        {#if sent}<Check size={16}/>{t('Sent')} · {t('Orien Group Chat')}
        {:else}<Send size={16}/>{busy === 'room' ? t('Sending…') : t('Send to group chat')}{/if}
      </button>
      <button type="button" class="publish" disabled={!!busy || posted} onclick={() => send('community')}>
        {#if posted}<Check size={16}/>{t('Posted to Community')}
        {:else}<Globe size={16}/>{busy === 'community' ? t('Posting') : t('Post to Community')}{/if}
      </button>
      {#if error}<p role="alert">{error}</p>{/if}
    </div>
  </div>
</Modal>

<style>
  /* Orienverse's Starlight postcard, with the original widescreen artwork. */
  .studio { display: grid; grid-template-columns: minmax(0, 1fr) clamp(260px, 28vw, 306px); overflow-y: auto; min-height: 0; overscroll-behavior: contain; }
  .stage {
    display: grid; place-items: center; min-width: 0; padding: clamp(22px, 3.8vw, 48px);
    background: radial-gradient(circle, #ffefcb21 1px, transparent 1.5px) 0 0 / 17px 17px,
      radial-gradient(ellipse at top left, #504063, #271f3b 65%, #1e192c);
  }
  figure {
    margin: 0; position: relative; width: 100%; min-width: 0; padding: 3.3% 3.3% 0; container-type: inline-size;
    transform: rotate(-1.4deg); color: #ffe7a6;
    background: radial-gradient(circle at 15% 70%, #503775, transparent 66%), #252042;
    box-shadow: 0 14px 30px #10091fa6, 0 2px 5px #10091f80;
  }
  figure::before, figure::after { content: ''; position: absolute; pointer-events: none; }
  figure::before { inset: 1.4% 1%; border: 1px solid #ffde89; box-shadow: 0 0 0 2px #252042, 0 0 0 3px #9672b7; }
  figure::after { inset: 0; background: radial-gradient(circle, #fff2bb 1px, transparent 1.7px) top 1.4% left / 5% 2.8% repeat-x,
      radial-gradient(circle, #fff2bb 1px, transparent 1.7px) bottom 1.4% left / 5% 2.8% repeat-x; }
  .art { position: relative; aspect-ratio: 16 / 9; background: #161129; box-shadow: 0 0 0 1px #ffdd8b, 0 0 0 3px #9a7bc8; }
  .art::before, .art::after { content: '✦'; position: absolute; top: 0; color: #fff4be; font-size: 5cqi; line-height: 1; text-shadow: 0 0 7px #ca89ef; transform: translate(-50%, -50%); }
  .art::after { left: 100%; }
  img { display: block; width: 100%; height: 100%; object-fit: cover; }
  figcaption { display: flex; align-items: center; justify-content: space-between; padding: 3.6% 1.5% 4.8%; gap: 4%; }
  .identity { display: grid; gap: 1cqi; min-width: 0; overflow-wrap: anywhere; }
  small { color: #d4ccff; font-size: clamp(10px, 2.25cqi, 14px); font-weight: 600; line-height: 1.3; letter-spacing: .11em; text-transform: uppercase; }
  strong { font-size: clamp(19px, 5.4cqi, 34px); font-weight: 650; letter-spacing: -.025em; line-height: 1.1; }
  .stamp {
    position: relative; flex: none; display: grid; place-content: center; justify-items: center; gap: .65cqi;
    width: 12cqi; aspect-ratio: 1; transform: rotate(6deg); background: #ffe6a3; color: #392655;
    --perforations: linear-gradient(black 0 0) center / 10.5cqi 10.5cqi no-repeat,
      radial-gradient(circle, transparent .52cqi, black .62cqi) -1cqi -1cqi / 2cqi 2cqi;
    -webkit-mask: var(--perforations);
    mask: var(--perforations);
  }
  .stamp::before { content: ''; position: absolute; inset: 1cqi; border: 1px solid #68467a; }
  .stamp :global(svg) { width: 5.4cqi; height: 5.4cqi; }
  .stamp span { font-size: 1.6cqi; font-weight: 800; line-height: 1; letter-spacing: .13em; }
  .options { display: flex; flex-direction: column; justify-content: center; gap: 11px; min-width: 0; padding: 22px; }
  .heading, .label, .options button { display: flex; align-items: center; gap: 8px; }
  .heading { justify-content: space-between; margin-bottom: 3px; }
  h2 { margin: 0; font-size: 20px; font-weight: 650; letter-spacing: -.03em; }
  .options button { justify-content: center; border: 0; border-radius: 12px; min-height: 42px; padding: 8px 12px; font-size: 13px; line-height: 1.35; font-weight: 600; }
  .options button:enabled:hover { filter: brightness(1.07); }
  .options button:disabled { opacity: .62; cursor: default; }
  .options .dismiss { width: 34px; min-height: 34px; border-radius: 50%; padding: 0; background: var(--surface); color: var(--dim); }
  .options .send { background: #ffe388; color: #322334; }
  .options .publish { background: #d5c6ff; color: #342349; }
  .label { padding-top: 16px; border-top: 1px solid var(--stroke); font-size: 12px; color: var(--dim); }
  textarea { resize: none; width: 100%; padding: 11px; font: inherit; line-height: 1.4; border-radius: 11px; border: 1px solid var(--stroke); color: inherit; background: var(--surface); }
  p { margin: 0; font-size: 12px; color: var(--ink); }
  @media (prefers-reduced-motion: no-preference) {
    figure { animation: develop .4s ease-out; }
    @keyframes develop { from { opacity: .35; transform: translateY(12px) rotate(2deg) scale(.97); } }
  }
  @media (max-width: 680px) and (orientation: portrait) {
    .studio { grid-template-columns: minmax(0, 1fr); }
    .stage { padding: 23px 18px; }
    figure { max-width: min(100%, 46dvh); }
    .options { padding: 12px 16px max(16px, var(--safe-bottom, env(safe-area-inset-bottom))); gap: 8px; }
    .options button { min-height: 44px; }
    .options .dismiss { width: 44px; }
    .label { padding-top: 9px; }
    textarea { font-size: 16px; padding: 8px 10px; height: 60px; }
  }
  @media (orientation: landscape) {
    figure { max-width: max(200px, calc((100dvh - 90px) * 1.25)); }
  }
  @media (max-height: 650px) {
    .stage { padding: 16px; }
    .options { gap: 6px; padding: 10px 14px; }
    .label { padding-top: 6px; }
    textarea { height: 50px; }
  }
</style>
