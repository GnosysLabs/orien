<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import Mail from '@lucide/svelte/icons/mail';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import X from '@lucide/svelte/icons/x';
  import Mark from '../../components/Mark.svelte';
  import PersonalSeal from './PersonalSeal.svelte';
  import { initial, type Design } from './personal.ts';
  import { region, type Journal, type StampChange } from './exchange.ts';
  import { problem, type CommunityClient, type Person } from '../../services/community.ts';

  type Member = Pick<Person, 'id' | 'name'>;
  let { viewer, name, client, personal, journal, partner, close, sync, writing, failure, revisit }: {
    viewer: number; name: string; client: CommunityClient; personal?: Design; journal?: Journal; partner?: Member;
    close(): void; sync(change?: StampChange): Promise<Journal | undefined>; failure: string; writing: boolean;
    revisit(index: number, fresh?: boolean): void;
  } = $props();
  const id = $props.id();
  let target = $state.raw<Member | undefined>(untrack(() => partner));
  const pending = $derived(journal?.requests.find(r => r.other === target?.id));
  const requests = $derived(journal?.requests ?? []);
  const incoming = $derived(requests.filter(r => r.incoming));
  const sent = $derived(requests.filter(r => !r.incoming));
  const previous = $derived(journal?.history.map(r => r.theirs.key).lastIndexOf('member:' + target?.id) ?? -1);
  const last = $derived(journal?.history[previous]);
  const again = $derived(last ? last.time + 365 * 86400000 : 0);
  const locked = $derived(again > (journal?.now ?? 0));
  const mine = $derived({ name, design: personal ?? initial, note: '' });
  const first = $derived(pending?.offer ?? mine);
  const second = $derived(pending?.incoming ? mine : undefined);
  const who = $derived(pending?.name ?? target?.name);
  let note = $state('');
  let username = $state('');
  let looking = $state(false);
  let feedback = $state('');
  let confirmOff = $state(false);
  const date = (time: number) => new Date(time).toLocaleDateString('en-GB', {day:'numeric', month:'short', year:'numeric'});
  function select(member?: Member) {
    target = member;
    note = username = feedback = '';
    confirmOff = false;
  }
  async function find(e: SubmitEvent) {
    e.preventDefault();
    if (looking || writing) return;
    const handle = username.trim().replace(/^@/, '');
    if (!/^[a-zA-Z0-9_]{1,20}$/.test(handle)) {
      feedback = 'Enter an Orien username.';
      return;
    }
    looking = true;
    feedback = '';
    try {
      const profile = await client.request(viewer, { kind: 'profile', name: handle });
      if (profile.account.id === viewer) feedback = 'Choose another member to exchange with.';
      else if (!profile.account.id || profile.blocked) feedback = 'This member is unavailable.';
      else select(profile.account);
    } catch (err) { feedback = problem(err); }
    finally { looking = false; }
  }
  let disposed = false;
  onMount(() => {
    // Do not replace a draft or a confirmation while the member is writing.
    const check = () => {
      if (!document.hidden && !looking && !writing && !failure && !confirmOff && journal
        && (!target || (pending && !pending.incoming))) void refresh();
    };
    const timer = setInterval(check, 30000);
    window.addEventListener('focus', check);
    return () => {
      disposed = true;
      clearInterval(timer);
      window.removeEventListener('focus', check);
    };
  });
  async function refresh() {
    const old = pending;
    const selected = target;
    const next = await sync();
    if (disposed || !next || selected !== target) return;
    if (old && !next.requests.some(r => r.id === old.id)) {
      const index = next.history.findIndex(r => r.id === old.id);
      if (index >= 0) return revisit(index, true);
      select();
      feedback = 'That request is no longer pending.';
    } else feedback = '';
  }
  async function update(change: StampChange) {
    feedback = '';
    const result = await sync(change);
    if (!result) return;
    if (change.action === 'accept') {
      const index = result.history.findIndex(item => item.id === change.id);
      if (index >= 0) return revisit(index, true);
    }
    if (change.action === 'send') {
      note = '';
      feedback = 'Request sent. You’ll each receive a stamp once accepted.';
    } else {
      select();
      if (change.action === 'decline') feedback = 'Request declined. No stamps were added.';
      if (change.action === 'cancel') feedback = 'Request withdrawn.';
    }
  }
</script>

