<script lang="ts">
  // The shop and pet share the mobile Market session, both paid in Rays.
  // The desktop components supply both screens.
  import { onDestroy, onMount } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte';
  import { FeedMemory, FeedState, setFeed } from '../features/community/feed.svelte';
  import Pet from '../features/pets/Pet.svelte';
  import { Mailbox, provideMessages } from '../features/messages/mailbox.svelte';
  import { petActions } from './pets';
  import Shop from '../features/community/Shop.svelte';
  import { setupRobots } from '../services/robots';
  import type { CommunityClient, CommunityRequest, Look, Person, Results } from '../services/community';
  import type { Snapshot } from '../services/wallet';

  let { pet, gift = undefined, language = 'en', startTab = undefined, close }: {
    pet?: { changed: (readThrough?: number) => void };
    gift?: Person;
    language?: string;
    /** The tab the shop opens on, by its label (e.g. 'Send effects'). */
    startTab?: string;
    close: (worn: Look | null) => void;
  } = $props();

  const display = new Display({ language });
  setDisplay(display);
  onDestroy(setupRobots());
  const { t } = display;
  const invoke = (cmd: string, args?: object) => (globalThis as any).__TAURI__.core.invoke(cmd, args);
  let disposed = false;
  const raw = async (method: string, path: string, body: unknown = null) => {
    if (disposed) throw 'locked';
    try { return await invoke('market_call', { method, path, body }); }
    catch (e) {
      const text = String(e);
      if (/sign in|signin/i.test(text)) throw 'signed-out';
      if (/not found|gone|closed/i.test(text)) throw 'not-found';
      throw e;
    }
  };
  const act = petActions(raw);
  const client: CommunityClient = {
    async request<R extends CommunityRequest>(_viewer: number | null, request: R): Promise<Results[R['kind']]> {
      const answer = await (async () => {
        switch (request.kind) {
          case 'board': return raw('GET', '/community/board');
          case 'shop': return raw('GET', '/me/shop');
          case 'rays': return raw('GET', '/me/rays');
          case 'profile': return raw('GET', `/users/${encodeURIComponent(request.name)}`);
          case 'gift_for': return raw('GET', `/me/shop/gift/${request.id}`);
          case 'members': return raw('GET', `/community/members?q=${encodeURIComponent(request.term)}`);
          case 'buy': return raw('POST', '/me/shop/buy', { item: request.item, to: request.to });
          case 'wear': return raw('POST', '/me/shop/wear', { slot: request.slot, item: request.item });
          default: throw 'This part of the shop is not available in this app.';
        }
      })();
      return answer as Results[R['kind']];
    },
    picture: async (name: string) => (await invoke('market_image', { name })) || '',
  };

  // The shop and an Orien are paid in Rays only, so neither is handed a wallet to pay from.
  const feed = new FeedState(client, new FeedMemory(), {
    message: () => {}, explorer: () => {},
  }, language);
  feed.say = display.format;
  setFeed(feed);

  provideMessages({
    enabled: () => !!pet, open: () => {}, mailbox: new Mailbox(),
    wallet: () => ({ snapshot: { overview: {}, entries: [] } as unknown as Snapshot }),
    refreshWallet: () => undefined,
  });

  // Pet chat itself needs no Community board. Start the shop session only
  // when the wardrobe opens, and allow retrying a failed board request.
  feed.loadShop = async () => {
    feed.shopIssue = '';
    try {
      if (!feed.board) {
        const board = await feed.call({ kind: 'board' });
        feed.board = board;
        feed.memory.viewer = board.you?.id ?? null;
        if (gift) feed.shopping = { gift };
      }
      feed.shop = await feed.call({ kind: 'shop' });
    } catch (e) {
      feed.shopIssue = e === 'signed-out' ? 'Sign in to Orien Network to open the shop.'
        : typeof e === 'string' && /\s/.test(e) ? e : t('The shop isn’t open on Orien Network yet. Try again in a moment.');
    }
  };

  onMount(() => {
    if (!pet) void feed.loadShop();
  });
  onDestroy(() => {
    disposed = true;
    feed.dispose();
  });

  function done() { close(feed.shop?.worn ?? null); }
