<script lang="ts">
  // The top of someone's page, in Community and in OrienTube alike: banner,
  // picture, name, numbers and what you can do. `page` says which one it's on.
  import { portal } from '../../platform.ts';
  import Gift from '@lucide/svelte/icons/gift';
  import type { Snippet } from 'svelte';
  import HandCoins from '@lucide/svelte/icons/hand-coins';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import UserRound from '@lucide/svelte/icons/user-round';
  import Pencil from '@lucide/svelte/icons/pencil';
  import { display } from '../../preferences.svelte.ts';
  import type { Profile, Social } from '../../services/community.ts';
  import { feed } from './feed.svelte.ts';
  import { passport } from '../passport/context.ts';
  import Postage from '../passport/Postage.svelte';
  import { recipientOf } from './recipient.ts';
  import Follow from '../orientube/Follow.svelte';
  import Contacts from './Contacts.svelte';
  import More from './More.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import Picture from '../messages/Picture.svelte';
  import Sign from '../looks/Sign.svelte';
  import Effect from '../looks/Effect.svelte';
  import { effectOf, frameOf, named } from '../looks/looks.ts';

  let { name, page, profile, social, viewer, videos, bio, ready = true, edit, original, children }: {
    name: string; page: 'community' | 'orientube'; profile?: Profile; social?: Social; viewer?: number;
    /** How many videos, in words: OrienTube only. */
    videos?: string;
    /** What they say about themselves, if not as written. */
    bio?: string;
    /** False while the picture is still being looked up. */
    ready?: boolean; edit?: () => void; original?: Snippet; children?: Snippet;
  } = $props();
  const f = feed();
  const openPassport = passport();
  const { t, format, settings } = display();
  const person = $derived(profile?.account);
  const mine = $derived(!!person && person.id === viewer);
  const recipient = $derived(profile && recipientOf(profile, f.client.offline));
  const list = (which: 'followers' | 'following') => { if (person) f.dialog = { kind:'list', person, which }; };
</script>

