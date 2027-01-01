<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { onMount, untrack } from 'svelte';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import Mail from '@lucide/svelte/icons/mail';
  import X from '@lucide/svelte/icons/x';
  import Mark from '../../components/Mark.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import Name from '../looks/Name.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import PersonalSeal from './PersonalSeal.svelte';
  import { initial, regionNames, validDesign, type Design } from './personal.ts';
  import { region, type Journal, type StampChange } from './exchange.ts';
  import { problem, type CommunityClient, type Face, type Person } from '../../services/community.ts';

  const { t, format, tr, settings } = display();
  const regions = $derived(regionNames(settings.language));

  type Member = Pick<Person, 'id' | 'name' | 'passportStamp' | 'passportPages'>;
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
  // Search and full profiles already carry the seal. A mini profile or a sent
  // request may only have a name. Ignore a late reply after switching partners.
  let preview = $state.raw<Member>();
  $effect(() => {
    const member = target;
    preview = undefined;
    if (!member || member.passportStamp || member.passportPages || pending?.incoming || locked) return;
    let active = true;
    void client.request(viewer, { kind:'profile', name:member.name }).then(({ account, blocked }) => {
      if (active && !blocked && account.id === member.id) preview = account;
    }).catch(() => { /* The envelope remains available offline. */ });
    return () => { active = false; };
  });
  const otherDesign = $derived(target?.passportStamp ?? (preview?.id === target?.id ? preview?.passportStamp : undefined));
  const second = $derived(pending?.incoming ? mine : target && otherDesign && validDesign(otherDesign)
    ? { name:target.name, design:otherDesign, note:'' } : undefined);
  const who = $derived(pending?.name ?? target?.name);
  let note = $state('');
  let username = $state('');
  const term = $derived(username.trim().replace(/^@/, ''));
  let suggesting = $state(false);
  let matches = $state.raw<Face[]>([]);
  let chosen = $state(0);
  let searchHint = $state('');
  let looking = $state(false);
  let feedback = $state('');
  let confirmOff = $state(false);
  const date = (time: number) => new Date(time).toLocaleDateString(settings.language === 'en' ? 'en-GB' : settings.language, {day:'numeric', month:'short', year:'numeric'});
  function select(member?: Member) {
    target = member;
    note = username = feedback = '';
    suggesting = false;
    confirmOff = false;
  }
  $effect(() => {
    matches = [];
    chosen = 0;
    searchHint = '';
    if (!suggesting || looking || writing || !/^[a-zA-Z0-9_]{2,20}$/.test(term)) return;
    const query = term;
    let active = true;
    const timer = setTimeout(async () => {
      try {
        const { members } = await client.request(viewer, { kind: 'members', term: query });
        if (!active) return;
        const found = members.filter(person => person.name.toLowerCase() !== name.toLowerCase()).slice(0, 6);
        matches = found;
        if (!found.length) searchHint = 'No matching members.';
      } catch {
        if (active) searchHint = 'Suggestions unavailable. Enter a full username to continue.';
      }
    }, 150);
    return () => { active = false; clearTimeout(timer); };
  });
  // The dialog handles Escape on document capture. Dismiss this list first.
  function dismissSuggestions(event: KeyboardEvent) {
    if (event.key !== 'Escape' || event.isComposing || (!matches.length && !searchHint)) return;
    event.stopPropagation();
    event.preventDefault();
    suggesting = false;
  }
  function keys(event: KeyboardEvent) {
    if (!matches.length || event.isComposing) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      chosen = (chosen + (event.key === 'ArrowDown' ? 1 : -1) + matches.length) % matches.length;
    } else if (event.key === 'Tab' && !event.shiftKey) {
      username = matches[chosen]!.name;
      suggesting = false;
    } else return;
    event.preventDefault();
  }
  async function find(handle: string) {
    if (looking || writing) return;
    suggesting = false;
    if (!/^[a-zA-Z0-9_]{1,20}$/.test(handle)) {
      feedback = 'Enter an Orien username.';
      return;
    }
    looking = true;
    feedback = '';
    try {
      const profile = await client.request(viewer, { kind: 'profile', name: handle });
      if (profile.account.id === viewer) feedback = 'Choose another member to swap with.';
      else if (!profile.account.id || profile.blocked) feedback = 'This member is unavailable.';
      else select(profile.account);
    } catch (err) { feedback = problem(err); }
    finally { looking = false; }
  }
  let disposed = false;
  onMount(() => {
    // Retry failed reads, but leave drafts and confirmations alone.
    const check = () => {
      if (!document.hidden && !looking && !writing && !confirmOff
        && (!journal || !target || (pending && !pending.incoming))) void refresh();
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

<svelte:window onkeydowncapture={dismissSuggestions}/>

<div lang={settings.language} class="exchange">
  <header>
    <div>
      <h2>{pending?.incoming ? t('Stamp request') : pending ? t('Awaiting reply') : t('Swap stamps')}</h2>
      <p>{t('Personal swap')} · Orien Network</p>
    </div>
    <button class="icon" disabled={writing} aria-label={t('Close swap')} onclick={close}><X size={18}/></button>
  </header>
  {#if !journal}
    {#if !failure}<p>{t('Loading your swaps…')}</p>{/if}
  {:else if !target}
    <form onsubmit={e => { e.preventDefault(); void find(matches[chosen]?.name ?? term); }}>
      <label for={id}>{t('Start a swap')}</label>
      <div class="line">
        <input {id} type="text" maxlength="21" placeholder={t('@username')} autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false"
          role="combobox" aria-autocomplete="list" aria-expanded={!!matches.length} aria-controls={id + '-members'}
          aria-activedescendant={matches.length ? id + '-member-' + chosen : undefined}
          bind:value={username} disabled={looking || writing} onkeydown={keys} onfocus={() => suggesting = true}
          oninput={() => { suggesting = true; feedback = ''; }} onblur={() => suggesting = false}/>
        <button class="action primary" onpointerdown={e => e.preventDefault()} disabled={looking || writing || !term}>{looking ? t('Finding…') : t('Continue')}</button>
      </div>
      {#if matches.length}
        <div class="matches" id={id + '-members'} role="listbox" aria-label={t('Matching members')}>
          {#each matches as person, i (person.name)}
            <button type="button" role="option" tabindex="-1" id={id + '-member-' + i} aria-selected={chosen === i}
              onpointerdown={e => e.preventDefault()} onpointerenter={() => chosen = i} onclick={() => find(person.name)}>
              <Avatar name={person.name} file={person.picture} look={lookOf(person)} load={client.picture} size={26}/>
              <Name name={person.name} look={lookOf(person)} sign={13}/>
            </button>
          {/each}
        </div>
      {:else if searchHint}
        <p role="status">{tr(searchHint)}</p>
      {/if}
    </form>
    {#each [incoming, sent] as group, i}
      {#if group.length}
        <section>
          <h3>{i ? t('Sent') : t('Received')} · {group.length}</h3>
          {#each group as r (r.id)}
            <div class="row">
              <span class="mini"><PersonalSeal name={r.offer.name} design={r.offer.design}/></span>
              <span><strong>{r.name}</strong><small>{format('Expires {0}', date(r.expires))}</small></span>
              <button class="action review" disabled={writing || looking} onclick={() => select({id:r.other, name:r.name})}>
                {i ? t('View') : t('Review request')}
              </button>
            </div>
          {/each}
        </section>
      {/if}
    {/each}
    {#if !requests.length}
      <div class="notice"><Mail size={17}/>{t('No pending requests')}</div>
    {/if}
    {#if journal.history.length}
      <button class="action" disabled={writing || looking} onclick={() => revisit(journal!.history.length - 1)}>{t('View encounters')} · {journal.history.length}</button>
    {/if}
    <div class="line settings">
      <p>{confirmOff ? t('Turning requests off will close all incoming requests.') : t('Allow incoming stamp requests')}</p>
      {#if confirmOff}<button class="action" disabled={writing} onclick={() => confirmOff = false}>{t('Keep on')}</button>{/if}
      <button class="action" disabled={writing || looking} onclick={() => {
        if (journal!.enabled && incoming.length && !confirmOff) confirmOff = true;
        else void update({action:'preference', enabled:!journal!.enabled});
      }}>{journal.enabled ? t('Turn off') : t('Turn on')}</button>
    </div>
  {:else if locked && last}
    <p>{format('You swapped stamps with {0} on {1}. You can swap again on {2}.', who!, date(last.time), date(again))}</p>
    <footer><button class="action requests" onclick={() => select()}>{t('All requests')}</button>
      <button class="action primary" onclick={() => revisit(previous)}>{t('View encounter')}</button></footer>
  {:else}
    <div class="notice"><Mail size={17}/><span>{pending?.incoming ? format('{0} wants to swap stamps with you.', who!) : pending ? format('Sent to {0}', who!) : format('For {0}', who!)}</span></div>
    <div class="postal">
      <div class="paper">
        <div class="head">{t('Personal swap')}<span></span><Mark size={20}/></div>
        <div class="pair">
          {#each [first, second] as item, i}
            <div class="party">
              {#if item}
                <div class="seal"><PersonalSeal design={item.design} name={item.name} proof/></div>
                <strong>{item.name}</strong>
                <small>{region(item, regions) ?? (item === mine && !personal ? t('Default stamp') : t('Personal stamp'))}</small>
              {:else}
                <div class="seal empty"><Mail size={32}/></div>
                <strong>{who}</strong>
                <small>{t('Stamp on acceptance')}</small>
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
        <label for={id}>{pending ? t('Reply') : t('Dedication')}<span>{t('Optional')} · {note.length} / 100</span></label>
        <textarea {id} maxlength="100" rows="2" placeholder={format('Leave a few words for {0}…', who!)} bind:value={note} disabled={writing}></textarea>
      </div>
      <p>{pending ? format('Accept to share your stamp and reply with {0}. Expires {1}.', who!, date(pending.expires))
        : format('Your stamp and note go to {0}. They’ll need the updated wallet to accept within 7 days.', who!)}</p>
    {:else}
      <p>{format('Expires {0}', date(pending.expires))} · {t('You can withdraw your request until it’s accepted.')}</p>
    {/if}
    <footer>
      <button class="action requests" disabled={writing} onclick={() => select()}>{t('All requests')}</button>
      {#if pending?.incoming}
        <button class="action" disabled={writing} onclick={() => update({action:'decline', id:pending!.id})}>{t('Decline')}</button>
        <button class="action primary" disabled={writing} onclick={() => update({action:'accept', id:pending!.id, design:mine.design, note:note.trim(), publish:true})}>{t('Accept swap')}</button>
      {:else if pending}
        <button class="action" disabled={writing} onclick={() => update({action:'cancel', id:pending!.id})}>{t('Withdraw request')}</button>
        <button class="action primary" disabled={writing} onclick={close}>{t('Done')}</button>
      {:else}
        <button class="action primary" disabled={writing} onclick={() => update({action:'send', to:target!.id, design:mine.design, note:note.trim(), publish:true})}>{t('Send request')}</button>
      {/if}
    </footer>
  {/if}
  {#if failure}
    <p role="alert">{failure}</p>
  {:else if writing || feedback}
    <p role="status">{writing ? t('Saving…') : tr(feedback)}</p>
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
  .matches { display:grid; margin-top:4px; padding:4px; background:var(--rail); border:1px solid var(--stroke); border-radius:9px; }
  .matches button { display:flex; align-items:center; gap:9px; min-width:0; padding:7px 9px; border-radius:6px; color:var(--ink); font-size:13px; }
  .matches button[aria-selected=true] { background:var(--selected); color:var(--accent); }
  .settings { border-top:1px solid var(--stroke); padding-top:12px; }
  .settings button { flex:none; }
  h3 { font:600 12px system-ui; color:var(--dim); }
  .row { position:relative; display:flex; align-items:center; width:100%; gap:12px; text-align:left; background:none; color:var(--ink); border-bottom:1px solid var(--stroke); padding:8px 2px; }
  .row > span:nth-child(2) { min-width:0; overflow-wrap:anywhere; }
  .row .review { margin-left:auto; flex:none; max-width:43%; height:auto; min-height:34px; padding:7px 11px; white-space:normal; line-height:1.25; text-align:center; overflow-wrap:anywhere; }
  .row .review::after { content:''; position:absolute; inset:0; }
  .row small { color:var(--dim); }
  .mini { display:block; flex:none; width:54px; padding:3px; border-radius:6px; background:#fcf5df; }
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
  footer button { min-height:36px; white-space:nowrap; }
  .requests { margin-right:auto; }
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

  :global(.phone) .exchange :is(button,input,textarea) { min-width:44px; min-height:44px; }
  :global(.phone) .settings { flex-wrap:wrap; }
  :global(.phone) .settings p { flex:1 1 125px; }
</style>
