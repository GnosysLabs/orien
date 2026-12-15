<script lang="ts">
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import Avatar from './Avatar.svelte';
  import type { Envelope, Messenger } from '../../services/messages.ts';

  let { gift, recipient, detail = false, picture }: { gift?: Envelope; picture?: Messenger['picture']; recipient?: string; detail?: boolean } = $props();
  const { t, format } = display();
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

<span class="paper" class:received class:spent={closed && !received} class:detail>
  <svg class="fold" viewBox="0 0 240 62" preserveAspectRatio="none" aria-hidden="true">
    <path fill="#580614" opacity=".35" d="M0 0H240V14Q133 60 120 60T0 14Z"/>
    <path fill="#ff7961" d="M0 0H240V12Q133 56 120 56T0 12Z"/>
    <path fill="#da2926" d="M0 0H240V11Q133 55 120 55T0 11Z"/>
    <path stroke="#ffdb91" stroke-opacity=".73" stroke-width=".8" fill="none" d="M240 7Q133 51 120 51T0 7"/>
  </svg>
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
  .paper {
    position: relative; isolation: isolate; overflow: hidden; display: grid; justify-items: center;
    gap: 5px; width: 100%; min-height: 146px; padding: 78px 15px 18px; border-radius: 12px;
    background: radial-gradient(ellipse at 52% 27%, #e6382d 0%, transparent 62%),
      linear-gradient(123deg, #b71024, #ca191e 41%, #990d1a);
    text-align: center; color: #fff1c8; line-height: 1.25; overflow-wrap: anywhere;
    box-shadow: 0 3px 8px #27030b22;
  }
  .paper::after { content: ''; position: absolute; inset: 0; border-radius: inherit; box-shadow: inset 0 1px 1px #ffaf7070, inset 0 0 0 1px #ffb18345; }
  svg { position: absolute; left: 0; width: 100%; z-index: -1; }
  .fold { top: 0; height: 62px; filter: drop-shadow(0 3px 4px #68010c55); }
  .paper::before {
    content: ''; position: absolute; inset: 0 0 auto; height: 62px;
    background: linear-gradient(122deg, #ff97656e, transparent 60%, #7d091753);
    clip-path: polygon(0 0,100% 0,100% 17%,50% 93%,0 17%);
  }
  .horizon { bottom: 0; height: 85px; color: #ffd89170; }
  .seal {
    position: absolute; top: 29px; width: 42px; height: 42px; border-radius: 50%; overflow: hidden;
    display: grid; place-items: center; color: #8c3615;
    background: linear-gradient(135deg, #fff1bc, #e1a13b 42%, #fff1ad 74%, #cc761e);
    box-shadow: inset 0 1px 1px #fffad9, 0 2px 0 #af511d, 0 4px 7px #62000080;
  }
  .seal::before { content: ''; position: absolute; inset: 3px; border-radius: 50%; border: 1px solid #b5672480; box-shadow: 0 1px #fff7ca, inset 0 1px #fff7ca; }
  .value { font-size: 27px; font-weight: 620; letter-spacing: -.035em; color: #fff5d7; text-shadow: 0 1px 2px #74000d50; }
  .value.long { font-size: 19px; }
  .value span { font-size: .59em; letter-spacing: .015em; font-weight: 540; }
  .title { font-size: 16px; font-weight: 600; }
  .sender { display: inline-flex; align-items: center; gap: 4px; vertical-align: middle; }
  .caption { font-size: 12px; line-height: 1.42; font-weight: 500; text-wrap: balance; }
  .dot { margin: 0 1px; color: #ffdc93; }
  .spent { filter: saturate(.42); }
  .received .seal { background: #ae1620; color: #ffdd8a; border: 1.5px solid; box-shadow: 0 2px 4px #67000b66; }
  .received .seal::before { box-shadow: none; border-color: #ffda8550; }
  @media (prefers-reduced-motion: no-preference) {
    .paper:not(.spent,.received) .seal::after {
      content: ''; position: absolute; inset: 0; background: linear-gradient(110deg, transparent 30%, #fffbd49e 50%, transparent 70%);
      transform: translateX(-110%);
    }
    :global(button:hover) .seal::after, :global(button:focus-visible) .seal::after { animation: glint .68s ease-out; }
    .detail.received .seal { animation: reveal .35s ease-out; }
  }
  @keyframes glint { to { transform: translateX(110%); } }
  @keyframes reveal { from { transform: scale(.86); } 55% { transform: scale(1.08); } }
</style>
