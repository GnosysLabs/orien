<script lang="ts">
  import { untrack } from 'svelte';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import Mail from '@lucide/svelte/icons/mail';
  import X from '@lucide/svelte/icons/x';
  import Mark from '../../components/Mark.svelte';
  import PersonalSeal from './PersonalSeal.svelte';
  import { initial, type Design } from './personal.ts';
  import { partners, region, nextExchange, acceptPreview, type Partner, type Encounter } from './exchange.ts';

  let { viewer, name, personal, history, partner, close, complete, revisit }: {
    viewer?: number; name: string; personal?: Design; history: Encounter[]; partner?: Partner;
    close(): void; complete(next: Encounter[]): void; revisit(index: number): void;
  } = $props();
  const id = $props.id();
  let cursor = $state(untrack(() => {
    const first = partners.findIndex(p => nextExchange(history, p.key) <= Date.now());
    return Math.max(0, first);
  }));
  const other = $derived(partner ?? partners[cursor]!);
  const mine = $derived({ name, design: personal ?? initial, note: '' });
  const available = $derived(nextExchange(history, other.key));
  const locked = $derived(available > Date.now());
  let step = $state<'write' | 'sent' | 'incoming' | 'declined'>('write');
  let outgoing = $state('');
  let reply = $state('');
  let error = $state(false);
  const review = $derived(step === 'sent' || step === 'incoming');
  const incoming = $derived(step === 'incoming');
  const author = $derived(incoming ? other : mine);
  const recipient = $derived(incoming ? mine : other);
  const message = $derived(incoming ? other.note : outgoing.trim());
  function request(fromOther: boolean) {
    reply = fromOther ? '' : other.note;
    step = fromOther ? 'incoming' : 'sent';
    error = false;
  }
  function accept() {
    let next: Encounter[];
    try {
      next = acceptPreview(viewer, history,
        { ...mine, note: (incoming ? reply : outgoing).trim() },
        { ...other, note: incoming ? other.note : reply.trim() });
    } catch { error = true; return; }
    complete(next);
  }
  function cycle(delta: number) {
    cursor = (cursor + delta + partners.length) % partners.length;
  }
</script>

