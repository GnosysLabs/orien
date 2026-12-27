<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Download from '@lucide/svelte/icons/download';
  import Copy from '@lucide/svelte/icons/copy';
  import { display } from '../preferences.svelte.ts';
  import { phone } from '../platform.ts';

  let { save, legacy }: {
    save: (data: string) => Promise<boolean>; legacy: (png: string) => Promise<boolean>;
  } = $props();
  const { t } = display();
  let target = $state.raw<HTMLImageElement>();
  let menu = $state<HTMLDivElement>();
  let message = $state('');
  let timer: ReturnType<typeof setTimeout>;
  let busy = false;
  let previous: HTMLElement | null;

  function notify(text: string) {
    clearTimeout(timer);
    message = text;
    timer = setTimeout(() => message = '', 3000);
  }

  function canvas(image: HTMLImageElement) {
    if (!image.naturalWidth || image.naturalWidth * image.naturalHeight > 32_000_000) throw 'invalid';
    const c = document.createElement('canvas');
    c.width = image.naturalWidth;
    c.height = image.naturalHeight;
    c.getContext('2d')!.drawImage(image, 0, 0);
    return c;
  }

  // A Live desktop can load new UI before its native commands are updated.
  async function download(src: string) {
    try { return await save(src); }
    catch (error) {
      if (phone || !String(error).includes('Command save_image not found')) throw error;
      if (src.startsWith('data:image/png;')) return legacy(src);
      if (!src.startsWith('data:image/jpeg;')) throw 'update';
      const image = new Image();
      image.src = src;
      await image.decode();
      return legacy(canvas(image).toDataURL('image/png'));
    }
  }

  export async function request(src: string) {
    if (busy) return;
    busy = true;
    try {
      if (await download(src) && !phone) notify(t('Saved'));
    } catch (error) {
      notify(error === 'update' ? t('Update to Latest') : t('Couldn’t save the file. Try again.'));
    } finally { busy = false; }
  }

  function dismiss() {
    if (menu?.contains(document.activeElement)) previous?.focus({ preventScroll: true });
    target = undefined;
  }

  async function copy() {
    const image = target;
    dismiss();
    if (!image) return;
    try {
      const png = new Promise<Blob>((resolve, reject) => canvas(image).toBlob(blob => blob ? resolve(blob) : reject()));
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': png })]);
      notify(t('Copied'));
    } catch { notify(t('Couldn’t copy. Try again.')); }
  }

  async function context(event: MouseEvent) {
    const image = event.target;
    if (!(image instanceof HTMLImageElement) || !/^data:image\/(jpeg|png|webp|gif);base64,/.test(image.src)) return;
    event.preventDefault();
    previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    target = image;
    await tick();
    if (!menu) return;
    menu.style.left = Math.max(4, Math.min(event.clientX, innerWidth - menu.offsetWidth - 4)) + 'px';
    menu.style.top = Math.max(4, Math.min(event.clientY, innerHeight - menu.offsetHeight - 4)) + 'px';
    menu.querySelector('button')?.focus({ preventScroll: true });
  }

  function key(event: KeyboardEvent) {
    if (!target) return;
    event.stopImmediatePropagation();
    if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault();
      dismiss();
    } else if (['ArrowUp', 'ArrowDown'].includes(event.key)) {
      event.preventDefault();
      menu?.querySelector<HTMLButtonElement>('button:not(:focus)')?.focus();
    }
  }

  onMount(() => {
    if (!phone) window.addEventListener('contextmenu', context, true);
    window.addEventListener('keydown', key, true);
    return () => {
      window.removeEventListener('contextmenu', context, true);
      window.removeEventListener('keydown', key, true);
      clearTimeout(timer);
    };
  });
</script>

<svelte:window onblur={dismiss} onresize={dismiss}/>
{#if target}
  <button class="backdrop" aria-label={t('Close')} tabindex="-1" onclick={dismiss} oncontextmenu={event => { event.preventDefault(); dismiss(); }}></button>
  <div class="choices" role="group" aria-label={t('Photos')} bind:this={menu}>
    <button onclick={() => { const src = target?.src; dismiss(); if (src) void request(src); }}><Download size={15}/>{t('Download image')}</button>
    <button onclick={copy}><Copy size={15}/>{t('Copy image')}</button>
  </div>
{/if}
{#if message}<div class="result" role="status">{message}</div>{/if}

<style>
  .backdrop { position: fixed; inset: 0; z-index: 1000; background: transparent; cursor: default; }
  .choices, .result { position: fixed; z-index: 1001; background: var(--panel); color: var(--ink); border: 1px solid var(--stroke); border-radius: 12px; box-shadow: 0 8px 28px #0003; font-size: 14px; }
  .choices { padding: 5px; max-width: calc(100vw - 8px); }
  .choices button { width: 100%; display: flex; gap: 10px; align-items: center; padding: 9px 12px; border-radius: 8px; }
  .choices button:is(:hover,:focus-visible) { background: var(--surface); }
  .result { left: 50%; transform: translateX(-50%); bottom: calc(28px + env(safe-area-inset-bottom)); padding: 10px 16px; pointer-events: none; }
</style>
