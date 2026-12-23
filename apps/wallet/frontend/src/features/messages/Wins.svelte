<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { wheelWin, type Message, type Messenger, type Person, type WheelWin } from '../../services/messages.ts';
  import type { Panel } from './model.ts';
  import Avatar from './Avatar.svelte';
  import { named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import { miniWheel, wheelSkin } from '../looks/skins.ts';

  /** `skin`: the wheel skin you wear, for "Spin yours". */
  let { run, picture, open, skin }: { run: Message[]; picture: Messenger['picture']; open: (panel: Panel) => void; skin?: string | null } = $props();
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
  // Each winner's chip shows the wheel they spun, in the skin they wear; a
  // classic wheel leaves the chip as it was. The card's own wheel is the
  // winner's when one person made the whole run.
  const wheelOf = (person: Partial<Person>) => wheelSkin(lookOf(person)?.wheel ?? person.look?.wheel);
  const icon = $derived(people.length === 1 ? wheelOf(people[0]!.person) : wheelSkin());
  const shown = $derived(all ? people : people.slice(-SHOWN));
  const hidden = $derived(people.length - shown.length);
  const head = $derived(run.length === 1 ? t('1 win') : people.length === 1 ? format('{0} spins · {1}', run.length, total)
    : people.length === run.length ? format('{0} wins · {1}', run.length, total)
    : format('{0} spins by {1} people · {2}', run.length, people.length, total));
</script>

<div class="group" data-id={last.id}>
  <button class="ico" class:skinned={icon.key !== 'classic'} style:--glow={icon.glow} aria-label={t('Lucky wheel')} onclick={() => open({ kind: 'wheel' })}><span class="mini">{@html miniWheel(icon)}</span></button>
  <div>
    <div class="head"><b>{t('Lucky wheel')}</b><span>{head}</span><time>{run.length === 1 ? at(first) : at(first) + '–' + at(last)}</time></div>
    <div class="wins">
      {#if hidden > 0}<button class="more" onclick={() => all = true}>{format('+{0} more', hidden)}</button>{/if}
      {#each shown as { person, wins }}
        {@const jackpot = wins.some(m => won(m).jackpot)}
        {@const name = person.name ?? t('Someone')}
        {@const theirs = wheelOf(person)}
        {@const skinned = theirs.key !== 'classic'}
        <button class="win" class:jackpot class:multi={wins.length > 1} class:skinned style:--tint={skinned ? theirs.glow : undefined} disabled={!person.id || person.bot}
          title={wins.length === 1 ? format('{0} won {1} at {2}', name, prize(won(wins[0]!).amount), at(wins[0]!))
            : format('{0} won {1} in {2} spins: {3}', name, prize(sum(wins)), wins.length, wins.map(m => number(won(m).amount)).join(' + '))}
          onclick={() => person.id && open({ kind: 'profile', person: person as Person })}>
          <Avatar name={person.name ?? '?'} id={person.id} file={person.picture} look={person.name ? undefined : null} load={picture} size={22}/>
          <span class="nm"><span use:named={person.name ? lookOf(person) : undefined}>{name}</span></span>
          {#if skinned}<span class="mini chip">{@html miniWheel(theirs)}</span>{/if}
          {#if wins.length > 1}
            <span class="pips">{#each wins as m}<i class:jackpot={won(m).jackpot}>{number(won(m).amount)}</i>{/each}</span><em>×{wins.length}</em>
          {/if}
          <b>{jackpot ? '🏆 ' : ''}{number(sum(wins))}</b>
        </button>
      {/each}
      <button class="spin" onclick={() => open({ kind: 'wheel' })}><span class="mini">{@html miniWheel(wheelSkin(skin))}</span>{t('Spin yours')}</button>
    </div>
  </div>
</div>

<style>
  .group { display: grid; grid-template-columns: 34px minmax(0, 1fr); column-gap: 11px; padding: 8px 10px; margin-top: 8px; }
  .ico { width: 34px; height: 34px; display: grid; place-items: center; padding: 0; background: none; border: 0; cursor: pointer; }
  .mini, .mini :global(svg) { display: block; width: 34px; height: 34px; }
  .ico .mini { filter: drop-shadow(0 2px 6px rgba(242,201,76,.35)); }
  .ico.skinned .mini { filter: drop-shadow(0 2px 6px color-mix(in srgb, var(--glow) 45%, transparent)); }
  .head { display: flex; align-items: baseline; gap: 8px; font-size: calc(13px * var(--chat-text, 1)); }
  .head b { color: var(--ink); font-weight: 600; }
  .head time, .head span { color: var(--dim); font-size: calc(12px * var(--chat-text, 1)); }
  .wins { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 6px; }
  .win { display: inline-flex; align-items: center; gap: 6px; height: calc(28px * var(--chat-text, 1)); max-width: 100%; padding: 0 10px 0 3px; border: 0; border-radius: calc(14px * var(--chat-text, 1)); cursor: pointer;
    background: rgba(242,201,76,.14); color: var(--ink); font: inherit; font-size: calc(12.5px * var(--chat-text, 1)); }
  /* A bought look (font, glow, bigger name) stays on the name, and the name
     never outgrows its chip: the chip grows with the name up to the card's
     width, and past that the name shrinks to fit (looks/fit.ts) instead of
     cropping. The holder's own padding (looks.css) leaves room for the glow. */
  .nm { box-sizing: content-box; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; line-height: calc(28px * var(--chat-text, 1)); }
  .nm > :global(span) { line-height: calc(28px * var(--chat-text, 1)); }
  .win b, .win em, .pips { flex: none; }
  .win:disabled { cursor: default; }
  .win:enabled:hover { background: rgba(242,201,76,.24); }
  /* A winner in a bought wheel skin: their small wheel, and a faint tint of its light. */
  .win.skinned { background: color-mix(in srgb, var(--tint) 14%, transparent); }
  .win.skinned:enabled:hover { background: color-mix(in srgb, var(--tint) 24%, transparent); }
  .mini.chip, .mini.chip :global(svg) { flex: none; width: 16px; height: 16px; }
  .mini.chip { margin: 0 -2px 0 -1px; }
  .win b { color: #f2c94c; font-weight: 700; }
  .win.jackpot { background: #1b1407; box-shadow: inset 0 0 0 1px #f2c94c; }
  .win.jackpot b { color: #ffd75e; }
  .win.multi { padding-right: 11px; }
  .pips { display: inline-flex; gap: 2px; }
  .pips i { min-width: calc(18px * var(--chat-text, 1)); height: calc(18px * var(--chat-text, 1)); padding: 0 4px; border-radius: 99px; display: grid; place-items: center; font-style: normal; font-size: calc(10.5px * var(--chat-text, 1)); font-weight: 650; background: rgba(242,201,76,.16); color: #f2c94c; }
  .pips i.jackpot { background: #f2c94c; color: #1b1407; }
  .win em { font-style: normal; font-size: calc(11px * var(--chat-text, 1)); font-weight: 600; color: var(--dim); }
  .win.multi b::before { content: '= '; color: var(--dim); font-weight: 500; }
  .more { height: calc(28px * var(--chat-text, 1)); padding: 0 10px; border: 0; border-radius: calc(14px * var(--chat-text, 1)); background: var(--selected); color: var(--dim); font: inherit; font-size: calc(12.5px * var(--chat-text, 1)); cursor: pointer; }
  .spin { display: inline-flex; align-items: center; gap: 6px; height: calc(28px * var(--chat-text, 1)); padding: 0 12px 0 4px; border: 0; border-radius: calc(14px * var(--chat-text, 1)); cursor: pointer;
    background: linear-gradient(180deg, #ffe27a, #f2c94c 50%, #d4932a); color: #3a2604; font: inherit; font-size: calc(12.5px * var(--chat-text, 1)); font-weight: 600; box-shadow: inset 0 1px 0 #ffffffa0, 0 3px 9px #00000033; }
  .spin .mini, .spin .mini :global(svg) { width: 20px; height: 20px; }
  .spin:hover { filter: brightness(1.06); }
  /* iPhone: "Lucky wheel" and the time on one line, the tally under them,
     nothing broken across lines. */
  :global(.phone) .group { padding-inline: 16px; }
  :global(.phone) .head { display: grid; grid-template-columns: minmax(0, 1fr) auto; column-gap: 10px; row-gap: 1px; }
  :global(.phone) .head > * { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  :global(.phone) .head span { grid-row: 2; grid-column: 1 / -1; }
  :global(.phone) .head time { grid-row: 1; grid-column: 2; }
</style>
