<script lang="ts">
  import { portal } from '../../platform.ts';
  import UserLabel from '../messages/UserLabel.svelte';
  import Badge from '@lucide/svelte/icons/badge-check';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import UserCheck from '@lucide/svelte/icons/user-check';
  import HandCoins from '@lucide/svelte/icons/hand-coins';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import AtSign from '@lucide/svelte/icons/at-sign';
  import { display } from '../../preferences.svelte.ts';
  import { units, type Profile, type Social } from '../../services/community.ts';
  import { shortAddress } from '../../services/explorer.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Sign from '../looks/Sign.svelte';
  import Effect from '../looks/Effect.svelte';
  import { effectOf, named } from '../looks/looks.ts';
  import Picture from '../messages/Picture.svelte';
  import Contacts from './Contacts.svelte';
  import { feed } from './feed.svelte.ts';
  import { coverFor, covers, passport, stampActivity } from '../passport/context.ts';
  import Cover from '../passport/Cover.svelte';
  import Postage from '../passport/Postage.svelte';
  import People from './People.svelte';
  import More from './More.svelte';
  import Videos from './Videos.svelte';
  import { recipientOf } from './recipient.ts';
  import GalleryMedia from '../collectables/GalleryMedia.svelte';
  import Viewer from '../collectables/Viewer.svelte';
  import { catalog, refreshCatalog } from '../collectables/catalog.svelte.ts';
  import { pieceName } from '../collectables/collections.ts';

  /** `mini`: the hover card. `details`: badges, wallets and the like. Neither: the collectable they show off. */
  let { profile, social, details = false, mini = false }: { profile: Profile; social?: Social; details?: boolean; mini?: boolean } = $props();
  const f = feed();
  const openPassport = passport();
  const activity = stampActivity();
  $effect(() => { void refreshCatalog(f.client, f.you?.id); });
  const { t, settings } = display();
  /** Base units as whole ORN, rounded. */
  const whole = (units: bigint) => ((units + 500_000_000n) / 1_000_000_000n).toLocaleString(settings.language);
  const p = $derived(profile.account);
  const pending = $derived(p.id === f.you?.id ? activity?.forViewer(p.id) : undefined);
  // A fresh profile includes the latest public cover, including edits on another device.
  $effect(() => {
    if (!openPassport || !details || p.id !== f.you?.id) return;
    const id = p.id;
    return () => { covers.delete(id); };
  });
  const wallets = $derived(profile.wallets.filter(w => /^[0-9a-f]{64}$/i.test(w.address)));
  const recipient = $derived(recipientOf(profile, f.client.offline));
  const badges: Record<string, string> = {
    verified: 'Proved ownership of a linked wallet.', team: 'Part of the team that builds Orien.',
    validator: 'Runs a validator for Orien Network.', early: 'Linked a wallet in Orien’s first month.',
    streak: 'Mined for a full week without a break.', holder: 'Holds at least 10,000 ORN in linked wallets.',
    referrer: 'Invited someone who linked a wallet and mined.', bughunter: 'Reported a wallet issue that was fixed.', collector: 'Owns a collectable.',
  };
  // A collectable they show off, when it is one this app knows.
  const piece = $derived.by(() => {
    const shown = profile.featured;
    const collection = shown && catalog.entries.find(c => c.id === shown.collection);
    return shown && collection ? { collection, n: shown.n } : undefined;
  });
  let look = $state<number>();
</script>