<section class="creator" aria-label={name}>
  <div class="cover">
    {#if person?.banner && page === 'community'}
      {@const file = person.banner}
      <button class="zoom" aria-label="View full banner" onclick={() => f.dialog = { kind:'photo', file }}><Picture {file} load={f.picture}/></button>
    {:else if person?.banner}<Picture file={person.banner} load={f.picture}/>{/if}
    {#if effectOf(person?.look)}<Effect item={effectOf(person?.look)!}/>{/if}
  </div>
  <div class="card">
    <div class="face look-seat" class:reach={frameOf(person?.look)?.reach}>
      {#if ready}<Avatar {name} file={person?.picture} look={person?.look ?? null} size={104} load={f.picture}/>{/if}
    </div>
    <div class="who">
      <h2><span use:named={person?.look}>{name}</span><Sign look={person?.look} size={24}/></h2>
      <p class="facts">
        {#if videos}<span>{videos}</span>{/if}
        {#if social}
          <button onclick={() => list('followers')}>
            {social.followers.toLocaleString()} {settings.language !== 'en' ? t('Followers') : social.followers === 1 ? 'follower' : 'followers'}</button>
          {#if page === 'community'}
            <button onclick={() => list('following')}>{social.following.toLocaleString()} {settings.language !== 'en' ? t('Following') : 'following'}</button>
          {/if}
          {#if social.follows_you}<span>{t('follows you')}</span>{/if}
        {/if}
        {#if page === 'community' && person?.created}
          <span>{format('Joined {0}', new Date(person.created * 1000).toLocaleDateString(settings.language, { month:'long', year:'numeric' }))}</span>
        {/if}
      </p>
    </div>
    {#if person && profile}
      <div class="buttons">
        {#if mine}
          {#if edit}<button class="pill" onclick={edit}><Pencil size={15}/>{t('Edit profile')}</button>{/if}
        {:else}
          {#if social}<Follow {person} {social}/>{/if}
          {#if recipient && !portal}
            <button class="pill" onclick={() => { if (f.verify(false)) f.dialog = { kind:'tip', name:person.name, picture:person.picture, to:recipient }; }}><HandCoins size={16}/>{t('Tip')}</button>
          {/if}
          <div class="direct">
            {#if profile.takes_messages !== false}
              <button class="pill round" aria-label={t('Message')} title={t('Message')} onclick={() => { if (f.verify(false)) f.actions.message({ person }); }}><MessageCircle size={16}/></button>
            {/if}
            {#if page === 'community' && openPassport && viewer && person.id && !profile.blocked}
              <button class="pill round" aria-label={t('Swap stamps')} title={t('Swap stamps')} onclick={() => openPassport(person, true)}><Postage size={16}/></button>
            {/if}
          </div>
          {#if page === 'community'}
            {#if f.rays?.active}
              <button class="pill round" aria-label={t('Gift')} title={format('Buy {0} something from the Rays shop', person.name)} onclick={() => f.openShop(person)}><Gift size={16}/></button>
            {/if}
            <More {person} round/>
          {/if}
        {/if}
        {#if page === 'orientube'}
          <button class="pill round" aria-label={t('View profile')} title={t('View profile')} onclick={() => f.profile(person.name)}><UserRound size={16}/></button>
        {/if}
      </div>
    {/if}
  </div>
  {#if person?.bio}<p class="bio" dir="auto">{bio || person.bio}</p>{@render original?.()}{/if}
  {#if person}<Contacts {person}/>{/if}
  {@render children?.()}
</section>

<style>
  button { cursor:pointer; color:inherit; font:inherit; border:0; padding:0; background:transparent; }
  .creator { margin-bottom:clamp(24px,3cqi,34px); }
  .cover { position:relative; isolation:isolate; overflow:hidden; height:clamp(120px,24cqi,280px); border-radius:18px;
    background:var(--screen-art); }
  .zoom { position:absolute; inset:0; width:100%; height:100%; cursor:zoom-in; }
  .zoom:focus-visible { outline-offset:-4px; border-radius:18px; }
  .card { display:flex; align-items:flex-end; flex-wrap:wrap; gap:12px 18px; padding:0 clamp(14px,2.2cqi,26px); }
  /* The picture stands half over the banner, ringed in the page's own colour. */
  .face { position:relative; z-index:1; flex:none; width:104px; height:104px; margin-top:-52px; line-height:0; border-radius:50%;
    background:var(--background); box-shadow:0 0 0 5px var(--background); }
  .face.reach { margin-left:14px; }
  .who { flex:1 1 200px; min-width:0; padding-top:14px; }
  /* Named under .creator so Community's own h2 and button styles don't win: both pages look the same. */
  .creator h2 { display:flex; align-items:center; margin:0; padding:0; font-size:clamp(23px,3.2cqi,32px); line-height:1.15; font-weight:620; letter-spacing:-.028em; overflow-wrap:anywhere; }
  .creator h2 :global(.sign) { margin-inline-start:6px; }
  /* Each fact brings its own dot; the one that starts a line is cut off at the edge. */
  .facts { display:flex; flex-wrap:wrap; margin:5px 0 0 -18px; clip-path:inset(-3px -3px -3px 16px); font-size:13.5px; line-height:1.4; color:var(--quiet); }
  .facts > * { display:flex; }
  .facts > *::before { content:'·'; width:18px; text-align:center; }
  .creator .facts button:enabled:hover { color:var(--ink); }
  button:focus-visible { outline:2px solid var(--ink); outline-offset:2px; }
  button:disabled { cursor:default; opacity:.55; }
  .buttons { display:flex; flex-wrap:wrap; gap:8px; }
  .direct { display:flex; gap:inherit; }
  .direct:empty { display:none; }
  .pill { display:flex; align-items:center; justify-content:center; gap:7px; box-sizing:border-box; min-height:38px; padding:0 15px;
    border:1px solid var(--stroke); border-radius:22px; background:var(--panel); font-size:13px; font-weight:550; white-space:nowrap; }
  .creator .pill:enabled:hover { color:var(--ink); background:var(--selected); }
  .round { width:38px; padding:0; }
  .bio { max-width:72ch; margin:16px 0 0; line-height:1.55; white-space:pre-wrap; overflow-wrap:anywhere; user-select:text; -webkit-user-select:text; }
  .bio, .creator > :global(.contacts) { margin-inline:clamp(14px,2.2cqi,26px); }
  :global(.phone) .buttons button { min-width:44px; min-height:44px; }
  :global(.phone) .direct { flex-wrap:wrap; }
</style>
