<script lang="ts">
  import { onMount, tick, type Snippet } from 'svelte';
  import type { IWalletKit } from '@reown/walletkit';
  import type { SessionTypes, PendingRequestTypes, ProposalTypes } from '@walletconnect/types';
  import type { Catalog, DappRequest, Review } from '../../services/portfolio.ts';
  import { scanImage } from '../home/qr.ts';
  import { checks, connect, links, macLinks, subscribe, payId } from './client.ts';
  import type { ProfileChallenge } from '../../services/management.ts';
  import { checkLinkSite, nativeLink, sameLink, linkMethod, authorized, expired, namespaces, nativeChallenge, nativePayment, orienChain, pairing, paymentMethod, requestsEvm, requestsOrien, sessionChains, sessionMatches, signInMethod, site, switchTarget, unsupported, requestsSolana, solanaChain, solanaResult, type SolanaAnswer } from './protocol.ts';
  import ConnectMark from './Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { callDetails, say } from './copy.ts';
  import Pay from './Pay.svelte';
  import { payLink, readCode } from './pay.ts';
  import Connections from './Connections.svelte';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import X from '@lucide/svelte/icons/x';

  let { walletName, navigate, exit, request, mobile = false, scan, current, passwordRequired = false, wallets, switchWallet }: {
    walletName?: string;
    navigate: () => void;
    exit?: () => void;
    request: <T>(data: DappRequest, password?: string) => Promise<T>;
    current: () => boolean;
    mobile?: boolean;
    scan?: () => Promise<string | null>;
    passwordRequired?: boolean;
    wallets?: { address: string; name: string; icon?: string }[];
    switchWallet?: (address: string) => void | Promise<void>;
  } = $props();

  const words = display();
  const { t, tr, format, join } = words;
  type Session = SessionTypes.Struct;
  type Pending = PendingRequestTypes.Struct;
  type Proposal = ProposalTypes.Struct;
  type Prepared = Review & { details: string };
  type SignIn = { id: number; origin: string; account: string; nonce: string };
  type OrnPayment = { id: number; origin: string; account: string; to: string; amount: string; fee: string; total: string; sequence: string };
  type Prompt = ReturnType<typeof site> & { expires: number; address: string } & (
    { type: 'proposal'; proposal: Proposal; approved: SessionTypes.Namespaces } |
    { type: 'request'; item: Pending; network: string; binding: string; link?: {id:number; challenge:ProfileChallenge}; signIn?: SignIn; payment?: OrnPayment; review?: Prepared; target?: number }
  );

  const enabled = 'orien.walletconnect.enabled';
  const reason = { code: 5000, message: 'User rejected the request.' };
  let kit = $state.raw<IWalletKit>();
  let dialog: HTMLDialogElement;
  let checkout = $state('');
  let pay = $state<Pay>();
  let managing = $state(false);
  let uri = $state('');
  let password = $state('');
  let open = $state(false); // Only incoming requests enter the browser's top layer.
  let busy = $state(false);
  let error = $state('');
  let note = $state('');
  let sessions = $state.raw<Session[]>([]);
  let catalog = $state.raw<Catalog>();
  let address = $derived(catalog?.addresses?.evm ?? '');
  let orien = $derived(catalog?.orien ?? '');
  let solana = $derived(catalog?.addresses?.solana ?? '');
  let prompt = $state.raw<Prompt>();
  let alive = false;
  let timer: ReturnType<typeof setTimeout>;
  const chainName = (chain: string) => chain === orienChain ? 'ORIEN' : chain === solanaChain ? 'Solana' : catalog?.networks.find(n => 'eip155:' + n.chain === chain)?.name ?? chain;
  const evmPermissions: Record<string, string> = {
    personal_sign: 'Sign messages', eth_signTypedData_v4: 'Sign typed data',
    eth_sendTransaction: 'Send transactions', wallet_switchEthereumChain: 'Switch networks',
  };
  const solanaPermissions: Record<string, string> = {
    solana_signMessage: 'Sign messages', solana_signTransaction: 'Sign transactions', solana_signAndSendTransaction: 'Send transactions',
  };
  // Whose account a website's request on this network is for.
  const accountOn = (chain: string) => chain === orienChain ? orien : chain === solanaChain ? solana : address;
  const accountOf = (p: Prompt) => p.type === 'proposal'
    ? p.approved.orien ? orien : p.approved.eip155 ? address : solana : accountOn(p.item.params.chainId);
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
    if (pay) return pay.back();
    if (!open || !dialog.open) return false;
    if (!busy) {
      if (prompt) void decide(false);
      else { dialog.close(); open = false; password = error = note = ''; }
    }
    return true;
  }
  // Never load remote icons inside the wallet webview. Only established
  // sessions reach the native same-origin image loader.
  const icons = new Map<string, Promise<string | null>>();
  function icon(session: Session) {
    const peer = session.peer.metadata;
    const origin = new URL(peer.url).origin;
    let result = icons.get(origin);
    if (!result) {
      if (icons.size >= 64) icons.delete(icons.keys().next().value!);
      result = request<string | null>({
        kind: 'dapp_icon', origin, icons: Array.isArray(peer.icons) ? peer.icons.slice(0, 6).filter(value => typeof value === 'string' && value.length <= 1024) : [],
      }).catch(() => null);
      icons.set(origin, result);
    }
    return result;
  }
  function connected(client: IWalletKit) {
    return Object.values(client.getActiveSessions()).filter(session =>
      sessionMatches(session.namespaces, orien, address, solana));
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
    error = note = '';
    try { valid(); await fn(); }
    catch (e) { if (alive && current()) failed(e); }
    finally { busy = false; if (alive) setTimeout(refresh, 0); }
  }
  export function manage(link = '') {
    if (!alive) { void tick().then(() => { if (alive) manage(link); }); return; }
    if (!current() || open || checkout) return;
    managing = true;
    navigate();
    if (busy) return;
    note = '';
    uri = '';
    void run(async () => {
      if (link) uri = payLink(link) ?? pairing(link);
      await init();
    });
  }
  // The listener outlives the page. The workspace renders this snippet in
  // its regular navigation slot without restarting the relay on tab changes.
  export function page() { return management; }
  export function leave() {
    managing = false;
    uri = '';
    if (!open) error = note = '';
  }
  function visit() {
    if (!managing) {
      managing = true;
      if (!busy && !open) void run(init);
    }
    return leave;
  }
  async function pair(input: string, payOnly = false) {
    const code = readCode(input, payOnly);
    if ('pay' in code) {
      if (!payId || !kit?.pay) throw 'WalletConnect Pay is not enabled in this build.';
      if (!address || !managing) throw 'Verify your account before paying.';
      uri = '';
      checkout = code.pay;
      return;
    }
    await init();
    uri = '';
    clearTimeout(timer);
    note = 'Waiting for the app to request a connection…';
    await kit!.pair({ uri: code.pair });
    timer = setTimeout(() => {
      if (!prompt && note.startsWith('Waiting')) note = 'No request received. Try a fresh link from the app.';
    }, 45000);
  }
  function scanCode(payOnly: boolean, image?: File) {
    void run(async () => {
      const result = image ? await scanImage(image) : await scan?.();
      valid();
      if (!managing) return;
      if (image && !result) throw 'No WalletConnect QR code found in this image.';
      if (result) await pair(result, payOnly);
    });
  }
  function disconnect(topic: string) {
    void run(async () => {
      const session = kit && connected(kit).find(session => session.topic === topic);
      if (!kit || !session) throw expired;
      await kit.disconnectSession({ topic, reason: { code: 6000, message: 'User disconnected.' } });
      note = session.namespaces.eip155 ? 'Disconnected. Existing token approvals remain on-chain.' : 'Disconnected.';
    });
  }
  // The desktop password sheet is rendered in the same window. A modal
  // dialog in the browser's top layer would make that sheet inert.
  async function authenticate<T>(data: DappRequest, pass: string) {
    dialog.close();
    try {
      return await request<T>(data, pass);
    } finally {
      if (open && alive && current()) show();
    }
  }
  async function unlock(pass = password) {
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
    if (!session || !sessionMatches(session.namespaces, orien, address, solana)) throw expired;
    authorized(session, account, item.params.chainId, item.params.request.method);
    return site(session!.peer.metadata.url, item.verifyContext);
  }

  // Record a consumed request before invoking a signer. If broadcasting succeeds
  // and the relay reply is lost, never sign that request again after restart.
  const usedKey = 'orien.walletconnect.consumed';
  function consumed(binding: string, until?: number) {
    const entries: Record<string,number> = JSON.parse(localStorage.getItem(usedKey) || '{}');
    if (entries[binding]) throw 'This request was already handled. Request a fresh one from the app.';
    if (until) {
      for (const [id, time] of Object.entries(entries)) if (time * 1000 < Date.now()) delete entries[id];
      entries[binding] = until;
      localStorage.setItem(usedKey, JSON.stringify(entries));
    }
  }
  let stalled = '';
  function refresh() {
    if (!alive || !current() || !kit || busy || checkout || document.hidden) return;
    sessions = connected(kit);
    if (prompt) {
      if (active(prompt)) return;
      const old = prompt;
      prompt = undefined;
      password = '';
      if (!error) failed(expired);
      if (old.type === 'request' && kit.getPendingSessionRequests().some(r => r.id === old.item.id && r.topic === old.item.topic)) {
        stalled = 'r' + old.item.topic + ':' + old.item.id;
        void respond(old.item, null, expired).catch(() => {});
        return;
      }
    }
    const proposal = Object.values(kit.getPendingSessionProposals())[0];
    const item = kit.getPendingSessionRequests()[0];
    if (!proposal && !item) return;
    const key = proposal ? 'p'+proposal.id : 'r'+item!.topic+':'+item!.id;
    if (stalled === key) return;
    show();
    note = '';
    if (!catalog) return;
    const native = proposal ? !!orien && requestsOrien(proposal) : item?.params.chainId === orienChain;
    if ((proposal ? requestsEvm(proposal) || requestsSolana(proposal) : !native) && !address) return;
    const account = accountOn(item?.params.chainId ?? '');
    const chains = catalog.networks;
    void run(async () => {
      try {
        if (proposal) {
          if (proposal.expiryTimestamp * 1000 <= Date.now()) throw expired;
          const verified = checks.get(proposal.id);
          if (!verified) throw 'Reconnect using a fresh QR code to verify the website.';
          const peer = site(proposal.proposer.metadata.url, verified);
          const approved = namespaces(proposal, chains, address, orien, solana);
          if (approved.orien?.methods.includes(linkMethod)) checkLinkSite(peer);
          prompt = { ...peer, type: 'proposal', address: approved.orien ? orien : approved.eip155 ? address : solana, approved, proposal, expires: proposal.expiryTimestamp };
        } else if (item) {
          const peer = validate(item, account);
          const { chainId, request: rpc } = item.params;
          const binding = item.topic + ':' + item.id;
          const net = chains.find(n => n.chain > 0 && chainId === 'eip155:' + n.chain);
          const sol = chainId === solanaChain;
          if (!native && !sol && !net) throw unsupported;
          consumed(binding);
          const expires = Math.min(kit!.getActiveSessions()[item.topic]!.expiry,
            rpc.expiryTimestamp ?? Math.floor(Date.now()/1000) + 300, Math.floor(Date.now()/1000) + 120);
          if (!Number.isSafeInteger(expires) || expires * 1000 <= Date.now()) throw expired;
          if (native && rpc.method === linkMethod) {
            const challenge = nativeLink(rpc.params, account, peer);
            const until = Math.min(expires, challenge.expires);
            const link = await request<{id:number;challenge:ProfileChallenge}>({
              kind:'orien_link_review', call:{challenge,origin:peer.origin,binding,expires:until}
            });
            valid();
            if (!sameLink(link.challenge, challenge) || until * 1000 <= Date.now()) throw expired;
            prompt = { ...peer, type:'request', network:'ORIEN', address:account, item, binding, link, expires:until };
          } else if (native && rpc.method === paymentMethod) {
            const details = nativePayment(rpc.params, account, peer);
            note = 'Checking ORN balance and fee…';
            const payment = await request<OrnPayment>({ kind:'orien_payment_review', call:{ ...details, binding, expires } });
            valid();
            if (payment.origin !== peer.origin || payment.account !== account || payment.to !== details.to ||
                payment.amount !== details.amount || expires * 1000 <= Date.now()) throw expired;
            prompt = { ...peer, type:'request', network:'ORIEN', address:account, item, binding, payment, expires };
          } else if (native) {
            const challenge = nativeChallenge(rpc.params, account, peer);
            const signIn = await request<SignIn>({ kind:'orien_review', call:{ ...challenge, binding, expires } });
            valid();
            if (signIn.origin !== peer.origin || signIn.account !== account || signIn.nonce !== challenge.nonce) throw expired;
            prompt = { ...peer, type:'request', network:'Orien', address:account, item, binding, signIn, expires };
          } else if (sol) {
            note = 'Checking the request…';
            const review = await request<Prepared>({ kind:'solana_dapp_review', call:{
              method: rpc.method, origin: peer.origin, params: rpc.params, account, binding, expires,
            }});
            valid();
            prompt = { ...peer, type:'request', network:'Solana', address:account, item, binding, review, expires };
          } else if (net) {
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
      if (!active(p) || p.address !== accountOf(p)) throw expired;
      if (p.type === 'proposal') {
        const id = p.proposal.id;
        if (approve && !sessionMatches(p.approved, orien, address, solana)) throw expired;
        if (approve) await kit!.approveSession({id, namespaces:p.approved});
        else await kit!.rejectSession({id,reason});
        checks.delete(id);
      } else if (!approve) await respond(p.item,null,reason.message);
      else {
        const peer = validate(p.item,p.address);
        if (p.link) {
          const rpc = p.item.params.request;
          const challenge = nativeLink(rpc.params, p.address, peer);
          if (rpc.method !== linkMethod || !sameLink(challenge, p.link.challenge)) throw expired;
          consumed(p.binding, kit!.getActiveSessions()[p.item.topic]!.expiry);
          try {
            const result = await authenticate<{challenge:ProfileChallenge; proof:unknown; signature:string}>(
              {kind:'orien_link_approve',id:p.link.id,binding:p.binding}, pass);
            valid();
            if (!active(p) || !sameLink(result.challenge, challenge) || !result.signature || !result.proof) throw expired;
            checkLinkSite(validate(p.item, p.address));
            await respond(p.item, result);
          } catch (e) {
            if (active(p)) await respond(p.item,null,'Profile link cancelled or expired.').catch(() => {});
            prompt = undefined;
            throw e;
          }
        } else if (p.payment) {
          const rpc = p.item.params.request;
          const details = nativePayment(rpc.params, p.address, peer);
          if (rpc.method !== paymentMethod || peer.origin !== p.payment.origin ||
              details.to !== p.payment.to || details.amount !== p.payment.amount) throw expired;
          consumed(p.binding, kit!.getActiveSessions()[p.item.topic]!.expiry);
          const warning = 'Payment status unknown. Check Activity before trying again.';
          let result;
          try {
            result = await authenticate<{reference:string}>(
              {kind:'orien_payment_approve',id:p.payment.id,binding:p.binding}, pass);
          } catch (e) {
            prompt = undefined;
            if (active(p)) await respond(p.item, null, 'Payment cancelled or unconfirmed.').catch(() => {});
            throw e === 'Payment approval cancelled.' ? e : warning;
          }
          prompt = undefined;
          valid();
          if (!active(p) || result.reference !== p.address + '/' + p.payment.sequence) throw warning;
          const currentPeer = validate(p.item, p.address);
          if (!currentPeer.verified || currentPeer.origin !== p.payment.origin) throw warning;
          try { await respond(p.item, {reference: result.reference}); }
          catch { throw 'Payment final. The app did not receive the receipt. Check Activity.'; }
        } else if (p.signIn) {
          const challenge = nativeChallenge(p.item.params.request.params, p.address, peer);
          if (challenge.origin !== p.signIn.origin || challenge.nonce !== p.signIn.nonce) throw expired;
          consumed(p.binding, kit!.getActiveSessions()[p.item.topic]!.expiry);
          try {
            const result = await authenticate<{address:string;proof:string}>(
              {kind:'orien_approve',id:p.signIn.id,binding:p.binding}, pass);
            valid();
            if (!active(p) || result.address !== p.address || !result.proof) throw expired;
            const currentPeer = validate(p.item,p.address);
            if (!currentPeer.verified || currentPeer.origin !== p.signIn.origin) throw expired;
            await respond(p.item, { address: result.address, proof: result.proof });
          } catch (e) {
            if (active(p)) await respond(p.item,null,'Sign-in cancelled or expired.').catch(() => {});
            prompt = undefined;
            throw e;
          }
        } else if (p.target) {
          if (kit!.getActiveSessions()[p.item.topic]?.namespaces.eip155?.events.includes('chainChanged'))
            await kit!.emitSessionEvent({topic:p.item.topic,chainId:p.item.params.chainId,
            event:{name:'chainChanged',data:p.target}});
          await respond(p.item,null);
        } else if (p.review) {
          consumed(p.binding,kit!.getActiveSessions()[p.item.topic]!.expiry);
          let result;
          try {
            const onSolana = p.item.params.chainId === solanaChain;
            const answer = await authenticate<string | {hash:string;status:string}>({kind:onSolana ? 'solana_dapp_approve' : 'dapp_approve',id:p.review.id,binding:p.binding},pass);
            valid();
            if (onSolana) result = solanaResult(p.item.params.request.method, answer as SolanaAnswer);
            else if (typeof answer === 'string') result = answer;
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
      dialog.close();
      open = false;
      uri = '';
      if (managing) {
        note = approve ? (p.type === 'proposal' ? 'Connected. Return to the app.' : 'Approved. Return to the app.') : 'Request declined.';
        clearTimeout(timer);
        timer = setTimeout(() => { if (!open && !busy) note = ''; }, 4500);
      }
    });
  }

  onMount(() => {
    alive = true;
    const stop = subscribe(refresh);
    const unlisten = mobile ? links(manage) : macLinks(manage);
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

{#snippet management(menu?: Snippet, banner?: Snippet<[boolean?, boolean?]>)}
  <Connections {menu} {banner} {mobile} {walletName} legacy={!!exit} {visit}
    {address} {orien} {solana} {wallets} {switchWallet} {sessions} {icon} {chainName} ready={!!catalog && !!kit} {busy}
    error={open ? '' : error} note={open ? '' : note} {passwordRequired}
    verify={pass => run(() => unlock(pass))} retry={() => run(init)}
    canPay={!!address && !!payId && !!kit?.pay} proposing={prompt?.type === 'proposal' || !!checkout} camera={!!scan} {scanCode} bind:uri submit={payOnly => run(() => pair(uri, payOnly))} {disconnect}/>
{/snippet}

{#if exit}
  <section class="screen" id="walletconnect" data-no-i18n hidden>
    <div class="topline"><button class="back" aria-label={t('Back')} onclick={exit}><ChevronLeft size={20}/></button>
      <ConnectMark size={23}/><h2>WalletConnect</h2>
    </div>
    {#if managing}{@render management()}{/if}
  </section>
{/if}

{#if checkout && kit && catalog && address}
  <Pay bind:this={pay} gateway={kit.pay} link={checkout} networks={catalog.networks} account={address} {solana}
    {current} {request} {passwordRequired} {consumed} close={() => { checkout = ''; void tick().then(refresh); }}/>
{/if}

<dialog bind:this={dialog} class="wc-sheet" aria-label="WalletConnect" data-no-i18n
  oncancel={event => { event.preventDefault(); back(); }}>
  <div class="wc-titlebar">
    <ConnectMark size={24}/>
    <strong>WalletConnect</strong>
    {#if !prompt}<button class="wc-close" aria-label={t('Close')} disabled={busy} onclick={back}><X size={19}/></button>{/if}
  </div>
  <section>
    {#if error}<p class="wc-warning" role="alert">{say(error, words)}</p>{/if}
    {#if note}<p role="status">{say(note, words)}</p>{/if}
    {#if prompt}
      <h2>{prompt.type === 'proposal' ? t('Connect to this app?') : prompt.link ? format('Link wallet to {0}?', '@' + prompt.link.challenge.name) : prompt.payment ? t('Review ORN payment') : prompt.signIn ? t('Sign in with Orien?') : prompt.target ? t('Switch network?') : prompt.review?.summary.fee ? t('Review transaction') : t('Review signature')}</h2>
      <strong class="wc-domain">{prompt.origin}</strong>
      {#if prompt.verified}<small>{t('Domain matched by WalletConnect Verify')}</small>
      {:else}<p class="wc-warning">{t('Unverified website. Only continue if you recognize this exact domain.')}</p>{/if}
      {#if prompt.type === 'proposal'}
        {#if walletName}<small>{t('Wallet')}</small><p><bdi>{walletName}</bdi></p>{/if}
        {#if prompt.approved.solana && (prompt.approved.orien || prompt.approved.eip155)}
          <p class="wc-warning">{t('This website will know these addresses belong to you.')}</p>
        {:else if prompt.approved.orien && prompt.approved.eip155}
          <p class="wc-warning">{t('This website will know both addresses belong to you.')}</p>
        {/if}
        <small>{t('Requested networks')}</small><p>{sessionChains(prompt.approved).map(chainName).join(' · ')}</p>
        {#if prompt.approved.orien}
          <small>{t('ORIEN account')}</small><code>{orien}</code>
          {#if prompt.approved.orien.methods.includes(linkMethod)}
            <p>{t('You’ll review the username before publishing your receiving addresses.')}</p>
          {/if}
          <p>{join(t('This app can see your ORIEN address.'), prompt.approved.orien.methods.includes(signInMethod) && t('It can request sign-ins.'),
            prompt.approved.orien.methods.includes(paymentMethod) ? t('It can request ORN payments.') : t('It cannot request ORN payments.'))}</p>
        {/if}
        {#if prompt.approved.solana}
          <small>{t('Solana account')}</small><code>{solana}</code>
          <small>{t('Solana permissions')}</small><p>{prompt.approved.solana.methods.map(m => tr(solanaPermissions[m] ?? m)).join(' · ') || t('View account')}</p>
        {/if}
        {#if prompt.approved.eip155}
          <small>{t('EVM account')}</small><code>{address}</code>
          <small>{t('EVM permissions')}</small><p>{prompt.approved.eip155.methods.map(m => tr(evmPermissions[m] ?? m)).join(' · ') || t('View account')}</p>
        {/if}
        <p>{t('Each sign-in, signature or payment requires your approval.')}</p>
      {:else if prompt.payment}
        <strong class="wc-amount">{prompt.payment.amount} ORN</strong>
        <small>{t('To')}</small><code>{prompt.payment.to}</code>
        <small>{t('From')}</small><code>{prompt.address}</code>
        <div class="wc-cost"><span>{t('Network fee')}</span><span>{prompt.payment.fee} ORN</span></div>
        <div class="wc-cost"><strong>{t('Total')}</strong><strong>{prompt.payment.total} ORN</strong></div>
        <p class="wc-warning">{t('Check the recipient. Sending ORN cannot be undone.')}</p>
        {#if passwordRequired}<input type="password" autocomplete="off" placeholder={t('Wallet password')} aria-label={t('Wallet password')} bind:value={password}/>{/if}
      {:else if prompt.link}
        <small>{walletName || t('ORIEN wallet')}</small><code>{prompt.address}</code>
        {@const [before, after] = t('Your wallet name and your ORN, Solana, Bitcoin and shared EVM addresses will be public under {0}. Anyone can look up their balances.').split('{0}')}
        <p>{before}<strong>@{prompt.link.challenge.name}</strong>{after}</p>
        <p>{t('Linking is free. No ORN will be sent.')}</p>
        {#if passwordRequired}<input type="password" autocomplete="off" placeholder={t('Wallet password')} aria-label={t('Wallet password')} bind:value={password}/>{/if}
      {:else if prompt.signIn}
        <small>{t('Account')}</small><code>{prompt.address}</code>
        <p>{t('Prove you own this Orien address to the website above. No ORN will move.')}</p>
        <small>{t('One-time challenge')}</small><code>{prompt.signIn.nonce}</code>
        {#if passwordRequired}<input type="password" autocomplete="off" placeholder={t('Wallet password')} aria-label={t('Wallet password')} bind:value={password}/>{/if}
      {:else if prompt.target}
        <small>{t('Account')}</small><code>{prompt.address}</code>
        <p>{prompt.network} → {chainName('eip155:'+prompt.target)}</p>
      {:else if prompt.review}
        <small>{t('Account')}</small><code>{prompt.address}</code>
        <small>{prompt.network} · {prompt.item.params.request.method}</small>
        {#if !prompt.review.summary.fee}
          <p class="wc-warning">{t('Signatures can grant access to assets, including future transfers. Check every field.')}</p>
        {/if}
        <pre>{prompt.review.summary.fee ? callDetails(prompt.review.details, words) : prompt.review.details}</pre>
        {#if prompt.review.summary.fee}
          <small>{prompt.review.summary.estimate ? t('Estimated fee') : t('Maximum fee')}</small>
          <strong>{prompt.review.summary.fee}</strong>
        {/if}
        {#if passwordRequired}<input type="password" autocomplete="off" placeholder={t('Wallet password')} aria-label={t('Wallet password')} bind:value={password}/>{/if}
      {/if}
    {:else if catalog && !catalog.addresses && !error && !busy}
      <h2>{t('Addresses locked on this device')}</h2>
      <p>{t('Unlock once to show balances, activity and receiving addresses for every network. No funds move.')}</p>
      {#if passwordRequired}<input type="password" autocomplete="off" placeholder={t('Wallet password')} aria-label={t('Wallet password')} bind:value={password}/>{/if}
      <button class="wc-primary" disabled={busy} onclick={() => run(() => unlock())}>{t('Unlock addresses')}</button>
    {:else if !error && !note}<p>{t('Checking the request…')}</p>{/if}
  </section>
  {#if prompt}
    <div class="wc-actions">
      <button disabled={busy} onclick={() => decide(false)}>{t('Decline')}</button>
      <button class="wc-primary" disabled={busy || (passwordRequired && prompt.type==='request' && !!(prompt.review || prompt.signIn || prompt.payment || prompt.link) && !password)}
        onclick={() => decide(true)}>{busy ? t('Please wait…') : prompt.type==='proposal' ? t('Connect') : prompt.link ? t('Link wallet') : prompt.payment ? t('Send ORN') : prompt.signIn ? t('Sign in') : prompt.target ? t('Switch') : prompt.review?.summary.fee ? t('Confirm') : t('Sign')}</button>
    </div>
  {/if}
</dialog>

<style>
  dialog.wc-sheet { position:fixed; inset:0; margin:auto; padding:0; width:min(440px, calc(100vw - 24px)); max-width:none; max-height:calc(100% - 52px - env(safe-area-inset-top) - env(safe-area-inset-bottom)); overflow:hidden;
    background:var(--ground); border:1px solid var(--line); color:var(--ink); border-radius:22px; box-shadow:0 18px 60px #0006; font: 15px/1.45 system-ui,sans-serif; text-align:left; }
  dialog.wc-sheet[open] { display:flex; flex-direction:column; }
  .wc-sheet::backdrop { background:#060a14a8; backdrop-filter:blur(6px); }
  #walletconnect .topline { gap:9px; }
  #walletconnect .topline :global(> svg) { color:#439cff; }
  .wc-sheet :is(.wc-titlebar,.wc-actions) { display:flex; align-items:center; gap:10px; flex-shrink:0; }
  .wc-sheet .wc-titlebar :global(svg:first-child) { color:#439cff; }
  .wc-sheet .wc-titlebar { padding:16px 20px; border-bottom:1px solid var(--line); font-size:17px; }
  .wc-sheet section { display:block; overflow:auto; padding:20px; overflow-wrap:anywhere; overscroll-behavior:contain; }
  .wc-sheet .wc-actions { padding:14px 20px; border-top:1px solid var(--line); }
  .wc-sheet h2 { font:bold 19px/1.25 system-ui; margin:22px 0 10px; letter-spacing:-.4px; }
  .wc-sheet h2:first-child { margin-top:0; }
  .wc-sheet p { color:var(--dim); font-size:14px; line-height:1.5; margin:8px 0 14px; }
  .wc-sheet small { display:block; color:var(--dim); font-size:13px; margin:12px 0 4px; }
  .wc-sheet :is(pre,code) { display:block; color:var(--ink); font:13px/1.5 ui-monospace,monospace; white-space:pre-wrap; overflow-wrap:anywhere; user-select:text; -webkit-user-select:text; direction:ltr; }
  .wc-sheet pre,.wc-sheet .wc-warning { background:var(--ground-deep); border-radius:12px; padding:12px; margin:10px 0; }
  .wc-sheet .wc-warning { color:var(--ink); background:#fba8291f; border-left:3px solid #e39732; }
  .wc-sheet .wc-amount { display:block; margin:18px 0; font-size:24px; font-variant-numeric:tabular-nums; }
  .wc-sheet .wc-cost { display:flex; justify-content:space-between; gap:12px; margin:14px 0; font-size:14px; font-variant-numeric:tabular-nums; }
  .wc-sheet .wc-domain { font-size:17px; }
  .wc-sheet button,.wc-sheet input:not([hidden]) { display:flex; justify-content:center; align-items:center; gap:8px; min-width:0; width:100%; box-sizing:border-box; border:0; border-radius:13px; background:var(--surface-hover); color:inherit; padding:11px 14px; min-height:44px; font:600 14px/1.3 system-ui; cursor:pointer; }
  .wc-sheet input:not([hidden]) { background:var(--field,var(--ground-deep)); font:16px system-ui; cursor:text; }
  .wc-sheet button:disabled { opacity:.45; cursor:default; }
  .wc-sheet button.wc-primary { background:#439cff; color:#061427; }
  .wc-sheet button.wc-close { margin-left:auto; border-radius:50%; padding:0; width:32px; min-height:32px; }
  .wc-sheet input+button { margin-top:10px; }
</style>
