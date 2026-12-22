<script lang="ts">
  // Members report a video or a comment; moderators find it under Review.
  import Modal from '../../components/Modal.svelte';
  import { autoGrow } from '../../components/autoGrow.ts';
  import { display } from '../../preferences.svelte.ts';

  let { comment = false, about, send, close, reason }: {
    comment?: boolean; about: string; send: (why: string) => Promise<unknown>; close: () => void; reason: (error: unknown) => string;
  } = $props();
  const { t } = display();
  let why = $state('');
  let busy = $state(false);
  let sent = $state(false);
  let error = $state('');
  async function submit() {
    if (busy || !why.trim()) return;
    busy = true;
    error = '';
    try { await send(why.trim()); sent = true; }
    catch (e) { error = reason(e); }
    finally { busy = false; }
  }
</script>

<Modal title={t(comment ? 'Report this comment' : 'Report this video')} subtitle={about} z={42} size="sm" {busy} {close}>
  {#if sent}<p role="status">{t('Report sent. A moderator will look at it.')}</p>
  {:else}
    <textarea use:autoGrow={why} class="tube-reason" rows="3" maxlength="1000" placeholder={t('What’s wrong with it?')} aria-label={t('What’s wrong with it?')}
      disabled={busy} bind:value={why}></textarea>
    {#if error}<p class="problem" role="alert">{error}</p>{/if}
  {/if}
  {#snippet footer()}
    {#if sent}<button class="action primary" onclick={close}>{t('Done')}</button>
    {:else}
      <button class="action primary" disabled={busy || !why.trim()} onclick={submit}>{t(busy ? 'Sending…' : 'Send report')}</button>
      <button class="action" disabled={busy} onclick={close}>{t('Cancel')}</button>
    {/if}
  {/snippet}
</Modal>

<style>
  p { margin:0; line-height:1.5; }
  .problem { margin-top:10px; color:var(--danger); }
</style>
