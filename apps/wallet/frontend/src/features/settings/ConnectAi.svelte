<script lang="ts">
  import { onMount } from 'svelte';
  import ArrowDownLeft from '@lucide/svelte/icons/arrow-down-left';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import CodeXml from '@lucide/svelte/icons/code-xml';
  import CircleDashed from '@lucide/svelte/icons/circle-dashed';
  import Clapperboard from '@lucide/svelte/icons/clapperboard';
  import ClipboardPaste from '@lucide/svelte/icons/clipboard-paste';
  import Cpu from '@lucide/svelte/icons/cpu';
  import Eye from '@lucide/svelte/icons/eye';
  import Heart from '@lucide/svelte/icons/heart';
  import MessageSquare from '@lucide/svelte/icons/message-square';
  import MousePointer from '@lucide/svelte/icons/mouse-pointer-2';
  import Orbit from '@lucide/svelte/icons/orbit';
  import Plus from '@lucide/svelte/icons/plus';
  import Repeat from '@lucide/svelte/icons/repeat-2';
  import Sparkle from '@lucide/svelte/icons/sparkle';
  import SquareTerminal from '@lucide/svelte/icons/square-terminal';
  import Tag from '@lucide/svelte/icons/tag';
  import Terminal from '@lucide/svelte/icons/terminal';
  import Trash from '@lucide/svelte/icons/trash-2';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Wind from '@lucide/svelte/icons/wind';
  import X from '@lucide/svelte/icons/x';
  import CopyButton from '../../components/CopyButton.svelte';
  import type { Label } from '../../labels.ts';
  import { display } from '../../preferences.svelte.ts';
  import { aiProblem, useAi, type Act, type AiApp, type AiRequest, type AiState, type Allowance, type Leave } from '../../services/ai.ts';
  import { grouped, plain, toUnits } from '../../services/staking.ts';
  import { ago } from '../exchange/clock.ts';
  import { engineText } from '../exchange/engine.ts';
  import { commandLine, configText, logLine, needsPerson, readLimit, share, split } from './ai.ts';

  /** Settings → Connect your AI (docs/connect-your-ai.md). The wallet decides everything; this only shows and asks. */
  const view = display();
  const { t, tr, format } = view;
  const ai = useAi();
  /** The wallet's own words for what went wrong, in the person's language. */
  const said = (error: unknown) => aiProblem(error, text => engineText(text, view));

  let now = $state.raw<AiState>();
  /** What went wrong, said in the row it happened in. `where` is as `busy`, or 'page' before anything shows. */
  let problem = $state<{ where: string; text: string }>();
  /** What is being changed: an app's id, or the name of the row. */
  let busy = $state('');
  let asking = $state(false);
  /** "Another app" was pressed open. */
  let byHand = $state(false);
  let all = $state(false);
  /** "On" was pressed under Trade: what that means is said first, and a button of its own turns it on. */
  let sure = $state(false);
  let sol = $state('');
  let orn = $state('');
  // A change since a read began makes that read old news.
  let changes = 0;
  let reading = false;

  const same = (typed: string, saved: string) => readLimit(typed) === toUnits(saved);
  const edited = $derived(!!now && (!same(sol, now.solDay) || !same(orn, now.ornDay)));
  const apps = $derived(split(now?.apps ?? []));
  // Its line only works while the wallet has it connected, so it is only shown then (or about to be).
  const open = $derived(byHand && (!!apps.other || busy === 'other'));
  // Just opening "Another app" is no news for the top of the page: that waits until the app was there once.
  const connected = $derived(!!now?.apps.some(app =>
    app.connected && (app.id !== 'other' || app.lastSeen !== null || !now!.running || now!.needsApproval)));
  const FEW = 12;

  function show(next: AiState) {
    if (!edited || !now) { sol = tidy(next.solDay); orn = tidy(next.ornDay); }
    now = next;
  }
  const tidy = (amount: string) => { const units = toUnits(amount); return units === null ? amount : grouped(units); };

  async function read() {
    if (!ai || reading || busy) return;
    const began = changes;
    reading = true;
    try {
      const next = await ai.request({ kind: 'state' });
      if (began === changes) { show(next); if (problem?.where === 'page') problem = undefined; }
    } catch (error) {
      // Once the page is up, a missed look isn't worth a word: the next one is seconds away.
      if (!now) problem = { where: 'page', text: said(error) };
    } finally { reading = false; }
  }
  export function refresh() { void read(); }

  onMount(() => {
    void read();
    const timer = setInterval(() => { if (!document.hidden && now) void read(); }, 4000);
    return () => clearInterval(timer);
  });

  /** Makes a change and shows what came of it. Stop goes through whatever else is waiting. */
  async function change(what: string, request: AiRequest, person = false): Promise<boolean> {
    if (!ai || (busy && what !== 'stop')) return false;
    changes++;
    busy = what; asking = person; problem = undefined;
    try {
      show(await ai.request(request));
      return true;
    } catch (error) {
      const text = said(error);
      if (text) problem = { where: what, text };
      return false;
    } finally {
      changes++;
      if (busy === what) { busy = ''; asking = false; }
    }
  }

  function allow(what: string, next: Partial<Allowance>) {
    if (!now) return;
    const { trade, solDay, ornDay } = now;
    const wanted = { trade, solDay, ornDay, ...next };
    return change(what, { kind: 'allow', ...wanted }, needsPerson(now, wanted));
  }

  async function trade(choice: Leave, warned = false) {
    if (!now) return;
    if (choice === 'on' && now.trade !== 'on' && !warned) { if (!sure) { sure = true; problem = undefined; } return; }
    if (choice === now.trade || await allow('trade', { trade: choice })) sure = false;
  }

  async function saveLimits() {
    const solDay = readLimit(sol), ornDay = readLimit(orn);
    if (solDay === null || ornDay === null) { problem = { where: 'limits', text: t('Enter an amount, such as 12 or 0.25.') }; return; }
    if (await allow('limits', { solDay: plain(solDay), ornDay: plain(ornDay) }) && now) {
      sol = tidy(now.solDay); orn = tidy(now.ornDay);
    }
  }

  /** Opening "Another app" connects it, so what is pasted works at once. That changes nothing else. */
  function toggleOther() {
    byHand = !open;
    if (byHand && !apps.other) void change('other', { kind: 'connect', app: 'other' });
  }
  async function disconnect(app: AiApp) {
    if (await change(app.id, { kind: 'disconnect', app: app.id }) && app.id === 'other') byHand = false;
  }

  const leaves: { id: Leave; label: Label }[] = [{ id: 'off', label: 'Off' }, { id: 'ask', label: 'Ask me' }, { id: 'on', label: 'On' }];
  const icons: Record<Act['kind'], typeof Eye> = {
    buy_order: ArrowDownLeft, buy_now: ArrowDownLeft, sell_order: ArrowUpRight, sell_now: ArrowUpRight, cancel: X, reprice: Tag,
    post: MessageSquare, reply: MessageSquare, quote: MessageSquare, react: Heart, repost: Repeat, delete_post: Trash,
    upload_video: Clapperboard, edit_video: Clapperboard,
  };
  // A plain sign for each app, never its logo; one that has none here gets its first letter.
  const signs: Record<string, typeof Eye> = {
    claude: Sparkle, codex: SquareTerminal, cursor: MousePointer, vscode: CodeXml, antigravity: Orbit, gemini: Terminal, windsurf: Wind, lmstudio: Cpu,
  };
  const tone = (act: Act) => act.kind.startsWith('buy') ? 'buy' : act.kind.startsWith('sell') ? 'sell' : '';
  /** What the choice made under Trade means. While each trade asks because of Community, the row below says so. */
  const trades = $derived<Label>(now?.trade === 'ask' ? 'You see each trade, or a whole list at once, and press OK. Cancelling an order never needs an OK.'
    : now?.trade === 'on' && !now.guarded ? 'On means it trades without asking you, up to your limits.' : 'Place orders, change their price and cancel them.');
  // Until an app was there, the one set up by hand has no name of its own.
  const unnamed: Label = 'Another app';
  const nameOf = (app: AiApp) => app.name === unnamed ? t(unnamed) : app.name;
  function named(id: string) {
    const app = now?.apps.find(app => app.id === id);
    return app ? nameOf(app) : id === 'other' ? t(unnamed) : id;
  }
