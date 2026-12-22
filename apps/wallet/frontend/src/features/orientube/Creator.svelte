<script lang="ts">
  // The top of a creator's page: who they are on Orien Network, from the same
  // profile Community shows. Their name is there at once; the rest fills in.
  import HandCoins from '@lucide/svelte/icons/hand-coins';
  import MessageCircle from '@lucide/svelte/icons/message-circle';
  import UserRound from '@lucide/svelte/icons/user-round';
  import Pencil from '@lucide/svelte/icons/pencil';
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem, type Profile, type Social } from '../../services/community.ts';
  import { feed } from '../community/feed.svelte.ts';
  import { words } from './words.svelte.ts';
  import Follow from './Follow.svelte';
  import Contacts from '../community/Contacts.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import Picture from '../messages/Picture.svelte';
  import Sign from '../looks/Sign.svelte';
  import Effect from '../looks/Effect.svelte';
  import { effectOf, frameOf, named } from '../looks/looks.ts';

  let { name, videos, viewer, edit }: { name: string; videos: string; viewer: number; edit?: () => void } = $props();
  const f = feed();
  const { t, settings } = display();
  let data = $state<{ profile: Profile; social: Social } | undefined>(untrack(() => f.cardNow(name)));
  let issue = $state('');
  let tries = $state(0);
  $effect(() => {
    const who = name;
    void tries;
    let live = true;
    untrack(() => { data = f.cardNow(who); issue = ''; });
    f.card(who).then(read => { if (live) data = read; }, e => { if (live) issue = problem(e); });
    return () => { live = false; };
  });
  const person = $derived(data?.profile.account);
  let original = $state(false);
  const bio = $derived(words.of(settings.language, '@' + name, person?.bio));
  $effect(() => { if (words.on && person?.bio) void words.wantBio(viewer, settings.language, name, person.bio); });
  const mine = $derived(person?.id === viewer);
  const wallets = $derived((data?.profile.wallets ?? []).filter(w => /^[0-9a-f]{64}$/i.test(w.address)).map(w => w.address.toLowerCase()));
  const recipient = $derived(wallets.find(a => a === person?.wallet?.toLowerCase()) ?? wallets[0] ?? (f.client.offline ? person?.tip_to : undefined));
</script>

<section class="creator" aria-label={name}>
  <div class="cover">
    {#if person?.banner}<Picture file={person.banner} load={f.picture}/>{/if}
    {#if effectOf(person?.look)}<Effect item={effectOf(person?.look)!}/>{/if}
  </div>
  <div class="card">
    <div class="face look-seat" class:reach={frameOf(person?.look)?.reach}>
      {#if person || issue}<Avatar {name} file={person?.picture} look={person?.look ?? null} size={104} load={f.picture}/>{/if}
    </div>
    <div class="who">
      <h2><span use:named={person?.look}>{name}</span><Sign look={person?.look} size={24}/></h2>
      <p class="facts">
        {#if videos}<span>{videos}</span>{/if}
        {#if data}
          {@const { profile, social } = data}
          <button onclick={() => f.dialog = { kind:'list', person:profile.account, which:'followers' }}>
            {social.followers.toLocaleString()} {settings.language !== 'en' ? t('Followers') : social.followers === 1 ? 'follower' : 'followers'}</button>
          {#if social.follows_you}<span>{t('follows you')}</span>{/if}
        {/if}
      </p>
    </div>
    {#if person && data}
      {@const { social, profile } = data}
      <div class="buttons">
        {#if mine}
          {#if edit}<button class="pill" onclick={edit}><Pencil size={15}/>{t('Edit profile')}</button>{/if}
        {:else}
          <Follow {person} {social}/>
          {#if recipient}
            <button class="pill" onclick={() => { if (f.verify(false)) f.dialog = { kind:'tip', name:person.name, picture:person.picture, to:recipient }; }}><HandCoins size={16}/>{t('Tip')}</button>
          {/if}
          {#if profile.takes_messages !== false}
            <button class="pill round" aria-label={t('Message')} title={t('Message')} onclick={() => { if (f.verify(false)) f.actions.message({ person }); }}><MessageCircle size={16}/></button>
          {/if}
        {/if}
        <button class="pill round" aria-label={t('View profile')} title={t('View profile')} onclick={() => f.profile(person.name)}><UserRound size={16}/></button>
      </div>
    {/if}
  </div>
  {#if person?.bio}<p class="bio" dir="auto">{bio && !original ? bio : person.bio}</p>
    {#if bio}<button class="tube-original" onclick={() => original = !original}>{t(original ? 'Show translation' : 'Show original')}</button>{/if}{/if}
  {#if person}<Contacts {person}/>{/if}
  {#if issue && !data}<p role="alert">{issue} <button class="again" onclick={() => tries++}>{t('Try again')}</button></p>
  {:else if f.issue && !f.dialog}<p role="alert">{f.issue}</p>{/if}
</section>

<style>
  .creator { margin-bottom:clamp(24px,3cqi,34px); }
  .cover { position:relative; isolation:isolate; overflow:hidden; height:clamp(120px,24cqi,280px); border-radius:18px;
    background:radial-gradient(ellipse at 88% 120%,#5568a2,transparent 64%),linear-gradient(125deg,#13141f,#423358); }
  .card { display:flex; align-items:flex-end; flex-wrap:wrap; gap:12px 18px; padding:0 clamp(14px,2.2cqi,26px); }
  /* The picture stands half over the banner, ringed in the page's own colour. */
  .face { position:relative; z-index:1; flex:none; width:104px; height:104px; margin-top:-52px; line-height:0; border-radius:50%;
    background:var(--background); box-shadow:0 0 0 5px var(--background); }
  .face.reach { margin-left:14px; }
  .who { flex:1 1 200px; min-width:0; padding-top:14px; }
  h2 { display:flex; align-items:center; gap:9px; margin:0; font-size:clamp(23px,3.2cqi,32px); line-height:1.15; font-weight:620; letter-spacing:-.028em; overflow-wrap:anywhere; }
  .facts { display:flex; flex-wrap:wrap; margin:5px 0 0; font-size:13.5px; line-height:1.4; color:var(--quiet); }
  .facts > * + *::before { content:'·'; display:inline-block; margin:0 7px; }
  button { cursor:pointer; color:inherit; font:inherit; border:0; padding:0; background:transparent; }
  .facts button:hover, .again { color:var(--ink); }
  .again { text-decoration:underline; }
  button:focus-visible { outline:2px solid var(--ink); outline-offset:2px; }
  button:disabled { cursor:default; opacity:.55; }
  .buttons { display:flex; flex-wrap:wrap; gap:8px; }
  .pill { display:flex; align-items:center; justify-content:center; gap:7px; box-sizing:border-box; min-height:38px; padding:0 15px;
    border:1px solid var(--stroke); border-radius:22px; background:var(--panel); font-size:13px; font-weight:550; white-space:nowrap; }
  .pill:enabled:hover { background:var(--selected); }
  .round { width:38px; padding:0; }
  .bio { max-width:72ch; margin:16px 0 0; line-height:1.55; white-space:pre-wrap; overflow-wrap:anywhere; user-select:text; -webkit-user-select:text; }
  .tube-original { display:block; margin-top:6px; font-size:12.5px; color:var(--quiet); }
  .tube-original:hover { color:var(--ink); }
  .bio, .tube-original, .creator > :global(.contacts), [role=alert] { margin-inline:clamp(14px,2.2cqi,26px); }
  [role=alert] { color:var(--danger); font-size:13px; }
</style>
