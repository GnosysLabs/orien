<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import { setupRobots } from '../services/robots.ts';
  import { tricksAi } from '../services/posting.ts';
  import Orienverse from '../features/orienverse/Orienverse.svelte';
  import type { PhoneVillage } from '../features/orienverse/phone.ts';
  import { passportClient } from './passport-client.ts';
  import { petActions } from './pets.ts';

  let { viewer, language, ios, current, invoke, signIn, adopt, close, sendId }: {
    viewer: number; language: string; ios: boolean; current: () => boolean;
    invoke: (cmd: string, args: object) => Promise<any>;
    signIn: () => void; adopt: () => void; close: () => void; sendId: () => string;
  } = $props();
  const { t } = setDisplay(new Display({ language: untrack(() => language) }));
  onDestroy(setupRobots());
  let view: Orienverse;
  let alive = true;
  onDestroy(() => { alive = false; });
  function guard() {
    if (!alive || !current()) throw 'account-changed';
  }
  async function request(cmd: string, args: object) {
    guard();
    try {
      const reply = await invoke(cmd, args);
      guard();
      return reply;
    } catch (err) {
      if (/sign in|signin|signed-out/i.test(String(err))) throw 'signed-out';
      if (tricksAi(err)) throw 'ai-trick';
      throw err;
    }
  }
  const call = (path: string, body?: object) => request('market_call', { method: body ? 'POST' : 'GET', path, body: body ?? null });
  // Your house and the adventure: the desktop's requests, through the phone's Market session.
  const act = petActions(async (method, path, body) => {
    try { return await request('market_call', { method, path, body: body ?? null }); }
    catch (error) {
      if (typeof error === 'string' && /not found|gone or closed/i.test(error)) throw 'not-found';
      throw error;
    }
  });
  // A lost reply can leave a successful chat send looking retryable.
  let pending: { name: string; body: string; id: string } | undefined;
  const community = untrack(() => passportClient(viewer, (cmd, args) => request(cmd, args ?? {}), () => alive && current()));
  const legacy: PhoneVillage = {
    get shareSheet() { return ios; },
    help: (district, project, day) => call('/pets/world/help', { district, project, day }),
    save: png => request('save_postcard', { png }),
    check: async to => (await call(to === 'chat' ? '/room/messages?limit=1' : '/community/board')).you,
    upload: async png => (await request('upload_postcard', { viewer, png })).name,
    async post(to, body, name) {
      if (to === 'chat' && (pending?.name !== name || pending.body !== body)) {
        pending = { name, body, id: sendId() };
      }
      const reply = await call(to === 'chat' ? '/room/messages' : '/community/posts',
        { body, pictures: [name], ...(to === 'chat' ? { client_id: pending?.id } : {}) });
      if (!reply?.id) throw 'unconfirmed';
      if (to === 'chat') pending = undefined;
      return reply.consolidate === true;
    },
    // Nesting, the Arena and an extra house ask the Market themselves: here they share this
    // screen's guard, so an ended session or another account stops them as it stops the village.
    async market(method, path, body) {
      try { return await request('market_call', { method, path, body: body ?? null }); }
      catch (error) {
        // A route this build of the app doesn't carry: say it as any refusal is said.
        if (error === 'not a Market call') throw 'Orien Network didn’t accept that. Check the details and try again.';
        // No connection: the shell's own English for it isn't in the language packs, this is.
        if (typeof error === 'string' && /can.t be reached/i.test(error)) throw 'Couldn’t reach Orien Network. Try again.';
        throw error;
      }
    }
  };
  export function inside() { return view?.inside() ?? false; }
  export function back() { view?.back(); }
</script>

<div class="v1-shop village">
  <Orienverse bind:this={view} {viewer} {legacy} {community} {act} {signIn} {adopt} exit={close}
    picture={name => request('market_image', {name})}
    read={(_, district) => call('/pets/world' + (district === undefined ? '' : '?district='+district))}>
    {#snippet menu()}
      <button class="v1-back" aria-label={t('Back')} onclick={back}><ChevronLeft size={16} strokeWidth={2}/></button>
    {/snippet}
  </Orienverse>
</div>

<style>
  .village {
    position:fixed; inset:var(--v1-top) 0 0; z-index:10000; isolation:isolate; background:var(--ground); color:var(--ink);
    padding:0 var(--safe-right) 0 var(--safe-left);
    --background:var(--ground); --panel:var(--surface); --stroke:var(--line); --quiet:var(--faint);
    --muted:var(--faint); --divider:var(--line); --selected:var(--surface-hover);
  }
  .village :global(.verse) { grid-template-rows: 68px minmax(0,1fr); }
  .village :global(.verse > main) { margin:0; padding:0; height:auto; min-height:0; width:100%; }
  .village :global(.studio header) { height:auto; margin:0; padding:0; }
  .village :global(.verse .layer) { padding-inline:var(--safe-left) var(--safe-right); }
  .village :global(.verse .frame.bare) { max-height:calc(100% - 8px); }
</style>
