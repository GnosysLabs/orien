<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Mark from './Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { callDetails, say } from './copy.ts';
  import type { DappRequest, Network, Review } from '../../services/portfolio.ts';
  import { solanaChain, solanaResult, type SolanaAnswer } from './protocol.ts';
  import { amount, onSolana, paymentNetwork, paymentCall, solanaPaymentCall, formUrl, type Gateway, type Options, type Option } from './pay.ts';

  let { gateway, link, networks, account, solana, current, request, passwordRequired, consumed, close }: {
    gateway: Gateway; link: string; networks: Network[]; account: string; solana: string; current: () => boolean;
    request: <T>(data: DappRequest, password?: string) => Promise<T>;
    passwordRequired: boolean; consumed: (binding: string, until?: number) => void; close: () => void;
  } = $props();

  const words = display();
  const { t, format, settings } = words;
  let dialog: HTMLDialogElement;
  let frame = $state<HTMLIFrameElement>();
  let options = $state.raw<Options>();
  let option = $state.raw<Option>();
  let form = $state('');
  let actions = $state.raw<(ReturnType<typeof paymentCall> | ReturnType<typeof solanaPaymentCall>)[]>([]);
  let review = $state.raw<Review & {details: string; binding: string; expires: number}>();
  let index = $state(0);
  let busy = $state(false);
  let signing = $state(false);
  let password = $state('');
  let error = $state('');
  let status = $state('');
  let receipt = $state('');
  let done = $state(false);
  let alive = false;
  let submitted = $state(false);
  const data: string[] = [];
  const info = $derived(options?.info);
  const choices = $derived(options?.options.filter(o => paymentNetwork(o, account, networks, solana)) ?? []);
  const network = $derived(option && paymentNetwork(option, account, networks, solana));
  const expiry = $derived(Math.min(info?.expiresAt ?? 0, option?.expiresAt ?? Infinity));
  const now = () => Math.floor(Date.now() / 1000);
  function check(expires = expiry) {
    if (!alive || !current()) throw 'Wallet changed or locked.';
    if (!Number.isSafeInteger(expires) || expires <= now()) throw 'Payment expired. Request a new checkout.';
  }
  export function back() {
    if (!signing) { alive = false; dialog.close(); close(); }
    return true;
  }
  async function run(fn: () => Promise<void>) {
    if (busy || !alive || !current()) return;
    busy = true;
    try { await fn(); }
    catch (e) {
      if (!alive) return;
      error = submitted ? 'Payment status unknown. Check with the merchant before paying again.'
        : typeof e === 'string' && e.length < 350 ? e : 'Unable to complete this checkout. Check the payment link or try again later.';
      review = undefined;
      form = status = '';
    } finally { busy = false; }
  }
  onMount(() => {
    alive = true;
    dialog.showModal();
    void run(async () => {
      const response = await gateway.getPaymentOptions({
        paymentLink: link, includePaymentInfo: true,
        accounts: [...networks.filter(n => n.chain > 0).map(n => 'eip155:' + n.chain + ':' + account),
          ...(solana ? [solanaChain + ':' + solana] : [])],
      });
      if (!alive || !current()) return;
      if (!response.info || !response.paymentId) throw 'Missing payment details.';
      amount(response.info.amount);
      for (const item of response.options) amount(item.amount);
      options = response;
      if (response.info.status !== 'requires_action') { finish(response.info.status); return; }
      check();
      if (!choices.length) throw 'No payment options available for this account on the supported networks.';
    });
    return () => { alive = false; dialog.close(); password = ''; data.length = 0; };
  });

  async function choose(item: Option) {
    option = item;
    check();
    const collect = item.collectData ?? (options!.options.some(o => o.collectData) ? undefined : options!.collectData);
    if (collect) { form = formUrl(collect.url); return; }
    await prepare();
  }
  function message(event: MessageEvent) {
    if (!form || busy || !frame?.contentWindow || event.source !== frame.contentWindow || event.origin !== new URL(form).origin) return;
    let result;
    try { result = typeof event.data === 'string' ? JSON.parse(event.data) : event.data; }
    catch { return; }
    if (result?.type === 'IC_COMPLETE' && result.success === true) { form = ''; void run(prepare); }
    else if (result?.type === 'IC_ERROR') { form = ''; error = 'The requested information could not be verified.'; }
  }
  function selection() { return { paymentId: options!.paymentId, optionId: option!.id }; }
  async function prepare() {
    check();
    if (!network) throw 'Payment network unavailable.';
    const chain = network.chain;
    const required = await gateway.getRequiredPaymentActions(selection());
    check();
    if (!required.length || required.length > 8) throw 'Unsupported payment actions.';
    actions = required.map(action => network === onSolana ? solanaPaymentCall(action.walletRpc, solana) : paymentCall(action.walletRpc, chain, account));
    await preview();
  }
  async function preview() {
    check();
    const key = JSON.stringify([options!.paymentId, account, index]);
    const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
    const binding = 'pay:' + Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2,'0')).join('');
    consumed(binding);
    const expires = Math.min(expiry, now() + 120);
    check(expires);
    const call = actions[index]!;
    const prepared = await request<Review & { details:string }>('chain' in call
      ? { kind:'dapp_review', call: { ...call, binding, expires } }
      : { kind:'solana_dapp_review', call: { ...call, binding, expires } });
    check(expires);
    review = { ...prepared, binding, expires };
    await tick();
    dialog.querySelector('section')?.scrollTo(0,0);
  }
  async function approve() {
    const item = review!;
    check(item.expires);
    const pass = password;
    password = '';
    signing = true;
    // Host authentication must stay interactive outside the browser's top layer.
    dialog.close();
    try {
      consumed(item.binding, expiry);
      const answer = await request<string | {hash:string;status:string}>({
        kind: 'chain' in actions[index]! ? 'dapp_approve' : 'solana_dapp_approve', id:item.id, binding:item.binding,
      }, pass);
      check();
      if (actions[index]?.method === 'solana_signTransaction') {
        // The whole signed payment: the gateway sends it.
        data.push(solanaResult('solana_signTransaction', answer as unknown as SolanaAnswer).transaction!);
      } else if (actions[index]?.method === 'eth_sendTransaction') {
        if (typeof answer === 'string' || !['Pending','Confirmed'].includes(answer.status) || !/^0x[0-9a-f]{64}$/i.test(answer.hash))
          throw 'Transaction not confirmed. Check Activity before trying again.';
        data.push(answer.hash);
      } else {
        if (typeof answer !== 'string' || !/^0x[0-9a-f]{130}$/i.test(answer)) throw 'No valid payment signature received.';
        data.push(answer);
      }
    } finally {
      signing = false;
      if (alive && current()) dialog.showModal();
    }
    review = undefined;
    if (index + 1 < actions.length) { index++; await preview(); return; }
    check();
    status = 'Submitting payment…';
    submitted = true;
    const until = Date.now() + 120000;
    do {
      const result = await gateway.confirmPayment({ ...selection(), data: [...data] });
      if (!alive || !current()) return;
      if (result.isFinal) {
        receipt = result.info?.txId ?? '';
        finish(result.status);
        return;
      }
      status = 'Payment processing. Check with the merchant before paying again.';
      await new Promise(resolve => setTimeout(resolve, Math.max(1000, Math.min(15000, result.pollInMs ?? 2500))));
    } while (alive && current() && Date.now() < until);
    done = true;
  }
  function finish(value: string) {
    done = true;
    status = value === 'succeeded' ? 'Payment successful' : value === 'processing' ? 'Payment processing'
      : value === 'failed' ? 'Payment failed' : value === 'expired' ? 'Payment expired'
      : value === 'cancelled' ? 'Payment cancelled' : 'Check the payment status with the merchant.';
  }
