<script lang="ts">
  import { autoGrow } from '../../components/autoGrow.ts';
  import { untrack } from 'svelte';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Clock from '@lucide/svelte/icons/clock';
  import { display } from '../../preferences.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { pictureProblem, pictureTypes, readPicture } from '../../services/profilePicture.ts';
  import { brief, checkLine, healthRows, grouped, type Page } from '../../services/staking.ts';
  import { checkText, stakingTime, stakingMessage } from './copy.ts';
  import Loading from '../../components/Loading.svelte';
  import Avatar from './Face.svelte';
  import { message, type StakingSession } from './session.svelte.ts';

  let { session, picture, commission }: { session: StakingSession; picture?: Messenger['picture']; commission: () => void } = $props();
  const { t, format } = display();
  const { rise } = stakingTime(t, format);
  const own = $derived(session.now!.own!);
  const live = $derived(session.listed(own.account));
  const units = (text: string | undefined) => brief(grouped(BigInt(text || '0')));
  const rated = $derived(session.rateSet(own.account));
  const stakes = $derived(session.stakes);
  const canEdit = $derived(!!stakes.page && !!stakes.save);

  // The validator's own name, words and picture, kept by Orien Network.
  let page = $state.raw<Page>();
  let mode = $state<'loading' | 'out' | 'link' | 'ready'>('loading');
  let why = $state('');
  let say = $state('');
  let bad = $state(false);
  let name = $state(''), bio = $state(''), site = $state('');
  let timer: ReturnType<typeof setTimeout> | undefined;
  let busy = false, again = false, refused = '';

  async function load() {
    if (!stakes.page) return;
    try {
      const found = await stakes.page(own.account);
      if (!found) { mode = 'out'; why = t('Sign in to Orien Network to give your validator a name, a few words, a website and a picture.'); return; }
      if (!found.verified) { mode = 'link'; why = t('Link this wallet to your profile first. That shows the validator is yours.'); return; }
      show(found.page);
    } catch (error) { mode = 'out'; why = stakingMessage(message(error), t, format); }
  }
  function show(next: Page | null) {
    page = next ?? { name: '', bio: '', website: '', picture: null };
    mode = 'ready';
    name = page.name ?? ''; bio = page.bio ?? ''; site = page.website ?? '';
  }
  $effect(() => { untrack(() => void load()); });
  function note(text: string, kind = false) { say = text; bad = kind; }
  async function save(leaving: boolean) {
    clearTimeout(timer);
    if (!page || !stakes.save) return;
    const n = name.trim(), b = bio.trim(), w = site.trim();
    if (n === (page.name ?? '') && b === (page.bio ?? '') && w === (page.website ?? '')) return;
    if (n.length < 3) { if (leaving) note(t('A name is 3 to 32 letters, numbers and spaces.'), true); return; }
    const asked = JSON.stringify([n, b, w]);
    if (asked === refused) return;
    if (busy) { again = true; return; }
    busy = true; note(t('Saving…'));
    try {
      const saved = await stakes.save(own.account, { name: n, bio: b, website: w });
      // A concurrent picture change owns its own field, even if this save returns last.
      if (saved.page) page = { ...saved.page, picture: page.picture };
      refused = ''; note(t('Saved')); void session.load();
    } catch (error) { refused = asked; note(stakingMessage(message(error), t, format), true); }
    busy = false;
    if (again) { again = false; void save(false); }
  }
  function typing() { note(''); clearTimeout(timer); timer = setTimeout(() => void save(false), 1500); }
  let input = $state<HTMLInputElement>();
  let changingPicture = $state(false);
  let pictureError = $state('');
  function chosen() {
    if (!input) return;
    const file = input.files?.[0];
    input.value = '';
    if (file) void changePicture(file);
  }
  async function changePicture(file?: File) {
    if (changingPicture) return;
    const owner = own.account;
    pictureError = '';
    changingPicture = true;
    try {
      let saved;
      if (file) {
        if (!stakes.picture) return;
        const issue = pictureProblem(file);
        if (issue) { pictureError = t(issue); return; }
        saved = await stakes.picture(owner, await readPicture(file));
      } else {
        if (!stakes.removePicture) return;
        saved = await stakes.removePicture(owner);
      }
      // Keep any edits still being typed or saved in the text fields.
      page = { ...page, picture: saved.page?.picture ?? null };
      void session.load();
    } catch (error) {
      pictureError = error === 'invalid' ? t('That picture couldn’t be used.')
        : error === 'signed-out' ? t('Sign in to Orien Network first.')
        : stakingMessage(message(error), t, format);
    } finally { changingPicture = false; }
  }
</script>

<div class="figs">
  <div><span>{t('Your stake')}</span><b>{live ? units(live.own_stake) : brief(own.own)}</b></div>
  <div><span>{t('Staked behind you')}</span><b>{live ? units(live.staked_behind) : brief(own.delegated)}</b></div>
  <div><span>{t('Backers')}</span><b>{live ? live.backers : own.backers}</b></div>
  <div><span>{t('Room left')}</span><b>{units(String(session.room(own.account) ?? 0n))}</b></div>
  <div><span>{t('Earned')}</span><b>{brief(grouped(session.earned(own.account)))}</b></div>
</div>

