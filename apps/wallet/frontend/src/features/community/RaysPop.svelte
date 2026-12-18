<script lang="ts">
  import { onDestroy } from 'svelte';
  import Ray from '../../components/Ray.svelte';
  import Toast from '../../components/Toast.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { feed } from './feed.svelte.ts';

  // The "+N Rays" moment: the emblem spins in, the count rolls up and
  // prismatic sparkles spill out, then it floats away. Plays with the chime.
  const f = feed();
  const { format } = display();
  const LIFE = 3400;
  const hues = ['#ffd36b', '#ff9ec7', '#8fe9ff', '#c7a6ff', '#9dffb8', '#fff3c4'];

  let shown = $state(0);
  let frame = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  // A fresh scatter each time, so no two pop-ups look the same.
  function scatter() {
    return Array.from({ length: 18 }, (_, i) => ({
      angle: i * 20 + Math.random() * 14 - 7,
      far: 46 + Math.random() * 46,
      drop: 10 + Math.random() * 26,
      size: 5 + Math.random() * 7,
      delay: 140 + Math.random() * 160,
      spin: (Math.random() < .5 ? -1 : 1) * (120 + Math.random() * 260),
      hue: hues[i % hues.length],
      ray: i % 6 === 0,
    }));
  }
  let sparks = $state(scatter());

  function roll(to: number) {
    cancelAnimationFrame(frame);
    const start = performance.now() + 180;
    const step = (now: number) => {
      const p = Math.min(1, Math.max(0, (now - start) / 650));
      // Whole Rays roll in ones; halves and quarters roll in tenths. Lands on the exact amount.
      const per = Number.isInteger(to) ? 1 : 10;
      shown = p < 1 ? Math.max(Math.min(to, 1), Math.round(to * (1 - (1 - p) ** 3) * per) / per) : to;
      if (p < 1) frame = requestAnimationFrame(step);
    };
    shown = Math.min(to, 1);
    frame = requestAnimationFrame(step);
  }

  $effect(() => {
    const e = f.earned;
    if (!e) return;
    sparks = scatter();
    roll(e.rays);
    clearTimeout(timer);
    timer = setTimeout(() => { if (f.earned === e) f.earned = undefined; }, LIFE);
  });

  onDestroy(() => { cancelAnimationFrame(frame); clearTimeout(timer); });
</script>

{#if f.earned}
  <Toast>
  {#key f.earned.at}
    <div class="pop" role="status" aria-label={format('+{0} Rays', f.earned.rays)}>
      <div class="sparks" aria-hidden="true">
        {#each sparks as s}
          <i class:ray={s.ray} style:--a="{s.angle}deg" style:--far="{s.far}px" style:--drop="{s.drop}px"
            style:--size="{s.size}px" style:--hue={s.hue} style:--spin="{s.spin}deg" style:animation-delay="{s.delay}ms">
            {#if s.ray}<Ray size={13}/>{/if}
          </i>
        {/each}
      </div>
      <div class="pill" aria-hidden="true">
        <span class="sun"><Ray size={22}/></span>
        <b>{format('+{0} Rays', shown)}</b>
      </div>
    </div>
  {/key}
  </Toast>
{/if}

<style>
  /* Toast centres it on the window; the phone places it over the page. */
  .pop { position: relative; pointer-events: none; animation: away 3.4s ease-in forwards; }
  .pill { position: relative; display: flex; align-items: center; gap: 9px; padding: 9px 18px 9px 12px; border-radius: 999px;
    overflow: hidden; white-space: nowrap; border: 1px solid #ffd36b66;
    background: linear-gradient(135deg, color-mix(in oklab, var(--rail) 88%, #ffbd50), var(--rail) 60%, color-mix(in oklab, var(--rail) 86%, #c7a6ff));
    box-shadow: 0 6px 22px #0004, 0 0 26px #ffbd5038;
    animation: arrive .55s cubic-bezier(.2,1.6,.4,1) both; }
  /* A light sweep across the pill once the count lands. */
  .pill::after { content: ''; position: absolute; inset: 0; transform: translateX(-120%);
    background: linear-gradient(100deg, transparent 30%, #fff6 48%, #ffe6f466 54%, transparent 70%);
    animation: sweep .9s .75s ease-out forwards; }
  b { font-size: 15px; font-weight: 650; font-variant-numeric: tabular-nums; letter-spacing: .01em;
    background: linear-gradient(90deg, #ffe29f, #ffb36b 40%, #ff9ec7 75%, #c7a6ff); -webkit-background-clip: text; background-clip: text; color: transparent; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) b {
    background: linear-gradient(90deg, #a45b07, #c2410c 50%, #be185d); -webkit-background-clip: text; background-clip: text; }
  .sun { display: grid; place-items: center; animation: spin .8s cubic-bezier(.2,1.3,.4,1) both; filter: drop-shadow(0 0 6px #ffd36b99); }

  .sparks { position: absolute; left: 30px; top: 50%; width: 0; height: 0; }
  .sparks i { position: absolute; left: calc(var(--size) / -2); top: calc(var(--size) / -2); width: var(--size); height: var(--size);
    opacity: 0; animation: spill 1.25s cubic-bezier(.15,.75,.35,1) both; }
  /* Four-point twinkles in prismatic colours; a few are tiny Ray emblems. */
  .sparks i:not(.ray) { background: var(--hue); filter: drop-shadow(0 0 4px var(--hue));
    clip-path: polygon(50% 0, 62% 38%, 100% 50%, 62% 62%, 50% 100%, 38% 62%, 0 50%, 38% 38%); }
  .sparks i.ray { width: 13px; height: 13px; left: -6.5px; top: -6.5px; display: grid; place-items: center; }

  @keyframes arrive { from { transform: translateY(-14px) scale(.55); opacity: 0; } to { transform: none; opacity: 1; } }
  @keyframes spin { from { transform: rotate(-200deg) scale(.2); } 70% { transform: rotate(12deg) scale(1.25); } to { transform: none; } }
  @keyframes sweep { to { transform: translateX(120%); } }
  @keyframes spill {
    0% { opacity: 0; transform: rotate(var(--a)) translateY(0) scale(.2); }
    12% { opacity: 1; }
    70% { opacity: 1; transform: rotate(var(--a)) translateY(calc(var(--far) * -1)) scale(1) rotate(var(--spin)); }
    100% { opacity: 0; transform: rotate(var(--a)) translateY(calc(var(--far) * -1)) translateX(0) scale(.4) rotate(var(--spin)) translateY(var(--drop)); }
  }
  @keyframes away { 0%, 82% { opacity: 1; translate: 0 0; } 100% { opacity: 0; translate: 0 -18px; } }

  :global(.phone) .pop { position: absolute; z-index: 4; left: 50%; bottom: 22px; transform: translateX(-50%); }
  @media (prefers-reduced-motion: reduce) {
    .sparks { display: none; }
    .pill, .sun, .pill::after { animation: none; }
  }
</style>
