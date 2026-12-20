<script lang="ts">
  import UserLabel from '../messages/UserLabel.svelte';
  import { useWalletSettings } from '../settings/navigation.ts';
  import Badge from '@lucide/svelte/icons/badge-check';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import Flag from '@lucide/svelte/icons/flag';
  import Ban from '@lucide/svelte/icons/ban';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import UserCheck from '@lucide/svelte/icons/user-check';
  import HandCoins from '@lucide/svelte/icons/hand-coins';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import Gift from '@lucide/svelte/icons/gift';
  import AtSign from '@lucide/svelte/icons/at-sign';
  import { lift, popup } from '../../components/popup.ts';
  import { display } from '../../preferences.svelte.ts';
  import { units, type Profile, type Social } from '../../services/community.ts';
  import { orn, shortAddress } from '../../services/explorer.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Sign from '../looks/Sign.svelte';
  import Effect from '../looks/Effect.svelte';
  import { effectOf, named } from '../looks/looks.ts';
  import Picture from '../messages/Picture.svelte';
  import CopyButton from '../../components/CopyButton.svelte';
  import { feed } from './feed.svelte.ts';
  import People from './People.svelte';
  import GalleryMedia from '../collectables/GalleryMedia.svelte';
  import Viewer from '../collectables/Viewer.svelte';
  import { catalog, refreshCatalog } from '../collectables/catalog.svelte.ts';
  import { pieceName } from '../collectables/collections.ts';

  let { profile, social, details = false, mini = false }: { profile: Profile; social?: Social; details?: boolean; mini?: boolean } = $props();
  const manageWallets = useWalletSettings();
  const f = feed();
  $effect(() => { void refreshCatalog(f.client, f.you?.id); });
  const { t, format } = display();
  const p = $derived(profile.account);
  const wallets = $derived(profile.wallets.filter(w => /^[0-9a-f]{64}$/i.test(w.address)));
  const verified = $derived(wallets.map(w => w.address.toLowerCase()));
  const recipient = $derived(verified.find(a => a === p.wallet?.toLowerCase()) ?? verified[0] ??
    (f.client.offline ? p.tip_to : undefined));
  const badges: Record<string, string> = {
    verified: 'Proved ownership of a linked wallet.', team: 'Part of the team that builds Orien.',
    validator: 'Runs a validator for Orien Network.', early: 'Linked a wallet in Orien’s first month.',
    streak: 'Mined for a full week without a break.', holder: 'Holds at least 10,000 ORN in linked wallets.',
    referrer: 'Invited someone who linked a wallet and mined.', bughunter: 'Reported a wallet issue that was fixed.', collector: 'Owns a collectable.',
  };
  // … opens a small menu floating by the button, like + in chats; picking a row
  // goes straight to that step instead of a dialog that only lists the rows.
  let menu = $state(false);
  // A collectable they show off, when it is one this app knows.
  const piece = $derived.by(() => {
    const shown = profile.featured;
    const collection = shown && catalog.entries.find(c => c.id === shown.collection);
    return shown && collection ? { collection, n: shown.n } : undefined;
  });
  let look = $state<number>();
  let trigger = $state<HTMLButtonElement>();
  function moderate(action: 'report' | 'block') {
    menu = false;
    if (f.verify(false)) f.dialog = { kind:'moderate', person:p, action };
  }
  function contact(base: string, handle: string) {
    if (f.client.offline) return f.toast('Links stay offline in the preview.');
    void f.run('contact', async () => { await f.call({kind:'open',url:base + encodeURIComponent(handle.replace(/^@/,''))}); });
  }
</script>

