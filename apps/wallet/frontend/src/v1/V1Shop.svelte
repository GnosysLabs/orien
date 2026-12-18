<script lang="ts">
  // The shop and pet share the mobile Market session, wallet review and
  // payment approval flow. The desktop components supply both screens.
  import { onDestroy, onMount } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte';
  import { FeedMemory, FeedState, setFeed } from '../features/community/feed.svelte';
  import Pet from '../features/pets/Pet.svelte';
  import { Mailbox, provideMessages } from '../features/messages/mailbox.svelte';
  import { petActions } from './pets';
  import Shop from '../features/community/Shop.svelte';
  import { setupRobots } from '../services/robots';
  import type { CommunityClient, CommunityRequest, Look, Person, Results } from '../services/community';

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
          case 'shop_order': return raw('POST', '/me/shop/orn', { items: request.items, to: request.to, from: request.from, seq: request.seq });
          case 'shop_paid': return raw('POST', `/me/shop/orn/${request.id}`, {});
          default: throw 'This part of the shop is not available in this app.';
        }
      })();
      return answer as Results[R['kind']];
    },
    picture: async (name: string) => (await invoke('market_image', { name })) || '',
    refreshAfterTip: () => { void refreshWallet(); },
  };

  let wallet = $state<any>();
  const feed = new FeedState(client, new FeedMemory(), {
    message: () => {}, explorer: () => {},
    tip: () => wallet,
  }, language);
  feed.say = display.format;
  setFeed(feed);

  provideMessages({
    enabled: () => !!pet, open: () => {}, mailbox: new Mailbox(),
    wallet: () => ({
      snapshot: { overview: wallet?.overview, payment: wallet?.state, walletName: wallet?.name, entries: [] },
      payments: wallet?.payments,
    }),
    refreshWallet,
  });

  // The old app's quote and send commands, in the shape ShopPay expects.
  async function refreshWallet() {
    try {
      const o = await invoke('overview_now');
      wallet = {
        overview: o, owner: o.address,
        name: t('Wallet'),
        balance: o.balance,
        biometric: o.biometric,
        state: { most: o.most, approval: 'device', sequence: String(o.payments), blocked: null, pending: null },
        payments: {
          quote: async (amount: string) => invoke('quote', { amount }),
          submit: async (owner: string, review: any) => {
            const current = await invoke('overview_now');
            if (disposed || current.address !== owner || String(current.payments) !== review.sequence || current.balance !== review.balance) {
              throw t('Wallet details changed. Review again.');
            }
            let password: string | null = null;
            if (wallet?.biometric) {
              try { await invoke('biometric_unlock'); } catch { /* Ask below. */ }
            }
            if (disposed) throw 'locked';
            let sent;
            try { sent = await invoke('send_payment_at', { to: review.to, amount: review.amount, at: Number(review.sequence), password }); }
            catch (e) {
              if (String(e) !== 'password: needed') throw e;
              password = await askPassword();
              if (password === null || disposed) throw 'Payment cancelled.';
              sent = await invoke('send_payment_at', { to: review.to, amount: review.amount, at: Number(review.sequence), password });
            }
            if (sent.earlier || sent.seq !== Number(review.sequence) || sent.to !== review.to || sent.amount_text !== review.amount) {
              throw 'An earlier payment finished first. Check Activity before paying again.';
            }
            return { to: sent.to, amount: sent.amount_text, fee: sent.fee_text, reference: `${owner}/${sent.seq}` };
          },
        },
      };
    } catch { wallet = undefined; }
  }

  let asking = $state(false);
  let password = $state('');
  let answer: ((value: string | null) => void) | undefined;
  function askPassword() {
    password = '';
    asking = true;
    return new Promise<string | null>(resolve => { answer = resolve; });
  }
  function finishPassword(value: string | null) {
    asking = false;
    password = '';
    answer?.(value);
    answer = undefined;
  }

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
    void refreshWallet();
    if (!pet) void feed.loadShop();
  });
  onDestroy(() => {
    disposed = true;
    finishPassword(null);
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
  {#if asking}
    <div class="ask-veil">
      <form class="ask-card" onsubmit={(e) => { e.preventDefault(); finishPassword(password); }}>
        <h2>{t('Wallet password')}</h2>
        <p>Type your wallet password to pay for this order.</p>
        <input type="password" autocomplete="current-password" bind:value={password} autofocus />
        <div>
          <button type="button" onclick={() => finishPassword(null)}>{t('Cancel')}</button>
          <button class="primary" type="submit">Pay</button>
        </div>
      </form>
    </div>
  {/if}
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
  .ask-veil { position: absolute; inset: 0; z-index: 40; display: grid; place-items: center; padding: 24px; background: #0008; }
  .ask-card { width: min(360px, 100%); padding: 20px; border-radius: 18px; background: var(--surface); border: 1px solid var(--line); }
  .ask-card h2 { margin: 0 0 8px; font-size: 19px; }
  .ask-card p { margin: 0 0 16px; color: var(--dim); }
  .ask-card input { width: 100%; min-height: 44px; padding: 0 12px; border: 1px solid var(--line); border-radius: 10px; background: var(--field); color: var(--ink); font: inherit; }
  .ask-card div { display: flex; justify-content: flex-end; gap: 10px; margin-top: 16px; }
  .ask-card button { min-height: 42px; padding: 0 16px; border: 1px solid var(--line); border-radius: 11px; background: none; color: var(--ink); font: inherit; }
  .ask-card button.primary { background: var(--accent); color: var(--ground); border-color: transparent; }
</style>