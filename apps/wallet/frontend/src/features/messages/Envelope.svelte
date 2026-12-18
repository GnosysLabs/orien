<script lang="ts">
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import Avatar from './Avatar.svelte';
  import type { Envelope, Messenger } from '../../services/messages.ts';
  import { envelopeLook, envelopeSkin, SPECKS } from '../looks/skins.ts';

  /** `skin`: an envelope item id to paint it in; by default the one the envelope was sent in. */
  let { gift, recipient, detail = false, picture, skin }: {
    gift?: Envelope; picture?: Messenger['picture']; recipient?: string; detail?: boolean; skin?: string | null;
  } = $props();
  const { t, format } = display();
  const uid = $props.id();
  const worn = $derived(skin === undefined ? gift?.skin : skin);
  const look = $derived(envelopeLook(worn));
  const fx = $derived(envelopeSkin(worn).fx);
  const amount = $derived(gift && orn(gift.orn));
  const received = $derived(gift?.mine != null);
  const closed = $derived(gift && ['done', 'expired', 'failed'].includes(gift.state));
  const status = $derived.by(() => {
    if (!gift) return recipient;
    if (detail) return format('From {0}', gift.sender.name);
    if (gift.mine != null) return format('You got {0} ORN', orn(gift.mine));
    if (gift.state === 'expired') return t('This envelope has expired.');
    if (gift.state === 'failed') return t("This envelope didn't arrive");
    if (gift.state === 'settling') return t('Awaiting confirmation');
    if (gift.state === 'done' || !gift.left) return t('All opened');
    return format('{0} of {1} left', gift.left, gift.shares);
  });
</script>

