<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import Flame from '@lucide/svelte/icons/flame';
  import Ray from '../../components/Ray.svelte';
  import Toast from '../../components/Toast.svelte';
  import { lift, popup } from '../../components/popup.ts';
  import { superBurst } from '../../components/superBurst.ts';
  import { display } from '../../preferences.svelte.ts';
  import { filled, tradeAt, type Goal } from '../../services/goal.ts';
  import { ornText } from '../../services/market.ts';
  import { ago } from './clock.ts';
  import { engineText } from './engine.ts';
  import type { GoalSession } from './goal.svelte.ts';
  import { GAP, goalSize } from './goalSize.ts';

  // The day's trades as circles on one line, ending in the Rays everyone can claim.
  // The circles shrink to fit any goal; with no room left, one ring shows the count.
  // Drawn only once the Market has answered, so the first answer is there already filled.
  let { goal: session }: { goal: GoalSession } = $props();
  const d = display();
  const { t, tr, format, settings } = d;
  const g = $derived(session.goal as Goal);
  const met = $derived(g.met);
  const n = $derived(g.goal);
  const done = $derived(filled(g));

  let trigger = $state<HTMLButtonElement>();
  let prize = $state<HTMLElement>();
  let open = $state(false);
  let tip = $state<{ x: number; y: number; text: string }>();
  // The prize and streak change only once the last circle has filled.
  let ready = $state(untrack(() => g.met));
  /** The goal was met while the person watched, so the claim button makes an entrance. */
  let watched = $state(false);
  $effect(() => {
    if (!met) { ready = watched = false; return; }
    if (untrack(() => ready)) return;
    const timer = setTimeout(() => { ready = watched = true; void tick().then(() => { if (prize) superBurst(prize, 1.6); }); }, 1250);
    return () => clearTimeout(timer);
  });
  const streak = $derived(g.streak - (met && !ready ? 1 : 0));
  const claimable = $derived(ready && g.canClaim);

  // Every width is measured as drawn, so the words fit whole in every language.
  let width = $state(0);
  let wide = $state({ name: 0, count: 0, streak: 0, promise: 0, claim: 0, short: 0, got: 0 });
  /** The prize keeps one width through the day, so the circles stay put when it changes. */
  const roomy = $derived(Math.max(136, wide.promise + 1, wide.claim + 1, wide.got + 1));
  const size = $derived(goalSize(width, n, { name: wide.name, count: wide.count, streak: wide.streak, prize: roomy }));
  const dot = $derived(g.on ? size.dot : 0);
  const words = $derived(g.on && size.words);
  // With the ring: what still fits beside it.
  const ringed = $derived(g.on && !dot && !claimable);
  const counted = $derived(!!dot || width >= 30 + 9 + wide.count);
  const beside = $derived(ringed ? width - 30 - 9 - wide.count - GAP : width);

  const rays = (k: number) => k === 1 ? t('1 Ray') : format('{0} Rays', k);
  const inRow = (k: number) => k === 1 ? t('1 day in a row') : format('{0} days in a row', k);
  const reward = $derived(rays(g.reward));
  const claimText = $derived(dot || wide.claim <= beside ? format('Claim {0}', reward) : wide.short <= beside ? t('Claim') : '');
  const left = $derived(Math.max(0, n - done));
  const until = $derived.by(() => {
    const all = Math.max(1, Math.round((g.ends - session.now) / 60)), h = Math.floor(all / 60), m = all % 60;
    return !h ? format('{0} min', m) : m ? format('{0} h {1} min', h, m) : format('{0} h', h);
  });
  const clock = $derived(new Date(g.ends * 1000).toLocaleTimeString(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const orn = (value: number) => ornText(value, settings.language);
  const sol = (value: number) => value.toLocaleString(settings.language, { maximumFractionDigits: 2 });
  const least = $derived(g.min.toLocaleString(settings.language, { maximumFractionDigits: 9 }));
  const week = $derived(g.week.map((day, i) => ({
    name: new Date((session.now - (6 - i) * 86_400) * 1000).toLocaleDateString(settings.language, { weekday: 'narrow', timeZone: 'UTC' }),
    today: i === 6, done: day || (i === 6 && met),
  })));

  // Pressing anything here first closes the open panel (popup.ts), so a press goes by how it stood before.
  let before = false;
  function toggle(event: MouseEvent) { open = event.detail ? !before : !open; tip = undefined; }
  function hover(event: Event, i: number) {
    const trade = i < done ? tradeAt(g, i) : undefined, box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    tip = { x: box.left + box.width / 2, y: box.bottom + 9,
      text: trade ? format('{0} ORN for {1} SOL, {2}', orn(trade.orn), sol(trade.sol), ago(trade.at, d, session.now))
        : i === done ? t('The next trade fills this one') : format('Trade {0} of {1}', i + 1, n) };
  }
  let gone = false;
  onDestroy(() => gone = true);
  async function claim() {
    const box = prize?.getBoundingClientRect();
    if (!await session.claim() || gone) return;
    // With the goal switched off the button leaves at once; the burst still plays where it was.
    if (prize?.isConnected) superBurst(prize, 1);
    else if (box) superBurst({ x: box.left + box.width / 2, y: box.top + box.height / 2 }, 1);
  }
</script>

<svelte:window onpointerdowncapture={() => before = open}/>

{#snippet claimFace(text: string)}<em><Ray size={16}/></em>{text}{/snippet}

{#if g.on || claimable}
<div class="goal" class:met bind:clientWidth={width} data-tauri-drag-region>
  <div class="measure" aria-hidden="true" inert>
    <span bind:offsetWidth={wide.name}>{t('Trades today')}</span>
    <b class="count" bind:offsetWidth={wide.count} style:min-width="{String(n).length * 2 + 1}ch">{g.count}<i>/{n}</i></b>
    <span class="streak" bind:offsetWidth={wide.streak}><Flame size={15}/>{g.streak}</span>
    <span class="promise" bind:offsetWidth={wide.promise}><Ray size={18}/>{reward}</span>
    <span class="claim" bind:offsetWidth={wide.claim}>{@render claimFace(format('Claim {0}', reward))}</span>
    <span class="claim" bind:offsetWidth={wide.short}>{@render claimFace(t('Claim'))}</span>
    <span class="got" bind:offsetWidth={wide.got}><Ray size={18}/>{format('{0} claimed', g.reward)}</span>
  </div>
  {#if width}
  {#if words && streak > 0}<button type="button" class="streak" title={inRow(streak)} aria-label={inRow(streak)} onclick={toggle}><Flame size={15}/>{streak}</button>{/if}
  {#if dot || ringed}<button type="button" class="open" bind:this={trigger} aria-expanded={open} aria-haspopup="dialog" onclick={toggle}
    aria-label={format('Trades today: {0} of {1}', g.count, n)}>
    {#if !dot}
      <svg class="ring" width="30" height="30" viewBox="0 0 30 30" aria-hidden="true">
        <circle cx="15" cy="15" r="13"/><circle class="arc" cx="15" cy="15" r="13" pathLength="100" stroke-dasharray="{done / n * 100} 100"/>
      </svg>
    {:else if words}<span class="name">{t('Trades today')}</span>{/if}
    {#if counted}<b class="count" style:min-width="{String(n).length * 2 + 1}ch">{g.count}<i>/{n}</i></b>{/if}
  </button>{/if}

  {#if dot}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="track" style:--s="{dot}px" style:--g="{size.gap}px" onmouseleave={() => tip = undefined}>
      {#each Array(n) as _, i (i)}
        <button type="button" class="node" class:on={i < done} class:next={i === done && !met} tabindex="-1" aria-hidden="true"
          onmouseenter={e => hover(e, i)} onclick={toggle}>
          <span>{#if dot >= 12}<Check size={dot * .62} strokeWidth={3.2}/>{/if}</span>
        </button><i class="line" class:on={i < done && (i + 1 < done || met)}></i>
      {/each}
    </div>
  {/if}

  {#if dot || ready}<span class="prize" style:min-width={dot ? roomy + 'px' : undefined} bind:this={prize}>
    {#if claimable}
      <button type="button" class="claim" class:arrive={watched} class:bare={!claimText} disabled={session.claiming} aria-label={format('Claim {0}', reward)} onclick={claim}>
        {@render claimFace(claimText)}</button>
    {:else if ready && g.claimed}
      <span class="got" title={format('{0} claimed', g.reward)}><Ray size={18}/>{dot || wide.got <= beside ? format('{0} claimed', g.reward) : ''}</span>
    {:else}
      <span class="promise" title={ready && g.reason ? tr(g.reason) : format('When the last circle fills, everyone can claim {0}', reward)}><Ray size={18}/>{dot || wide.promise <= beside ? reward : ''}</span>
    {/if}
  </span>{/if}
  {/if}
</div>

{#if tip}<div class="mount"><div class="tip" use:lift style:left="{tip.x}px" style:top="{tip.y}px">{tip.text}</div></div>{/if}

{#if open && trigger && g.on}
  <div class="mount"><div class="panel" role="dialog" aria-label={t('Trades today')} tabindex="-1" use:lift use:popup={{ trigger, close: () => open = false }}>
    <div class="top">
      <strong>{met ? t('We did it!') : left === 1 ? t('One more trade to go') : format('{0} more trades to go', left)}</strong>
      <p>{g.claimed ? format('You have your {0}. See you tomorrow.', reward) : met ? format('Everyone can claim {0} for the next {1}.', reward, until)
        : format('Reach {0} together and everyone can claim {1}.', n, reward)}</p>
      {#if g.reason}<p class="reason">{tr(g.reason)}</p>{/if}
    </div>
    <div class="week">
      {#each week as day}<span class:done={day.done} class:today={day.today}><i>{#if day.done}<Check size={12} strokeWidth={3}/>{/if}</i>{day.name}</span>{/each}
    </div>
    <p class="run"><Flame size={14}/>{g.streak > 0 ? inRow(g.streak) : t('A new streak starts with today’s goal')}</p>
    <div class="list">
      {#each [...g.trades].reverse() as trade}
        <div><b>{orn(trade.orn)} ORN</b><span>{ago(trade.at, d, session.now)}</span></div>
      {:else}<div><span>{t('No trades yet today. Yours could be the first.')}</span></div>{/each}
    </div>
    <p class="foot">{d.join(format('Trades of {0} SOL or more count, once a day for the same two people.', least), format('New circles in {0}, at {1} your time.', until, clock))}</p>
  </div></div>
{/if}

{:else}<div class="goal" data-tauri-drag-region></div>{/if}

{#if session.popped}
  {#key session.popped}<Toast><div class="pop" role="status" onanimationend={e => { if (e.target === e.currentTarget) session.popped = undefined; }}><Ray size={22}/><b>+{rays(session.popped.rays)}</b></div></Toast>{/key}
{:else if session.problem}
  <Toast><p class="refused" role="alert">{engineText(session.problem, d)}</p></Toast>
{/if}


<style>
  .goal { --fill: var(--good); flex: 1; min-width: 0; display: flex; align-items: center; justify-content: center; gap: 14px; align-self: stretch; font-size: 13px; font-variant-numeric: tabular-nums; white-space: nowrap; }
  /* Copies of every wording the bar can show, only to know how wide each one is. */
  .measure { position: absolute; width: 0; height: 0; overflow: hidden; visibility: hidden; }
  .measure > * { width: max-content; }
  .measure .claim::after { content: none; }
  .open { display: flex; align-items: center; gap: 9px; min-height: 34px; color: var(--dim); flex: none; }
  .open:hover .name { color: var(--ink); }
  .count { font-weight: 560; color: var(--ink); }
  .count i { font-style: normal; font-weight: 480; color: var(--dim); }
  .ring circle { fill: none; stroke: var(--stroke); stroke-width: 3; }
  .ring .arc { stroke: var(--fill); stroke-linecap: round; transform: rotate(-90deg); transform-origin: center; transition: stroke-dasharray .7s cubic-bezier(.3,1,.4,1), stroke .5s; }

  .track { display: flex; align-items: center; flex: none; }
  .node { position: relative; display: grid; place-items: center; flex: none; width: var(--s); height: 34px; }
  /* An empty circle never leaves: the line runs up to it, colour grows inside it, then the checkmark is drawn on top. */
  .node span { position: relative; display: grid; place-items: center; width: var(--s); height: var(--s); border-radius: 50%; color: #07130d;
    box-shadow: inset 0 0 0 max(1.5px, calc(var(--s) * .09)) color-mix(in srgb, var(--dim) 48%, transparent); transition: box-shadow .3s, scale .2s; }
  .node.next span { transition: box-shadow .35s .7s, scale .2s; }
  .node span::before { content: ''; position: absolute; inset: 0; border-radius: 50%; background: var(--fill); transform: scale(0); transition: transform .34s .32s cubic-bezier(.3,.9,.4,1), background .5s .95s; }
  .node:hover span { scale: 1.14; }
  .node.next span, .node.on span { box-shadow: inset 0 0 0 max(1.5px, calc(var(--s) * .09)) var(--fill); }
  .node.on span::before { transform: none; }
  .node :global(svg) { position: relative; stroke-dasharray: 30; stroke-dashoffset: 30; transition: stroke-dashoffset .12s; }
  .node.on :global(svg) { stroke-dashoffset: 0; transition: stroke-dashoffset .4s .6s ease-out; }
  .line { position: relative; flex: none; width: var(--g); height: 2px; background: color-mix(in srgb, var(--dim) 48%, transparent); }
  .line::after { content: ''; position: absolute; inset: 0; background: var(--fill); transform: scaleX(0); transform-origin: left; transition: transform .34s ease-out, background .5s .95s; }
  .line.on::after { transform: none; }
  /* The goal is met: sunlight runs along the line to the prize. */
  .met { --fill: #ffce73; }
  .met .node span { transition: box-shadow .5s .95s, scale .2s; }
  /* The last stretch reaches the prize after the last circle fills. */
  .met .line:last-child::after { transition: transform .34s .72s ease-out, background .5s .95s; }

  .count { text-align: right; }
  .prize { display: flex; align-items: center; flex: none; margin-left: -4px; }
  .promise :global(svg), .got :global(svg), .claim :global(svg) { vertical-align: 0; }
  .promise, .got, .claim, .streak { display: inline-flex; align-items: center; gap: 7px; }
  .promise { color: var(--dim); }
  .got { color: var(--ink); }
  .claim { position: relative; overflow: hidden; min-height: 30px; padding: 0 13px 0 4px; border-radius: 99px; font-weight: 620; color: #2b1a00; background: linear-gradient(100deg, #ffe29f, #ffbe66 60%, #ffa9b8); }
  .claim.arrive { animation: arrive .5s cubic-bezier(.2,1.6,.4,1) both; }
  .claim.bare { padding: 0 4px; }
  .claim em { display: grid; place-items: center; width: 23px; height: 23px; border-radius: 50%; background: #2b1a00; }
  .claim::after { content: ''; position: absolute; inset: 0; background: linear-gradient(100deg, transparent 35%, #fffb 50%, transparent 65%); transform: translateX(-110%); animation: sweep 3.4s 1.6s ease-in-out infinite; }
  .claim:enabled:hover { filter: brightness(1.06); }
  .streak { flex: none; gap: 4px; min-height: 34px; color: #ffb46b; font-weight: 560; }

  .mount { display: contents; }
  .tip { position: fixed; z-index: 40; transform: translateX(-50%); padding: 6px 10px; border-radius: 7px; background: var(--selected); border: 1px solid var(--stroke); color: var(--ink); font-size: 12.5px; white-space: nowrap; pointer-events: none; }
  .panel { position: fixed; z-index: 39; width: min(330px, calc(100vw - 16px)); max-height: none !important; overflow: hidden; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); box-shadow: 0 18px 50px #000a; font-size: 13px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .panel > * { padding: 13px 18px; }
  .panel > * + * { border-top: 1px solid var(--stroke); }
  .top strong { font-size: 15.5px; font-weight: 580; color: var(--ink); }
  .top p { margin-top: 3px; line-height: 1.45; }
  .top .reason { color: var(--ink); }
  .week { display: flex; justify-content: space-between; padding-bottom: 6px; }
  .week span { display: grid; justify-items: center; gap: 6px; font-size: 12px; }
  .week i { display: grid; place-items: center; width: 22px; height: 22px; border-radius: 50%; color: #2b1a00; box-shadow: inset 0 0 0 1.5px var(--stroke); }
  .week .done i { background: #ffce73; box-shadow: none; }
  .week .today { color: var(--ink); font-weight: 600; }
  .week .today:not(.done) i { box-shadow: inset 0 0 0 1.5px var(--good); }
  .panel .run { display: flex; align-items: center; gap: 6px; border-top: 0; padding-top: 4px; color: #ffb46b; }
  .list { padding: 0; max-height: 132px; overflow-y: auto; }
  .list div { display: flex; justify-content: space-between; padding: 8px 18px; }
  .list div + div { border-top: 1px solid var(--divider); }
  .list b { font-weight: 520; color: var(--ink); }
  .foot { font-size: 12px; line-height: 1.5; }

  .pop { display: flex; align-items: center; gap: 9px; padding: 9px 18px 9px 12px; border-radius: 99px; border: 1px solid #ffd36b66; background: linear-gradient(135deg, color-mix(in oklab, var(--rail) 86%, #ffbd50), var(--rail) 60%, color-mix(in oklab, var(--rail) 84%, #c7a6ff)); box-shadow: 0 6px 22px #0006, 0 0 26px #ffbd5038; animation: pop 3s ease both; }
  .pop b { font-size: 15px; font-weight: 650; background: linear-gradient(90deg, #ffe29f, #ffb36b 40%, #ff9ec7 75%, #c7a6ff); -webkit-background-clip: text; background-clip: text; color: transparent; }

  .refused { margin: 0; padding: 10px 16px; border-radius: 12px; background: var(--rail, var(--surface)); color: var(--ink); border: 1px solid var(--stroke); box-shadow: 0 10px 30px #0005; font-size: 13px; }
  /* On the light themes the warm tones deepen, as the Ray itself does (Ray.svelte). */
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) :is(.streak, .run) { color: #a45b07; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) .pop b {
    background: linear-gradient(90deg, #a45b07, #c2410c 50%, #be185d); -webkit-background-clip: text; background-clip: text; }

  @keyframes arrive { from { transform: scale(.5); opacity: 0; } to { transform: none; opacity: 1; } }
  @keyframes sweep { 0%, 55% { transform: translateX(-110%); } 100% { transform: translateX(110%); } }
  @keyframes pop { 0% { transform: translateY(-14px) scale(.55); opacity: 0; } 14%, 84% { transform: none; opacity: 1; } 100% { transform: translateY(-16px); opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .goal *, .goal *::after, .pop { animation-duration: .01s !important; animation-iteration-count: 1 !important; transition: none !important; } .pop { animation-duration: 3s !important; } }
</style>
