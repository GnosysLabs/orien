<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { wheelWin, type Message, type Messenger, type Person, type WheelWin } from '../../services/messages.ts';
  import type { Panel } from './model.ts';
  import Avatar from './Avatar.svelte';
  import { named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';

  let { run, picture, open }: { run: Message[]; picture: Messenger['picture']; open: (panel: Panel) => void } = $props();
  const { t, format, settings } = display();
  const SHOWN = 8;
  let all = $state(false);
  // A run is all Rays wins or all old ORN wins (chat history), never both.
  const won = (m: Message): WheelWin => wheelWin(m) ?? { unit: 'orn', amount: 0, jackpot: false };
  const rays = $derived(won(run[0]!).unit === 'rays');
  const sum = (wins: Message[]) => Math.round(wins.reduce((n, m) => n + won(m).amount, 0) * 100) / 100;
  const number = (n: number) => n.toLocaleString(settings.language);
  const prize = (n: number) => format(rays ? '{0} Rays' : '{0} ORN', n);
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const at = (m: Message) => clock.format(m.created * 1000);
  const first = $derived(run[0]!);
  const last = $derived(run.at(-1)!);
  const total = $derived(prize(sum(run)));
  // Someone who spins more than once gets one chip with all their wins,
  // placed where their latest spin landed.
  const people = $derived.by(() => {
    const by = new Map<string, { person: Partial<Person>; wins: Message[] }>();
    for (const m of run) {
      const key = String(m.author?.id ?? 'm' + m.id);
      const entry = by.get(key) ?? { person: m.author ?? {}, wins: [] };
      by.delete(key); entry.wins.push(m); by.set(key, entry);
    }
    return [...by.values()];
  });
  const shown = $derived(all ? people : people.slice(-SHOWN));
  const hidden = $derived(people.length - shown.length);
  const head = $derived(run.length === 1 ? t('1 win') : people.length === 1 ? format('{0} spins · {1}', run.length, total)
    : people.length === run.length ? format('{0} wins · {1}', run.length, total)
    : format('{0} spins by {1} people · {2}', run.length, people.length, total));
</script>

{#snippet wheel()}
  <svg class="mini" viewBox="-52 -52 104 104" aria-hidden="true"><circle r="49" fill="#2a1d06"/><circle r="45.5" fill="none" stroke="#f2c94c" stroke-width="7"/><path d="M0 0L0 -40A40 40 0 0 1 34.64 -20Z" fill="#f2c94c"/><path d="M0 0L34.64 -20A40 40 0 0 1 34.64 20Z" fill="#e8404a"/><path d="M0 0L34.64 20A40 40 0 0 1 0 40Z" fill="#4f8cff"/><path d="M0 0L0 40A40 40 0 0 1 -34.64 20Z" fill="#3fbf7f"/><path d="M0 0L-34.64 20A40 40 0 0 1 -34.64 -20Z" fill="#a66bff"/><path d="M0 0L-34.64 -20A40 40 0 0 1 0 -40Z" fill="#0d0904"/><circle r="40" fill="none" stroke="#f7d774" stroke-width="1.5"/><circle r="9" fill="#f2c94c" stroke="#7a4f0e" stroke-width="1.5"/></svg>
{/snippet}

<div class="group" data-id={last.id}>
  <button class="ico" aria-label={t('Lucky wheel')} onclick={() => open({ kind: 'wheel' })}>{@render wheel()}</button>
  <div>
    <div class="head"><b>{t('Lucky wheel')}</b><span>{head}</span><time>{run.length === 1 ? at(first) : at(first) + '–' + at(last)}</time></div>
    <div class="wins">
      {#if hidden > 0}<button class="more" onclick={() => all = true}>{format('+{0} more', hidden)}</button>{/if}
      {#each shown as { person, wins }}
        {@const jackpot = wins.some(m => won(m).jackpot)}
        {@const name = person.name ?? t('Someone')}
        <button class="win" class:jackpot class:multi={wins.length > 1} disabled={!person.id || person.bot}
          title={wins.length === 1 ? format('{0} won {1} at {2}', name, prize(won(wins[0]!).amount), at(wins[0]!))
            : format('{0} won {1} in {2} spins: {3}', name, prize(sum(wins)), wins.length, wins.map(m => number(won(m).amount)).join(' + '))}
          onclick={() => person.id && open({ kind: 'profile', person: person as Person })}>
          <Avatar name={person.name ?? '?'} id={person.id} file={person.picture} look={person.name ? undefined : null} load={picture} size={22}/>
          <span class="nm"><span use:named={person.name ? lookOf(person) : undefined}>{name}</span></span>
          {#if wins.length > 1}
            <span class="pips">{#each wins as m}<i class:jackpot={won(m).jackpot}>{number(won(m).amount)}</i>{/each}</span><em>×{wins.length}</em>
          {/if}
          <b>{jackpot ? '🏆 ' : ''}{number(sum(wins))}</b>
        </button>
      {/each}
      <button class="spin" onclick={() => open({ kind: 'wheel' })}>{@render wheel()}{t('Spin yours')}</button>
    </div>
  </div>
</div>

<style>
  .group { display: grid; grid-template-columns: 34px minmax(0, 1fr); column-gap: 11px; padding: 8px 10px; margin-top: 8px; }
  .ico { width: 34px; height: 34px; display: grid; place-items: center; padding: 0; background: none; border: 0; cursor: pointer; }
  .mini { display: block; width: 34px; height: 34px; }
  .ico .mini { filter: drop-shadow(0 2px 6px rgba(242,201,76,.35)); }
  .head { display: flex; align-items: baseline; gap: 8px; font-size: 13px; }
  .head b { color: var(--ink); font-weight: 600; }
  .head time, .head span { color: var(--dim); font-size: 12px; }
  .wins { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 6px; }
  .win { display: inline-flex; align-items: center; gap: 6px; height: 28px; max-width: 100%; padding: 0 10px 0 3px; border: 0; border-radius: 14px; cursor: pointer;
    background: rgba(242,201,76,.14); color: var(--ink); font: inherit; font-size: 12.5px; }
  /* A bought look (font, glow, bigger name) stays on the name, and the name
     never outgrows its chip: the chip grows with the name up to the card's
     width, and past that the name shrinks to fit (looks/fit.ts) instead of
     cropping. The holder's own padding (looks.css) leaves room for the glow. */
  .nm { box-sizing: content-box; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; line-height: 28px; }
  .nm > :global(span) { line-height: 28px; }
  .win b, .win em, .pips { flex: none; }
  .win:disabled { cursor: default; }
  .win:enabled:hover { background: rgba(242,201,76,.24); }
  .win b { color: #f2c94c; font-weight: 700; }
  .win.jackpot { background: #1b1407; box-shadow: inset 0 0 0 1px #f2c94c; }
  .win.jackpot b { color: #ffd75e; }
  .win.multi { padding-right: 11px; }
  .pips { display: inline-flex; gap: 2px; }
  .pips i { min-width: 18px; height: 18px; padding: 0 4px; border-radius: 9px; display: grid; place-items: center; font-style: normal; font-size: 10.5px; font-weight: 650; background: rgba(242,201,76,.16); color: #f2c94c; }
  .pips i.jackpot { background: #f2c94c; color: #1b1407; }
  .win em { font-style: normal; font-size: 11px; font-weight: 600; color: var(--dim); }
  .win.multi b::before { content: '= '; color: var(--dim); font-weight: 500; }
  .more { height: 28px; padding: 0 10px; border: 0; border-radius: 14px; background: var(--selected); color: var(--dim); font: inherit; font-size: 12.5px; cursor: pointer; }
  .spin { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 12px 0 4px; border: 0; border-radius: 14px; cursor: pointer;
    background: linear-gradient(180deg, #ffe27a, #f2c94c 50%, #d4932a); color: #3a2604; font: inherit; font-size: 12.5px; font-weight: 600; box-shadow: inset 0 1px 0 #ffffffa0, 0 3px 9px #00000033; }
  .spin .mini { width: 20px; height: 20px; }
  .spin:hover { filter: brightness(1.06); }
  /* iPhone: "Lucky wheel" and the time on one line, the tally under them,
     nothing broken across lines. */
  :global(.phone) .group { padding-inline: 16px; }
  :global(.phone) .head { display: grid; grid-template-columns: minmax(0, 1fr) auto; column-gap: 10px; row-gap: 1px; }
  :global(.phone) .head > * { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  :global(.phone) .head span { grid-row: 2; grid-column: 1 / -1; }
  :global(.phone) .head time { grid-row: 1; grid-column: 2; }
</style>
