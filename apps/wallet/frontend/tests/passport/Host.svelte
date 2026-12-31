<script>
  import { Display, setDisplay } from '../../src/preferences.svelte.ts';
  import '../../src/styles/base.css';
  import Passport from '../../src/features/passport/Passport.svelte';
  import StampAlerts from '../../src/features/passport/StampAlerts.svelte';
  import StampInbox from '../../src/features/passport/StampInbox.svelte';
  import Notices from '../../src/features/community/Notices.svelte';
  import Profile from '../../src/features/community/Profile.svelte';
  import { setFeed } from '../../src/features/community/feed.svelte.ts';
  import { providePassport } from '../../src/features/passport/context.ts';
  import { StampActivity } from '../../src/features/passport/activity.svelte.ts';

  let { viewer, name } = $props();
  setDisplay(new Display({}));
  let book = $state.raw();
  const open = (member, exchange, stamp) => book = { member, exchange, stamp };
  providePassport(open, new StampActivity());

  // Substitute only the native transport. The runner binds each browser to
  // its own Market session. No session token enters the browser.
  const client = {
    async request(id, query) {
      if (id !== viewer) throw 'account-changed';
      const { status, data } = await window.requestMarket(query);
      if (status === 200) return data;
      throw ({ 'passport pause':'stamp-pause', 'passport stale':'stamp-stale',
        'not taking messages':'declined' })[data?.error] ?? 'unavailable';
    },
  };

  setFeed({ you: { id: viewer, name }, client: { request: async () => ({ collections: [] }) } });
  let profile = $state();
  async function visitor() {
    const { account } = await client.request(viewer, { kind:'profile', name:'Robin' });
    profile = { account, wallets: [] };
  }
</script>

<div class="orien desktop" data-theme="obsidian" style="padding:24px; min-height:100vh; background:var(--surface)">
  <button class="action" onclick={() => open()}>My Passport</button>
  {#if profile}
    <Profile details {profile}/>
  {:else if name !== 'Robin'}
    <button class="action" onclick={visitor}>Visit Robin</button>
  {/if}
  <StampInbox {viewer} open={() => open(undefined, true)}/>
  <Notices {client} {viewer} picture={() => {}} message={() => {}} profile={() => {}} post={() => {}}/>
  <StampAlerts {viewer} {client} paused={!!book}/>
  {#if book}
    <Passport {viewer} {name} {client} {...book} close={() => book = undefined}/>
  {/if}
</div>
