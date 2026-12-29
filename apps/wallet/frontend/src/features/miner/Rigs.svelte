<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Search from '@lucide/svelte/icons/search';
  import Trash from '@lucide/svelte/icons/trash-2';
  import X from '@lucide/svelte/icons/x';
  import CopyButton from '../../components/CopyButton.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { dateTime, hashrate } from '../../services/explorer.ts';
  import { matchesRig, systems, unusedRigs, validCode, type Rig, type RigEdit } from '../../services/miner.ts';
  import type { MiningSession } from './session.svelte.ts';
  import { phone } from '../../platform.ts';

  let { miner, address, net, editProfile }: { editProfile: () => void; miner: MiningSession; address: string; net: number } = $props();
  const { t, format, settings } = display();
  const fleet = $derived(miner.fleet);
  const mining = $derived(miner.rows.filter(r => r.mining).length + Number(miner.missingLocal));
  const code = $derived(fleet?.code);
  let addingFor = $state<number>();
  const adding = $derived(!!fleet && addingFor === fleet.viewer);
  let editId = $state('');
  let name = $state('');
  let input = $state<HTMLInputElement>();
  let confirm = $state<'rotate' | 'remove'>();
  let failed = $state(false);
  const editable = $derived(!!miner.client.edit && !miner.rigError && !miner.editing);
  let query = $state('');
  let searchInput = $state<HTMLInputElement>();
  const term = $derived(query.trim());
  const status = (rig: Rig) => t(rig.mining ? 'Mining' : rig.online ? 'Not mining' : rig.last_seen ? 'Offline' : 'Waiting for its first report');
  const found = (rig: Rig) => !term || matchesRig(rig, term, status(rig));
  // The one being renamed stays in sight whatever is searched for.
  const shown = $derived(miner.rows.filter(r => r.id === editId || found(r)));
  /** Only the ones in sight: a search narrows what the button removes. */
  const unused = $derived(fleet ? unusedRigs(fleet).filter(found) : []);
  /** The unused rigs being asked about: what was shown is what goes. */
  let clearing = $state.raw<Rig[]>();
  const rate = (rig: Rig) => net && rig.mining && fleet ? rig.tries_per_second / net * fleet.wanted : 0;

  onMount(() => {
    miner.rigsOpen = true;
    void miner.loadRigs(false, true);
    return () => miner.closeRigs();
  });

  function clear() {
    confirm = undefined;
    clearing = undefined;
    editId = '';
    name = '';
    failed = false;
  }

  function toggleSetup() {
    clear();
    const opening = !adding;
    addingFor = opening ? fleet?.viewer : undefined;
    // Opening shows the pairing code and its command straight away; closing hides the code again.
    if (opening || miner.pairing) void miner.loadRigs(opening, true);
  }

  export function back() {
    if (miner.editing) return true;
    if (confirm || editId || clearing) { clear(); return true; }
    if (query) { query = ''; return true; }
    if (adding) { toggleSetup(); return true; }
    return false;
  }

  async function rename(rig: Rig) {
    clear();
    name = rig.name;
    editId = rig.id;
    await tick();
    input?.focus();
    input?.select();
  }

  async function apply(change: RigEdit) {
    if (!editable || (change.kind === 'rename' && !change.name)) return;
    failed = false;
    if (await miner.edit(change)) clear();
    else { failed = true; confirm = undefined; }
  }

  async function removeUnused() {
    if (!editable || !clearing) return;
    failed = false;
    const done = await miner.clear(clearing.map(r => r.id));
    clear();
    failed = !done;
  }
</script>

