<script lang="ts">
  import Share from '@lucide/svelte/icons/share';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem } from '../../services/community.ts';
  import { clipUrl, numbered, posterUrl } from './collections.ts';
  import { sharing } from './share.ts';

  let { viewer, collection, n, name, title }: {
    viewer: number; collection: string; n: number; name: string; title: string;
  } = $props();
  const scope = sharing();
  const { t, tr } = display();
  let visible = $state(false);
  let destination = $state<'community' | 'room'>('community');
  let caption = $state('');
  let busy = $state(false);
  let sent = $state(false);
  let error = $state('');
  let lastBody = '';
  let clientId = '';

  async function send() {
    const url = clipUrl(collection, n);
    if (busy || sent || !url || !scope?.send || scope.viewer !== viewer) return;
    const body = [caption.trim(), url].filter(Boolean).join('\n');
    if (body !== lastBody) {
      lastBody = body;
      clientId = Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, '0')).join('');
    }
    busy = true;
    error = '';
    try {
      await scope.send(destination, body, clientId);
      sent = true;
      caption = lastBody = '';
    } catch (e) { error = tr(problem(e)); }
    finally { busy = false; }
  }
</script>

{#if scope?.send}
  <button type="button" class="share-piece" title={t('Share')} aria-label={t('Share')} onclick={() => { sent = false; error = ''; visible = true; }}>
    <Share size={16}/>{t('Share')}
  </button>
{/if}
{#if visible}
  <Modal title={t('Share')} z={42} size="sm" {busy} close={() => visible = false}>
    <div class="summary">
      <img alt="" src={posterUrl(collection, n, false)}/>
      <div><strong>{title}</strong><small>{name} · #{numbered(n)}</small></div>
    </div>
    {#if sent}
      <p role="status">{t('Sent')} · {t(destination === 'community' ? 'Community' : 'Orien Group Chat')}</p>
    {:else}
      <div class="destinations">
        <button disabled={busy} aria-pressed={destination === 'community'} onclick={() => destination = 'community'}>{t('Community')}</button>
        <button disabled={busy} aria-pressed={destination === 'room'} onclick={() => destination = 'room'}>{t('Orien Group Chat')}</button>
      </div>
      <textarea disabled={busy} aria-label={t('Message')} placeholder={t('Message')} rows="3" maxlength="360" bind:value={caption}></textarea>
      {#if error}<p role="alert">{error}</p>{/if}
    {/if}
    {#snippet footer()}
      <button class="action" disabled={busy} onclick={() => visible = false}>{t(sent ? 'Close' : 'Cancel')}</button>
      {#if !sent}<button class="action primary" disabled={busy} onclick={send}>{t(destination === 'community' ? 'Post' : 'Send')}</button>{/if}
    {/snippet}
  </Modal>
{/if}

<style>
  .share-piece, .destinations button { display: inline-flex; align-items: center; justify-content: center; gap: 6px; padding: 8px 11px; background: transparent; border: 1px solid var(--stroke); border-radius: 9px; color: var(--ink); font-size: 13px; }
  .share-piece:hover, .destinations button:hover { background: var(--surface-hover); }
  .summary, .destinations { display: flex; align-items: center; gap: 10px; margin-bottom: 14px; }
  .summary img { width: 92px; aspect-ratio: 16/9; border-radius: 8px; object-fit: cover; }
  small { display: block; color: var(--dim); margin-top: 3px; }
  .destinations { align-items: stretch; }
  .destinations button { flex: 1; }
  .destinations button[aria-pressed=true] { background: var(--ink); color: var(--ground); }
  textarea { width: 100%; resize: vertical; padding: 10px; border-radius: 9px; background: var(--ground); color: var(--ink); border: 1px solid var(--stroke); }
  [role=alert] { color: var(--bad); }
</style>