<div class="exchange">
  <header>
    <div>
      <h2>{pending?.incoming ? 'Stamp request' : pending ? 'Awaiting reply' : 'Exchange stamps'}</h2>
      <p>Private exchange · Orien Network</p>
    </div>
    <button class="icon" disabled={writing || looking} aria-label="Refresh exchanges" onclick={refresh}><Refresh size={16}/></button>
    <button class="icon" disabled={writing} aria-label="Close exchange" onclick={close}><X size={18}/></button>
  </header>
  {#if !journal}
    {#if !failure}<p>Loading your exchanges…</p>{/if}
  {:else if !target}
    <form onsubmit={find}>
      <label for={id}>Start an exchange</label>
      <div class="line">
        <input {id} type="text" maxlength="21" placeholder="@username" autocomplete="off" autocapitalize="none" spellcheck="false" bind:value={username} disabled={looking || writing}/>
        <button class="action primary" disabled={looking || writing || !username.trim()}>{looking ? 'Finding…' : 'Continue'}</button>
      </div>
    </form>
    {#each [incoming, sent] as group, i}
      {#if group.length}
        <section>
          <h3>{i ? 'Sent' : 'Received'} · {group.length}</h3>
          {#each group as r (r.id)}
            <button class="row" disabled={writing || looking} onclick={() => select({id:r.other, name:r.name})}>
              <span class="mini"><PersonalSeal name={r.offer.name} design={r.offer.design}/></span>
              <span><strong>{r.name}</strong><small>Expires {date(r.expires)}</small></span>
              <span>{i ? 'View' : 'Review'}</span>
            </button>
          {/each}
        </section>
      {/if}
    {/each}
    {#if !requests.length}
      <div class="notice"><Mail size={17}/>No pending requests</div>
    {/if}
    {#if journal.history.length}
      <button class="action" disabled={writing || looking} onclick={() => revisit(journal!.history.length - 1)}>View encounters · {journal.history.length}</button>
    {/if}
    <div class="line settings">
      <p>{confirmOff ? 'Turning requests off will close all incoming requests.' : 'Allow incoming stamp requests'}</p>
      {#if confirmOff}<button class="action" disabled={writing} onclick={() => confirmOff = false}>Keep on</button>{/if}
      <button class="action" disabled={writing || looking} onclick={() => {
        if (journal!.enabled && incoming.length && !confirmOff) confirmOff = true;
        else void update({action:'preference', enabled:!journal!.enabled});
      }}>{journal.enabled ? 'Turn off' : 'Turn on'}</button>
    </div>
  {:else if locked && last}
    <p>You exchanged stamps with {who} on {date(last.time)}. You can exchange again on {date(again)}.</p>
    <footer><button class="quiet" onclick={() => select()}>All requests</button>
      <button class="action primary" onclick={() => revisit(previous)}>View encounter</button></footer>
  {:else}
    <div class="notice"><Mail size={17}/><span>{pending?.incoming ? who + ' wants to exchange stamps with you.' : pending ? 'Sent to ' + who : 'For ' + who}</span></div>
    <div class="postal">
      <div class="paper">
        <div class="head">Personal exchange<span></span><Mark size={20}/></div>
        <div class="pair">
          {#each [first, second] as item, i}
            <div class="party">
              {#if item}
                <div class="seal"><PersonalSeal design={item.design} name={item.name} proof/></div>
                <strong>{item.name}</strong>
                <small>{region(item) ?? (item === mine && !personal ? 'Default stamp' : 'Personal stamp')}</small>
              {:else}
                <div class="seal empty"><Mail size={32}/></div>
                <strong>{who}</strong>
                <small>Stamp on acceptance</small>
              {/if}
            </div>
            {#if !i}<div class="swap"><ArrowLeftRight size={20}/></div>{/if}
          {/each}
        </div>
        {#if pending?.offer.note}<div class="dedication" dir="auto">{pending.offer.note}</div>{/if}
      </div>
    </div>
    {#if !pending || pending.incoming}
      <div>
        <label for={id}>{pending ? 'Reply' : 'Dedication'}<span>Optional · {note.length} / 100</span></label>
        <textarea {id} maxlength="100" rows="2" placeholder="Leave a few words for {who}…" bind:value={note} disabled={writing}></textarea>
      </div>
      <p>{pending ? 'Accept to share your stamp and reply with ' + who + '. Expires ' + date(pending.expires) + '.'
        : 'Your stamp and note go to ' + who + '. They’ll need the updated Live wallet to accept within 7 days.'}</p>
    {:else}
      <p>Expires {date(pending.expires)} · You can withdraw your request until it’s accepted.</p>
    {/if}
    <footer>
      <button class="quiet" disabled={writing} onclick={() => select()}>All requests</button>
      {#if pending?.incoming}
        <button class="action" disabled={writing} onclick={() => update({action:'decline', id:pending!.id})}>Decline</button>
        <button class="action primary" disabled={writing} onclick={() => update({action:'accept', id:pending!.id, design:mine.design, note:note.trim()})}>Accept exchange</button>
      {:else if pending}
        <button class="action" disabled={writing} onclick={() => update({action:'cancel', id:pending!.id})}>Withdraw request</button>
        <button class="action primary" disabled={writing} onclick={close}>Done</button>
      {:else}
        <button class="action primary" disabled={writing} onclick={() => update({action:'send', to:target!.id, design:mine.design, note:note.trim()})}>Send request</button>
      {/if}
    </footer>
  {/if}
  {#if failure}
    <p role="alert">{failure}</p>
    <button class="action" disabled={writing} onclick={refresh}>Refresh exchanges</button>
  {:else if writing || feedback}
    <p role="status">{writing ? 'Saving…' : feedback}</p>
  {/if}
</div>

<style>
  .exchange { width:min(628px,100vw - 36px); overflow-y:auto; padding:18px 24px; display:flex; flex-direction:column; gap:11px; }
  .exchange > * { flex:none; }
  header, footer, label, .notice, .line, .head { display:flex; align-items:center; gap:9px; }
  header, label { justify-content:space-between; }
  h2 { font:normal 26px Georgia,serif; letter-spacing:-.5px; }
  p, label span { color:var(--dim); font:12.5px/1.4 system-ui; margin:3px 0 0; overflow-wrap:anywhere; }
  header > div, .settings p { margin-right:auto; }
  .line input { background:var(--surface); padding:9px 12px; color:var(--ink); border:1px solid var(--stroke); border-radius:8px; flex:1; min-width:0; }
  .settings { border-top:1px solid var(--stroke); padding-top:12px; }
  .settings button { flex:none; }
  h3 { font:600 12px system-ui; color:var(--dim); }
  .row { display:flex; align-items:center; width:100%; gap:12px; text-align:left; background:none; color:var(--ink); border-bottom:1px solid var(--stroke); padding:8px 2px; }
  .row > span:last-child { margin-left:auto; font-size:13px; }
  .row small { color:var(--dim); }
  .mini { display:block; width:54px; padding:3px; border-radius:6px; background:#fcf5df; }
  .seal.empty { display:grid; place-items:center; aspect-ratio:1; border:2px dashed #28495a66; border-radius:50%; color:#28506488; }
  p[role] { color:var(--ink); }
  .notice { min-height:31px; overflow-wrap:anywhere; }
  .postal { border-radius:12px; padding:5px; background:repeating-linear-gradient(-52deg,#934634 0 14px,#fcf5df 14px 25px,#275166 25px 39px,#fcf5df 39px 50px); }
  .paper { padding:14px 22px 17px; border-radius:8px; color:#213e50; background:
    repeating-radial-gradient(ellipse at 15% -100%,transparent 0 6px,#42868a21 6.5px 7px),linear-gradient(115deg,#eef1df,#fcf5df 44%,#f6eacf); }
  .head { text-transform:uppercase; letter-spacing:.16em; font:600 11px ui-monospace,monospace; }
  .head span { flex:1; height:3px; border-block:1px solid #42606a77; }
  .pair { display:grid; grid-template-columns:1fr 44px 1fr; align-items:center; margin-top:3px; }
  .party { text-align:center; min-width:0; }
  .seal { width:min(84%, 181px); margin:0 auto 6px; transform:rotate(-8deg); mix-blend-mode:multiply; }
  .party:last-child .seal { transform:rotate(7deg); }
  .party strong { display:block; font:normal 19px Georgia,serif; overflow-wrap:anywhere; }
  small { display:block; color:#54636a; font:12px system-ui; margin-top:2px; }
  .swap { justify-self:center; display:grid; place-items:center; width:38px; aspect-ratio:1; border:1px solid #536d7699; border-radius:50%; }
  .dedication { padding-top:8px; margin-top:10px; border-top:1px dashed #46697888; font:500 23px/1.16 'Orien Caveat',cursive; text-align:center; color:#253e6a; overflow-wrap:anywhere; }
  label { font:500 13px system-ui; margin-bottom:7px; }
  textarea { background:var(--surface); border:1px solid var(--stroke); padding:7px 12px; font:500 22px/1.2 'Orien Caveat',cursive;
    color:var(--ink); border-radius:8px; width:100%; display:block; }
  textarea::placeholder { color:var(--dim); }
  footer { justify-content:end; flex-wrap:wrap; }
  footer button { min-height:36px; }
  .quiet { background:none; color:var(--ink); padding:0; margin-right:auto; font:500 13px system-ui; }
  .primary { background:#f7f0d9; color:#142f38; font-weight:600; }
  .primary:enabled:hover { background:#fff9e9; color:#142f38; }
  .exchange button:focus-visible { outline:2px solid var(--ink); outline-offset:2px; }
  @media(max-width:560px) {
    .exchange { width:100vw; max-width:100%; padding:16px 14px; gap:12px; }
    .paper { padding:11px 10px 15px; }
    .pair { grid-template-columns:1fr 27px 1fr; margin-top:9px; }
    .seal { width:95%; }
    .swap { width:28px; }
    .party strong { font-size:16px; }
    footer { gap:6px; }
    footer .action { padding:0 9px; }
    h2 { font-size:22px; }
  }
</style>
