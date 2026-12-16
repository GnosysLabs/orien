<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { IWalletKit } from '@reown/walletkit';
  import type { SessionTypes, PendingRequestTypes, ProposalTypes } from '@walletconnect/types';
  import type { Catalog, DappRequest, Review } from '../../services/portfolio.ts';
  import { scanImage } from '../home/qr.ts';
  import { checks, connect, links, subscribe } from './client.ts';
  import { authorized, expired, namespaces, pairing, site, switchTarget, unsupported } from './protocol.ts';
  import license from './LICENSE.md?raw';
  import ConnectMark from './Mark.svelte';
  import FileText from '@lucide/svelte/icons/file-text';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Scan from '@lucide/svelte/icons/scan-qr-code';
  import X from '@lucide/svelte/icons/x';

  let { request, mobile = false, scan, current, passwordRequired = false }: {
    request: <T>(data: DappRequest, password?: string) => Promise<T>;
    current: () => boolean;
    mobile?: boolean;
    scan?: () => Promise<string | null>;
    passwordRequired?: boolean;
  } = $props();

  type Session = SessionTypes.Struct;
  type Pending = PendingRequestTypes.Struct;
  type Proposal = ProposalTypes.Struct;
  type Prepared = Review & { details: string };
  type Prompt = ReturnType<typeof site> & { expires: number; address: string } & (
    { type: 'proposal'; proposal: Proposal; approved: SessionTypes.Namespaces } |
    { type: 'request'; item: Pending; network: string; binding: string; review?: Prepared; target?: number }
  );

  const enabled = 'orien.walletconnect.enabled';
  const reason = { code: 5000, message: 'User rejected the request.' };
  let kit: IWalletKit | undefined;
  let dialog: HTMLDialogElement;
  let file = $state<HTMLInputElement>();
  let uri = $state('');
  let password = $state('');
  let open = $state(false);
  let busy = $state(false);
  let error = $state('');
  let note = $state('');
  let sessions = $state.raw<Session[]>([]);
  let catalog = $state.raw<Catalog>();
  let address = $derived(catalog?.addresses?.evm ?? '');
  let prompt = $state.raw<Prompt>();
  let alive = false;
  let timer: ReturnType<typeof setTimeout>;
  const chainName = (chain: string) => catalog?.networks.find(n => 'eip155:' + n.chain === chain)?.name ?? chain;
  const networks = (ns: SessionTypes.Namespaces) =>
    (ns.eip155?.accounts ?? []).map(a => chainName(a.split(':').slice(0, 2).join(':'))).join(' · ');
  function valid() {
    if (!alive || !current()) throw 'The wallet changed or locked.';
  }
  function failed(e: unknown) {
    error = typeof e === 'string' && e.length < 400 ? e : 'WalletConnect could not complete the request. Check your connection.';
    note = '';
  }
  function show() {
    open = true;
    if (!dialog.open) dialog.showModal();
  }
  export function back() {
    if (!open || !dialog.open) return false;
    if (!busy) {
      if (prompt) void decide(false);
      else { dialog.close(); open = false; uri = password = error = note = ''; }
    }
    return true;
  }
  function connected(client: IWalletKit) {
    return Object.values(client.getActiveSessions()).filter(session =>
      session.namespaces.eip155?.accounts.some(a => a.endsWith(':' + address)));
  }
  async function init() {
    const data = await request<Catalog>({ kind: 'catalog' });
    valid();
    catalog = data;
    kit ??= await connect();
    valid();
    sessions = connected(kit);
    localStorage.setItem(enabled, '1');
  }
  async function run(fn: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = '';
    try { valid(); await fn(); }
    catch (e) { if (alive && current()) { show(); failed(e); } }
    finally { busy = false; if (alive) setTimeout(refresh, 0); }
  }
  export function manage(link = '') {
    if (!alive) { void tick().then(() => { if (alive) manage(link); }); return; }
    if (busy || prompt || !current()) return;
    show();
    void run(async () => {
      if (link) uri = pairing(link);
      await init();
    });
  }
  async function pair(input: string) {
    const value = pairing(input);
    if (!value) throw 'Paste a new WalletConnect link.';
    await init();
    uri = '';
    note = 'Waiting for the app to request a connection…';
    await kit!.pair({ uri: value });
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (!prompt && note.startsWith('Waiting')) note = 'No request received. Try a fresh link from the app.';
    }, 45000);
  }
  function scanCode() {
    if (!scan) { file?.click(); return; }
    void run(async () => {
      dialog.close();
      try {
        const result = await scan();
        valid();
        if (result) await pair(result);
      } finally { if (alive && current()) show(); }
    });
  }
  // The desktop password sheet is rendered in the same window. A modal
  // dialog in the browser's top layer would make that sheet inert.
  async function authenticate<T>(data: DappRequest, pass: string) {
    dialog.close();
    try {
      return await request<T>(data, pass);
    } finally {
      if (alive && current()) show();
    }
  }
  async function unlock() {
    const pass = password;
    password = '';
    await authenticate({kind:'setup'}, pass);
    await init();
  }
  function active(p: Prompt) {
    if (!kit || !current() || p.expires * 1000 <= Date.now()) return false;
    if (p.type === 'proposal') return Object.values(kit.getPendingSessionProposals()).some(item => item.id === p.proposal.id);
    return !!kit.getActiveSessions()[p.item.topic] && kit.getPendingSessionRequests().some(r => r.id === p.item.id && r.topic === p.item.topic);
  }
  function respond(item: Pending, result: unknown, message?: string, code = 4001) {
    const base = { id: item.id, jsonrpc: '2.0' as const };
    return kit!.respondSessionRequest({ topic: item.topic, response: message ?
      { ...base, error: { code, message } } : { ...base, result } });
  }
  function validate(item: Pending, account: string) {
    const session = kit!.getActiveSessions()[item.topic];
    authorized(session, account, item.params.chainId, item.params.request.method);
    return site(session!.peer.metadata.url, item.verifyContext);
  }

  // Record a consumed request before invoking a signer. If broadcasting succeeds
  // and the relay reply is lost, never sign that request again after restart.
  const usedKey = 'orien.walletconnect.consumed';
  function consumed(binding: string, until?: number) {
    const entries: Record<string,number> = JSON.parse(localStorage.getItem(usedKey) || '{}');
    if (entries[binding]) throw 'Already handled. Check Activity before trying again.';
    if (until) {
      for (const [id, time] of Object.entries(entries)) if (time * 1000 < Date.now()) delete entries[id];
      entries[binding] = until;
      localStorage.setItem(usedKey, JSON.stringify(entries));
    }
  }
  let stalled = '';
  function refresh() {
    if (!alive || !current() || !kit || busy || document.hidden) return;
    sessions = connected(kit);
    if (prompt) {
      if (active(prompt)) return;
      const old = prompt;
      prompt = undefined;
      password = '';
      if (!error) failed(expired);
      if (old.type === 'request' && kit.getPendingSessionRequests().some(r => r.id === old.item.id && r.topic === old.item.topic)) {
        stalled = 'r' + old.item.id;
        void respond(old.item, null, expired).catch(() => {});
        return;
      }
    }
    const proposal = Object.values(kit.getPendingSessionProposals())[0];
    const item = kit.getPendingSessionRequests()[0];
    if (!proposal && !item) return;
    const key = proposal ? 'p'+proposal.id : 'r'+item!.id;
    if (stalled === key) return;
    show();
    note = '';
    if (!catalog?.addresses) return;
    const account = catalog.addresses.evm;
    const chains = catalog.networks;
    void run(async () => {
      try {
        if (proposal) {
          if (proposal.expiryTimestamp * 1000 <= Date.now()) throw expired;
          const verified = checks.get(proposal.id);
          if (!verified) throw 'Reconnect using a fresh QR code to verify the website.';
          const peer = site(proposal.proposer.metadata.url, verified);
          const approved = namespaces(proposal, chains, account);
          prompt = { ...peer, type: 'proposal', address: account, approved, proposal, expires: proposal.expiryTimestamp };
        } else if (item) {
          const peer = validate(item, account);
          const { chainId, request: rpc } = item.params;
          const binding = item.topic + ':' + item.id;
          const net = chains.find(n => n.chain > 0 && chainId === 'eip155:' + n.chain);
          if (!net) throw unsupported;
          consumed(binding);
          const expires = Math.min(kit!.getActiveSessions()[item.topic]!.expiry,
            rpc.expiryTimestamp ?? Math.floor(Date.now()/1000) + 300, Math.floor(Date.now()/1000) + 120);
          let review: Prepared | undefined;
          let target: number | undefined;
          if (rpc.method === 'wallet_switchEthereumChain') {
            target = switchTarget(rpc.params, chains).chain;
            authorized(kit!.getActiveSessions()[item.topic],account,'eip155:'+target,rpc.method);
          } else {
            note = 'Checking the request…';
            review = await request<Prepared>({ kind:'dapp_review', call:{
              method: rpc.method, origin: peer.origin, params: rpc.params, account, chain: net.chain, binding, expires,
            }});
            valid();
          }
          prompt = { ...peer, type:'request', network:net.name, address:account, item, binding, review, target, expires };
        }
        note = '';
        await tick();
        dialog.querySelector<HTMLElement>('section')?.scrollTo(0,0);
      } catch (e) {
        stalled = key;
        if (proposal) checks.delete(proposal.id);
        if (proposal) await kit!.rejectSession({id:proposal.id,reason:{code:5100,message:'Unsupported or unsafe proposal.'}});
        else if (item) await respond(item,null,'Unsupported or unsafe request.',4200);
        throw e;
      }
    });
  }
  function decide(approve: boolean) {
    const p = prompt;
    if (!p || busy || !kit) return;
    const pass = password;
    password = '';
    void run(async () => {
      if (!active(p) || p.address !== address) throw expired;
      if (p.type === 'proposal') {
        const id = p.proposal.id;
        if (approve) await kit!.approveSession({id, namespaces:p.approved});
        else await kit!.rejectSession({id,reason});
        checks.delete(id);
      } else if (!approve) await respond(p.item,null,reason.message);
      else {
        validate(p.item,p.address);
        if (p.target) {
          if (kit!.getActiveSessions()[p.item.topic]?.namespaces.eip155?.events.includes('chainChanged'))
            await kit!.emitSessionEvent({topic:p.item.topic,chainId:p.item.params.chainId,
            event:{name:'chainChanged',data:p.target}});
          await respond(p.item,null);
        } else if (p.review) {
          consumed(p.binding,kit!.getActiveSessions()[p.item.topic]!.expiry);
          let result;
          try {
            const answer = await authenticate<string | {hash:string;status:string}>({kind:'dapp_approve',id:p.review.id,binding:p.binding},pass);
            valid();
            if (typeof answer === 'string') result = answer;
            else if (answer.status === 'Pending') result = answer.hash;
            else throw 'Broadcast not confirmed. Check Activity before trying again. ' + answer.hash;
          } catch (e) {
            await respond(p.item,null,'Request cancelled or transaction unconfirmed.');
            throw e;
          }
          if (!active(p)) throw 'Request ended. Check Activity before trying again.';
          try { await respond(p.item,result); }
          catch { throw 'Could not deliver the response. Check Activity before trying again.'; }
        }
      }
      prompt = undefined;
      note = approve ? (p.type === 'proposal' ? 'Connected. Return to the app.' : 'Approved. Return to the app.') : 'Request declined.';
    });
  }

  onMount(() => {
    alive = true;
    const stop = subscribe(refresh);
    const unlisten = mobile ? links(manage) : undefined;
    const poll = setInterval(() => { if (kit) refresh(); }, 2000);
    if (localStorage.getItem(enabled)) {
      void init().then(refresh).catch(() => { /* A manual open retries offline startup. */ });
    }
    return () => {
      alive = false;
      stop(); unlisten?.(); clearInterval(poll); clearTimeout(timer);
      dialog.close(); password = uri = '';
    };
  });
