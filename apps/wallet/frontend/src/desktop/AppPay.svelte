<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Modal, { LEAVE } from '../components/Modal.svelte';
  import Mark from '../components/Mark.svelte';
  import Ray from '../components/Ray.svelte';
  import Avatar from '../features/messages/Avatar.svelte';
  import { display } from '../preferences.svelte.ts';
  import { setupRobots } from '../services/robots.ts';
  import { payAddress, raysMissing, type PayAsk, type PayAskHost } from '../services/appPay.ts';

  /**
   * An app wants to be paid in Rays or ORN (src-tauri/src/rays_pay.rs): how much,
   * what for and who gets it, and the person's yes or no. The wallet comes to the
   * front for it, so it is guarded as the AI's question is (AiAsk.svelte): only
   * its buttons answer it, a stray key never pays, and for the first moment a
   * click does nothing. One whose app closed goes away by itself. After a yes to
   * ORN the card stays, saying so, until the payment is final or has failed.
   */
  let { host, wait = false, picture, settled }: {
    host: PayAskHost;
    /** A password is being typed: the question holds until that is over. */
    wait?: boolean;
    /** Loads the developer's picture. */
    picture?: (name: string) => Promise<string>;
    /** ORN said yes to was paid, or wasn't: the balance and what's pending may have changed. */
    settled?: () => void;
  } = $props();
  const { t, format, settings } = display();
  // The developer's robot, when they have no picture: this stands outside the wallet's frame, which draws its own.
  onDestroy(setupRobots());
  const SETTLE = 450;

  let queue = $state.raw<PayAsk[]>([]);
  // The last question, kept on screen while it fades.
  let held = $state.raw<PayAsk>();
  let sending = $state(false);
  // The ORN payment said yes to, on its way.
  let paying = $state<number>();
  let frame = $state<HTMLDivElement>();
  const current = $derived(queue[0]);
  const ask = $derived(current ?? held);
  const underway = $derived(!!ask && paying === ask.id);
  const busy = $derived(sending || underway);
  const leaving = $derived(!queue.length && !!held);
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  let shownAt = 0;
  let pressedAt = 0;
  $effect(() => { if (current && !wait) shownAt = performance.now(); });

  function drop(gone: (item: PayAsk) => boolean) {
    const last = queue[0];
    const rest = queue.filter(item => !gone(item));
    if (rest.length === queue.length) return;
    queue = rest;
    if (rest.length || !last) return;
    held = last;
    setTimeout(() => { held = undefined; }, LEAVE);
  }

  onMount(() => {
    let alive = true;
    void (async () => {
      let after = 0;
      while (alive) {
        const next = await host.next(after).catch(() => undefined);
        if (!alive) break;
        if (next === undefined) await new Promise(done => setTimeout(done, 1500));
        else if (next) { after = next.id; queue = [...queue, next]; }
      }
    })();
    const watch = setInterval(async () => {
      if (!queue.length || sending) return;
      const seen = queue;
      const open = await host.open().catch(() => null);
      // Only those that were there before the look: a newer one isn't in its answer.
      if (!open || !alive) return;
      const over = seen.some(item => item.id === paying) && !open.includes(paying!);
      drop(item => seen.includes(item) && !open.includes(item.id));
      if (over) settled?.();
    }, 500);
    return () => { alive = false; clearInterval(watch); };
  });

  async function answer(yes: boolean) {
    const asked = queue[0];
    if (!asked || busy || (yes && asked.short)) return;
    sending = true;
    // ORN said yes to stays open until it settles: the look above takes it away.
    const stays = yes && asked.kind === 'orn';
    if (stays) paying = asked.id;
    const heard = await host.answer(asked.id, yes).then(() => true, () => false);
    sending = false;
    if (!stays) drop(item => item.id === asked.id);
    // An answer that never arrived can be given again.
    else if (!heard) paying = undefined;
  }
  // By when it was pressed, not let go: the window may come to the front in between. A key has no press (detail 0).
  function click(event: MouseEvent, yes: boolean) {
    if ((event.detail ? pressedAt : performance.now()) - shownAt > SETTLE) void answer(yes);
  }

  // A dialog of the page may be open underneath, listening for the same keys.
  function keys(event: KeyboardEvent) {
    if (!queue.length || !frame || document.activeElement !== document.body && !frame.contains(document.activeElement)) return;
    if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); }
    else if (event.key === 'Tab') {
      event.preventDefault(); event.stopPropagation();
      const stops = [...frame.querySelectorAll<HTMLElement>('footer button:enabled')];
      const at = stops.indexOf(document.activeElement as HTMLElement), step = event.shiftKey ? -1 : 1;
      stops[at < 0 ? (event.shiftKey ? stops.length - 1 : 0) : (at + step + stops.length) % stops.length]?.focus();
    } else if (event.key === 'Enter' && event.repeat) event.preventDefault();
  }
  // The next question takes the same card: focus leaves the button just pressed.
  $effect(() => { if (current && !wait) frame?.focus({ preventScroll: true }); });