<section>
  <h3>{t('Commission')}</h3>
  <p>{t('The share you keep of what ORN staked behind you earn.')}</p>
  <div class="rate">
    <div><b>{rated === null ? t('The commission status is temporarily unavailable.') : rated ? session.rate(own.account) + '%' : t('Not set')}</b>{#if own.raise}<small>{rise(own.raise)}</small>{/if}</div>
    <button class="action" onclick={commission}>{rated ? t('Change') : t('Set commission')}</button>
  </div>
</section>

{#if canEdit}
  <section>
    <h3>{t('How your validator appears')}</h3>
    <p>{t('A name, a few words and a picture of its own, apart from your profile. Shown to everyone choosing a validator.')}</p>
    {#if mode === 'loading'}<small><Loading/></small>
    {:else if mode !== 'ready'}<p class="why">{why}</p>
    {:else}
      <div class="page">
        <div class="pic">
          <Avatar name={name || '?'} file={page?.picture} load={picture} size={64}/>
          {#if stakes.picture}
            <input type="file" accept={pictureTypes} hidden bind:this={input} onchange={chosen}/>
            <button class="action" disabled={changingPicture} onclick={() => input?.click()}>{t('Change picture')}</button>
          {/if}
          {#if page?.picture && stakes.removePicture}
            <button class="action" disabled={changingPicture} onclick={() => changePicture()}>{t('Remove')}</button>
          {/if}
          {#if changingPicture}<small role="status">{t('Saving…')}</small>{/if}
          {#if pictureError}<small class="bad" role="alert">{pictureError}</small>{/if}
        </div>
        <div class="fields">
          <label>{t('Name')}<input bind:value={name} maxlength="32" autocomplete="off" spellcheck="false" placeholder={t('Such as Aurora Node')} oninput={typing} onblur={() => void save(true)}
            onkeydown={e => { if (e.key === 'Enter') e.currentTarget.blur(); }}/></label>
          <label>{t('About your validator')}<textarea use:autoGrow={bio} bind:value={bio} maxlength="300" rows="3" oninput={typing} onblur={() => void save(true)}
            placeholder={t('Where it runs, who looks after it, why people can rely on it')}></textarea></label>
          <label>{t('Website')}<input bind:value={site} maxlength="100" autocomplete="off" autocapitalize="off" spellcheck="false" inputmode="url" placeholder="https://" oninput={typing} onblur={() => void save(true)}
            onkeydown={e => { if (e.key === 'Enter') e.currentTarget.blur(); }}/></label>
          <small class:bad>{say}</small>
        </div>
      </div>
    {/if}
  </section>
{/if}

<section>
  <div class="head"><h3>{t('Health checks')}</h3><button class="action" disabled={session.loading} onclick={() => void session.load()}>{t('Check again')}</button></div>
  <p>{t('People can stake behind your validator only while it passes every check.')}</p>
  {#each healthRows(live, true) as row}
    <div class="evidence" class:warning={row.warn} title={row.hint ? format(row.hint.label, ...row.hint.values) : undefined}><span>{t(row.label)}</span><b>{row.count}</b></div>
  {/each}
  <ul>
    {#if live}
      {#each live.checks as check}
        {@const line = checkLine(check, live, rated)}
        {@const label = line && checkText(line, t, format)}
        {@const detail = !check.ok && check.says && check.id !== 'agreeing' ? stakingMessage(check.says, t, format) : ''}
        <li><span class:ok={check.ok}>{#if check.ok}<CircleCheck size={15}/>{:else if line?.waiting}<Clock size={15}/>{:else}<CircleAlert size={15}/>{/if}</span>
          <div>{label ?? check.says}
            {#if label && detail && detail !== label}<small>{detail}</small>{/if}
          </div>
        </li>
      {/each}
    {:else}<li><span><CircleAlert size={15}/></span><div>{t("The checks can't be loaded right now.")}</div></li>{/if}
  </ul>
</section>

<style>
  .evidence { display:flex; gap:12px; justify-content:space-between; font-size:13px; color:var(--dim); }
  .evidence b { font-variant-numeric:tabular-nums; white-space:nowrap; }
  .evidence.warning b { color:#f2c57c; }
  .figs { display: grid; grid-template-columns: repeat(auto-fit, minmax(120px, 1fr)); gap: 14px 22px; padding-block: 22px; border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .figs span { display: block; color: var(--dim); font-size: 12px; }
  .figs b { display: block; margin-top: 4px; font-size: 21px; font-weight: 505; letter-spacing: -.035em; font-variant-numeric: tabular-nums; }
  section { display: grid; gap: 8px; padding-block: 22px; border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  h3 { margin: 0; font-size: 14px; font-weight: 560; }
  p { margin: 0; color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  small { color: var(--dim); font-size: 12px; }
  .bad { color: var(--ink); }
  .head, .rate { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .rate b { font-size: 20px; font-weight: 505; letter-spacing: -.03em; display: block; }
  .page { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 22px; margin-top: 6px; align-items: start; }
  .pic { display: grid; gap: 8px; justify-items: start; }
  .pic small { max-width: 20ch; overflow-wrap: anywhere; }
  .fields { display: grid; gap: 12px; }
  label { display: grid; gap: 5px; color: var(--quiet); font-size: 12.5px; }
  input, textarea { padding: 9px 10px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 8px; color: var(--ink); font: inherit; font-size: 13px; }
  input:focus, textarea:focus { outline: none; border-color: var(--accent); }
  ul { list-style: none; margin: 4px 0 0; padding: 0; display: grid; gap: 10px; }
  li { display: flex; gap: 10px; align-items: flex-start; font-size: 12.5px; line-height: 1.45; color: var(--quiet); }
  li span { color: var(--dim); margin-top: 1px; }
  li span.ok { color: var(--good); }
  li small { display: block; margin-top: 2px; }
  @media (max-width: 640px) { .page { grid-template-columns: minmax(0, 1fr); } }
</style>
