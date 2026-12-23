<script lang="ts" module>
  import type { Label } from '../labels.ts';
  import { phone } from '../platform.ts';
  export type Prompt = {
    id: number;
    kind: 'password' | 'words' | 'backup';
    title: string;
    detail: string;
    remember: boolean;
    words: string[];
  };
  export type Reply = { secret: string; remember: boolean } | null;
  export type PromptHost = {
    next(after: number): Promise<Prompt | null>;
    waiting(): Promise<number[]>;
    saveBackup(id: number): Promise<boolean>;
    answer(id: number, reply: Reply): Promise<void>;
  };
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Eye from '@lucide/svelte/icons/eye';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import LockKeyhole from '@lucide/svelte/icons/lock-keyhole';
  import FileDown from '@lucide/svelte/icons/file-down';
  import Check from '@lucide/svelte/icons/check';
  import KeyRound from '@lucide/svelte/icons/key-round';
  import Modal, { LEAVE } from '../components/Modal.svelte';
  import { display } from '../preferences.svelte.ts';

  /**
   * Wallet passwords and recovery words, asked for by the native side
   * (src-tauri/src/prompt.rs) and shown here in the wallet's own design.
   * Prompts queue in order; the native caller waits for each answer.
   *
   * Steps such as restore (words, password, confirm) are separate prompts.
   * One dialog stays up through them: after an answer the card waits a
   * moment for the next step and changes in place, so the blurred backdrop
   * never drops out between steps. Only when nothing follows does it fade.
   */
  let { host }: { host: PromptHost } = $props();
  const { t, format } = display();
  // Time the native side has to open the next step before the dialog fades.
  const HOLD = 450;
  const calm = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

  let queue = $state<Prompt[]>([]);
  // The answered prompt, kept on screen while the next step is on its way.
  let held = $state<Prompt>();
  let leaving = $state(false);
  const prompt = $derived(queue[0] ?? held);
  let secret = $state('');
  let remember = $state(false);
  let visible = $state(false);
  let sending = $state(false);
  let saving = $state(false);
  let saved = $state(false);
  let saveError = $state<Label>();
  const busy = $derived(sending || saving);
  let frame = $state<HTMLDivElement>();
  let timer: ReturnType<typeof setTimeout> | undefined;

  const count = $derived(secret.trim() ? secret.trim().split(/\s+/).length : 0);
  const ready = $derived(prompt?.kind === 'backup' || (prompt?.kind === 'words' ? count === 24 : secret.length > 0));

  onMount(() => {
    let alive = true;
    void (async () => {
      let after = 0;
      while (alive) {
        const next = await host.next(after).catch(() => undefined);
        if (!alive) break;
        if (next === undefined) { await new Promise(done => setTimeout(done, 1500)); continue; }
        if (next) {
          after = next.id;
          arrive(next);
        } else if (queue.length) {
          // Nothing new: drop prompts the native side stopped waiting for.
          const open = await host.waiting().catch(() => null);
          if (open && alive) queue = queue.filter(item => open.includes(item.id) || item === prompt);
        }
      }
    })();
    return () => { alive = false; clearTimeout(timer); };
  });

  function arrive(next: Prompt) {
    queue = [...queue, next];
    if (!held) return;
    // The next step is here: it takes the card over, backdrop untouched.
    clearTimeout(timer);
    held = undefined; leaving = false;
    clear();
  }

  function clear() {
    secret = ''; remember = false; visible = false; sending = false;
    saved = false; saveError = undefined;
  }

  async function saveBackup() {
    const current = queue[0];
    if (current?.kind !== 'backup' || busy) return;
    saving = true;
    saveError = undefined;
    try {
      if (await host.saveBackup(current.id)) saved = true;
    } catch (error) {
      saveError = error === 'exists' ? 'That file already exists. Choose a new name.'
        : 'Couldn’t save the file. Try again.';
    } finally {
      saving = false;
    }
  }

  async function reply(answer: Reply) {
    const current = queue[0];
    if (!current || busy) return;
    sending = true;
    try { await host.answer(current.id, answer).catch(() => {}); }
    finally {
      queue = queue.filter(item => item.id !== current.id);
      if (queue.length) clear();
      else {
        // Keep the card (still busy) for the next step; cancelling ends now.
        held = current;
        timer = setTimeout(leave, answer ? HOLD : 0);
      }
    }
  }
  function leave() {
    leaving = true;
    timer = setTimeout(() => { held = undefined; leaving = false; clear(); }, calm ? 0 : LEAVE);
  }
  const submit = () => { if (ready && !sending) void reply({ secret: prompt?.kind === 'backup' ? '' : secret, remember }); };
  const cancel = () => void reply(null);

  // A new step morphs the card from its old size to the new one.
  let size: { width: number; height: number } | undefined;
  $effect.pre(() => {
    void prompt?.id;
    size = frame ? { width: frame.offsetWidth, height: frame.offsetHeight } : undefined;
  });
  $effect(() => {
    const id = prompt?.id;
    const from = size;
    size = undefined;
    if (id === undefined || !frame || !from) return;
    const to = { width: frame.offsetWidth, height: frame.offsetHeight };
    if (!calm && (from.width !== to.width || from.height !== to.height)) {
      frame.animate([{ width: from.width + 'px', height: from.height + 'px' }, { width: to.width + 'px', height: to.height + 'px' }],
        { duration: 240, easing: 'cubic-bezier(.2, .8, .2, 1)' });
    }
    void tick().then(() => {
      if (!frame || prompt?.id !== id || frame.contains(document.activeElement) && document.activeElement !== frame) return;
      // Never the button on the words to write down: a held Enter would skip them.
      (frame.querySelector<HTMLElement>('[data-autofocus]') ?? frame).focus({ preventScroll: true });
    });
  });