</script>

<svelte:window onkeydowncapture={keys} onpointerdowncapture={() => { pressedAt = performance.now(); }} onfocus={() => { shownAt = performance.now(); }}/>

{#if ask && !wait}
  {@const amount = ask.kind === 'orn' ? ask.amount : numbers.format(ask.rays)}
  {@const title = ask.kind === 'orn' ? format('Pay {0} ORN in {1}?', amount, ask.app.name).replace(amount + ' ORN', amount + '\u00a0ORN')
    : ask.rays === 1 ? format('Pay 1 Ray in {0}?', ask.app.name) : format('Pay {0} Rays in {1}?', amount, ask.app.name)}
  <Modal {title} close={() => {}} {busy} bare firm z={59} size="sm" {leaving} bind:frame>
    <div class="top" class:coin={ask.kind === 'orn'}>
      <span class="art" aria-hidden="true">
        {#if ask.app.icon}<img src={ask.app.icon} alt="" draggable="false"/>{:else}{ask.app.name.slice(0, 1)}{/if}
      </span>
      <h2>{title}</h2>
      <p class="amount" class:out={ask.short} class:orn={ask.kind === 'orn'} style:--long={amount.length}>
        {#if ask.kind === 'orn'}<Mark size={Math.min(36, Math.round(420 / amount.length))}/>{:else}<Ray size={42}/>{/if}<span dir="ltr">{amount}</span></p>
    </div>
    <dl>
      {#if ask.item}<div><dt>{t('What for')}</dt><dd><bdi>{ask.item}</bdi></dd></div>{/if}
      {#if ask.kind === 'orn'}
        <div><dt>{t('Goes to')}</dt>
          <dd class="to">{#if ask.name}<bdi>{ask.name}</bdi>{/if}<code dir="ltr" title={ask.to}>{payAddress(ask.to)}</code></dd></div>
        <div><dt>{t('Network fee')}</dt><dd>{ask.fee} ORN</dd></div>
        <div><dt>{t('Paid from')}</dt><dd><bdi>{ask.wallet}</bdi></dd></div>
      {:else}
        {#if ask.developer}
          <div><dt>{t('Goes to')}</dt>
            <dd class="who"><Avatar name={ask.developer.name} file={ask.developer.picture?.split('/').pop()} load={picture} look={null} size={22}/><bdi>{ask.developer.name}</bdi></dd></div>
        {/if}
        {#if !ask.test && !ask.short}
          <div><dt>{t('Rays left after')}</dt><dd>{numbers.format(ask.balance - ask.rays)}</dd></div>
        {/if}
      {/if}
    </dl>
    {#if ask.kind === 'orn'}
      {#if ask.short}<p class="note short">{ask.missing ? format('You need {0} more ORN.', ask.missing) : t('You need more ORN.')}</p>
      {:else if ask.dev || ask.signsIn}
        <p class="note">{#if ask.dev}{t('This app is in development. Real ORN will be sent.')}{/if}
          {#if ask.signsIn}<span>{t('Paying also signs you in to this app.')}</span>{/if}</p>
      {/if}
    {:else if ask.test}<p class="note">{t('This is a test. No Rays move.')}</p>
    {:else if ask.short === 'rays'}<p class="note short">{raysMissing(ask) === 1 ? t('You need 1 more Ray.') : format('You need {0} more Rays.', numbers.format(raysMissing(ask)))}</p>
    {:else if ask.short}<p class="note short">{t('That’s more than you can pay in apps today.')}</p>{/if}
    <footer class:one={ask.short || underway}>
      {#if ask.short}
        <button type="button" class="yes" disabled={busy} onclick={event => click(event, false)}>{t('Close')}</button>
      {:else if underway}
        <p class="paying" role="status"><i aria-hidden="true"></i>{t('Paying…')}</p>
      {:else}
        <button type="button" class="no" disabled={busy} onclick={event => click(event, false)}>{t('Don’t pay')}</button>
        <button type="button" class="yes" disabled={busy} onclick={event => click(event, true)}>{t('Pay')}</button>
      {/if}
    </footer>
  </Modal>
{/if}

<style>
  .top { flex: none; display: grid; justify-items: center; padding: 28px 24px 24px; text-align: center;
    background: radial-gradient(ellipse 80% 90% at 50% 100%, #ffbd5017, transparent); }
  .coin { background: radial-gradient(ellipse 80% 90% at 50% 100%, color-mix(in srgb, var(--accent) 7%, transparent), transparent); }
  .art { display: grid; place-items: center; width: 60px; height: 60px; border-radius: 17px; overflow: hidden;
    background: var(--surface); color: var(--quiet); font-size: 25px; font-weight: 600; }
  .art img { width: 100%; height: 100%; object-fit: cover; }
  h2 { margin-top: 15px; font-size: 16.5px; line-height: 1.35; font-weight: 640; letter-spacing: -.02em; overflow-wrap: anywhere; text-wrap: balance; }
  .amount { display: flex; align-items: center; gap: 9px; margin-top: 16px; }
  /* A long amount gets smaller rather than wrap or be cut. */
  .amount span { font-size: min(46px, calc(430px / var(--long))); line-height: 1; font-weight: 620; letter-spacing: -.045em; font-variant-numeric: tabular-nums; }
  .amount.orn { gap: 11px; }
  .amount.out { opacity: .5; }
  /* Edge-to-edge hairlines between bands; text keeps its padding. */
  dl { flex: 0 1 auto; min-height: 0; overflow-y: auto; margin: 0; }
  dl div { display: flex; justify-content: space-between; align-items: baseline; gap: 20px; padding: 13px 24px; border-top: 1px solid var(--divider); }
  dt { flex: none; color: var(--dim); font-size: 13px; }
  dd { min-width: 0; margin: 0; text-align: right; font-size: 14px; line-height: 1.45; font-weight: 520; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .who { display: flex; align-items: center; gap: 8px; align-self: center; }
  .who bdi { min-width: 0; }
  .to { display: grid; justify-items: end; gap: 1px; }
  code { font: 12px/1.5 ui-monospace, Menlo, monospace; color: var(--quiet); }
  .to code:only-child { font-size: 13px; color: inherit; }
  .note { flex: none; padding: 13px 24px; border-top: 1px solid var(--divider); color: var(--quiet); font-size: 13.5px; line-height: 1.5; text-align: center; text-wrap: balance; }
  .note span { display: block; }
  .short { color: var(--danger, #e5675d); font-weight: 540; }
  footer { flex: none; display: grid; grid-template-columns: 1fr 1fr; border-top: 1px solid var(--divider); }
  footer.one { grid-template-columns: 1fr; }
  .paying { display: flex; align-items: center; justify-content: center; gap: 10px; min-height: 50px; color: var(--quiet); font-size: 14px; font-weight: 560; }
  .paying i { width: 16px; height: 16px; border: 2px solid var(--stroke); border-top-color: var(--accent); border-radius: 50%; }
  @media (prefers-reduced-motion: no-preference) { .paying i { animation: spin .9s linear infinite; } }
  @keyframes spin { to { transform: rotate(360deg); } }
  footer button { min-height: 50px; padding: 10px 14px; font-size: 14px; }
  .no { color: var(--quiet); border-right: 1px solid var(--divider); }
  .yes { font-weight: 600; }
  footer button:enabled:hover, footer button:focus-visible { background: var(--surface); }
  .no:enabled:hover, .no:focus-visible { color: var(--ink); }
  .yes:enabled:hover, .yes:focus-visible { color: var(--accent); }
</style>
