<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import Globe from '@lucide/svelte/icons/globe';
  import Send from '@lucide/svelte/icons/send';
  import X from '@lucide/svelte/icons/x';
  import type { Snippet } from 'svelte';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem } from '../../services/community.ts';
  import { sharing } from './share.ts';

  // Sends a link with an optional caption to the group chat or Community. Collectables
  // and OrienTube videos both use it; `preview` is their picture, 16:9.
  let { viewer, url, name, title, preview, close }: {
    viewer: number; url?: string; name: string; title: string; preview: Snippet; close: () => void;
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
    <figure>
      <div class="preview">
        {@render preview()}
      </div>
      <figcaption>
        <small>{name}</small>
        <strong>{title}</strong>
      </figcaption>
    </figure>
    <div class="options">
      <h2>{t('Share')}</h2>
      <button type="button" class="dismiss" data-autofocus disabled={!!busy} aria-label={t('Close')} onclick={close}><X size={18}/></button>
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
  .studio { display: grid; grid-template-columns: minmax(0, 1fr) clamp(272px, 30vw, 324px); overflow-y: auto; min-height: 0; overscroll-behavior: contain; }
  figure { display: grid; align-content: center; margin: 0; min-width: 0; background: var(--surface); }
  .preview { position: relative; min-width: 0; }
  .preview :global(img) { display: block; width: 100%; aspect-ratio: 16 / 9; object-fit: cover; }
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
  textarea { resize: none; width: 100%; padding: 11px; font: inherit; line-height: 1.4; border-radius: 11px; border: 1px solid var(--stroke); color: inherit; background: var(--surface); }
  p { margin: 0; font-size: 12px; color: var(--ink); }
  @media (max-width: 680px) and (orientation: portrait) {
    .studio { grid-template-columns: minmax(0, 1fr); }
    figcaption { padding: 14px 16px; }
    .options { padding: 12px 16px max(16px, var(--safe-bottom, env(safe-area-inset-bottom))); gap: 8px; }
    .options button { min-height: 44px; }
    h2 { margin-right: 0; min-height: 0; }
    .options .dismiss { width: 44px; min-height: 44px; background: rgba(0,0,0,.45); color: white; border: 1px solid rgba(255,255,255,.14); backdrop-filter: blur(10px); }
    textarea { font-size: 16px; padding: 8px 10px; height: 60px; }
  }
  @media (max-height: 650px) {
    .preview :global(img) { max-height: max(140px, calc(100dvh - 116px)); }
    .preview :global(img), .preview :global(video) { object-fit: contain; }
    figcaption { padding: 10px 16px; }
    .options { gap: 6px; padding: 10px 14px; }
    textarea { height: 50px; }
  }
</style>
