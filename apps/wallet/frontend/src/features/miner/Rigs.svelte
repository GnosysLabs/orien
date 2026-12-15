<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash-2';
  import CopyButton from '../../components/CopyButton.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { dateTime, hashrate } from '../../services/explorer.ts';
  import { validCode, type Rig, type RigEdit } from '../../services/miner.ts';
  import type { MiningSession } from './session.svelte.ts';
  import { phone } from '../../platform.ts';

  let { miner, address, net, editProfile }: { editProfile: () => void; miner: MiningSession; address: string; net: number } = $props();
  const { t, settings } = display();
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
  const systems: Record<string, string> = { macos: 'Mac', windows: 'Windows', linux: 'Linux', android: 'Android', ios: 'iPhone' };
  const editable = $derived(!!miner.client.edit && !miner.rigError && !miner.editing);
  const rate = (rig: Rig) => net && rig.mining && fleet ? rig.tries_per_second / net * fleet.wanted : 0;

  onMount(() => {
    miner.rigsOpen = true;
    void miner.loadRigs(false, true);
    return () => miner.closeRigs();
  });

  function clear() {
    confirm = undefined;
    editId = '';
    name = '';
    failed = false;
  }

  function toggleSetup() {
    clear();
    addingFor = adding ? undefined : fleet?.viewer;
    if (miner.pairing) void miner.loadRigs(false, true);
  }

  export function back() {
    if (miner.editing) return true;
    if (confirm || editId) { clear(); return true; }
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
        <p>{t('Machines mining')} {mining} · {hashrate(miner.total)}{#if net && miner.total}{' · '}<span class="nowrap">{t('Shares an hour')} ≈ {(miner.total * fleet.wanted / net).toLocaleString(settings.language, { maximumFractionDigits: 1 })}</span>{/if}</p>
      </div>
      <button class="action" aria-expanded={adding} disabled={miner.editing} onclick={toggleSetup}>
        {#if !adding}<Plus size={14}/>{/if}{t(adding ? 'Done' : 'Add a rig')}
      </button>
    </div>
    {#if adding}
      <section>
        <h3>Orien Wallet</h3>
        <p>{t('On the new computer, sign in to the same Orien Network account. No pairing code needed.')}</p>
        <p class="path">{t('Settings')} → {t('Edit Profile')}</p>
        <p class="path">{t('Mining')} → {t('This computer')} → {t('Start mining')}</p>
        <p>{t('Check the payout address before you start mining. Signing in does not copy your wallets.')}</p>
        <details>
          <summary>{t('Use my other device')}</summary>
          <p>{t('Only copy wallets to a computer you trust.')}</p>
          <p class="path">{t('Settings')} → {t('Wallets')} → {t('Use my other device')}</p>
          <p>{t('On your other device, open Orien Wallet, go to')} <b>{t('Settings')}</b> {t('and choose')} <b>{t('Link a new device')}</b>{t('. Then scan this code, or type it.')}</p>
        </details>
        <button class="action cli" aria-expanded={miner.pairing} disabled={miner.editing}
          onclick={() => { clear(); void miner.loadRigs(!miner.pairing, true); }}>
          {t('Command line or HiveOS')} {miner.pairing ? '▴' : '▾'}
        </button>
        {#if miner.pairing}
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
            <p>For HiveOS, add <code>--pair {code}</code> to the flight sheet’s Extra config arguments. Rigs use their worker names.</p>
          {:else}
            <p role="status">{miner.listing || miner.editing ? t('Loading…') : t('Not available')}</p>
          {/if}
        {/if}
      </section>
    {/if}
    {#each miner.rows as rig (rig.id)}
      {@const os = rig.system?.split('-')[0]}
      {@const perHour = rate(rig)}
      <div class="machine">
        <i class:on={rig.mining}></i>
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
          {#if phone}
            <!-- One line on the iPhone: the dot already says mining or not. -->
            <p class="detail">{!rig.online ? (rig.last_seen ? t('Offline') + ' · ' + dateTime(rig.last_seen, settings.language) : t('Waiting for its first report'))
              : rig.mining ? t('Cores in use') + ' ' + rig.threads : t('Not mining')}{os ? ' · ' + (systems[os] ?? os) : ''}</p>
          {:else}
          <p>
            {#if !rig.online}
              {rig.last_seen ? t('Offline') + ' · ' + dateTime(rig.last_seen, settings.language) : t('Waiting for its first report')}
            {:else if rig.mining}
              {t('Mining')} · {t('Cores in use')} {rig.threads}
            {:else}{t('Not mining')}{/if}
            · {rig.kind === 'app' ? 'Orien Wallet' : 'orien ' + (rig.version ?? '')}{os ? ' · ' + (systems[os] ?? os) : ''}
          </p>
          {/if}
        </div>
        {#if editId !== rig.id && (rig.mining || !phone)}
          {@const shares = perHour < .75 ? '<1' : Math.round(perHour).toLocaleString(settings.language)}
          <div class="speed"><span class="value">{rig.mining ? hashrate(rig.tries_per_second) : '—'}</span>
            {#if perHour > 0}<p aria-label={t('Shares an hour') + ' ≈ ' + shares}>{phone ? '≈ ' + shares + ' / h' : t('Shares an hour') + ' ≈ ' + shares}</p>{/if}
          </div>
        {/if}
      </div>
    {:else}
      <div class="empty">{miner.missingLocal ? t('Waiting for its first report') : t('No machines yet. Mine in Orien Wallet while signed in, or add a rig.')}</div>
    {/each}
    <p class="note">{t('Each machine’s rewards go to the address it mines for, at every checkpoint.')}</p>
  {/if}
{/if}

<style>
  .head, .machine, .pair, .command, .name, form, .warning { display: flex; align-items: center; gap: 12px; }
  .head { justify-content: space-between; padding: 26px 0 18px; }
  h2 { font-size: 17px; font-weight: 530; margin-bottom: 4px; }
  p, .pair, .warning { font-size: 12.5px; color: var(--dim); line-height: 1.6; }
  section { padding-block: 18px; margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); background: var(--rail); border-block: 1px solid var(--stroke); margin-bottom: 18px; }
  h3 { font-size: 14px; font-weight: 560; margin-bottom: 6px; }
  .path { color: var(--ink); margin: 4px 0; }
  details { margin-top: 10px; }
  summary { cursor: pointer; padding: 6px 0; font-size: 13px; }
  .cli { margin-top: 10px; }
  .pair { margin-top: 14px; }
  .command code { min-width: 0; overflow-wrap: anywhere; }
  .pair, form { flex-wrap: wrap; margin-bottom: 8px; gap: 8px; }
  .pair b { color: var(--ink); font: 550 16px ui-monospace, Menlo, monospace; letter-spacing: .08em; margin-right: auto; }
  .command { justify-content: space-between; margin: 10px 0; background: var(--background); padding: 6px 9px 6px 13px; border-radius: 5px; }
  code { user-select: text; -webkit-user-select: text; font: 12px/1.65 ui-monospace, Menlo, monospace; color: var(--quiet); }
  .machine { min-height: 78px; padding-block: 12px; border-bottom: 1px solid var(--divider); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .machine i { width: 7px; height: 7px; border-radius: 50%; background: var(--dim); flex-shrink: 0; }
  .machine i.on { background: var(--good); }
  .identity { flex: 1; min-width: 0; }
  .name { gap: 5px; }
  strong { font-weight: 540; }
  .speed { text-align: right; font-size: 15px; }
  .speed p { margin-top: 4px; }
  input { border: 1px solid var(--stroke); padding: 6px 9px; width: min(270px,100%); border-radius: 5px; }
  .note, .warning { margin-top: 20px; }
  .head button { flex-shrink: 0; }
  @media (max-width: 540px) { .speed { max-width: 36%; } }

  /* iPhone: header as a title with its button beside it and the totals under
     both; each rig one row: dot on the name's line, the name with its edit
     button, one line of detail, the speed on the right with shares under it. */
  .nowrap { white-space: nowrap; }
  :global(.phone) .head { display: grid; grid-template-columns: minmax(0, 1fr) auto; column-gap: 12px; align-items: center; padding: 20px 0 14px; }
  :global(.phone) .head > div { display: contents; }
  :global(.phone) .head h2 { grid-area: 1 / 1; margin: 0; }
  :global(.phone) .head p { grid-area: 2 / 1 / 3 / 3; margin-top: -2px; line-height: 1.45; }
  :global(.phone) .head button { grid-area: 1 / 2; }
  :global(.phone) .machine { align-items: flex-start; min-height: 0; padding-block: 11px; gap: 12px; }
  :global(.phone) .machine i { width: 8px; height: 8px; margin-top: 10px; }
  :global(.phone) .name { height: 28px; gap: 2px; min-width: 0; }
  :global(.phone) .name strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  :global(.phone) .name .icon { min-width: 36px; min-height: 36px; margin: -4px 0 -4px -6px; flex-shrink: 0; color: var(--dim); }
  :global(.phone) .detail { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; line-height: 1.4; margin-top: 1px; }
  :global(.phone) .speed { max-width: none; flex-shrink: 0; }
  :global(.phone) .speed .value { display: block; line-height: 28px; font-variant-numeric: tabular-nums; }
  :global(.phone) .speed p { margin-top: 1px; line-height: 1.4; white-space: nowrap; }
  :global(.phone) .machine:has(form) i { margin-top: 16px; }
  :global(.phone) .identity form { margin-bottom: 4px; }
  :global(.phone) .identity input { flex: 1 1 100%; width: 100%; min-height: 40px; font-size: 1rem; }
</style>
