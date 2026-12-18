<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import Mark from '../../components/Mark.svelte';
  import Check from '@lucide/svelte/icons/check';
  import { display } from '../../preferences.svelte.ts';
  import type { Wheel, WheelSpin } from '../../services/messages.ts';
  import { SPECKS, slice as paintOf, wheelSkin } from '../looks/skins.ts';

  /** `skin`: the wheel skin you wear from the Rays shop (an item id); the classic wheel without one. */
  let { wheel, spin, busy, close, finished, names = {}, skin }: {
    names?: Record<string, string>; skin?: string | null;
    wheel: Wheel; spin: () => Promise<Wheel>; busy: boolean; close: () => void; finished: () => Promise<void>;
  } = $props();
  const { t, tr, format, join, settings } = display();
  const uid = $props.id();

  // Each slice: a light and a deep shade, and its words' colour; the top prize
  // is black and gold. A skin repaints them, and the rim, hub, lights, pointer
  // and glow; the classic wheel keeps the plain 2.0 frame.
  const paint = $derived(wheelSkin(skin));
  const skinned = $derived(paint.key !== 'classic');
  const fx = $derived(paint.fx);
  const confetti = $derived(skinned ? [...paint.slices.map(([light]) => light), paint.jackpot[1], paint.glow, '#fff']
    : ['#f2c94c', '#ffe27a', '#e8404a', '#7fb0ff', '#6fe0a6', '#c79bff', '#fff']);
  const frame = $derived(skinned ? `--wh-divider:${paint.divider};--wh-glow:${paint.glow};--wh-bulb:${paint.bulb};--wh-pin:${paint.pointer};--wh-back:${paint.rimBack}` : undefined);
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
  let raf = 0;
  let timers: ReturnType<typeof setTimeout>[] = [];
  let burst = 0;

  const n = $derived(current.prizes.length || 6);
  const step = $derived(360 / n);
  // Today's spins pay Rays. Only on the day the wheel switched over can an
  // earlier ORN spin be among them; its slot is on the old wheel, so it is
  // counted but never used to aim this one.
  const spins = $derived(current.spins ?? []);
  // A Market from before the switch answers the ORN wheel (prizes in `orn`):
  // its slices say ORN and its own spins aim it.
  const ornWheel = $derived(current.unit !== 'rays' && current.prizes.length > 0 && current.prizes.every(p => p.rays == null));
  const rays = $derived(spins.filter(s => s.rays != null));
  const total = $derived(rays.reduce((sum, s) => sum + (s.rays ?? 0), 0));
  // An ORN spin from before the switch was paid to a wallet: shown as "+1 ORN".
  const orn = $derived(Math.round(spins.reduce((sum, s) => sum + (s.rays == null ? Number(s.orn || 0) : 0), 0) * 100) / 100);
  const mixed = $derived(rays.length > 0 && rays.length < spins.length);
  const number = (value: number) => value.toLocaleString(settings.language);
  const winOf = (s: WheelSpin) => s.rays != null ? format('{0} Rays', s.rays) : format('{0} ORN', Number(s.orn || 0));
  const left = $derived(current.spins_left ?? (current.can_spin ? 1 : 0));
  const hours = $derived(Math.min(24, current.hours || 0));
  const tiers = $derived(current.tiers ?? []);
  const next = $derived(tiers.find(tier => tier.hours > hours));
  const used = $derived(spins.length);
  const resting = $derived(!spinning && !busy);
  const last = $derived(spins.at(-1));
  const need = $derived(next ? next.hours - hours : 0);
  const until = $derived.by(() => {
    const all = Math.ceil(Math.max(0, current.next - Date.now() / 1000) / 60), h = Math.floor(all / 60), m = all % 60;
    return h ? h + 'h ' + m + 'm' : m + 'm';
  });
  const wallet = (address: string) => names[address] || (address.length > 20 ? address.slice(0, 8) + '…' + address.slice(-6) : address);
  // The Market's own English, as a sentence.
  const sentence = (text: string) => { const said = tr(text); return said.charAt(0).toUpperCase() + said.slice(1) + (/[.!?。！？]$/.test(said) ? '' : '.'); };
  // A slice's words shrink to fit: "1,000" and longer words for JACKPOT.
  const amountSize = (text: string) => text.length > 3 ? 15 : text.length > 2 ? 18 : 22;
  const unitSize = (text: string) => Math.max(5, Math.min(8, 56 / text.length));
  const bulbs = $derived(Array.from({ length: 24 }, (_, i) => point(i * 15, 110)));

  // Land where the last spin stopped, with no animation.
  $effect(() => {
    const slot = untrack(() => (ornWheel ? spins : rays).at(-1)?.slot);
    if (slot != null && untrack(() => turn) === 0) aim(slot);
  });
  onDestroy(() => { cancelAnimationFrame(raf); timers.forEach(clearTimeout); });

  function aim(slot: number) {
    const target = 360 - (slot + 0.5) * step + (Math.random() - 0.5) * step * 0.6;
    instant = true;
    turn = turn - (turn % 360) + target;
  }
  const SPEED = 720; // degrees a second at full speed
  // One continuous spin: it builds up to full speed at once, keeps going until
  // the prize is known, then slows down from that same speed onto the prize.
  function run(prize: Promise<number>): Promise<void> {
    return new Promise<void>(done => {
      const from = turn, start = performance.now();
      const ramp = 900;
      let angle = from, before = -1;
      let slot: number | null = null, failed = false;
      let stop: { at: number; from: number; to: number; time: number } | null = null;
      prize.then(v => { slot = v; }, () => { failed = true; });
      const put = (deg: number) => {
        angle = deg;
        if (disc) disc.style.transform = 'rotate(' + deg + 'deg)';
        const at = Math.floor((((deg % 360) + 360) % 360) / step);
        if (before >= 0 && at !== before) { ticking = false; requestAnimationFrame(() => { ticking = true; }); }
        before = at;
      };
      const tick = (now: number) => {
        if (failed) { turn = angle; done(); return; }
        if (stop) {
          const p = Math.min(1, (now - stop.at) / stop.time);
          put(stop.from + (stop.to - stop.from) * (1 - Math.pow(1 - p, 3)));
          if (p >= 1) { turn = angle; done(); return; }
        } else {
          const e = now - start;
          // the ramp is an ease-in, so the angle under it is e²/(2·ramp) of full speed
          put(e >= ramp ? from + SPEED * (ramp / 2 + (e - ramp)) / 1000 : from + SPEED * (e * e / (2 * ramp)) / 1000);
          if (slot != null && e >= ramp) {
            // Decelerate with a cubic ease-out, which starts at 3·distance/time:
            // choose the distance so that start speed is exactly the current one.
            const target = 360 - (slot + 0.5) * step + (Math.random() - 0.5) * step * 0.6;
            let to = angle - (angle % 360) + target;
            while (to - angle < 1080) to += 360;
            stop = { at: now, from: angle, to, time: 3 * (to - angle) / SPEED * 1000 };
          }
        }
        raf = requestAnimationFrame(tick);
      };
      raf = requestAnimationFrame(tick);
    });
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
    instant = true;
    const got: { result?: Wheel; reason?: unknown } = {};
    try {
      const request = spin().then(r => { got.result = r; return r.spins.at(-1)?.slot ?? 0; }, e => { got.reason = e; throw e; });
      await run(request);
      const result = got.result;
      if (!result) throw got.reason;
      const slot = result.spins.at(-1)?.slot ?? 0;
      spinning = false; won = true; winning = slot;
      pop(slot >= result.prizes.length - 2);
      current = result;
      void finished();
    } catch (error) {
      spinning = false;
      issue = typeof error === 'string' ? tr(error) : error instanceof Error ? error.message : t('Something went wrong.');
    }
  }
  const slice = (i: number) => {
    const [x1, y1] = point(i * step, r), [x2, y2] = point((i + 1) * step, r);
    return 'M0 0L' + f(x1) + ' ' + f(y1) + 'A' + r + ' ' + r + ' 0 0 1 ' + f(x2) + ' ' + f(y2) + 'Z';
  };