<span class={['paper', look.class, { received, spent: closed && !received, detail }]} style={look.style || undefined}>
  <svg class="fold" viewBox="0 0 240 62" preserveAspectRatio="none" aria-hidden="true">
    {#if look.style}
      <defs>
        <linearGradient id={uid + '-flap'} x1="0" y1="0" x2="0" y2="1"><stop class="top" offset="0"/><stop class="bottom" offset="1"/></linearGradient>
      </defs>
    {/if}
    <path class="under" opacity=".35" d="M0 0H240V14Q133 60 120 60T0 14Z"/>
    <path class="lip" d="M0 0H240V12Q133 56 120 56T0 12Z"/>
    <path class="flap" fill={look.style ? 'url(#' + uid + '-flap)' : undefined} d="M0 0H240V11Q133 55 120 55T0 11Z"/>
    <path class="edge" stroke-opacity=".73" stroke-width=".8" fill="none" d="M240 7Q133 51 120 51T0 7"/>
  </svg>
  {#if fx}
    <span class={'fx fx-' + fx} aria-hidden="true">
      {#if fx === 'stars'}{#each SPECKS.slice(0, 12) as [x, y, size], i}
        <i style:left={50 + x / 2 + '%'} style:top={50 + y / 2 + '%'} style:--size={size * 1.5 + 'px'} style:animation-delay={-((i * 1.37) % 3.2) + 's'}></i>
      {/each}{/if}
    </span>
  {/if}
  <svg class="horizon" viewBox="0 0 240 90" preserveAspectRatio="none" fill="none" aria-hidden="true">
    {#each [0, 1] as side}
      <g transform={side ? 'translate(240 0) scale(-1 1)' : undefined}>
        {#each Array(11) as _, i}
          <path d={`M-2 ${7 + i * 6} Q23 ${66 + i * 3} ${100 - i * 6} 93`} stroke="currentColor" stroke-width=".6"/>
        {/each}
      </g>
    {/each}
  </svg>
  <span class="seal" aria-hidden="true"><Mark size={21}/></span>
  {#if amount}
    <span class="value" class:long={amount.length > 10}>{amount} <span>ORN</span></span>
    <span class="caption">
      {t('Red envelope')}<span class="dot">{' · '}</span>{#if detail && gift}<span class="sender">
        <Avatar name={gift.sender.name} id={gift.sender.id} file={gift.sender.picture} look={gift.sender.look} load={picture} size={18}/>{status}
      </span>{:else}{status}{/if}
    </span>
  {:else}
    <span class="title">{t('Send a red envelope')}</span>
    <span class="caption">{status}</span>
  {/if}
</span>

<style>
  /* Every colour is a skin's (skins.ts, envelopeLook), falling back to the
     plain red envelope's own. */
  .paper {
    position: relative; isolation: isolate; overflow: hidden; display: grid; justify-items: center;
    gap: 5px; width: 100%; min-height: 146px; padding: 78px 15px 18px; border-radius: 12px;
    background: radial-gradient(ellipse at 52% 27%, var(--env-glow, #e6382d) 0%, transparent 62%),
      linear-gradient(123deg, var(--env-paper-2, #b71024), var(--env-paper-1, #ca191e) 41%, var(--env-paper-3, #990d1a));
    text-align: center; color: var(--env-ink, #fff1c8); line-height: 1.25; overflow-wrap: anywhere;
    box-shadow: 0 3px 8px #27030b22;
  }
  /* A skin's shades that the plain envelope sets by hand. */
  .paper.env-skin {
    --env-lip: color-mix(in srgb, var(--env-flap-1) 62%, #fff);
    --env-drop: color-mix(in srgb, var(--env-shade) 33%, transparent);
    --env-rim-1: color-mix(in srgb, var(--env-soft) 40%, transparent);
    --env-rim-2: color-mix(in srgb, var(--env-soft) 26%, transparent);
    --env-sheen: color-mix(in srgb, var(--env-glow) 40%, transparent);
    --env-dusk: color-mix(in srgb, var(--env-shade) 33%, transparent);
    --env-lines: color-mix(in srgb, var(--env-line) 44%, transparent);
    --env-seal-hi: color-mix(in srgb, var(--env-seal-1) 55%, #fff);
    --env-seal-rim: color-mix(in srgb, var(--env-seal-4) 72%, #000);
    --env-seal-drop: color-mix(in srgb, var(--env-shade) 50%, transparent);
    --env-seal-line: color-mix(in srgb, var(--env-seal-4) 50%, transparent);
    --env-seal-glint: color-mix(in srgb, var(--env-seal-1) 70%, #fff);
    --env-ink-shade: color-mix(in srgb, var(--env-shade) 31%, transparent);
    --env-open: color-mix(in srgb, var(--env-flap-2) 70%, var(--env-shade));
    --env-open-ink: var(--env-edge);
    --env-open-drop: color-mix(in srgb, var(--env-shade) 40%, transparent);
    --env-open-ring: color-mix(in srgb, var(--env-open-ink) 31%, transparent);
    --env-glint: color-mix(in srgb, var(--env-seal-1) 62%, transparent);
  }
  /* Gold foil: dark words want a light edge, and its seal opens red. */
  .paper.env-skin-gold { --env-ink-shade: #fff6d080; --env-open: var(--env-seal-2); --env-open-ink: var(--env-seal-ink); }
  .paper::after { content: ''; position: absolute; inset: 0; border-radius: inherit; box-shadow: inset 0 1px 1px var(--env-rim-1, #ffaf7070), inset 0 0 0 1px var(--env-rim-2, #ffb18345); }
  svg { position: absolute; left: 0; width: 100%; z-index: -1; }
  .fold { top: 0; height: 62px; filter: drop-shadow(0 3px 4px var(--env-drop, #68010c55)); }
  .fold .under { fill: var(--env-shade, #580614); }
  .fold .lip { fill: var(--env-lip, #ff7961); }
  /* The flap: one red, or a skin's light-to-deep shade. */
  .fold .flap:not([fill]) { fill: #da2926; }
  .fold .top { stop-color: var(--env-flap-1); }
  .fold .bottom { stop-color: var(--env-flap-2); }
  .fold .edge { stroke: var(--env-edge, #ffdb91); }
  .paper::before {
    content: ''; position: absolute; inset: 0 0 auto; height: 62px;
    background: linear-gradient(122deg, var(--env-sheen, #ff97656e), transparent 60%, var(--env-dusk, #7d091753));
    clip-path: polygon(0 0,100% 0,100% 17%,50% 93%,0 17%);
  }
  .horizon { bottom: 0; height: 85px; color: var(--env-lines, #ffd89170); }
  .seal {
    position: absolute; top: 29px; width: 42px; height: 42px; border-radius: 50%; overflow: hidden;
    display: grid; place-items: center; color: var(--env-seal-ink, #8c3615);
    background: linear-gradient(135deg, var(--env-seal-1, #fff1bc), var(--env-seal-2, #e1a13b) 42%, var(--env-seal-3, #fff1ad) 74%, var(--env-seal-4, #cc761e));
    box-shadow: inset 0 1px 1px var(--env-seal-hi, #fffad9), 0 2px 0 var(--env-seal-rim, #af511d), 0 4px 7px var(--env-seal-drop, #62000080);
  }
  .seal::before { content: ''; position: absolute; inset: 3px; border-radius: 50%; border: 1px solid var(--env-seal-line, #b5672480);
    box-shadow: 0 1px var(--env-seal-glint, #fff7ca), inset 0 1px var(--env-seal-glint, #fff7ca); }
  .value { font-size: 27px; font-weight: 620; letter-spacing: -.035em; color: var(--env-ink, #fff5d7); text-shadow: 0 1px 2px var(--env-ink-shade, #74000d50); }
  .value.long { font-size: 19px; }
  .value span { font-size: .59em; letter-spacing: .015em; font-weight: 540; }
  .title { font-size: 16px; font-weight: 600; }
  .sender { display: inline-flex; align-items: center; gap: 4px; vertical-align: middle; }
  .caption { font-size: 12px; line-height: 1.42; font-weight: 500; text-wrap: balance; }
  /* A skin's paper can be light: its small words keep a soft edge. */
  .paper.env-skin :is(.caption, .title) { text-shadow: 0 1px 1px var(--env-ink-shade); }
  .dot { margin: 0 1px; color: var(--env-soft, #ffdc93); }
  .spent { filter: saturate(.42); }
  .received .seal { background: var(--env-open, #ae1620); color: var(--env-open-ink, #ffdd8a); border: 1.5px solid; box-shadow: 0 2px 4px var(--env-open-drop, #67000b66); }
  .received .seal::before { box-shadow: none; border-color: var(--env-open-ring, #ffda8550); }

  /* A skin's moving light, over the paper, under the seal and the words.
     Foil: a sheen that glides across and back. Aurora: soft bands of light
     that drift and return. Stars: specks that brighten and fade. Each runs
     forth and back (alternate), so it never jumps. */
  .fx { position: absolute; inset: 0; z-index: -1; overflow: hidden; border-radius: inherit; pointer-events: none; }
  .fx-foil::before, .fx-aurora::before { content: ''; position: absolute; inset: -10% -100%; }
  .fx-foil::before { transform: translateX(-14%);
    background: linear-gradient(104deg, transparent 37%, #fff0 40%, #ffffff52 46.5%, #ffffff94 50%, #ffffff52 53.5%, #fff0 60%); }
  .fx-aurora::before { opacity: .4; mix-blend-mode: screen; filter: blur(8px);
    background: linear-gradient(118deg, transparent 28%, var(--env-glow) 36%, transparent 44%, transparent 50%, var(--env-line) 56%, transparent 63%); }
  .fx-stars i { position: absolute; width: var(--size); height: var(--size); margin: calc(var(--size) / -2); border-radius: 50%;
    background: #fff; box-shadow: 0 0 calc(var(--size) * 2) #ffffffa0; opacity: .55; }
  .spent .fx { opacity: .4; }
  @media (prefers-reduced-motion: no-preference) {
    .paper:not(.spent,.received) .seal::after {
      content: ''; position: absolute; inset: 0; background: linear-gradient(110deg, transparent 30%, var(--env-glint, #fffbd49e) 50%, transparent 70%);
      transform: translateX(-110%);
    }
    :global(button:hover) .seal::after, :global(button:focus-visible) .seal::after { animation: glint .68s ease-out; }
    .detail.received .seal { animation: reveal .35s ease-out; }
    .fx-foil::before { animation: foil 5.2s ease-in-out infinite alternate; }
    .fx-aurora::before { animation: aurora 11s ease-in-out infinite alternate; }
    .fx-stars i { animation: speck 3.2s ease-in-out infinite alternate; }
    .spent .fx :is(*, ::before) { animation-play-state: paused; }
  }
  @keyframes glint { to { transform: translateX(110%); } }
  @keyframes foil { 0%, 14% { transform: translateX(-30%); } 86%, 100% { transform: translateX(30%); } }
  @keyframes aurora { from { transform: translateX(-9%) skewX(-6deg); } to { transform: translateX(9%) skewX(6deg); } }
  @keyframes speck { from { opacity: .08; transform: scale(.6); } to { opacity: .95; transform: scale(1); } }
  @keyframes reveal { from { transform: scale(.86); } 55% { transform: scale(1.08); } }
</style>
