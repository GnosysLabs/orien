<script lang="ts">
  import { onMount } from 'svelte';
  import { autoGrow } from '../../components/autoGrow.ts';
  import { display } from '../../preferences.svelte.ts';
  import Avatar from '../messages/Avatar.svelte';

  let { viewer, me, picture, busy, submit, cancelReply }: {
    viewer: number; me: { name: string; picture: string | null };
    picture?: (file: string) => Promise<string>; busy: boolean;
    submit: (text: string) => Promise<boolean>; cancelReply?: () => void;
  } = $props();
  const { t } = display();
  let field: HTMLTextAreaElement;
  let text = $state('');
  let editing = $state(false);
  let posting = $state(false);
  const label = $derived(t(cancelReply ? 'Reply' : 'Comment'));
  onMount(() => { if (cancelReply) field.focus(); });

  function cancel() {
    if (posting) return;
    field.blur();
    editing = false;
    text = '';
    cancelReply?.();
  }

  async function send() {
    if (posting || busy || !text.trim()) return;
    posting = true;
    const sent = await submit(text.trim());
    posting = false;
    if (sent) cancel();
  }

  function keyboard(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === 'Escape') { event.preventDefault(); cancel(); }
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      void send();
    }
  }
</script>

<div class="composer">
  <Avatar id={viewer} name={me.name} file={me.picture} load={picture} size={cancelReply ? 28 : 36}/>
  <div class="entry">
    <textarea bind:this={field} rows="1" use:autoGrow={text} maxlength="2000" bind:value={text}
      aria-label={label} placeholder={t(cancelReply ? 'Add a reply…' : 'Add a comment…')}
      readonly={posting} onfocus={() => editing = true} onkeydown={keyboard}></textarea>
    {#if editing || text || cancelReply}
      <div class="buttons">
        {#if text.length >= 1800}<small>{text.length}/2,000</small>{/if}
        <button disabled={posting} onclick={cancel}>{t('Cancel')}</button>
        <button class="send" disabled={busy || !text.trim()} onclick={send}>{posting ? t('Posting…') : label}</button>
      </div>
    {/if}
  </div>
</div>

<style>
  .composer { display:flex; gap:var(--avatar-gap); margin:26px 0 0; }
  .entry { flex:1; min-width:0; }
  textarea { display:block; width:100%; box-sizing:border-box; resize:none; overflow-y:hidden; padding:6px 0;
    color:var(--ink); background:transparent; font:inherit; line-height:1.5; border:0; border-bottom:1px solid var(--stroke); border-radius:0; }
  textarea:focus { outline:none; border-color:var(--ink); }
  textarea::placeholder, small { color:var(--quiet); }
  .buttons { display:flex; align-items:center; justify-content:flex-end; gap:6px; margin-top:9px; }
  button { font:inherit; font-size:13px; font-weight:560; border:0; border-radius:18px; padding:8px 15px; cursor:pointer; background:transparent; color:var(--ink); }
  button:hover { background:var(--selected); }
  .send { background:var(--ink); color:var(--background); }
  .send:hover { background:var(--ink); opacity:.85; }
  button:disabled { opacity:.45; cursor:default; }
</style>