{#snippet more()}
  <button bind:this={trigger} class="icon" class:corner={mini} class:open={menu} aria-label={t('More')} title={t('More')}
    aria-haspopup="menu" aria-expanded={menu} onclick={() => menu = !menu}><Ellipsis size={mini ? 19 : 16}/></button>
  {#if menu && trigger}
    <div class="dropdown profile-more" role="menu" aria-label={p.name} use:lift use:popup={{ trigger, close: () => menu = false, align: 'end' }}>
      <button role="menuitem" onclick={() => moderate('report')}><span>{t('Report')} {p.name}</span><span class="glyph"><Flag size={16}/></span></button>
      <button role="menuitem" onclick={() => moderate('block')}><span>{t('Block')} {p.name}</span><span class="glyph"><Ban size={16}/></span></button>
    </div>
  {/if}
{/snippet}

{#if !details}
  <div class="hero" class:mini>
    {#if mini}
      <div class="top">
        <div class="banner">{#if p.banner}<Picture file={p.banner} load={f.picture}/>{/if}</div>
        {#if p.banner}<div class="reflect" aria-hidden="true"><Picture file={p.banner} load={f.picture}/></div>{/if}
        {#if effectOf(p.look)}<Effect item={effectOf(p.look)!}/>{/if}
        <div class="face look-seat"><Avatar name={p.name} file={p.picture} look={p.look} size={64} load={f.picture}/></div>
        {#if p.id !== f.you?.id}{@render more()}{/if}
      </div>
      <div class="who">
        <h2><span use:named={p.look}>{p.name}</span><Sign look={p.look} size={21}/></h2>
        {#if p.created}<small>Joined {new Date(p.created * 1000).toLocaleDateString(undefined,{month:'long', year:'numeric'})}</small>{/if}
      </div>
    {/if}
    {#if piece && !mini}
      <div class="featured">
        <button class="open" aria-label={piece.collection.name + ' · ' + pieceName(piece.collection, piece.n)} onclick={() => look = 0}>
          <GalleryMedia collection={piece.collection.id} n={piece.n} label={piece.collection.name + ' · ' + pieceName(piece.collection, piece.n)}/>
        </button>
        <small>{pieceName(piece.collection, piece.n)} · {piece.collection.name}</small>
      </div>
      <Viewer list={[{ collection: piece.collection.id, n: piece.n }]} bind:index={look} client={f.client} viewer={f.you?.id} tip={f.actions.tip}/>
    {/if}
    <div class="line wrap" class:actions={!mini} class:minibar={mini}>
      {#if p.id !== f.you?.id}
        {#if social}
          <button class="action glyph-action" disabled={f.pending['follow'+p.id]} aria-label={t(social.you_follow ? 'Following' : 'Follow')} title={t(social.you_follow ? 'Following' : 'Follow')}
            onclick={() => f.follow(p,!social?.you_follow,social)}>
            {#if social.you_follow}<UserCheck size={17}/>{:else}<UserPlus size={17}/>{/if}
          </button>
        {/if}
        {#if recipient}
          <button class="action glyph-action" aria-label={t('Tip')} title={t('Tip')} onclick={() => {
            if (recipient && f.verify(false)) f.dialog = { kind:'tip', name:p.name, picture:p.picture, to:recipient };
          }}><HandCoins size={17}/></button>
        {/if}
        {#if mini && f.mention}
          <button class="action glyph-action" aria-label={t('Mention')} title={t('Mention')} onclick={() => { f.dialog = undefined; f.mention?.(p.name); }}><AtSign size={17}/></button>
        {/if}
        {#if profile.takes_messages !== false}
          <button class="action glyph-action" aria-label={t('Message')} title={t('Message')} onclick={() => { if (f.verify(false)) f.actions.message({person:p}); }}><MessageCircle size={17}/></button>
        {/if}
        {#if !mini && f.rays?.active}
          <button class="action glyph-action" aria-label={t('Gift')} title={format('Buy {0} something from the Rays shop', p.name)} onclick={() => f.openShop(p)}><Gift size={17}/></button>
        {/if}
        {#if !mini}{@render more()}{/if}
      {:else}
        <button class="action" onclick={manageWallets}>Manage wallets</button>
        <button class="action" onclick={() => f.dialog = {kind:'blocked'}}>{t('Manage blocks')}</button>
      {/if}
    </div>
    {#if p.bio}<p class="selectable" dir="auto">{p.bio}</p>{/if}
    {#if !mini && p.created}
      <small class="joined">Joined {new Date(p.created * 1000).toLocaleDateString(undefined,{month:'long', year:'numeric'})}</small>
    {/if}
    <People person={p} counts={social}/>
    {#if p.contact?.telegram || p.contact?.x || p.contact?.discord}
      <div class="chip-row contacts">
        {#each ['telegram', 'x'] as platform}
          {@const telegram = platform === 'telegram'}
          {@const handle = (telegram ? p.contact.telegram : p.contact.x)?.replace(/^@/, '')}
          {#if handle}
            {@const label = (telegram ? 'Telegram' : 'X') + ' · @' + handle}
            <button class="ui-chip contact-chip" title={label} aria-label={label}
              onclick={() => contact(telegram ? 'https://t.me/' : 'https://x.com/', handle)}>
              <span class="contact-mark {platform}" aria-hidden="true"></span>
              <bdi class="chip-text" dir="ltr">@{handle}</bdi>
              <ArrowUpRight size={13}/>
            </button>
          {/if}
        {/each}
        {#if p.contact.discord}
          {@const handle = p.contact.discord.replace(/^@/, '')}
          <CopyButton text={handle} label={t('Copy') + ' · Discord · ' + handle}>
            <span class="contact-mark discord" aria-hidden="true"></span>
            <bdi class="chip-text" dir="ltr">{handle}</bdi>
          </CopyButton>
        {/if}
      </div>
    {/if}
    {#if mini}<button class="action full" onclick={() => f.profile(p.name)}>View profile</button>{/if}
  </div>
{:else}
  {#if profile.mining}
    {@const mining = profile.mining}
    <section class="group"><h3>{t('Mining')}</h3>
      <div class="chip-row">
        <span class="ui-chip"><b>#{mining.rank}</b></span>
        <span class="ui-chip"><b>{units(mining.mined)}</b> ORN</span>
        <span class="ui-chip">{mining.streak} hours in a row</span>
      </div>
    </section>
  {/if}
  {#if social?.known?.people.length}
    <section class="group"><h3>Followed by people you know</h3>
      <button class="row mutual" onclick={() => f.dialog = {kind:'list',person:p,which:'followers'}}>
        {#each social.known.people as person}<UserLabel {person} load={f.picture} size={22}/>{/each}
        {#if social.known.count > social.known.people.length} and {social.known.count - social.known.people.length} others{/if}
      </button>
    </section>
  {/if}
  {#if p.badges?.length || wallets.length || p.wallet_verified}
    <section class="group">
      <h3>{t('Badges')}</h3>
      {#each p.badges ?? ['verified'] as badge}
        <div class="row"><Badge size={18}/><div><strong>{badge === 'verified' ? t('Linked wallet') : badge === 'bughunter' ? 'Bug hunter' : badge}</strong><br/><small>{badges[badge] ?? ''}</small></div></div>
      {/each}
    </section>
  {/if}
  {#if wallets.length}
    {#await f.call({kind:'validators'}) then directory}
      {@const operator = directory.validators.find(v => wallets.some(w => v.account.toLowerCase() === w.address.toLowerCase()))}
      {#if operator}
        <section class="group">
          <h3>{t('Validator')}</h3>
          <strong>{orn(String(BigInt(operator.own_stake) + BigInt(operator.staked_behind)))} {t('ORN staked')}</strong>
          <div class="chip-row metrics">
            <span class="ui-chip">{operator.commission_set ? operator.commission_percent + '%' : '—'} commission</span>
            <span class="ui-chip">{operator.backers} backers</span>
          </div>
          <p>{operator.stakeable ? 'Runs a validator for Orien Network.' : 'Not taking new stake right now.'}</p>
        </section>
      {/if}
    {:catch}
      <p class="muted">Validator details unavailable.</p>
    {/await}
    <section class="group"><h3>{t('Wallets')}</h3>
      {#each wallets as w}
        <button class="row" title={w.address} onclick={() => f.actions.explorer(w.address.toLowerCase())}>
          <strong class="grow">{w.name || t('Wallet')}</strong><span class="ui-chip">{shortAddress(w.address)}<ArrowUpRight size={13}/></span>
        </button>
      {/each}
    </section>
  {/if}
  {#if social?.photos?.length}
    <section class="group"><h3>{t('Photos')}</h3><div class="photos">
      {#each social.photos.slice(0,6) as photo}
        <button aria-label="Open photo" onclick={() => f.dialog = {kind:'photo',file:photo.name}}><Picture file={photo.name} load={f.picture}/></button>
      {/each}
    </div></section>
  {/if}
  {#if social?.similar?.length}
    <section class="group"><h3>Similar people to follow</h3><People people={social.similar}/></section>
  {/if}
  {#if !profile.mining && !wallets.length && !p.badges?.length && !social?.similar?.length && !social?.photos?.length && !social?.known?.count}
    <div class="empty">{t('Nothing here yet.')}</div>
  {/if}
{/if}

<style>
  .glyph-action { display: inline-grid; place-items: center; min-width: 40px; padding: 0 12px; }
  .hero .actions .glyph-action, .minibar .glyph-action { min-height: 34px; padding: 0 13px; }
  .featured { display: grid; gap: 12px; margin-bottom: 14px; }
  .featured :global(.clip) { border-radius: 12px; border: 1px solid var(--stroke); }
  .featured .open { display: block; padding: 0; width: 100%; text-align: left; border-radius: 12px; }
  .featured small { color: var(--dim); font-size: 12px; }
  .metrics, .contacts { margin-top: 10px; }
  .hero { padding: 20px 0 4px; }
  .hero:not(.mini) { border-bottom: 1px solid var(--divider); padding-bottom: 14px; }
  .hero .actions { gap: 5px; }
  .actions .action { min-height: 30px; font-size: 12px; padding: 0 8px; }
  .joined { display: block; margin-top: 9px; }
  .hero.mini { padding: 0 16px 16px; }
  .top { position: relative; isolation: isolate; margin: 0 -16px; padding-bottom: 32px;
    /* The card holding it rounds its corners (--card-corner) without clipping, so frames can stand out. */
    border-radius: var(--card-corner, 0px) var(--card-corner, 0px) 0 0; }
  /* The banner mirrored just under itself, like a reflection in water, fading out
     by the bottom of the avatar. Only the part inside the header shows. */
  .reflect { position: absolute; left: 0; right: 0; top: 93px; bottom: 0; overflow: hidden; pointer-events: none; }
  .reflect :global(span) { height: 99px; transform: scaleY(-1); opacity: .9;
    /* Only the bottom 35px of this box shows. It fades slowly, and unevenly across the width,
       so it reads as water rather than a ruler line. */
    --fade: linear-gradient(to top, #000, #000c 7%, #0008 15%, #0004 24%, #0001 31%, transparent 36%);
    --uneven: linear-gradient(90deg, #000, #000b 14%, #000 29%, #0007 47%, #000e 62%, #0009 80%, #000);
    -webkit-mask-image: var(--fade), var(--uneven); mask-image: var(--fade), var(--uneven);
    -webkit-mask-composite: source-in; mask-composite: intersect; }
  .banner { height: 96px; overflow: hidden; border-radius: inherit; background: linear-gradient(135deg, var(--selected), var(--panel)); }
  .corner { position: absolute; z-index: 2; top: 8px; right: 8px; width: 32px; height: 32px;
    border-radius: 50%; color: #fff; background: #0009; }
  .corner:enabled:hover { background: #000c; color: #fff; }
  .corner:focus-visible { outline: 2px solid white; outline-offset: 2px; }
  @media (pointer: coarse) { .corner { width: 44px; height: 44px; } }
  .icon.open { color: var(--ink); background: var(--selected); }
  .corner.open { background: #000c; color: #fff; }
  .profile-more { min-width: 210px; transform-origin: top right; animation: more-in .16s cubic-bezier(.2, .9, .3, 1.2); }
  @keyframes more-in { from { opacity: 0; transform: scale(.94); } }
  @media (prefers-reduced-motion: reduce) { .profile-more { animation: none; } }
  .profile-more > button { position: relative; justify-content: space-between; }
  .profile-more > button + button::before { content: ''; position: absolute; top: 0; left: 10px; right: 10px; height: 1px; background: var(--stroke); }
  .profile-more > button:is(:hover, :focus-visible)::before, .profile-more > button:is(:hover, :focus-visible) + button::before { opacity: 0; }
  .profile-more .glyph { display: grid; place-items: center; flex: none; width: 18px; height: 18px; color: var(--dim); }
  .face { position: absolute; left: 16px; bottom: 0; border-radius: 50%; box-shadow: 0 0 0 4px var(--rail); line-height: 0; }
  .who { margin: 8px 0 12px; min-width: 0; }
  .who h2 { overflow-wrap: anywhere; display: flex; align-items: center; gap: 7px; }
  .who small { display: block; margin-top: 2px; }
  .minibar { gap: 6px; }
  .minibar .action { min-height: 30px; font-size: 12px; padding: 0 12px; }
  .hero h2 { font-size: 19px; }
  p { margin-top: 15px; white-space: pre-wrap; font-size: 13px; }
  .full { margin-top: 14px; }
  .row.mutual { display: flex; flex-wrap: wrap; gap: 6px 10px; align-items: center; justify-content: flex-start; }
  .row strong { text-transform: capitalize; }
  /* iPhone: the profile's buttons share the width evenly, each easy to tap. */
  :global(.phone) .hero .actions { flex-wrap: nowrap; gap: 8px; margin-top: 4px; }
  :global(.phone) .actions .action { flex: 1 1 0; min-width: 0; min-height: 38px; padding: 0 4px; justify-content: center;
    font-size: .875rem; font-weight: 560; border-radius: 9px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  :global(.phone) .actions .icon { flex: none; min-width: 38px; min-height: 38px; }
</style>