{#if !miner.client.list}
  <div class="empty">{t('Not available')}</div>
{:else if !fleet && !miner.rigError}
  <div class="empty" role="status">
    {#if fleet === null}
      <Monitor size={24}/>
      <p>{t('Sign in to your Orien Network account.')}</p>
      <button class="action" onclick={editProfile}>{t('Sign in')}</button>
    {:else}{t('Loading…')}{/if}
  </div>
{:else}
  {#if failed || miner.rigError}
    <div class="warning" role="alert">
      {failed ? 'Couldn’t confirm the change. Check the machine list before trying again.' : 'Couldn’t update your rigs. Readings may be out of date.'}
      <button class="action" disabled={miner.listing || miner.editing} onclick={() => { failed = false; void miner.loadRigs(); }}>{t('Try again')}</button>
    </div>
  {/if}
  {#if fleet}
    <div class="head">
      <div><h2>{t('Machines')} · {miner.rows.length + Number(miner.missingLocal)}</h2>
      </div>
      <button class="action" aria-expanded={adding} disabled={miner.editing} onclick={toggleSetup}>
        {#if !adding}<Plus size={14}/>{/if}{t(adding ? 'Done' : 'Add a rig')}
      </button>
    </div>
    <dl class="stats">
      <div><dd>{mining}<small> / {miner.rows.length + Number(miner.missingLocal)}</small></dd><dt>{t('Machines mining')}</dt></div>
      <div><dd>{hashrate(miner.total)}</dd><dt>{t('Your speed')}</dt></div>
      {#if net && miner.total}
        <div><dd>≈ {(miner.total * fleet.wanted / net).toLocaleString(settings.language, { maximumFractionDigits: 1 })}</dd><dt>{t('Shares an hour')}</dt></div>
      {/if}
    </dl>
    {#if adding}
      <section>
        <div class="signin">
          <strong>Orien Wallet</strong>
          <p>{t('On the new computer, sign in to the same Orien Network account. No pairing code needed.')}</p>
        </div>
        <div class="pair">
          <span>{t('Pairing code')}</span>
          <b>{validCode(code) ? code : '—'}</b>
          {#if confirm === 'rotate'}
            <button class="action" disabled={!editable} onclick={() => apply({ kind: 'rotate' })}>{t('Change code')}</button>
            <button class="action" disabled={miner.editing} onclick={clear}>{t('Cancel')}</button>
          {:else}
            <button class="action" disabled={!editable || !validCode(code)} onclick={() => { clear(); confirm = 'rotate'; }}>{t('Change code')}</button>
          {/if}
        </div>
        {#if confirm === 'rotate'}
          <p role="alert">Replace this code? The old one will stop working. Paired machines stay connected.</p>
        {:else if validCode(code)}
          {@const command = 'orien mine ' + address + ' --pair ' + code}
          <p>{t('Run this command once on the new computer to mine for the selected wallet. Keep the code private.')}</p>
          <div class="command"><code>{command}</code><CopyButton text={command} label={t('Copy')}/></div>
          <p class="fine">For HiveOS, add <code>--pair {code}</code> to the flight sheet’s Extra config arguments. Rigs use their worker names.</p>
        {:else}
          <p role="status">{miner.listing || miner.editing ? t('Loading…') : t('Not available')}</p>
        {/if}
      </section>
    {/if}
    {#if miner.clearing}
      <div class="unused" role="status"><strong class="progress">{format('Removing… {0} of {1}', miner.clearing.done, miner.clearing.of)}</strong></div>
    {:else if clearing}
      <div class="unused" role="alert">
        <div>
          <strong>{format('Remove {0} offline rigs from the list?', clearing.length)}</strong>
          <p class="names">{clearing.map(r => r.name).join(', ')}</p>
          <p>{t('To show one again, pair it again.')}</p>
        </div>
        <div class="answer">
          <button class="action" disabled={!editable} onclick={removeUnused}>{t('Remove')}</button>
          <button class="action" disabled={miner.editing} onclick={clear}>{t('Cancel')}</button>
        </div>
      </div>
    {:else if unused.length}
      <div class="tidy"><button class="action" disabled={!editable} onclick={() => { clear(); clearing = unused; }}><Trash size={14}/>{t('Remove offline rigs')} · {unused.length}</button></div>
    {/if}
    {#if miner.rows.length > 1 || query}
      <div class="search">
        <Search size={14}/>
        <input bind:this={searchInput} bind:value={query} aria-label={t('Search')} placeholder={t('Search')} maxlength="100" autocomplete="off" spellcheck="false"/>
        {#if term}<span role="status">{shown.length}</span>{/if}
        {#if query}<button class="icon" aria-label={t('Clear')} onclick={() => { query = ''; searchInput?.focus(); }}><X size={13}/></button>{/if}
      </div>
    {/if}
    <div class="fleet"><div class="machines">
    {#each shown as rig (rig.id)}
      {@const os = rig.system?.split('-')[0]}
      {@const perHour = rate(rig)}
      <div class="machine">
        <i class:on={rig.mining} class:idle={rig.online && !rig.mining} class:off={!rig.online} title={rig.mining ? t('Mining') : rig.online ? t('Not mining') : t('Offline')}></i>
        <div class="identity">
          {#if editId === rig.id}
            <form onsubmit={e => { e.preventDefault(); if (!confirm) void apply({ kind: 'rename', id: rig.id, name: name.trim() }); }}>
              <input bind:this={input} bind:value={name} aria-label={t('Name')} disabled={miner.editing || !!confirm} maxlength="40" autocomplete="off"/>
              {#if confirm === 'remove'}
                <button type="button" class="action" disabled={!editable} onclick={() => apply({ kind: 'remove', id: rig.id })}>{t('Remove')}</button>
              {:else}
                <button class="action" disabled={!editable || !name.trim()}>{t('Save')}</button>
                {#if rig.kind !== 'app' || !rig.online}
                  <button class="icon" type="button" aria-label={t('Remove')} disabled={!editable} onclick={() => confirm = 'remove'}><Trash size={14}/></button>
                {/if}
              {/if}
              <button class="action" type="button" disabled={miner.editing} onclick={clear}>{t('Cancel')}</button>
            </form>
            {#if confirm === 'remove'}<p role="alert">Remove {rig.name} from this account? A paired rig will need to join again.</p>{/if}
          {:else}
            <div class="name"><strong>{rig.name}</strong>
              <button class="icon" disabled={!editable} aria-label={t('Rename') + ' ' + rig.name} onclick={() => rename(rig)}><Pencil size={13}/></button>
            </div>
          {/if}
          <p class="chip-row detail">
            {#if !rig.online}
              {#if rig.last_seen}
                <span class="ui-chip">{t('Offline')}</span>
                {dateTime(rig.last_seen, settings.language)}
              {:else}{t('Waiting for its first report')}{/if}
            {:else if rig.mining}
              {#if !phone}<span class="ui-chip">{t('Mining')}</span>{/if}
              <span class="ui-chip">{t('Cores in use')} {rig.threads}</span>
            {:else}<span class="ui-chip">{t('Not mining')}</span>{/if}
            {#if !phone}<span class="ui-chip">{rig.kind === 'app' ? 'Orien Wallet' : 'orien ' + (rig.version ?? '')}</span>{/if}
            {#if os}<span class="ui-chip">{systems[os] ?? os}</span>{/if}
          </p>
        </div>
        {#if editId !== rig.id && (rig.mining || !phone)}
          {@const shares = perHour < .75 ? '<1' : Math.round(perHour).toLocaleString(settings.language)}
          <div class="speed"><span class="value">{rig.mining ? hashrate(rig.tries_per_second) : '—'}</span>
            {#if perHour > 0}<p aria-label={t('Shares an hour') + ' ≈ ' + shares}>{phone ? '≈ ' + shares + ' / h' : t('Shares an hour') + ' ≈ ' + shares}</p>{/if}
          </div>
        {/if}
      </div>
    {:else}
      <div class="empty">{term && miner.rows.length ? t('No results') : miner.missingLocal ? t('Waiting for its first report') : t('No machines yet. Mine in Orien Wallet while signed in, or add a rig.')}</div>
    {/each}
    </div></div>
    <p class="note">{t('Each machine’s rewards go to the address it mines for, at every checkpoint.')}</p>
  {/if}
{/if}

<style>
  .head, .machine, .pair, .command, .name, form, .warning { display: flex; align-items: center; gap: 12px; }
  .head { justify-content: space-between; padding: 26px 0 18px; }
  h2 { font-size: 17px; font-weight: 530; margin-bottom: 4px; }
  p, .pair, .warning { font-size: 12.5px; color: var(--dim); line-height: 1.6; }
  section { padding-block: 18px; margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); background: var(--rail); border-block: 1px solid var(--stroke); margin-bottom: 18px; }
  .signin { margin-bottom: 20px; padding: 14px 16px; border-radius: 12px; background: var(--background); border: 1px solid var(--stroke); }
  .signin strong { font-size: 14px; }
  .signin p { margin-top: 2px; color: var(--quiet); }
  .pair { margin-bottom: 12px; }
  .fine { font-size: 12px; }
  .command code { min-width: 0; overflow-wrap: anywhere; }
  .pair, form { flex-wrap: wrap; margin-bottom: 8px; gap: 8px; }
  .pair b { color: var(--ink); font: 550 20px ui-monospace, Menlo, monospace; letter-spacing: .1em; margin-right: auto; }
  .command { justify-content: space-between; margin: 10px 0 12px; background: var(--background); padding: 10px 10px 10px 14px; border-radius: 8px; }
  code { user-select: text; -webkit-user-select: text; font: 12px/1.65 ui-monospace, Menlo, monospace; color: var(--quiet); }
  .search { display: flex; align-items: center; gap: 9px; min-height: 36px; margin-bottom: 14px; padding: 0 6px 0 12px; border-radius: 10px; background: var(--rail); border: 1px solid var(--stroke); color: var(--dim); font-size: 12.5px; }
  .search input { flex: 1; min-width: 0; width: auto; padding: 0; border: 0; color: var(--ink); }
  .search:focus-within { border-color: var(--dim); }
  .search input:focus-visible { outline: none; }
  .tidy { display: flex; justify-content: flex-end; margin-bottom: 14px; }
  .unused { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 14px 24px; margin-bottom: 18px; padding: 16px; border-radius: 12px; background: var(--rail); border: 1px solid var(--stroke); }
  .unused > div:first-child { flex: 1 1 340px; min-width: 0; }
  .unused strong { font-size: 14px; }
  .names { margin-block: 4px; color: var(--quiet); overflow-wrap: anywhere; }
  .answer { display: flex; gap: 8px; }
  .progress { font-variant-numeric: tabular-nums; }
  .machine { min-height: 78px; padding-block: 12px; border-bottom: 1px solid var(--divider); padding-inline: var(--gutter, 0px); }
  /* Two machines side by side in a wide window, one under the other where
     they would be squeezed. Lines still run edge to edge, one down the middle. */
  .fleet { container-type: inline-size; margin-inline: calc(var(--gutter, 0px) * -1); }
  @container (min-width: 960px) {
    .machines:has(> .machine:nth-child(2)) { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); border-top: 1px solid var(--divider); }
    .machines > .machine:nth-child(odd):not(:only-child) { padding-inline-end: 24px; border-inline-end: 1px solid var(--divider); }
    .machines > .machine:nth-child(even) { padding-inline-start: 24px; }
    .machines:has(> .machine:nth-child(2)):has(> .machine:last-child:nth-child(odd))::after { content: ''; border-bottom: 1px solid var(--divider); }
  }
  .machine i { width: 9px; height: 9px; border-radius: 50%; flex-shrink: 0; }
  .machine i.on { background: #22d05f; box-shadow: 0 0 7px #22d05f99; }
  .machine i.idle { background: #f5b82e; box-shadow: 0 0 7px #f5b82e80; }
  .machine i.off { background: #f04a45; box-shadow: 0 0 7px #f04a4580; }
  .identity { flex: 1; min-width: 0; }
  .name { gap: 5px; }
  strong { font-weight: 540; }
  .speed { text-align: right; font-size: 15px; }
  .speed p { margin-top: 4px; }
  input { border: 1px solid var(--stroke); padding: 6px 9px; width: min(270px,100%); border-radius: 5px; }
  .note, .warning { margin-top: 20px; }
  .head button { flex-shrink: 0; }
  .stats { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 10px; margin: 0 0 20px; }
  .stats > div { display: flex; flex-direction: column-reverse; gap: 4px; padding: 14px 16px; border-radius: 12px; background: var(--rail); border: 1px solid var(--stroke); min-width: 0; }
  .stats dd { margin: 0; font-size: 26px; font-weight: 560; line-height: 1.15; color: var(--ink); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .stats dd small { font-size: 15px; font-weight: 500; color: var(--dim); }
  .stats dt { font-size: 12px; color: var(--dim); }
  @media (max-width: 540px) { .speed { max-width: 36%; } }

  /* iPhone: header as a title with its button beside it and the totals under
     both; each rig one row: dot on the name's line, the name with its edit
     button, compact details, the speed on the right with shares under it. */
  :global(.phone) .head { display: grid; grid-template-columns: minmax(0, 1fr) auto; column-gap: 12px; align-items: center; padding: 20px 0 14px; }
  :global(.phone) .head > div { display: contents; }
  :global(.phone) .head h2 { grid-area: 1 / 1; margin: 0; }
  :global(.phone) .head button { grid-area: 1 / 2; }
  :global(.phone) .search { min-height: 44px; }
  :global(.phone) .search input { font-size: 1rem; }
  :global(.phone) .machine { align-items: flex-start; min-height: 0; padding-block: 11px; gap: 12px; }
  :global(.phone) .machine i { width: 8px; height: 8px; margin-top: 10px; }
  :global(.phone) .name { height: 28px; gap: 2px; min-width: 0; }
  :global(.phone) .name strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  :global(.phone) .name .icon { min-width: 36px; min-height: 36px; margin: -4px 0 -4px -6px; flex-shrink: 0; color: var(--dim); }
  :global(.phone) .detail { gap: 4px; margin-top: 3px; }
  :global(.phone) .speed { max-width: none; flex-shrink: 0; }
  :global(.phone) .speed .value { display: block; line-height: 28px; font-variant-numeric: tabular-nums; }
  :global(.phone) .speed p { margin-top: 1px; line-height: 1.4; white-space: nowrap; }
  :global(.phone) .machine:has(form) i { margin-top: 16px; }
  :global(.phone) .identity form { margin-bottom: 4px; }
  :global(.phone) .identity input { flex: 1 1 100%; width: 100%; min-height: 40px; font-size: 1rem; }
</style>