</script>

<div class="v1-shop phone" role="dialog" aria-modal="true" class:pet-host={!!pet} aria-label={pet ? t('Your own AI friend') : t('Rays shop')}>
  {#if pet}
    <Pet {act} narrow back={done} changed={pet.changed}/>
  {:else}
    <header>
      <button class="back" onclick={done} aria-label={t('Back')}>‹</button>
      <h1>{t('Rays shop')}</h1>
      <span class="balance-space"></span>
    </header>
    <Shop narrow phoneLayout {startTab} />
  {/if}
  {#if feed.status}<div class="toast" role="status">{feed.status}</div>{/if}
  {#if feed.issue}<div class="toast issue" role="alert">{feed.issue}</div>{/if}
</div>

<style>
  .v1-shop {
    /* Wallet 1.x's tokens (--ink, --dim, --field, --good, --bad, --accent come straight
       from the page), under the names the shop expects. A name set to itself is
       invalid CSS, so only the renamed ones are listed. */
    --background: var(--ground); --panel: var(--surface);
    --quiet: var(--faint); --muted: var(--faint);
    --stroke: var(--line); --divider: var(--line); --selected: var(--surface-hover);
    --shop-safe: var(--safe-bottom, env(safe-area-inset-bottom));
    position: fixed; inset: 0; z-index: 10000; display: flex; flex-direction: column;
    background: var(--ground); color: var(--ink); font: 14px/1.4 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  }
  .pet-host { padding: var(--safe-top) var(--safe-right) var(--safe-bottom) var(--safe-left); }
  :global(.kb-up) .pet-host { padding-bottom: 0; }
  .pet-host :global(section.pet) { flex: 1; }
  .pet-host :global(.pet > .heading) { padding: 0 6px; gap: 4px; min-height: 56px; }
  .pet-host :global(.pet > .heading strong) { font-size: 16px; }
  .pet-host :global(.pet .chat footer) { padding: 8px 14px 10px; }
  .pet-host :global(.pet .editor) { padding: 5px 5px 5px 14px; align-items: center; border-radius: 24px; }
  .pet-host :global(.pet .send) { width: 36px; height: 36px; }
  .pet-host :global(.pet .action.primary) { background: var(--ink); color: var(--background); }
  .pet-host :global(.pet .bubble) { font-size: 15px; }
  .pet-host :global(.dress:not(.wide) .fitting) { max-height: 48vh; }
  .v1-shop :global(.frame > header) { margin: 0; height: auto; padding: 20px 20px 6px; }
  /* Wallet 1.x styles every phone <header> (fixed height, negative side margins), so
     these rules name .v1-shop to win: the safe area on top, then a 44px row, one
     hairline under it edge to edge. */
  .v1-shop header { flex: none; display: flex; align-items: center; gap: 0; height: auto; margin: 0; padding: var(--safe-top, env(safe-area-inset-top)) 6px 0; background: var(--ground); border-bottom: 1px solid var(--line); }
  .v1-shop header h1 { flex: 1; min-width: 0; margin: 0; font-size: 17px; font-weight: 600; line-height: 44px; text-align: center; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .balance-space { width: 44px; height: 44px; flex: none; }
  .v1-shop header button { width: 44px; height: 44px; flex: none; display: grid; place-items: center; border: 0; border-radius: 12px; background: none; color: var(--ink); font-size: 32px; line-height: 1; padding: 0 0 4px; }
  .v1-shop header button:active { background: var(--surface-hover); }
  .v1-shop :global(.shop) { flex: 1; min-height: 0; }
  .toast { position: absolute; left: 16px; right: 16px; top: calc(52px + var(--safe-top, env(safe-area-inset-top))); z-index: 30; padding: 12px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--line); box-shadow: 0 10px 30px #0006; }
  .toast.issue { color: var(--bad); }
</style>