{#if mini}
  <div class="hero mini">
    <div class="top">
      <div class="banner">{#if p.banner}<Picture file={p.banner} load={f.picture}/>{/if}</div>
      {#if p.banner}<div class="reflect" aria-hidden="true"><Picture file={p.banner} load={f.picture}/></div>{/if}
      {#if effectOf(p.look)}<Effect item={effectOf(p.look)!}/>{/if}
      <div class="face look-seat"><Avatar name={p.name} file={p.picture} look={p.look} size={64} load={f.picture}/></div>
      {#if p.id !== f.you?.id}<More person={p}/>{/if}
    </div>
    <div class="who">
      <h2><span use:named={p.look}>{p.name}</span><Sign look={p.look} size={21}/></h2>
      {#if p.created}<small>Joined {new Date(p.created * 1000).toLocaleDateString(undefined,{month:'long', year:'numeric'})}</small>{/if}
    </div>
    {#if p.id !== f.you?.id}
      <div class="line wrap minibar">
        {#if social}
          <button class="action glyph-action" disabled={f.pending['follow'+p.id]} aria-label={t(social.you_follow ? 'Following' : 'Follow')} title={t(social.you_follow ? 'Following' : 'Follow')}
            onclick={() => f.follow(p,!social?.you_follow,social)}>
            {#if social.you_follow}<UserCheck size={17}/>{:else}<UserPlus size={17}/>{/if}
          </button>
        {/if}
        {#if recipient && !portal}
          <button class="action glyph-action" aria-label={t('Tip')} title={t('Tip')} onclick={() => {
            if (recipient && f.verify(false)) f.dialog = { kind:'tip', name:p.name, picture:p.picture, to:recipient };
          }}><HandCoins size={17}/></button>
        {/if}
        {#if f.mention}
          <button class="action glyph-action" aria-label={t('Mention')} title={t('Mention')} onclick={() => { f.dialog = undefined; f.mention?.(p.name); }}><AtSign size={17}/></button>
        {/if}
        {#if profile.takes_messages !== false}
          <button class="action glyph-action" aria-label={t('Message')} title={t('Message')} onclick={() => { if (f.verify(false)) f.actions.message({person:p}); }}><MessageCircle size={17}/></button>
        {/if}
        {#if openPassport && f.you && p.id && !profile.blocked}
          <button class="action glyph-action" aria-label={t('Swap stamps')} title={t('Swap stamps')}
            onclick={() => { f.dialog = undefined; openPassport(p, true); }}><Postage/></button>
        {/if}
      </div>
    {/if}
    {#if p.bio}<p class="selectable" dir="auto">{p.bio}</p>{/if}
    <People person={p} counts={social}/>
    <Contacts person={p}/>
    <button class="action full" onclick={() => f.profile(p.name)}>View profile</button>
  </div>
{:else if !details}
  {#if piece}
    <section class="group featured"><h3>{t('Favorite Collectable')}</h3>
      <button class="open" aria-label={piece.collection.name + ' · ' + pieceName(piece.collection, piece.n)} onclick={() => look = 0}>
        <GalleryMedia autoplay collection={piece.collection.id} n={piece.n} label={piece.collection.name + ' · ' + pieceName(piece.collection, piece.n)}/>
      </button>
      <small>{pieceName(piece.collection, piece.n)} · {piece.collection.name}</small>
    </section>
    <Viewer list={[{ collection: piece.collection.id, n: piece.n }]} bind:index={look} client={f.client} viewer={f.you?.id} tip={f.actions.tip}/>
  {/if}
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
  <Videos name={p.name}/>
  {#if social?.known?.people.length}
    <section class="group"><h3>Followed by people you know</h3>
      <button class="row mutual" onclick={() => f.dialog = {kind:'list',person:p,which:'followers'}}>
        {#each social.known.people as person}<UserLabel {person} load={f.picture} size={22}/>{/each}
        {#if social.known.count > social.known.people.length} and {social.known.count - social.known.people.length} others{/if}
      </button>
    </section>
  {/if}
  {#if openPassport}
    <section class="group">
      <h3>{t('Passport')}</h3>
      <Cover small name={p.name} color={coverFor(p.id, p.passportCover).color} fresh={pending?.length}
        open={() => openPassport(p, false, pending?.[0]?.key)}/>
    </section>
  {:else if p.badges?.length || wallets.length || p.wallet_verified}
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
          <div class="validator">
            {#if operator.profile?.name}<strong>{operator.profile.name}</strong>{/if}
            {#if operator.profile?.bio}<p class="about" dir="auto">{operator.profile.bio}</p>{/if}
            <dl>
              <div><dt>{t('ORN staked')}</dt><dd>{whole(BigInt(operator.own_stake || '0') + BigInt(operator.staked_behind || '0'))}</dd></div>
              <div><dt>{t('Backers')}</dt><dd>{operator.backers.toLocaleString(settings.language)}</dd></div>
              <div><dt>{t('Commission')}</dt><dd>{operator.commission_set === false ? t('Not set') : operator.commission_set ? operator.commission_percent + '%' : '—'}</dd></div>
              {#if operator.served}<div><dt>{t('Agreed')}</dt><dd>{Math.floor((operator.agreed ?? 0) / operator.served * 100)}%</dd></div>{/if}
            </dl>
            <p>{t(operator.stakeable ? 'Eligible for staking' : 'Not taking new stake right now.')}</p>
            <button class="action full" onclick={() => (f.actions.validator ?? f.actions.explorer)(operator.account)}>{t('View validator')}</button>
          </div>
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
  {#if !openPassport && !profile.mining && !wallets.length && !p.badges?.length && !social?.similar?.length && !social?.photos?.length && !social?.known?.count}
    <div class="empty">{t('Nothing here yet.')}</div>
  {/if}
{/if}

<style>
  .glyph-action { display: inline-grid; place-items: center; min-width: 40px; padding: 0 12px; }
  .minibar .glyph-action { min-height: 34px; padding: 0 13px; vertical-align: middle; }
  .featured { display: grid; gap: 12px; }
  .featured h3 { margin: 0; }
  .featured :global(.clip) { border-radius: 12px; border: 1px solid var(--stroke); }
  .featured .open { display: block; padding: 0; width: 100%; text-align: left; border-radius: 12px; }
  .featured small { color: var(--dim); font-size: 12px; }
  .validator .about { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; }
  dl { display: grid; grid-template-columns: 1fr 1fr; gap: 12px 16px; margin: 10px 0 12px; }
  dt { color: var(--dim); font-size: 12px; }
  dd { margin: 2px 0 0; font-size: 16px; font-weight: 600; letter-spacing: -.02em; font-variant-numeric: tabular-nums; }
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
  :global(.phone) .face { z-index: 4; }
  .face { position: absolute; left: 16px; bottom: 0; border-radius: 50%; box-shadow: 0 0 0 4px var(--rail); line-height: 0; }
  .who { margin: 8px 0 12px; min-width: 0; }
  .who h2 { overflow-wrap: anywhere; display: flex; align-items: center; }
  .who small { display: block; margin-top: 2px; }
  .minibar { gap: 6px; }
  .minibar .action { min-height: 30px; font-size: 12px; padding: 0 12px; }
  .hero h2 { font-size: 19px; }
  p { margin-top: 15px; white-space: pre-wrap; font-size: 13px; }
  .full { width: 100%; margin-top: 14px; }
  .row.mutual { display: flex; flex-wrap: wrap; gap: 6px 10px; align-items: center; justify-content: flex-start; }
  .row strong { text-transform: capitalize; }
  :global(.phone) .minibar button { min-width:44px; min-height:44px; }
</style>
