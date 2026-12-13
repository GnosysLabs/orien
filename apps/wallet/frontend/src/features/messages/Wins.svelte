<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import type { Message, Messenger, Person } from '../../services/messages.ts';
  import type { Panel } from './model.ts';
  import Avatar from './Avatar.svelte';

  let { run, picture, open }: { run: Message[]; picture: Messenger['picture']; open: (panel: Panel) => void } = $props();
  const { settings } = display();
  const SHOWN = 8;
  let all = $state(false);
  const slot = (m: Message) => m.wheel?.slot ?? m.wheel?.turn;
  const round = (n: number) => String(Math.round(n * 100) / 100);
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const at = (m: Message) => clock.format(m.created * 1000);
  const first = $derived(run[0]!);
  const last = $derived(run.at(-1)!);
  const total = $derived(run.reduce((sum, m) => sum + Number(m.wheel?.orn || 0), 0));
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
  const head = $derived(run.length === 1 ? '1 win' : people.length === 1 ? run.length + ' spins · ' + round(total) + ' ORN'
    : people.length === run.length ? run.length + ' wins · ' + round(total) + ' ORN'
    : run.length + ' spins by ' + people.length + ' people · ' + round(total) + ' ORN');
</script>

{#snippet wheel()}
  <svg class="mini" viewBox="-52 -52 104 104" aria-hidden="true"><circle r="46" fill="var(--selected)" stroke="var(--stroke)" stroke-width="3"/>{#each [0, 1, 2, 3, 4, 5] as i}<path d={'M0 0L' + (Math.sin(i * Math.PI / 3) * 40).toFixed(1) + ' ' + (-Math.cos(i * Math.PI / 3) * 40).toFixed(1) + 'A40 40 0 0 1 ' + (Math.sin((i + 1) * Math.PI / 3) * 40).toFixed(1) + ' ' + (-Math.cos((i + 1) * Math.PI / 3) * 40).toFixed(1) + 'Z'} fill={i === 5 ? 'var(--accent)' : i % 2 ? 'var(--stroke)' : 'var(--surface)'}/>{/each}<circle r="9" fill="var(--ink)"/></svg>
{/snippet}

<div class="group" data-id={last.id}>
  <button class="ico" aria-label="Lucky wheel" onclick={() => open({ kind: 'wheel' })}>{@render wheel()}</button>
  <div>
    <div class="head"><b>Lucky wheel</b><span>{head}</span><time>{run.length === 1 ? at(first) : at(first) + '–' + at(last)}</time></div>
    <div class="wins">
      {#if hidden > 0}<button class="more" onclick={() => all = true}>+{hidden} more</button>{/if}
      {#each shown as { person, wins }}
        {@const jackpot = wins.some(m => slot(m) === 5)}
        {@const sum = round(wins.reduce((n, m) => n + Number(m.wheel?.orn || 0), 0))}
        <button class="win" class:jackpot class:multi={wins.length > 1} disabled={!person.id || person.bot}
          title={wins.length === 1 ? (person.name ?? 'Someone') + ' won ' + wins[0]!.wheel?.orn + ' ORN at ' + at(wins[0]!)
            : (person.name ?? 'Someone') + ' won ' + sum + ' ORN in ' + wins.length + ' spins: ' + wins.map(m => m.wheel?.orn).join(' + ')}
          onclick={() => person.id && open({ kind: 'profile', person: person as Person })}>
          <Avatar name={person.name ?? '?'} file={person.picture} load={picture} size={22}/>
          <span>{person.name ?? 'Someone'}</span>
          {#if wins.length > 1}
            <span class="pips">{#each wins as m}<i class:jackpot={slot(m) === 5}>{m.wheel?.orn}</i>{/each}</span><em>×{wins.length}</em>
          {/if}
          <b>{jackpot ? '🏆 ' : ''}{wins.length > 1 ? sum : wins[0]!.wheel?.orn}</b>
        </button>
      {/each}
      <button class="spin" onclick={() => open({ kind: 'wheel' })}>{@render wheel()}Spin yours</button>
    </div>
  </div>
</div>

<style>
  .group { display: grid; grid-template-columns: 34px minmax(0, 1fr); column-gap: 11px; padding: 8px 10px; margin-top: 8px; }
  .ico { width: 34px; height: 34px; display: grid; place-items: center; padding: 0; background: none; border: 0; cursor: pointer; }
  .mini { display: block; width: 34px; height: 34px; }
  .head { display: flex; align-items: baseline; gap: 8px; font-size: 13px; }
  .head b { color: var(--ink); font-weight: 600; }
  .head time, .head span { color: var(--dim); font-size: 12px; }
  .wins { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 6px; }
  .win { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 10px 0 3px; border: 1px solid var(--stroke); border-radius: 14px; cursor: pointer;
    background: var(--panel); color: var(--ink); font: inherit; font-size: 12.5px; }
  .win:disabled { cursor: default; }
  .win:enabled:hover { background: var(--selected); }
  .win b { font-weight: 650; }
  .win.jackpot { border-color: var(--accent); }
  .win.jackpot b { color: var(--accent); }
  .win.multi { padding-right: 11px; }
  .pips { display: inline-flex; gap: 2px; }
  .pips i { min-width: 18px; height: 18px; padding: 0 4px; border-radius: 9px; display: grid; place-items: center; font-style: normal; font-size: 10.5px; font-weight: 650; background: var(--selected); color: var(--quiet); }
  .pips i.jackpot { background: var(--accent); color: var(--background); }
  .win em { font-style: normal; font-size: 11px; font-weight: 600; color: var(--dim); }
  .win.multi b::before { content: '= '; color: var(--dim); font-weight: 500; }
  .more { height: 28px; padding: 0 10px; border: 0; border-radius: 14px; background: var(--selected); color: var(--dim); font: inherit; font-size: 12.5px; cursor: pointer; }
  .spin { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 12px 0 4px; border: 0; border-radius: 14px; cursor: pointer;
    background: var(--ink); color: var(--background); font: inherit; font-size: 12.5px; font-weight: 600; }
  .spin .mini { width: 20px; height: 20px; }
  .spin:hover { background: var(--accent); }
</style>