</script>

<svelte:window onmessage={message}/>
<dialog class="wc-sheet" bind:this={dialog} data-no-i18n aria-label="WalletConnect Pay" oncancel={e => { e.preventDefault(); back(); }}>
  <div class="pay-head"><Mark size={23}/>WalletConnect Pay</div>
  <section>
    {#if info}
      <small>{t('Merchant')}</small><h2><bdi>{info.merchant.name}</bdi></h2>
      <strong>{amount(info.amount)}</strong>
      {#if option}<p>{amount(option.amount)} · {network?.name}</p>{/if}
    {/if}
    {#if error}<p role="alert">{say(error, words)}</p>
    {:else if status}
      <p role="status">{say(status, words)}</p>
      {#if receipt}<code>{receipt}</code>{/if}
    {:else if form}
      <p>{t('Additional information required by WalletConnect Pay')}</p>
      <iframe title={t('WalletConnect Pay information')} bind:this={frame} src={form} sandbox="allow-scripts allow-forms allow-same-origin" referrerpolicy="no-referrer"></iframe>
    {:else if review}
      <small>{format('Step {0} of {1}', index + 1, actions.length)} · {actions[index]?.method}</small>
      <code>{account}</code>
      <p>{t('Check the amounts, permissions and recipient. Approvals may allow future transfers.')}</p>
      <pre>{review.summary.fee ? callDetails(review.details, words) : review.details}</pre>
      {#if review.summary.fee}<p>{review.summary.estimate ? t('Estimated fee') : t('Maximum fee')} · {review.summary.fee}</p>{/if}
      {#if passwordRequired}<input type="password" placeholder={t('Wallet password')} aria-label={t('Wallet password')} autocomplete="off" bind:value={password}/>{/if}
    {:else if info && !option}
      <small>{t('Pay with')}</small>
      {#each choices as item}
        <button disabled={busy} onclick={() => run(() => choose(item))}>
          {amount(item.amount)} · {paymentNetwork(item, account, networks)?.name}
          {#if item.collectData} · {t('Info required')}{/if}
        </button>
      {/each}
      <small>{format('Expires {0}', new Date(info.expiresAt * 1000).toLocaleString(settings.language))}</small>
    {:else}<p role="status">{t('Loading payment…')}</p>{/if}
    {#if error && data.length > 0}<p>{t('Earlier approvals may remain active. Check Activity.')}</p>{/if}
  </section>
  <div class="pay-actions">
    <button disabled={signing} onclick={back}>{error || done || submitted ? t('Close') : t('Cancel')}</button>
    {#if review && !error}
      <button class="pay" disabled={busy || (passwordRequired && !password)} onclick={() => run(approve)}>
        {index + 1 === actions.length ? t('Approve and pay') : t('Approve step')}
      </button>
    {/if}
  </div>
</dialog>

<style>
  dialog { padding:0; width:min(440px,calc(100vw - 24px)); max-width:none; max-height:calc(100% - 52px - env(safe-area-inset-top) - env(safe-area-inset-bottom)); border:1px solid var(--line); border-radius:22px; color:var(--ink); background:var(--ground); font:15px/1.45 system-ui; overflow:hidden; }
  dialog[open] { display:flex; flex-direction:column; }
  dialog::backdrop { background:#060a14a8; backdrop-filter:blur(6px); }
  .pay-head, .pay-actions { display:flex; gap:10px; align-items:center; padding:16px 20px; font-weight:620; }
  .pay-head :global(svg) { color:#439cff; }
  section { overflow:auto; overflow-wrap:anywhere; padding:16px 20px; border-block:1px solid var(--line); }
  h2 { margin:3px 0; font:650 20px/1.3 system-ui; }
  p, small { display:block; color:var(--dim); margin:12px 0 6px; }
  button, input { width:100%; min-width:0; min-height:44px; border:0; padding:10px; border-radius:12px; background:var(--surface-hover); color:var(--ink); font:550 14px/1.3 system-ui; }
  section button { margin-bottom:8px; }
  button.pay { background:#439cff; color:#051427; }
  button:disabled { opacity:.5; }
  input { font-size:16px; }
  code, pre { display:block; font:13px/1.5 monospace; white-space:pre-wrap; overflow-wrap:anywhere; user-select:text;-webkit-user-select:text; }
  pre { padding:12px; border-radius:12px; background:var(--ground-deep); }
  iframe { width:100%; height:52vh; border:0; }
</style>