</script>

{#if prompt}
  <Modal title={prompt.title} close={cancel} {busy} bare firm z={60} size={prompt.kind === 'backup' ? (phone ? 'md' : 'lg') : 'sm'} {leaving}
    submit={prompt.kind === 'words' ? undefined : submit} bind:frame>
    {#key prompt.id}
      <div class="prompt" class:wide={prompt.kind === 'backup'} in:fly={{ y: 6, duration: calm ? 0 : 220, easing: cubicOut }}>
        <header>
          <span class="glyph" aria-hidden="true">
            {#if prompt.kind === 'password'}<LockKeyhole size={17}/>{:else}<KeyRound size={17}/>{/if}
          </span>
          <div>
            <h2>{prompt.title}</h2>
            <p>{prompt.detail}</p>
          </div>
        </header>

        {#if prompt.kind === 'password'}
          <div class="entry">
            <input type={visible ? 'text' : 'password'} bind:value={secret} autocomplete="current-password"
              spellcheck="false" aria-label={t('Wallet password')} placeholder={t('Wallet password')} disabled={sending} data-autofocus/>
            <button class="eye" type="button" tabindex="-1" onclick={() => (visible = !visible)}
              aria-label={t(visible ? 'Hide password' : 'Show password')} title={t(visible ? 'Hide password' : 'Show password')}>
              {#if visible}<EyeOff size={16}/>{:else}<Eye size={16}/>{/if}
            </button>
          </div>
          {#if prompt.remember}
            <label class="remember">
              <span>{phone ? t('Remember on this iPhone' as Label) : t('Remember on this computer')}</span>
              <input type="checkbox" class="switch" bind:checked={remember} disabled={sending}/>
            </label>
          {/if}
        {:else if prompt.kind === 'words'}
          <div class="entry words">
            <textarea bind:value={secret} rows="4" spellcheck="false" autocomplete="off" autocapitalize="off"
              aria-label={t('Recovery words')} disabled={sending} data-autofocus
              onkeydown={event => { if (event.key === 'Enter' && !event.shiftKey) { event.preventDefault(); submit(); } }}></textarea>
            <span class="count" class:done={count === 24}>{format('{0} of 24 words', count)}</span>
          </div>
        {:else}
          <ol class="grid">
            {#each prompt.words as word, i (i)}
              <li><span>{String(i + 1).padStart(2, '0')}</span>{word}</li>
            {/each}
          </ol>
          {#if !phone}
            <div class="backup">
              <button type="button" class="action" onclick={saveBackup} disabled={busy} aria-describedby="backup-warning">
                <FileDown size={16}/>{saving ? t('Saving…') : t('Save as .txt')}
              </button>
              <p id="backup-warning">{t('This file is unencrypted. Anyone with it can spend your funds.')}</p>
              {#if saveError}
                <p role="alert">{t(saveError)}</p>
              {:else if saved}
                <p role="status"><Check size={14}/>{t('Saved')}</p>
              {/if}
            </div>
          {/if}
        {/if}

        <footer>
          <button type="button" class="cancel" onclick={cancel} disabled={busy}>{t('Cancel')}</button>
          <button type="button" class="go" onclick={submit} disabled={!ready || busy}>
            {prompt.kind === 'backup' ? t('I saved my words') : t('Continue')}
          </button>
        </footer>
      </div>
    {/key}
  </Modal>
{/if}

<style>
  .prompt { display: flex; flex-direction: column; min-height: 0; }
  header { display: flex; gap: 14px; align-items: flex-start; padding: 24px 24px 20px; }
  .glyph { flex: none; display: grid; place-items: center; width: 34px; height: 34px; margin-top: 1px;
    border: 1px solid var(--divider); border-radius: 9px; color: var(--quiet); }
  h2 { font-size: 16.5px; line-height: 1.3; font-weight: 640; letter-spacing: -.02em; }
  header p { margin-top: 4px; color: var(--dim); font-size: 13px; line-height: 1.5; overflow-wrap: anywhere; }

  /* Edge-to-edge hairlines between bands; text keeps its padding. */
  .entry, .remember, .grid, footer { border-top: 1px solid var(--divider); }
  .entry { position: relative; display: flex; align-items: center; transition: background .15s; }
  .entry:focus-within { background: var(--surface); }
  .entry input, .entry textarea { flex: 1; min-width: 0; padding: 17px 24px; background: none; border: 0; border-radius: 0;
    color: var(--ink); font: inherit; font-size: 15px; outline: none; }
  .entry input { padding-right: 52px; letter-spacing: .02em; }
  .entry input::placeholder { color: var(--dim); opacity: .7; letter-spacing: 0; }
  .entry textarea { resize: none; line-height: 1.6; font-family: ui-monospace, 'SF Mono', Menlo, Consolas, monospace; font-size: 13.5px; padding-bottom: 34px; }
  .eye { position: absolute; right: 14px; display: grid; place-items: center; width: 30px; height: 30px; min-height: 30px; padding: 0;
    border: 0; border-radius: 7px; background: none; color: var(--dim); }
  .eye:hover { color: var(--ink); background: var(--surface-hover, var(--selected)); }
  .count { position: absolute; right: 24px; bottom: 10px; color: var(--dim); font-size: 11.5px; font-variant-numeric: tabular-nums; }
  .count.done { color: var(--good); }

  .remember { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 14px 24px;
    color: var(--quiet); font-size: 13px; cursor: pointer; }

  .wide { overflow-y: auto; }
  .wide header, .backup, footer { flex: none; }
  .backup { display: grid; gap: 8px; padding: 14px 24px; border-top: 1px solid var(--divider); }
  .backup button { min-height: 42px; }
  .backup p { font-size: 12.5px; line-height: 1.4; color: var(--dim); text-align: center; }
  .backup [role=alert] { color: var(--danger, #e5675d); }
  .backup [role=status] { display: flex; align-items: center; justify-content: center; gap: 5px; color: var(--good); }

  .grid { flex: 1 1 auto; overflow-y: auto; min-height: 100px; display: grid; grid-template-columns: repeat(4, 1fr); margin: 0; padding: 0; list-style: none; }
  .grid li { display: flex; align-items: baseline; gap: 9px; padding: 11px 14px; font-family: ui-monospace, 'SF Mono', Menlo, Consolas, monospace;
    font-size: 13.5px; color: var(--ink); border-bottom: 1px solid var(--divider); border-right: 1px solid var(--divider); user-select: text; -webkit-user-select: text; }
  .grid li:nth-child(4n) { border-right: 0; }
  .grid li:nth-last-child(-n + 4) { border-bottom: 0; }
  .grid li span { color: var(--dim); font-size: 11px; font-variant-numeric: tabular-nums; }

  footer { display: grid; grid-template-columns: 1fr 1fr; }
  footer button { min-height: 50px; border: 0; border-radius: 0; background: none; font: inherit; font-size: 14px; cursor: pointer; }
  .cancel { color: var(--quiet); border-right: 1px solid var(--divider); }
  .cancel:hover:enabled { color: var(--ink); background: var(--surface); }
  .go { color: var(--ink); font-weight: 600; }
  .go:hover:enabled { background: var(--surface); color: var(--accent); }
  .go:disabled { opacity: .4; }

  @media (max-width: 560px) {
    .grid { grid-template-columns: repeat(2, 1fr); }
    .grid li:nth-child(4n) { border-right: 1px solid var(--divider); }
    .grid li:nth-child(2n) { border-right: 0; }
    .grid li:nth-last-child(-n + 4) { border-bottom: 1px solid var(--divider); }
    .grid li:nth-last-child(-n + 2) { border-bottom: 0; }
    footer { padding-bottom: env(safe-area-inset-bottom); }
  }
</style>