</script>

{#snippet trouble(where: string)}
  {#if problem?.where === where}<small class="why" role="alert">{problem.text}</small>{/if}
{/snippet}

{#snippet program(app: AiApp)}
  {@const Sign = app.name === unnamed ? Plus : signs[app.id]}
  {@const name = nameOf(app)}
  <div class="row">
    <span class="badge" aria-hidden="true">{#if Sign}<Sign size={15}/>{:else}{name[0]?.toUpperCase()}{/if}</span>
    <span class="txt"><b>{name}</b>
      <small>
        {#if app.note}<span>{tr(app.note)}</span>{/if}
        {#if app.connected}
          {#if app.lastSeen}<span>{format('Last used {0}', ago(app.lastSeen, view))}</span>
          {:else if app.id === 'other'}<span>{t('Not used yet')}</span>
          {:else}<span class="next">{format('Restart {0} to finish', name)}</span>{/if}
        {/if}
      </small>
      {@render trouble(app.id)}
    </span>
    {#if app.connected}
      <button class="action" disabled={!!busy} onclick={() => disconnect(app)}>{t('Disconnect')}</button>
    {:else}
      <button class="action" disabled={!!busy} onclick={() => change(app.id, { kind: 'connect', app: app.id })}>{t(busy === app.id ? 'Connecting…' : 'Connect')}</button>
    {/if}
  </div>
{/snippet}

{#snippet limit(title: Label, used: string, most: string, value: string, set: (text: string) => void)}
  <label class="limit">
    <span class="txt"><b>{t(title)}</b><small>{format('{0} of {1} used', tidy(used), tidy(most))}</small></span>
    <input class="amount" {value} oninput={event => { set(event.currentTarget.value); if (problem?.where === 'limits') problem = undefined; }} disabled={busy === 'limits'} inputmode="decimal" autocomplete="off" spellcheck="false"/>
    <span class="meter" aria-hidden="true"><i style:width={share(used, most) * 100 + '%'}></i></span>
  </label>
{/snippet}

{#snippet code(title: string, text: string, label: string)}
  <div class="row code">
    <span class="txt"><small>{title}</small><code>{text}</code></span>
    <CopyButton {text} {label}/>
  </div>
{/snippet}

<p class="lede">{t('Let the AI app on this computer look after your orders, and use Community if you switch that on. It never sees your keys, and it can’t send your coins or read your messages.')}</p>

{#if !ai}
  <p class="lede">{t('Open the desktop app to use this setting.')}</p>
{:else if !now}
  {#if problem}<p class="problem" role="alert">{problem.text}</p><button class="action" onclick={read}>{t('Try again')}</button>{:else}<p class="lede">{t('Loading…')}</p>{/if}
{:else if !now.available}
  <div class="group"><p class="row">{t('This is a test version, and AI apps can’t connect to it. Use the regular Orien Wallet app instead.')}</p></div>
{:else}
  {#if connected}
    <div class="group">
      <div class="row">
        <i class="dot" class:live={now.running} aria-hidden="true"></i>
        <span class="txt" role="status"><b>{t(now.running ? 'Your AI can use Orien Wallet' : 'Stopped. Your AI can’t do anything here.')}</b>{@render trouble('stop')}{@render trouble('start')}</span>
        {#if now.running}<button class="action stop" disabled={busy === 'stop'} onclick={() => change('stop', { kind: 'stop' })}>{t('Stop')}</button>
        {:else}<button class="action primary" disabled={!!busy} onclick={() => change('start', { kind: 'start' })}>{t('Start again')}</button>{/if}
      </div>
      {#if now.running && now.needsApproval}
        <div class="row">
          <i class="dot wait" aria-hidden="true"></i>
          <span class="txt"><b>{t('Trading is waiting for you')}</b><small>{t('After you press Stop or close Orien Wallet, trading needs your approval again.')}</small>{@render trouble('approve')}</span>
          <button class="action primary" disabled={!!busy} onclick={() => allow('approve', {})}>{t(busy === 'approve' ? 'Waiting for approval…' : 'Approve')}</button>
        </div>
      {/if}
    </div>
  {/if}

  <h3 class:first={!connected}>{t('Your AI apps')}</h3>
  <div class="group">
    {#each apps.here as app (app.id)}{@render program(app)}{/each}
    {#if apps.missing.length}
      <div class="row">
        <span class="glyph" aria-hidden="true"><CircleDashed size={17}/></span>
        <span class="txt"><span class="names">{apps.missing.map(app => app.name).join(' · ')}</span><small>{t('Not found on this computer')}</small></span>
      </div>
    {/if}
    {#if apps.other}{@render program(apps.other)}{/if}
    <button class="row" aria-expanded={open} disabled={!open && !!busy} onclick={toggleOther}>
      {#if apps.other?.name === unnamed}
        <!-- The row above already says "Another app". -->
        <span class="glyph" aria-hidden="true"><ClipboardPaste size={17}/></span>
        <span class="txt"><b>{t('What to paste into it')}</b></span>
      {:else}
        <span class="badge" aria-hidden="true"><Plus size={15}/></span>
        <span class="txt"><b>{t('Another app')}</b><small>{t('Any app on this computer that works with MCP')}</small>{#if !apps.other}{@render trouble('other')}{/if}</span>
      {/if}
      <ChevronDown size={16}/>
    </button>
    {#if open}
      {@render code(t('If the app asks for a command, paste this'), commandLine(now.line), t('Copy command'))}
      {@render code(t('If the app has a settings file, add this to it'), configText(now.line), t('Copy settings'))}
    {/if}
  </div>

  <h3>{t('What it can do')}</h3>
  <div class="group">
    <div class="row">
      <span class="glyph" aria-hidden="true"><Eye size={17}/></span>
      <span class="txt"><b>{t('Look')}</b><small>{t('See your orders, balances and prices.')}</small></span>
      <span class="always">{t('Always on')}</span>
    </div>
    <div class="row choice">
      <span class="glyph" aria-hidden="true"><ArrowLeftRight size={17}/></span>
      <span class="txt"><b id="ai-trade">{t('Trade')}</b><small role="status">{t(busy === 'trade' && asking ? 'Waiting for approval…' : trades)}</small>{#if !sure}{@render trouble('trade')}{/if}</span>
      <span class="chips" role="group" aria-labelledby="ai-trade">
        {#each leaves as choice}
          <button class="ui-chip" type="button" aria-pressed={now.trade === choice.id} disabled={!!busy} onclick={() => trade(choice.id)}>{t(choice.label)}</button>
        {/each}
      </span>
    </div>
    {#if sure}
      <div class="row choice" role="alert">
        <span class="glyph caution" aria-hidden="true"><TriangleAlert size={17}/></span>
        <span class="txt"><b>{t('On means it trades without asking you, up to your limits.')}</b>{@render trouble('trade')}</span>
        <span class="pair">
          <button class="action" disabled={!!busy} onclick={() => trade('ask')}>{t('Ask me')}</button>
          <button class="action primary" disabled={!!busy} onclick={() => trade('on', true)}>{t(busy === 'trade' ? 'Waiting for approval…' : 'Turn on without asking')}</button>
        </span>
      </div>
    {/if}
    {#if now.guarded}
      <div class="row">
        <span class="glyph caution" aria-hidden="true"><TriangleAlert size={17}/></span>
        <span class="txt"><b>{t('Your AI read Community, so each trade asks you first.')}</b><small>{t('Start a new chat in your AI app before you reset this. The old one still remembers what it read.')}</small>{@render trouble('reset')}</span>
        <button class="action" disabled={!!busy} onclick={() => change('reset', { kind: 'reset' }, true)}>{t(busy === 'reset' ? 'Waiting for approval…' : 'Reset')}</button>
      </div>
    {/if}
    <div class="row choice">
      <span class="glyph" aria-hidden="true"><MessageSquare size={17}/></span>
      <span class="txt"><b id="ai-community">{t('Community')}</b>
        <small>{t('Read Community, react, reply, post and upload videos. You see everything but reactions before it goes out.')}</small>
        <small>{t('Other people write what’s there. Posts that try to trick an AI are turned away, but one could still slip through. So once it has read Community, each trade asks you first.')}</small>
        {@render trouble('community')}
      </span>
      <span class="chips" role="group" aria-labelledby="ai-community">
        {#each [false, true] as on}
          <button class="ui-chip" type="button" aria-pressed={now.community === on} disabled={!!busy}
            onclick={() => { if (now?.community !== on) void change('community', { kind: 'community', on }); }}>{t(on ? 'On' : 'Off')}</button>
        {/each}
      </span>
    </div>
  </div>

  {#if now.trade !== 'off'}
    <h3>{t('Limits')}</h3>
    <form class="group" onsubmit={event => { event.preventDefault(); if (edited) void saveLimits(); }}>
      <div class="limits">
        {@render limit('SOL it can spend in 24 hours', now.solUsed, now.solDay, sol, text => sol = text)}
        {@render limit('ORN it can sell in 24 hours', now.ornUsed, now.ornDay, orn, text => orn = text)}
      </div>
      {#if now.wallet || edited}
        <div class="row">
          <span class="txt"><small>{now.wallet ? format('Trading uses “{0}” and no other wallet.', now.wallet.name) : ''}</small>{@render trouble('limits')}</span>
          {#if edited}<button class="action primary" disabled={!!busy}>{t(busy !== 'limits' ? 'Save' : asking ? 'Waiting for approval…' : 'Saving…')}</button>{/if}
        </div>
      {/if}
    </form>
  {/if}

  <h3>{t('What it did')}</h3>
  <div class="group">
    {#each all ? now.log : now.log.slice(0, FEW) as done}
      {@const line = logLine(done, view)}
      {@const Icon = icons[done.act.kind]}
      <div class="row done">
        <span class="glyph {done.ok ? tone(done.act) : ''}" aria-hidden="true"><Icon size={16}/></span>
        <span class="said"><span class="selectable" dir="auto">{line.text}</span>{#if line.why}<small class="why">{line.why}</small>{/if}</span>
        <small class="when">{done.act.pictures ? `${t('Photos')}: ${done.act.pictures} · ` : ''}{named(done.app)} · {ago(done.at, view)}</small>
      </div>
    {:else}
      <p class="row">{t('Nothing here yet.')}</p>
    {/each}
    {#if !all && now.log.length > FEW}<button class="row more" onclick={() => all = true}>{t('Show more')}</button>{/if}
  </div>
{/if}

<style>
  .lede { color: var(--dim); line-height: 1.55; margin: 0 0 18px; max-width: 62ch; }
  .problem { color: var(--danger, #e5675d); line-height: 1.5; margin: 0 0 14px; }
  h3 { font-size: 15px; font-weight: 560; margin: 0 0 12px; }
  h3.first { margin-top: 28px; }
  /* As the other settings: lines reach both edges of the column, text keeps the gutter. */
  .group { border-top: 1px solid var(--stroke); margin: 0 calc(var(--gutter, 0px) * -1) 28px; }
  .row { display: flex; align-items: center; gap: 14px; width: 100%; min-height: 54px; padding: 10px var(--gutter, 0px); text-align: left; color: var(--dim); border-bottom: 1px solid var(--stroke); }
  button.row:hover { color: var(--ink); }
  .row .action { flex: none; max-width: 48%; white-space: normal; height: auto; padding-block: 7px; }
  .txt { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .txt small + small { margin-top: 4px; }
  .txt b { color: var(--ink); font-weight: 510; font-size: 13.5px; }
  small { font-size: 12px; color: var(--dim); line-height: 1.45; }
  small span + span::before { content: '· '; color: var(--dim); }
  .next { color: var(--ink); }
  .names { font-size: 13.5px; line-height: 1.45; }
  .badge, .glyph { flex: none; display: grid; place-items: center; width: 28px; }
  .badge { height: 28px; border-radius: 7px; background: var(--selected); color: var(--ink); font-weight: 650; font-size: 13px; }
  .row[aria-expanded=true] > :global(svg:last-child) { transform: rotate(180deg); }
  .dot { flex: none; width: 8px; height: 8px; margin: 0 10px; border-radius: 50%; background: var(--dim); }
  .dot.live { background: var(--good); }
  .dot.wait { background: none; box-shadow: inset 0 0 0 2px var(--dim); }
  .stop { color: var(--danger, #e5675d); border-color: color-mix(in srgb, var(--danger, #e5675d) 45%, var(--stroke)); }
  .stop.action:enabled:hover { color: var(--danger, #e5675d); background: color-mix(in srgb, var(--danger, #e5675d) 12%, transparent); }
  /* In a narrow window the choice goes below its words instead of squeezing them. */
  .choice { flex-wrap: wrap; }
  .choice .txt { flex-basis: 200px; }
  .chips, .pair { flex: none; display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 6px; max-width: 100%; margin-left: auto; }
  .caution { color: var(--ink); }
  .pair .action { max-width: 100%; }
  .always { flex: none; max-width: 40%; text-align: right; font-size: 12px; }
  .code { align-items: flex-start; }
  code { display: block; margin-top: 3px; font: 12px/1.6 ui-monospace, 'SF Mono', Menlo, Consolas, monospace; color: var(--ink); white-space: pre-wrap; overflow-wrap: anywhere; }
  /* Side by side with a line between; one above the other where that would squeeze them. */
  .limits { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 300px), 1fr)); overflow-x: clip; }
  .limit { position: relative; display: flex; align-items: center; gap: 14px; min-width: 0; min-height: 66px; padding: 12px var(--gutter, 0px); margin-left: -1px; border: 1px solid var(--stroke); border-width: 0 0 1px 1px; }
  /* The line below shows what is used, so it never lights up with the field. */
  .limit.limit:focus-within { border-color: var(--stroke); }
  .amount { flex: none; width: 104px; text-align: right; font-size: 15px; font-weight: 520; font-variant-numeric: tabular-nums; color: var(--ink);
    background: var(--background); border: 1px solid var(--stroke); border-radius: 6px; padding: 8px 10px; }
  /* What is used so far runs along the line below, from its left end. */
  .meter { position: absolute; inset: auto 0 -1px; height: 2px; }
  .meter i { display: block; height: 100%; background: var(--accent); transition: width .2s ease; }
  .done { align-items: baseline; min-height: 0; padding-block: 12px; }
  .done .glyph { align-self: flex-start; padding-top: 1px; }
  .done .buy { color: var(--good); }
  .done .sell { color: var(--danger, #e5675d); }
  .said { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; color: var(--ink); line-height: 1.45; white-space: pre-wrap; }
  .why { color: var(--danger, #e5675d); }
  .when { flex: none; max-width: 42%; text-align: right; font-variant-numeric: tabular-nums; }
  .more { justify-content: center; }
</style>
