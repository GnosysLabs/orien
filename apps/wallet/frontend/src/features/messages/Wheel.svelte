<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import { display } from '../../preferences.svelte.ts';
  import type { Wheel } from '../../services/messages.ts';

  let { wheel, spin, busy, close, finished }: {
    wheel: Wheel; spin: () => Promise<Wheel>; busy: boolean; close: () => void; finished: () => Promise<void>;
  } = $props();
  const { t, settings } = display();

  // Each slice: a light and a deep shade; the top prize is black and gold.
  const colors = [['#ffe27a', '#e0a325'], ['#ff6b74', '#b81f2c'], ['#7fb0ff', '#2b5fd9'], ['#6fe0a6', '#1f9a5c'], ['#c79bff', '#7a3fe0'], ['#3a2a12', '#0d0904']];
  const ink = ['#3a2604', '#fff', '#fff', '#08341d', '#fff', '#ffd75e'];
  const confetti = ['#f2c94c', '#ffe27a', '#e8404a', '#7fb0ff', '#6fe0a6', '#c79bff', '#fff'];
  const r = 100;
  const point = (deg: number, radius: number) => [Math.sin(deg * Math.PI / 180) * radius, -Math.cos(deg * Math.PI / 180) * radius] as const;
  const f = (n: number) => n.toFixed(2);

  let current = $state.raw<Wheel>(untrack(() => wheel));
  let turn = $state(0);
  let instant = $state(true);
  let spinning = $state(false);
  let won = $state(false);
  let winning = $state(-1);
  let issue = $state('');
  let ticking = $state(false);
  let bits = $state.raw<{ id: number; x: number; y: number; r: number; delay: number; color: string }[]>([]);
  let disc: SVGGElement | undefined = $state();
  let frame = 0;
  let timers: ReturnType<typeof setTimeout>[] = [];
  let burst = 0;

  const n = $derived(current.prizes.length || 6);
  const step = $derived(360 / n);
  const spins = $derived(current.spins);
  const total = $derived(Math.round(spins.reduce((sum, s) => sum + Number(s.orn || 0), 0) * 100) / 100);
  const left = $derived(current.spins_left ?? (current.can_spin ? 1 : 0));
  const hours = $derived(Math.min(24, current.hours || 0));
  const tiers = $derived(current.tiers ?? []);
  const next = $derived(tiers.find(tier => tier.hours > hours));
  const used = $derived(spins.length);
  const resting = $derived(!spinning && !busy);
  const last = $derived(spins.at(-1));
  const until = $derived.by(() => {
    const all = Math.ceil(Math.max(0, current.next - Date.now() / 1000) / 60), h = Math.floor(all / 60), m = all % 60;
    return h ? h + 'h ' + m + 'm' : m + 'm';
  });
  const bulbs = $derived(Array.from({ length: 24 }, (_, i) => point(i * 15, 110)));

  // Land where the last spin stopped, with no animation.
  $effect(() => {
    const slot = untrack(() => last?.slot);
    if (slot != null && untrack(() => turn) === 0) aim(slot, false);
  });
  onDestroy(() => { cancelAnimationFrame(frame); timers.forEach(clearTimeout); });

  function aim(slot: number, fast: boolean) {
    const target = 360 - (slot + 0.5) * step + (Math.random() - 0.5) * step * 0.6;
    let to = turn - (turn % 360) + target;
    if (fast) to += 360 * 7;
    instant = !fast;
    turn = to;
    if (!fast) requestAnimationFrame(() => { instant = false; });
  }
  function wait(ms: number) { return new Promise<void>(done => timers.push(setTimeout(done, ms))); }
  function watch() {
    let before = -1;
    const tick = () => {
      if (!spinning || !disc) return;
      const m = new DOMMatrix(getComputedStyle(disc).transform);
      const angle = ((Math.atan2(m.b, m.a) * 180 / Math.PI) + 360) % 360;
      const at = Math.floor(angle / step);
      if (before >= 0 && at !== before) { ticking = false; requestAnimationFrame(() => { ticking = true; }); }
      before = at;
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
  }
  function pop(big: boolean) {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const made = Array.from({ length: big ? 120 : 60 }, (_, i) => {
      const a = Math.random() * Math.PI * 2, d = 90 + Math.random() * (big ? 190 : 130);
      return { id: ++burst, x: Math.cos(a) * d, y: Math.sin(a) * d, r: Math.random() * 720 - 360, delay: Math.random() * .15, color: confetti[i % confetti.length]! };
    });
    bits = made;
    timers.push(setTimeout(() => { bits = []; }, 1800));
  }
  async function go() {
    if (spinning || busy || !current.can_spin) return;
    issue = ''; spinning = true; won = false; winning = -1;
    watch();
    // It starts turning at once, and slows onto the prize once known.
    instant = false; turn += 900;
    try {
      const result = await spin();
      const slot = result.spins.at(-1)?.slot ?? 0;
      await wait(900);
      aim(slot, true);
      await wait(5300);
      spinning = false; won = true; winning = slot;
      pop(slot >= result.prizes.length - 2);
      current = result;
      void finished();
    } catch (error) {
      spinning = false;
      issue = typeof error === 'string' ? error : error instanceof Error ? error.message : 'Something went wrong';
    }
  }
  const slice = (i: number) => {
    const [x1, y1] = point(i * step, r), [x2, y2] = point((i + 1) * step, r);
    return 'M0 0L' + f(x1) + ' ' + f(y1) + 'A' + r + ' ' + r + ' 0 0 1 ' + f(x2) + ' ' + f(y2) + 'Z';
  };
</script>

<div class="stage">
  <h3>{t('Lucky wheel')}</h3>
  <div class="wheel" class:spinning class:won>
    <svg viewBox="-120 -120 240 240" aria-hidden="true">
      <defs>
        {#each colors as [a, b], i}
          <radialGradient id={'wh-g' + i} cx="0" cy="0" r={r} gradientUnits="userSpaceOnUse"><stop offset="0.15" stop-color={a}/><stop offset="1" stop-color={b}/></radialGradient>
        {/each}
        <linearGradient id="wh-gold" x1="0" y1="-1" x2="0" y2="1"><stop offset="0" stop-color="#fff3c4"/><stop offset=".45" stop-color="#f2c94c"/><stop offset="1" stop-color="#9c6512"/></linearGradient>
        <radialGradient id="wh-hub" cx="-.3" cy="-.3" r="1.2"><stop offset="0" stop-color="#fff6d0"/><stop offset=".5" stop-color="#f2c94c"/><stop offset="1" stop-color="#9c6512"/></radialGradient>
      </defs>
      <g class="disc" class:instant bind:this={disc} style:transform={'rotate(' + turn + 'deg)'}>
        {#each current.prizes as prize, i}
          {@const mid = (i + .5) * step}
          <path class="slice" class:win={won && winning === i} d={slice(i)} fill={'url(#wh-g' + i % colors.length + ')'} stroke="#f7d774" stroke-width="1.6"/>
          <g transform={'rotate(' + mid + ')'}>
            <text x="0" y={f(-r * .68)} text-anchor="middle" dominant-baseline="middle" font-size={prize.orn.length > 2 ? 19 : 23} font-weight="900" fill={ink[i % ink.length]} stroke="rgba(0,0,0,.18)" stroke-width=".6">{prize.orn}</text>
            <text x="0" y={f(-r * .47)} text-anchor="middle" dominant-baseline="middle" font-size="8.5" font-weight="800" letter-spacing="1" fill={ink[i % ink.length]} opacity=".8">{i === n - 1 ? 'JACKPOT' : 'ORN'}</text>
          </g>
        {/each}
        <circle r={r * .995} fill="none" stroke="rgba(255,255,255,.12)" stroke-width="10" transform="scale(.96)"/>
      </g>
      <circle r="110" fill="none" stroke="#2a1d06" stroke-width="18"/><circle r="110" fill="none" stroke="url(#wh-gold)" stroke-width="14"/>
      <circle r="102.6" fill="none" stroke="rgba(0,0,0,.35)" stroke-width="1.5"/>
      {#each bulbs as [x, y], i}<circle class="bulb" class:odd={i % 2} cx={f(x)} cy={f(y)} r="3.6"/>{/each}
      <circle r="20" fill="url(#wh-hub)" stroke="#7a4f0e" stroke-width="2"/><circle r="12" fill="#1b1407"/>
      <text y="1" text-anchor="middle" dominant-baseline="middle" font-size="8" font-weight="900" fill="#f2c94c" letter-spacing=".5">ORN</text>
    </svg>
    <span class="pin" class:tick={ticking} onanimationend={() => ticking = false}></span>
    {#each bits as bit (bit.id)}
      <span class="bit" style:background={bit.color} style:--x={bit.x + 'px'} style:--y={bit.y + 'px'} style:--r={bit.r + 'deg'} style:animation-delay={bit.delay + 's'}></span>
    {/each}
  </div>

  {#if last && resting}
    <div class="won">
      {#if spins.length > 1}
        +{total} ORN<small>{spins.map(s => s.orn).join(' + ')} · {spins.length} spins</small>
      {:else}+{last.orn} ORN{/if}
    </div>
  {/if}

  <p class="text">
    {#if spinning || busy}Good luck!
    {:else if last && current.can_spin}You won {last.orn} ORN. You have {left === 1 ? '1 more spin' : left + ' more spins'} today.
    {:else if last}{last.status === 'paid' ? 'It’s in your wallet' : 'It’s on its way to your wallet'} {last.wallet}.{#if !next} More spins in {until}.{/if}
    {:else if current.can_spin}Every spin wins, and the group chat sees what you won.
    {:else if current.reason}{current.reason.charAt(0).toUpperCase() + current.reason.slice(1)}.{/if}
  </p>

  {#if tiers.length}
    <div class="tiers">
      <div class="head"><b>Mine more, spin more</b><span>{hours} of 24 hours mined</span></div>
      <div class="track">
        <div class="rail"><div class="fill" style:width={hours / 24 * 100 + '%'}></div></div>
        {#each tiers as tier, i}
          {@const state = i < used ? 'used' : hours >= tier.hours ? 'ready' : 'locked'}
          <div class={'tok ' + state} style:left={tier.hours / 24 * 100 + '%'} title={'Spin ' + tier.spins + ', ' + (state === 'locked' ? 'unlocks at ' + tier.hours + ' hours' : state === 'used' ? 'spun' : 'ready')}>
            <span class="coin">{#if state === 'used'}<Check size={13} strokeWidth={3.2}/>{:else}{tier.spins}{/if}</span><i class="tip"></i><small>{tier.hours}h</small>
          </div>
        {/each}
      </div>
      <div class="foot">
        {#if !next}You've unlocked all {tiers.at(-1)!.spins} spins today.
        {:else}Mine {next.hours - hours} more {next.hours - hours === 1 ? 'hour' : 'hours'} to unlock {hours < tiers[0]!.hours ? 'your first spin' : 'spin ' + next.spins}.{/if}
      </div>
    </div>
  {/if}

  {#if issue}<p class="problem" role="alert">{issue}</p>{/if}
  <div class="buttons">
    <button class="action" disabled={spinning} onclick={close}>{t('Close')}</button>
    {#if current.can_spin || spinning}
      <button class="spin" disabled={spinning || busy} onclick={go}>{spinning ? 'Spinning…' : left > 1 ? 'Spin (' + left + ' left)' : spins.length ? 'Spin again' : 'Spin'}</button>
    {/if}
  </div>
  <small class="odds">Prizes {current.prizes[0]?.orn} to {current.prizes.at(-1)?.orn} ORN, paid to your linked wallet. {current.remaining} ORN left today.</small>
  <small class="reset">{new Date(current.next * 1000).toLocaleString(settings.language)}</small>
</div>

<style>
  .stage { position: relative; display: grid; gap: 0; justify-items: center; text-align: center; margin: -15px -20px -21px; padding: 24px 20px 20px;
    background: radial-gradient(120% 70% at 50% 28%, rgba(255,196,64,.16), transparent 62%), radial-gradient(90% 60% at 50% 100%, rgba(166,107,255,.14), transparent 70%), var(--surface); }
  h3 { font-size: 22px; font-weight: 800; letter-spacing: -.01em; text-transform: uppercase; margin: 0;
    background: linear-gradient(180deg, #fff3c4, #f2c94c 45%, #c98a1e); -webkit-background-clip: text; background-clip: text; color: transparent;
    filter: drop-shadow(0 2px 8px rgba(242,201,76,.35)); }
  .wheel { position: relative; width: min(290px, 74vw); aspect-ratio: 1; margin: 20px auto 0; }
  .wheel::before { content: ''; position: absolute; inset: -14px; border-radius: 50%; z-index: 0; opacity: .55; filter: blur(18px);
    background: conic-gradient(#f2c94c, #e8404a, #a66bff, #4f8cff, #3fbf7f, #f2c94c); animation: halo 8s linear infinite; transition: opacity .4s; }
  .wheel.spinning::before { opacity: .95; animation-duration: 1.4s; }
  @keyframes halo { to { transform: rotate(360deg); } }
  svg { position: relative; z-index: 1; width: 100%; height: 100%; display: block; overflow: visible; filter: drop-shadow(0 10px 22px rgba(0,0,0,.5)); }
  .disc { transform-box: view-box; transform-origin: 0 0; transition: transform 5.2s cubic-bezier(.1,.75,.08,1); }
  .disc.instant { transition: none; }
  .bulb { fill: #fff6d0; animation: blink 1.2s steps(1) infinite; }
  .bulb.odd { animation-delay: .6s; }
  .spinning .bulb { animation-duration: .22s; }
  .spinning .bulb.odd { animation-delay: .11s; }
  .won .bulb { animation-duration: .35s; }
  @keyframes blink { 0% { fill: #fff6d0; filter: drop-shadow(0 0 3px #ffd75e); } 50% { fill: #7a5a12; filter: none; } }
  .slice.win { animation: win .5s ease-in-out 4 alternate; }
  @keyframes win { to { filter: brightness(1.45) saturate(1.2); } }
  .pin { position: absolute; z-index: 2; top: -14px; left: 50%; width: 38px; height: 50px; margin-left: -19px; transform-origin: 50% 8px;
    background: #fff; clip-path: polygon(0 0, 100% 0, 100% 30%, 50% 100%, 0 30%); }
  .pin::after { content: ''; position: absolute; inset: 3px 3.5px 5px; clip-path: polygon(0 0, 100% 0, 100% 30%, 50% 100%, 0 30%);
    background: linear-gradient(180deg, #ffb066, #ff7a1a 50%, #e0520a); }
  .pin.tick { animation: tick .12s ease-out; }
  @keyframes tick { 40% { transform: rotate(-22deg); } }
  .bit { position: absolute; z-index: 3; left: 50%; top: 50%; width: 8px; height: 14px; border-radius: 2px; pointer-events: none;
    animation: burst 1.5s cubic-bezier(.15,.7,.3,1) forwards; }
  @keyframes burst { 0% { transform: translate(-50%,-50%) rotate(0) scale(.4); opacity: 1; }
    100% { transform: translate(calc(-50% + var(--x)), calc(-50% + var(--y))) rotate(var(--r)) scale(1); opacity: 0; } }
  .won { margin-top: 14px; font-size: 34px; font-weight: 800; letter-spacing: -.02em; animation: pop .6s cubic-bezier(.2,1.6,.4,1);
    background: linear-gradient(180deg, #fff3c4, #f2c94c 50%, #d4932a); -webkit-background-clip: text; background-clip: text; color: transparent; filter: drop-shadow(0 3px 12px rgba(242,201,76,.45)); }
  .won small { display: block; margin-top: 2px; font-size: 13px; font-weight: 600; letter-spacing: 0; color: var(--dim); -webkit-text-fill-color: var(--dim); }
  @keyframes pop { 0% { transform: scale(.3); opacity: 0; } 100% { transform: scale(1); opacity: 1; } }
  .text { margin: 16px auto 0; max-width: 300px; color: var(--dim); font-size: 13px; line-height: 1.45; white-space: normal; }
  .tiers { width: min(312px, 100%); margin: 16px auto 0; padding: 14px 14px 12px; border-radius: 16px; text-align: left; box-sizing: border-box;
    background: rgba(242,201,76,.06); box-shadow: inset 0 0 0 1px rgba(242,201,76,.16); }
  .head { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 2px 10px; }
  .head b { color: #f2c94c; font-size: 11.5px; font-weight: 800; letter-spacing: .06em; text-transform: uppercase; white-space: nowrap; }
  .head span { color: var(--dim); font-size: 12px; white-space: nowrap; }
  .track { position: relative; height: 66px; margin: 8px 13px 0; }
  .rail { position: absolute; left: 0; right: 0; top: 37px; height: 6px; border-radius: 3px; background: var(--selected); }
  .fill { position: absolute; left: 0; top: 0; bottom: 0; border-radius: 3px; background: linear-gradient(90deg, #d4932a, #f2c94c 70%, #ffe27a);
    box-shadow: 0 0 10px rgba(242,201,76,.45); transition: width .6s cubic-bezier(.2,.8,.2,1); }
  .tok { position: absolute; top: 0; width: 26px; margin-left: -13px; display: grid; justify-items: center; }
  .coin { width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center; font-size: 12px; font-weight: 900;
    background: var(--selected); color: var(--dim); box-shadow: inset 0 0 0 1.5px var(--stroke); }
  .tip { width: 2px; height: 9px; margin-top: 1px; background: var(--stroke); }
  .tok small { margin-top: 10px; color: var(--dim); font-size: 11px; font-weight: 600; white-space: nowrap; }
  .ready .coin { background: linear-gradient(180deg, #ffe27a, #f2c94c 50%, #d4932a); color: #3a2604; box-shadow: 0 0 0 3px rgba(242,201,76,.22), 0 0 14px rgba(242,201,76,.55); animation: ready 1.8s ease-in-out infinite; }
  .used .coin { background: rgba(242,201,76,.2); color: #f2c94c; box-shadow: inset 0 0 0 1.5px rgba(242,201,76,.5); }
  .ready .tip, .used .tip { background: #f2c94c; }
  .ready small, .used small { color: var(--ink); }
  @keyframes ready { 50% { transform: scale(1.08); } }
  .foot { margin-top: 4px; color: var(--dim); font-size: 12.5px; line-height: 1.45; }
  .problem { margin: 12px 0 0; color: #ff6b74; }
  .buttons { display: flex; gap: 10px; width: min(312px, 100%); margin-top: 20px; }
  .buttons button { flex: 1; height: 42px; min-width: 0; border-radius: 12px; }
  .spin { flex: 1.5; background: linear-gradient(180deg, #ffe27a, #f2c94c 45%, #d4932a); color: #3a2604; font-weight: 800; letter-spacing: .04em; text-transform: uppercase; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
    border: 0; box-shadow: 0 6px 18px rgba(242,201,76,.3), inset 0 1px 0 rgba(255,255,255,.6); }
  .spin:not(:disabled) { animation: breathe 1.8s ease-in-out infinite; }
  .spin:disabled { opacity: .7; }
  @keyframes breathe { 50% { transform: scale(1.04); box-shadow: 0 0 24px rgba(242,201,76,.45); } }
  .odds, .reset { margin-top: 12px; line-height: 1.5; }
  .reset { margin-top: 2px; opacity: .7; }
  @media (prefers-reduced-motion: reduce) {
    .wheel::before, .bulb, .spin, .slice.win, .won, .ready .coin { animation: none !important; }
    .bit { display: none; }
  }
</style>