</script>

<div class="stage">
  <div class={['wheel', fx && 'fx-' + fx, { spinning, won, skinned }]} style={frame}>
    <svg viewBox="-120 -120 240 240" aria-hidden="true">
      <defs>
        {#each current.prizes as _, i}
          {@const [light, deep] = paintOf(paint, i, n)}
          <radialGradient id={uid + '-g' + i} cx="0" cy="0" r={r} gradientUnits="userSpaceOnUse"><stop offset="0.15" stop-color={light}/><stop offset="1" stop-color={deep}/></radialGradient>
        {/each}
        {#if skinned}
          <linearGradient id={uid + '-rim'} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stop-color={paint.rim[0]}/><stop offset=".45" stop-color={paint.rim[1]}/><stop offset="1" stop-color={paint.rim[2]}/>
          </linearGradient>
          <radialGradient id={uid + '-hub'} cx=".36" cy=".3" r=".85">
            <stop offset="0" stop-color={paint.hub[0]}/><stop offset=".5" stop-color={paint.hub[1]}/><stop offset="1" stop-color={paint.hub[2]}/>
          </radialGradient>
        {/if}
        {#if fx === 'neon'}
          <filter id={uid + '-neon'} x="-50%" y="-50%" width="200%" height="200%">
            <feGaussianBlur stdDeviation="2.4" result="blur"/><feMerge><feMergeNode in="blur"/><feMergeNode in="blur"/><feMergeNode in="SourceGraphic"/></feMerge>
          </filter>
        {:else if fx === 'glint'}
          <clipPath id={uid + '-face'}><circle r={r}/></clipPath>
          <linearGradient id={uid + '-sheen'} x1="0" y1="0" x2="1" y2=".4">
            <stop offset=".38" stop-color="#fff" stop-opacity="0"/><stop offset=".5" stop-color="#fff" stop-opacity=".62"/><stop offset=".62" stop-color="#fff" stop-opacity="0"/>
          </linearGradient>
        {/if}
      </defs>
      {#if skinned}<circle r="113.5" fill={paint.rimBack}/>{/if}
      <g class="disc" class:instant bind:this={disc} style:transform={'rotate(' + turn + 'deg)'}>
        {#each current.prizes as _, i}
          <path class="slice" class:win={won && winning === i} d={slice(i)} fill={'url(#' + uid + '-g' + i + ')'}/>
        {/each}
        {#if fx === 'neon'}
          <g class="lines" stroke={paint.divider} filter={'url(#' + uid + '-neon)'}>
            {#each current.prizes as _, i}{@const [x, y] = point(i * step, r)}<path d={'M0 0L' + f(x) + ' ' + f(y)}/>{/each}
            <circle r={r - .7} fill="none"/>
          </g>
        {:else if fx === 'stars' || fx === 'twinkle'}
          <g class="specks">
            {#each SPECKS as [x, y, size], i}
              <circle cx={x} cy={y} r={size} style:animation-duration={2.4 + (i % 5) * .35 + 's'} style:animation-delay={-((i * 1.37) % 3) + 's'}/>
            {/each}
          </g>
        {/if}
        <g filter={fx === 'neon' ? 'url(#' + uid + '-neon)' : undefined}>
          {#each current.prizes as prize, i}
            {@const [, , ink] = paintOf(paint, i, n)}
            {@const amount = prize.rays != null ? number(prize.rays) : number(Number(prize.orn || 0))}
            {@const unit = i === n - 1 ? t('JACKPOT') : prize.rays != null ? 'RAYS' : 'ORN'}
            <g transform={'rotate(' + (i + .5) * step + ')'}>
              <text class="amount" fill={ink} x="0" y={f(-r * .68)} text-anchor="middle" dominant-baseline="middle" font-size={amountSize(amount)} font-weight="650">{amount}</text>
              <text class="unit" fill={ink} x="0" y={f(-r * .47)} text-anchor="middle" dominant-baseline="middle" font-size={unitSize(unit)} letter-spacing="1">{unit}</text>
            </g>
          {/each}
        </g>
      </g>
      {#if fx === 'glint'}
        <g clip-path={'url(#' + uid + '-face)'}><rect class="sheen" x={-r} y={-r} width={r * 2} height={r * 2} fill={'url(#' + uid + '-sheen)'}/></g>
      {/if}
      {#if skinned}
        <circle r="107" fill="none" stroke={'url(#' + uid + '-rim)'} stroke-width="7" filter={fx === 'neon' ? 'url(#' + uid + '-neon)' : undefined}/>
        <circle r="103.5" fill="none" stroke={paint.rimBack} stroke-opacity=".6" stroke-width=".8"/>
      {:else}
        <circle class="rim" r="107" fill="none" stroke-width="7"/>
      {/if}
      <g filter={fx === 'neon' ? 'url(#' + uid + '-neon)' : undefined}>
        {#each bulbs as [x, y], i}<circle class="bulb" class:odd={i % 2} cx={f(x)} cy={f(y)} r="2.2"/>{/each}
      </g>
      {#if skinned}
        <circle r="17" fill={'url(#' + uid + '-hub)'} stroke={paint.hubEdge} stroke-width="1.6"/>
        <circle r="11.5" fill="none" stroke={paint.hubEdge} stroke-opacity=".55" stroke-width=".7"/>
        <circle r="5.5" fill={paint.hubCore}/><circle r="1.6" fill={paint.hubInk}/>
      {:else}
        <circle class="hub" r="17"/><circle class="core" r="5"/>
      {/if}
    </svg>
    <span class="pin" class:tick={ticking} onanimationend={() => ticking = false}></span>
    {#each bits as bit (bit.id)}
      <span class="bit" style:background={bit.color} style:--x={bit.x + 'px'} style:--y={bit.y + 'px'} style:--r={bit.r + 'deg'} style:animation-delay={bit.delay + 's'}></span>
    {/each}
  </div>

  {#if last && resting}
    <div class="won">
      {rays.length ? format('+{0} Rays', total) : '+' + format('{0} ORN', orn)}
      {#if spins.length > 1}<small>{format('{0} in {1} spins', spins.map(s => mixed ? winOf(s) : number(s.rays ?? Number(s.orn || 0))).join(' + '), spins.length)}</small>{/if}
    </div>
  {/if}

  <p class="text">
    {#if spinning || busy}{t('Good luck!')}
    {:else if last && current.can_spin}{join(format('You won {0}.', winOf(last)), left === 1 ? t('You have 1 more spin today.') : format('You have {0} more spins today.', left))}
    {:else if last && last.rays != null}{join(t('Added to your Rays. Spend them in the Rays shop.'), !next && format('More spins in {0}.', until))}
    {:else if last}
      {@const [before, after] = t(last.status === 'paid' ? 'It’s in your wallet {0}.' : 'It’s on its way to your wallet {0}.').split('{0}')}
      {before}<span class="who"><Mark size={13}/>{wallet(last.wallet)}</span>{join(after, !next && format('More spins in {0}.', until))}
    {:else if current.can_spin}{t('Every spin wins, and the group chat sees what you won.')}
    {:else if current.reason}{sentence(current.reason)}{/if}
  </p>

  {#if tiers.length}
    <div class="tiers">
      <div class="head"><b>{t('Mine more, spin more')}</b><span>{format('{0} of {1} hours mined', hours, 24)}</span></div>
      <div class="track">
        <div class="rail"><div class="fill" style:width={hours / 24 * 100 + '%'}></div></div>
        {#each tiers as tier, i}
          {@const state = i < used ? 'used' : hours >= tier.hours ? 'ready' : 'locked'}
          <div class={'tok ' + state} style:left={tier.hours / 24 * 100 + '%'}
            title={state === 'locked' ? format('Spin {0}, unlocks at {1} hours', tier.spins, tier.hours) : format(state === 'used' ? 'Spin {0}, spun' : 'Spin {0}, ready', tier.spins)}>
            <span class="coin">{#if state === 'used'}<Check size={13} strokeWidth={3.2}/>{:else}{tier.spins}{/if}</span><i class="tip"></i><small>{format('{0} h', tier.hours)}</small>
          </div>
        {/each}
      </div>
      <div class="foot">
        {#if !next}{format("You've unlocked all {0} spins today.", tiers.at(-1)!.spins)}
        {:else if hours < tiers[0]!.hours}{need === 1 ? t('Mine 1 more hour to unlock your first spin.') : format('Mine {0} more hours to unlock your first spin.', need)}
        {:else}{need === 1 ? format('Mine 1 more hour to unlock spin {0}.', next.spins) : format('Mine {0} more hours to unlock spin {1}.', need, next.spins)}{/if}
      </div>
    </div>
  {/if}

  {#if issue}<p class="problem" role="alert">{issue}</p>{/if}
  <div class="buttons">
    <button class="action" disabled={spinning} onclick={close}>{t('Close')}</button>
    {#if current.can_spin || spinning}
      <button class="action primary spin" disabled={spinning || busy} onclick={go}>{spinning ? t('Spinning…') : left > 1 ? format('Spin ({0} left)', left) : spins.length ? t('Spin again') : t('Spin')}</button>
    {/if}
  </div>
  {#if current.prizes.length && !ornWheel}
    <small class="odds">{format('Prizes {0} to {1} Rays, added to your Rays at once.', current.prizes[0]!.rays, current.prizes.at(-1)!.rays)}</small>
  {/if}
  <small class="odds">{format('Resets {0}', new Date(current.next * 1000).toLocaleString(settings.language))}</small>
</div>

<style>
  .stage { display: grid; justify-items: center; text-align: center; gap: 0; }
  .wheel { position: relative; width: min(270px, 74vw); aspect-ratio: 1; margin: 22px auto 0; }
  .wheel::before { content: ''; position: absolute; inset: -10px; border-radius: 50%; opacity: 0; filter: blur(22px); background: var(--wh-glow, var(--accent)); transition: opacity .4s; }
  .wheel.spinning::before, .wheel.won::before { opacity: .22; }
  /* A skin's own light stays faintly behind it, and brightens while it turns. */
  .wheel.skinned::before { opacity: .16; }
  .wheel.skinned:is(.spinning, .won)::before { opacity: .34; }
  svg { position: relative; width: 100%; height: 100%; display: block; overflow: visible; }
  .disc { transform-box: view-box; transform-origin: 0 0; transition: transform 5.2s cubic-bezier(.1,.75,.08,1); }
  .disc.instant { transition: none; }
  .slice { stroke: var(--wh-divider, #f7d774); stroke-width: 1.4; }
  .slice.win { animation: win .5s ease-in-out 4 alternate; }
  @keyframes win { to { filter: brightness(1.4) saturate(1.2); } }
  .unit { font-weight: 700; opacity: .8; }
  .rim { stroke: var(--stroke); }
  .bulb { fill: var(--wh-bulb, var(--dim)); opacity: .55; }
  /* A hairline of the rim's dark keeps light bulbs apart from a light rim. */
  .skinned .bulb { opacity: .85; stroke: var(--wh-back); stroke-width: .6; stroke-opacity: .5; }
  .spinning .bulb { animation: blink .3s steps(1) infinite; }
  .spinning .bulb.odd { animation-delay: .15s; }
  .won .bulb { fill: var(--wh-bulb, var(--accent)); opacity: 1; }
  @keyframes blink { 50% { opacity: 1; fill: var(--wh-bulb, var(--ink)); } }
  .skinned.spinning .bulb { animation-name: blink-skin; }
  @keyframes blink-skin { 50% { opacity: .25; } }
  /* Neon: lit lines between the slices. Stars and twinkle: specks on the
     disc, turning with it; twinkle's slowly brighten and fade, each in its
     own time. Glint: a soft light that glides over the disc and back. */
  .lines { stroke-width: 1.3; stroke-linecap: round; }
  .specks circle { fill: #fff; opacity: .8; }
  .fx-twinkle .specks circle { animation: twinkle 2.8s ease-in-out infinite alternate; }
  @keyframes twinkle { from { opacity: .12; } to { opacity: .95; } }
  .sheen { transform: translateX(-180px); animation: glint 5.6s ease-in-out infinite alternate; }
  @keyframes glint { 0%, 12% { transform: translateX(-180px); } 88%, 100% { transform: translateX(180px); } }
  .hub { fill: var(--background); stroke: var(--stroke); stroke-width: 2; }
  .core { fill: var(--ink); }
  .pin { position: absolute; top: -9px; left: 50%; width: 22px; height: 28px; margin-left: -11px; transform-origin: 50% 6px; background: var(--wh-pin, var(--ink)); clip-path: polygon(0 0, 100% 0, 100% 35%, 50% 100%, 0 35%); }
  .pin.tick { animation: tick .12s ease-out; }
  @keyframes tick { 40% { transform: rotate(-20deg); } }
  .bit { position: absolute; z-index: 3; left: 50%; top: 50%; width: 7px; height: 12px; border-radius: 2px; pointer-events: none; animation: burst 1.5s cubic-bezier(.15,.7,.3,1) forwards; }
  @keyframes burst { 0% { transform: translate(-50%,-50%) rotate(0) scale(.4); opacity: 1; }
    100% { transform: translate(calc(-50% + var(--x)), calc(-50% + var(--y))) rotate(var(--r)) scale(1); opacity: 0; } }
  .won { margin-top: 16px; font-size: 30px; font-weight: 650; letter-spacing: -.02em; color: var(--ink); animation: pop .5s cubic-bezier(.2,1.5,.4,1); }
  .won small { display: block; margin-top: 2px; font-size: 12px; font-weight: 500; letter-spacing: 0; color: var(--dim); }
  @keyframes pop { 0% { transform: scale(.6); opacity: 0; } 100% { transform: scale(1); opacity: 1; } }
  .text { margin: 12px auto 0; max-width: 300px; color: var(--dim); font-size: 13px; line-height: 1.45; white-space: normal; }
  .tiers { width: 100%; margin-top: 16px; padding: 12px 14px; border-radius: 10px; text-align: left; box-sizing: border-box; background: var(--surface); border: 1px solid var(--stroke); }
  .head { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 2px 10px; }
  .head b { font-size: 12px; font-weight: 600; color: var(--ink); }
  .head span { color: var(--dim); font-size: 12px; white-space: nowrap; }
  .track { position: relative; height: 62px; margin: 6px 13px 0; }
  .rail { position: absolute; left: 0; right: 0; top: 36px; height: 4px; border-radius: 2px; background: var(--selected); }
  .fill { position: absolute; left: 0; top: 0; bottom: 0; border-radius: 2px; background: var(--accent); transition: width .6s cubic-bezier(.2,.8,.2,1); }
  .tok { position: absolute; top: 0; width: 26px; margin-left: -13px; display: grid; justify-items: center; }
  .coin { width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center; font-size: 12px; font-weight: 650; background: var(--selected); color: var(--dim); box-shadow: inset 0 0 0 1px var(--stroke); }
  .tip { width: 2px; height: 9px; margin-top: 1px; background: var(--stroke); }
  .tok small { margin-top: 9px; color: var(--dim); font-size: 11px; white-space: nowrap; }
  .ready .coin { background: var(--accent); color: var(--background); box-shadow: none; animation: ready 1.8s ease-in-out infinite; }
  .used .coin { background: var(--selected); color: var(--accent); box-shadow: inset 0 0 0 1.5px var(--accent); }
  .ready .tip, .used .tip { background: var(--accent); }
  .ready small, .used small { color: var(--ink); }
  @keyframes ready { 50% { transform: scale(1.08); } }
  .foot { margin-top: 2px; color: var(--dim); font-size: 12px; line-height: 1.45; }
  .who { display: inline-flex; align-items: center; gap: 4px; vertical-align: -2px; color: var(--ink); font-weight: 550; }
  .problem { margin: 12px 0 0; color: var(--dim); }
  .buttons { display: flex; gap: 8px; width: 100%; margin-top: 16px; }
  .buttons button { flex: 1; height: 38px; min-width: 0; }
  .buttons .spin { flex: 1.5; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .odds { margin-top: 12px; line-height: 1.5; }
  @media (min-width: 640px) {
    .stage { grid-template-columns: 280px minmax(0, 1fr); column-gap: 36px; justify-items: start; text-align: left; align-content: center; }
    .stage > :global(*) { grid-column: 2; }
    .stage > .wheel { grid-column: 1; grid-row: 1 / span 9; align-self: center; width: 280px; margin: 8px 0; }
    .text { margin-left: 0; margin-right: 0; max-width: none; }
    .won { margin-top: 10px; }
    .buttons { order: 0; }
    .odds { text-align: left; }
  }
  @media (prefers-reduced-motion: reduce) {
    .bulb, .slice.win, .won, .ready .coin, .specks circle { animation: none !important; }
    .fx-twinkle .specks circle { opacity: .6; }
    .sheen { animation: none; transform: translateX(-62px); }
    .bit { display: none; }
  }
</style>