<div class="exchange">
  <header>
    <div>
      <h2>{step === 'write' ? 'Exchange stamps' : step === 'declined' ? 'Request declined' : 'Stamp request'}</h2>
      <p>{review ? (incoming ? 'Your view' : recipient.name + '’s view') + ' · ' : ''}Local simulation · Nobody is contacted</p>
    </div>
    <button class="icon" aria-label="Close exchange" onclick={close}><X size={18}/></button>
  </header>
  {#if review}
    <div class="notice"><Mail size={17}/><span><b>{author.name}</b> wants to exchange stamps with you.</span></div>
  {:else if step === 'write' && !partner}
    <div class="chooser">
      <span>Sample partner</span>
      <button class="icon" aria-label="Previous partner" onclick={() => cycle(-1)}><ChevronLeft size={16}/></button>
      <strong>{other.name}</strong>
      <button class="icon" aria-label="Next partner" onclick={() => cycle(1)}><ChevronRight size={16}/></button>
    </div>
  {:else if partner}
    <p>This is a sample design for {other.name}. It’s only used for this preview.</p>
  {/if}

  <div class="postal">
    <div class="paper">
      <div class="head">Personal exchange<span></span><Mark size={20}/></div>
      <div class="pair">
        {#each [author, recipient] as item, i}
          <div class="party">
            <div class="seal"><PersonalSeal design={item.design} name={item.name} proof/></div>
            <strong>{item.name}</strong>
            <small>{region(item) ?? (item === mine && !personal ? 'Default stamp' : 'Personal stamp')}</small>
          </div>
          {#if !i}<div class="swap"><ArrowLeftRight size={20}/></div>{/if}
        {/each}
      </div>
      {#if review && message}
        <div class="dedication" dir="auto">{message}</div>
      {/if}
    </div>
  </div>

  {#if locked}
    <p>Already exchanged. You can exchange again on {new Date(available).toLocaleDateString('en-GB', {day:'numeric', month:'long', year:'numeric'})}.</p>
    <footer><button class="action" onclick={close}>Close</button>
      <button class="action primary" onclick={() => revisit(history.map(item => item.theirs.key).lastIndexOf(other.key))}>View encounter</button>
    </footer>
  {:else if step === 'declined'}
    <p>No stamps were added to either passport.</p>
    <footer><button class="action" onclick={() => { outgoing = ''; reply = ''; step = 'write'; }}>Try again</button>
      <button class="action primary" onclick={close}>Done</button></footer>
  {:else}
    <div>
      <label for={id}>{review ? 'Reply' : 'Dedication'}<span>Optional · {review ? reply.length : outgoing.length} / 100</span></label>
      {#if review}
        <textarea {id} maxlength="100" rows="2" placeholder="Write a few words back…" bind:value={reply}></textarea>
      {:else}
        <textarea {id} maxlength="100" rows="2" placeholder="Leave a few words for {other.name}…" bind:value={outgoing}></textarea>
      {/if}
    </div>
    {#if error}<p role="alert">Couldn’t add this exchange. Check local storage or reopen the passport to refresh your encounters.</p>{/if}
    <footer>
      {#if review}
        <button class="quiet" onclick={close}>Cancel</button>
        <button class="action" onclick={() => step = 'declined'}>Decline</button>
        <button class="action primary" onclick={accept}>Accept exchange</button>
      {:else}
        {#if !partner}<button class="quiet" onclick={() => request(true)}>Try incoming</button>{/if}
        <button class="action" onclick={close}>Cancel</button>
        <button class="action primary" onclick={() => request(false)}>Send test request</button>
      {/if}
    </footer>
  {/if}
</div>

<style>
  .exchange { width:min(628px,100vw - 36px); overflow-y:auto; padding:20px 24px; display:flex; flex-direction:column; gap:14px; }
  .exchange > * { flex:none; }
  header, footer, label, .notice, .chooser, .head { display:flex; align-items:center; gap:9px; }
  header, label { justify-content:space-between; }
  h2 { font:normal 26px Georgia,serif; letter-spacing:-.5px; }
  p, label span, .chooser span { color:var(--dim); font:12.5px/1.4 system-ui; margin:3px 0 0; overflow-wrap:anywhere; }
  .chooser span { margin:0 auto 0 0; }
  .chooser strong { min-width:68px; text-align:center; }
  .notice { min-height:31px; overflow-wrap:anywhere; }
  .postal { border-radius:12px; padding:5px; background:repeating-linear-gradient(-52deg,#934634 0 14px,#fcf5df 14px 25px,#275166 25px 39px,#fcf5df 39px 50px); }
  .paper { padding:14px 22px 17px; border-radius:8px; color:#213e50; background:
    repeating-radial-gradient(ellipse at 15% -100%,transparent 0 6px,#42868a21 6.5px 7px),linear-gradient(115deg,#eef1df,#fcf5df 44%,#f6eacf); }
  .head { text-transform:uppercase; letter-spacing:.16em; font:600 11px ui-monospace,monospace; }
  .head span { flex:1; height:3px; border-block:1px solid #42606a77; }
  .pair { display:grid; grid-template-columns:1fr 44px 1fr; align-items:center; margin-top:3px; }
  .party { text-align:center; min-width:0; }
  .seal { width:84%; margin:0 auto 6px; transform:rotate(-8deg); mix-blend-mode:multiply; }
  .party:last-child .seal { transform:rotate(7deg); }
  .party strong { display:block; font:normal 19px Georgia,serif; overflow-wrap:anywhere; }
  small { display:block; color:#54636a; font:12px system-ui; margin-top:2px; }
  .swap { justify-self:center; display:grid; place-items:center; width:38px; aspect-ratio:1; border:1px solid #536d7699; border-radius:50%; }
  .dedication { padding-top:10px; margin-top:14px; border-top:1px dashed #46697888; font:500 23px/1.16 'Orien Caveat',cursive; text-align:center; color:#253e6a; overflow-wrap:anywhere; }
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