</script>

<dialog bind:this={dialog} class="wc-sheet" aria-label="WalletConnect" data-no-i18n
  oncancel={event => { event.preventDefault(); back(); }}>
  <div class="wc-titlebar">
    <ConnectMark size={24}/>
    <strong>WalletConnect</strong>
    {#if !prompt}<button class="wc-close" aria-label="Close" disabled={busy} onclick={back}><X size={19}/></button>{/if}
  </div>
  <section>
    {#if error}<p class="wc-warning" role="alert">{error}</p>{/if}
    {#if note}<p role="status">{note}</p>{/if}
    {#if prompt}
      <h2>{prompt.type === 'proposal' ? 'Connect to this app?' : prompt.target ? 'Switch network?' : prompt.review?.summary.fee ? 'Review transaction' : 'Review signature'}</h2>
      <strong class="wc-domain">{prompt.origin}</strong>
      {#if prompt.verified}<small>Domain matched by WalletConnect Verify</small>
      {:else}<p class="wc-warning">Unverified website. Only continue if you recognize this exact domain.</p>{/if}
      <small>Account</small><code>{prompt.address}</code>
      {#if prompt.type === 'proposal'}
        <small>Networks</small><p>{networks(prompt.approved)}</p>
        <small>Requested permissions</small><code>{prompt.approved.eip155?.methods.join(', ') || 'View account'}</code>
        <p>The app can see your address and balances. Each signature and transaction needs your approval.</p>
      {:else if prompt.target}
        <p>{prompt.network} → {chainName('eip155:'+prompt.target)}</p>
      {:else if prompt.review}
        <small>{prompt.network} · {prompt.item.params.request.method}</small>
        {#if !prompt.review.summary.fee}
          <p class="wc-warning">Signatures can grant access to assets, including future transfers. Check every field.</p>
        {/if}
        <pre>{prompt.review.details}</pre>
        {#if prompt.review.summary.fee}
          <small>{prompt.review.summary.estimate ? 'Estimated fee' : 'Maximum fee'}</small>
          <strong>{prompt.review.summary.fee}</strong>
        {/if}
        {#if passwordRequired}<input type="password" autocomplete="off" placeholder="Wallet password" aria-label="Wallet password" bind:value={password}/>{/if}
      {/if}
    {:else if catalog && !catalog.addresses}
      <h2>Verify your account</h2>
      <p>Unlock once to verify this wallet’s Ethereum address.</p>
      {#if passwordRequired}<input type="password" autocomplete="off" placeholder="Wallet password" aria-label="Wallet password" bind:value={password}/>{/if}
      <button class="wc-primary" disabled={busy} onclick={() => run(unlock)}>Verify account</button>
    {:else if catalog}
      <h2>Connect an app</h2>
      <code>{address}</code>
      <p>{scan || mobile ? "Scan a WalletConnect QR code" : "Open a WalletConnect QR image"} or paste the connection link from the app you want to use.</p>
      <input type="file" hidden capture={mobile ? "environment" : undefined} accept="image/png,image/jpeg,image/webp" bind:this={file} onchange={() => {
        if (!file) return; const image = file.files?.[0]; file.value = '';
        if (image) void run(async () => pair(await scanImage(image) || ''));
      }}/>
      <button disabled={busy} onclick={scanCode}><Scan size={18}/>{scan || mobile ? 'Scan QR code' : 'Open QR image'}</button>
      <div class="wc-row">
        <input type="password" placeholder="Paste wc: link" aria-label="WalletConnect link" autocomplete="off" autocapitalize="off" spellcheck="false" bind:value={uri}/>
        <button class="wc-primary" disabled={busy || !uri.trim()} onclick={() => run(() => pair(uri))}>Connect</button>
      </div>
      <h2>Connected apps</h2>
      {#if !sessions.length}<p>No connected apps.</p>{/if}
      {#each sessions as session (session.topic)}
        <article>
          <strong>{new URL(session.peer.metadata.url).origin}</strong>
          <small>{networks(session.namespaces)}</small>
          <code>{session.namespaces.eip155?.accounts[0]?.split(':')[2]}</code>
          <small>Expires {new Date(session.expiry*1000).toLocaleDateString()}</small>
          <button disabled={busy} onclick={() => run(async () => {
            await kit!.disconnectSession({topic:session.topic,reason:{code:6000,message:'User disconnected.'}});
            note = 'Disconnected. Existing token approvals remain on-chain.';
          })}>Disconnect</button>
        </article>
      {/each}
      <details class="wc-license">
        <summary><FileText size={17}/>WalletConnect license<ChevronDown size={16}/></summary>
        <small>Portions © 2025 Reown, Inc. All Rights Reserved</small>
        {#each license.trim().split(/\n\s*\n/) as paragraph}
          <p>{#each paragraph.replaceAll('\\.', '.').split('**') as part, i}{#if i % 2}<strong>{part}</strong>{:else}{part}{/if}{/each}</p>
        {/each}
      </details>
    {:else if busy}<p>Connecting…</p>
    {:else}<button onclick={() => manage()}>Retry</button>{/if}
  </section>
  {#if prompt}
    <div class="wc-actions">
      <button disabled={busy} onclick={() => decide(false)}>Decline</button>
      <button class="wc-primary" disabled={busy || (passwordRequired && prompt.type==='request' && !!prompt.review && !password)}
        onclick={() => decide(true)}>{busy ? 'Please wait…' : prompt.type==='proposal' ? 'Connect' : prompt.target ? 'Switch' : prompt.review?.summary.fee ? 'Confirm' : 'Sign'}</button>
    </div>
  {/if}
</dialog>

<style>
  dialog.wc-sheet { position:fixed; inset:0; margin:auto; padding:0; width:min(440px, calc(100vw - 24px)); max-width:none; max-height:calc(100% - 52px - env(safe-area-inset-top) - env(safe-area-inset-bottom)); overflow:hidden;
    background:#181b21; border:1px solid #ffffff20; color:#f4f6fb; border-radius:22px; box-shadow:0 18px 60px #0006; font: 15px/1.45 system-ui,sans-serif; text-align:left; color-scheme:dark; }
  dialog.wc-sheet[open] { display:flex; flex-direction:column; }
  .wc-sheet::backdrop { background:#060a14a8; backdrop-filter:blur(6px); }
  .wc-sheet :is(.wc-titlebar,.wc-actions,.wc-row) { display:flex; align-items:center; gap:10px; flex-shrink:0; }
  .wc-sheet .wc-titlebar :global(svg:first-child) { color:#439cff; }
  .wc-sheet .wc-titlebar { padding:16px 20px; border-bottom:1px solid #ffffff12; font-size:17px; }
  .wc-sheet section { display:block; overflow:auto; padding:20px; overflow-wrap:anywhere; overscroll-behavior:contain; }
  .wc-sheet .wc-actions { padding:14px 20px; border-top:1px solid #ffffff18; }
  .wc-sheet h2 { font:bold 19px/1.25 system-ui; margin:22px 0 10px; letter-spacing:-.4px; }
  .wc-sheet h2:first-child { margin-top:0; }
  .wc-sheet p { color:#c6ceda; font-size:14px; line-height:1.5; margin:8px 0 14px; }
  .wc-sheet small { display:block; color:#a9b7ca; font-size:13px; margin:12px 0 4px; }
  .wc-license summary { display:flex; align-items:center; gap:9px; padding:0 13px; min-height:44px; border-radius:13px; cursor:pointer; background:#222832; border:1px solid #ffffff16; color:#d8e4f5; font:550 14px/1.3 system-ui; }
  .wc-license summary::-webkit-details-marker { display:none; }
  .wc-license summary:is(:hover,:focus-visible) { background:#303743; }
  .wc-license summary :global(svg:first-child) { color:#65afff; }
  .wc-license summary :global(svg:last-child) { margin-left:auto; color:#a9b7ca; }
  .wc-license[open] summary :global(svg:last-child) { transform:rotate(180deg); }
  .wc-sheet .wc-license p { font-size:13px; user-select:text; }
  .wc-license strong { color:#f4f6fb; }
  .wc-sheet :is(pre,code) { display:block; color:#edf2fb; font:13px/1.5 ui-monospace,monospace; white-space:pre-wrap; overflow-wrap:anywhere; user-select:text; direction:ltr; }
  .wc-sheet pre,.wc-sheet .wc-warning,.wc-sheet article { background:#101319; border-radius:12px; padding:12px; margin:10px 0; }
  .wc-sheet .wc-warning { color:#ffce8b; background:#fba82914; }
  .wc-sheet .wc-domain { font-size:17px; }
  .wc-sheet button,.wc-sheet input:not([hidden]) { display:flex; justify-content:center; align-items:center; gap:8px; min-width:0; width:100%; box-sizing:border-box; border:0; border-radius:13px; background:#303743; color:inherit; padding:11px 14px; min-height:44px; font:600 14px/1.3 system-ui; cursor:pointer; }
  .wc-sheet input:not([hidden]) { background:#0d1118; font:16px system-ui; cursor:text; }
  .wc-sheet button:disabled { opacity:.45; cursor:default; }
  .wc-sheet button.wc-primary { background:#439cff; color:#061427; }
  .wc-sheet button.wc-close { margin-left:auto; border-radius:50%; padding:0; width:32px; min-height:32px; }
  .wc-sheet .wc-row,.wc-sheet article button,.wc-sheet input+button { margin-top:10px; }
  .wc-sheet .wc-row input { flex:1 1 0; }
  .wc-sheet .wc-row button { flex:none; width:auto; white-space:nowrap; margin:0; }
</style>
