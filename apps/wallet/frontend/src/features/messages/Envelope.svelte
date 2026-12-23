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
  // A few small twinkles, as on the dialog's envelope: [left %, top %, delay s].
  const sparks = [[12, 40, 0], [88, 34, 1.3], [8, 80, 2.4], [92, 76, .7]] as const;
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
  <svg class="lattice" width="100%" height="100%" aria-hidden="true">
    <defs>
      <pattern id={uid + '-lattice'} width="14" height="14" patternUnits="userSpaceOnUse">
        <path d="M7 0L14 7L7 14L0 7Z M7 3.5L10.5 7L7 10.5L3.5 7Z" fill="none" stroke-width=".5"/>
      </pattern>
    </defs>
    <rect width="100%" height="100%" fill={'url(#' + uid + '-lattice)'}/>
  </svg>
  {#if fx}
    <span class={'fx fx-' + fx} aria-hidden="true">
      {#if fx === 'stars'}{#each SPECKS.slice(0, 12) as [x, y, size], i}
        <i style:left={50 + x / 2 + '%'} style:top={50 + y / 2 + '%'} style:--size={size * 1.5 + 'px'} style:animation-delay={-((i * 1.37) % 3.2) + 's'}></i>
      {/each}{/if}
    </span>
  {/if}
  <svg class="flap" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
    <defs>
      <linearGradient id={uid + '-flap'} x1="0" y1="0" x2="0" y2="1"><stop class="top" offset="0"/><stop class="bottom" offset="1"/></linearGradient>
    </defs>
    <path class="shade" d="M0 0H100V10L50 112L0 10Z"/>
    <path fill={'url(#' + uid + '-flap)'} d="M0 0H100V3L50 100L0 3Z"/>
    <path class="edge" d="M0 3L50 100L100 3" vector-effect="non-scaling-stroke"/>
  </svg>
  {#each sparks as [x, y, delay]}
    <svg class="spark" style:left={x + '%'} style:top={y + '%'} style:animation-delay={delay + 's'} viewBox="-5 -5 10 10" aria-hidden="true"><path d="M0-5Q.6-.6 5 0Q.6.6 0 5Q-.6.6-5 0Q-.6-.6 0-5Z"/></svg>
  {/each}
  <span class="seal" aria-hidden="true"><Mark size={15}/></span>
  <span class="words">
    {#if amount}
      <span class="value" class:long={amount.length > 10}>{amount}<small>ORN</small></span>
      <span class="caption">
        {t('Red envelope')}<span class="dot">{' · '}</span>{#if detail && gift}<span class="sender">
          <Avatar name={gift.sender.name} id={gift.sender.id} file={gift.sender.picture} look={gift.sender.look} load={picture} size={16}/>{status}
        </span>{:else}{status}{/if}
      </span>
    {:else}
      <span class="title">{t('Send a red envelope')}</span>
      <span class="caption">{status}</span>
    {/if}
  </span>
</span>

<style>
  /* The dialog's envelope (EnvelopeArt.svelte) in miniature: the same 3:2
     shape, shallow angular flap, gold seal at its point, faint lattice and
     gold amount. Every colour is a skin's (skins.ts, envelopeLook), falling
     back to the plain envelope's own red and gold. */
  .paper {
    --gold: linear-gradient(180deg, #fff6d2 0%, #ffd978 38%, #f0ac3a 72%, #ffe39a 100%);
    --flap: 13%;
    position: relative; isolation: isolate; overflow: hidden; display: grid; align-content: center; justify-items: center;
    width: 100%; aspect-ratio: 3 / 2; padding: calc(var(--flap) + 14px) 14px 8px; border-radius: 12px;
    background: radial-gradient(70% 90% at 50% 8%, var(--env-glow, #e42c33) 0%, transparent 70%),
      linear-gradient(180deg, var(--env-paper-1, #c3132b) 0%, var(--env-paper-2, #9b0c22) 58%, var(--env-deep, #78071a) 100%);
    text-align: center; color: var(--env-soft, #ffe3a6); line-height: 1.25; overflow-wrap: anywhere;
    box-shadow: 0 3px 8px #27030b22;
  }
  /* A skin's shades that the plain envelope sets by hand; its amount is its own ink. */
  .paper.env-skin {
    --gold: linear-gradient(180deg, var(--env-ink), color-mix(in srgb, var(--env-ink) 70%, var(--env-soft)));
    --env-deep: color-mix(in srgb, var(--env-paper-3) 74%, var(--env-shade));
    --env-rim-1: color-mix(in srgb, var(--env-soft) 40%, transparent);
    --env-rim-2: color-mix(in srgb, var(--env-soft) 26%, transparent);
    --env-seal-hi: color-mix(in srgb, var(--env-seal-1) 55%, #fff);
    --env-seal-rim: color-mix(in srgb, var(--env-seal-4) 72%, #000);
    --env-seal-drop: color-mix(in srgb, var(--env-shade) 50%, transparent);
    --env-seal-line: color-mix(in srgb, var(--env-seal-4) 50%, transparent);
    --env-ink-shade: color-mix(in srgb, var(--env-shade) 45%, transparent);
    --env-open: color-mix(in srgb, var(--env-flap-2) 70%, var(--env-shade));
    --env-open-ink: var(--env-edge);
    --env-open-drop: color-mix(in srgb, var(--env-shade) 40%, transparent);
    --env-open-ring: color-mix(in srgb, var(--env-open-ink) 31%, transparent);
    --env-glint: color-mix(in srgb, var(--env-seal-1) 62%, transparent);
  }
  /* Gold foil: dark words want a light edge, and its seal opens red. */
  .paper.env-skin-gold { --env-ink-shade: #fff6d070; --env-open: var(--env-seal-2); --env-open-ink: var(--env-seal-ink); }
  /* A soft rim, and a gold hairline along the bottom edge. */
  .paper::after { content: ''; position: absolute; inset: 0; z-index: 3; border-radius: inherit; pointer-events: none;
    box-shadow: inset 0 1px 1px var(--env-rim-1, #ffaf7055), inset 0 0 0 1px var(--env-rim-2, #ffb18330); }
  .paper::before { content: ''; position: absolute; inset: auto 0 0; height: 1px; z-index: 1;
    background: linear-gradient(90deg, transparent, color-mix(in srgb, var(--env-edge, #f6cf74) 70%, transparent) 20%, var(--env-edge, #fff0c0) 50%, color-mix(in srgb, var(--env-edge, #f6cf74) 70%, transparent) 80%, transparent); }
  .lattice { position: absolute; inset: 0; z-index: -1; opacity: .09; stroke: var(--env-line, #f6cf74);
    -webkit-mask: radial-gradient(90% 100% at 50% 100%, #000, transparent); mask: radial-gradient(90% 100% at 50% 100%, #000, transparent); }
  .flap { position: absolute; z-index: 1; inset: 0 0 auto; width: 100%; height: var(--flap); overflow: visible; }
  .flap .top { stop-color: var(--env-flap-1, #dc2d33); }
  .flap .bottom { stop-color: var(--env-flap-2, #cc1f2b); }
  .flap .shade { fill: var(--env-shade, #4d0511); opacity: .35; }
  .flap .edge { fill: none; stroke: var(--env-edge, #ffd894); stroke-opacity: .75; stroke-width: 1; }
  .spark { position: absolute; z-index: 0; width: 7px; height: 7px; margin: -3.5px; fill: var(--env-edge, #ffe39a); opacity: .5; }
  .seal {
    position: absolute; z-index: 2; top: calc(var(--flap) - 15px); left: 50%; width: 30px; height: 30px; margin-left: -15px;
    display: grid; place-items: center; border-radius: 50%; overflow: hidden; color: var(--env-seal-ink, #8a3414);
    background: linear-gradient(135deg, var(--env-seal-1, #fff3c2), var(--env-seal-2, #e8a83d) 42%, var(--env-seal-3, #fff0aa) 72%, var(--env-seal-4, #cc7a1f));
    box-shadow: inset 0 1px 1px var(--env-seal-hi, #fffbe0), 0 1.5px 0 var(--env-seal-rim, #a84d1b), 0 4px 9px var(--env-seal-drop, #4a000aaa);
  }
  .seal::before { content: ''; position: absolute; inset: 2px; border-radius: 50%; border: 1px solid var(--env-seal-line, #b5672470); }
  .words { position: relative; z-index: 2; display: grid; justify-items: center; gap: 4px; min-width: 0; max-width: 100%; }
  .value {
    display: block; font-size: calc(30px * var(--chat-text, 1)); line-height: 1.05; font-weight: 720; letter-spacing: -.035em; font-variant-numeric: tabular-nums;
    background: var(--gold); -webkit-background-clip: text; background-clip: text; color: transparent;
    filter: drop-shadow(0 1.5px 2px var(--env-ink-shade, #4a000a99));
  }
  .value.long { font-size: calc(21px * var(--chat-text, 1)); }
  .value small { margin-left: .2em; font-size: .42em; font-weight: 660; letter-spacing: .06em; color: var(--env-soft, #ffd98a); -webkit-text-fill-color: var(--env-soft, #ffd98a); }
  .title { font-size: calc(16px * var(--chat-text, 1)); font-weight: 640; color: var(--env-ink, #fff1d6); }
  .sender { display: inline-flex; align-items: center; gap: 4px; vertical-align: middle; }
  .caption { font-size: calc(11.5px * var(--chat-text, 1)); line-height: 1.4; font-weight: 540; text-wrap: balance; color: var(--env-soft, #ffe3a6); }
  /* A skin's paper can be light: its small words keep a soft edge. */
  .paper.env-skin :is(.caption, .title) { text-shadow: 0 1px 1px var(--env-ink-shade); }
  .dot { margin: 0 1px; color: var(--env-soft, #ffdc93); }
  /* An emptied or expired envelope keeps its colours; only the amount rests a touch. */
  .spent .value { opacity: .9; }
  .received .seal { background: var(--env-open, #ae1620); color: var(--env-open-ink, #ffdd8a); border: 1.5px solid; box-shadow: 0 2px 4px var(--env-open-drop, #67000b66); }
  .received .seal::before { border-color: var(--env-open-ring, #ffda8550); }

  /* A skin's moving light, over the paper, under the seal and the words.
     Foil: a sheen that glides across and back. Aurora: soft bands of light
     that drift and return. Stars: specks that brighten and fade. Each runs
     forth and back (alternate), so it never jumps. */
  .fx { position: absolute; inset: 0; z-index: 0; overflow: hidden; border-radius: inherit; pointer-events: none; }
  .fx-foil::before, .fx-aurora::before { content: ''; position: absolute; inset: -10% -100%; }
  .fx-foil::before { transform: translateX(-14%);
    background: linear-gradient(104deg, transparent 37%, #fff0 40%, #ffffff52 46.5%, #ffffff94 50%, #ffffff52 53.5%, #fff0 60%); }
  .fx-aurora::before { opacity: .4; mix-blend-mode: screen; filter: blur(8px);
    background: linear-gradient(118deg, transparent 28%, var(--env-glow) 36%, transparent 44%, transparent 50%, var(--env-line) 56%, transparent 63%); }
  .fx-stars i { position: absolute; width: var(--size); height: var(--size); margin: calc(var(--size) / -2); border-radius: 50%;
    background: #fff; box-shadow: 0 0 calc(var(--size) * 2) #ffffffa0; opacity: .55; }
  @media (prefers-reduced-motion: no-preference) {
    .spark { animation: twinkle 3.4s ease-in-out infinite; }
    /* The seal's glint: now and then on one still to open, at once on hover. */
    .paper:not(.spent, .received) .seal::after {
      content: ''; position: absolute; inset: 0; background: linear-gradient(110deg, transparent 30%, var(--env-glint, #fffbd49e) 50%, transparent 70%);
      transform: translateX(-120%); animation: idle 4.5s 1s ease-in-out infinite;
    }
    :global(button:hover) .seal::after, :global(button:focus-visible) .seal::after { animation: glint .68s ease-out; }
    .detail.received .seal { animation: reveal .35s ease-out; }
    .fx-foil::before { animation: foil 5.2s ease-in-out infinite alternate; }
    .fx-aurora::before { animation: aurora 11s ease-in-out infinite alternate; }
    .fx-stars i { animation: speck 3.2s ease-in-out infinite alternate; }
  }
  @keyframes twinkle { 0%, 100% { opacity: .15; transform: scale(.6); } 50% { opacity: .85; transform: scale(1.1); } }
  @keyframes idle { 0%, 70% { transform: translateX(-120%); } 85%, 100% { transform: translateX(120%); } }
  @keyframes glint { from { transform: translateX(-120%); } to { transform: translateX(120%); } }
  @keyframes foil { 0%, 14% { transform: translateX(-30%); } 86%, 100% { transform: translateX(30%); } }
  @keyframes aurora { from { transform: translateX(-9%) skewX(-6deg); } to { transform: translateX(9%) skewX(6deg); } }
  @keyframes speck { from { opacity: .08; transform: scale(.6); } to { opacity: .95; transform: scale(1); } }
  @keyframes reveal { from { transform: scale(.86); } 55% { transform: scale(1.08); } }
</style>
