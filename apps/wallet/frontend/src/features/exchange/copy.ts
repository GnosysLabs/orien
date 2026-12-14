import type { Display } from '../../preferences.svelte.ts';
import type { Order, Status } from '../../services/exchange.ts';

export const sample = () => import.meta.env.MODE !== 'desktop';

/** What a failed call means for the person: ask for the password, or say it plainly. */
export function exchangeFailure(error: string, t: Display['t']): { ask: boolean; text: string } {
  if (error === 'password: needed') return { ask: true, text: t('This wallet has a password. Type it to go on.') };
  if (error === 'password: wrong') return { ask: true, text: t("That is not this wallet's password.") };
  if (error === 'signed-out') return { ask: false, text: t('Sign in to Orien Network under Community to use the exchange.') };
  if (error === 'locked') return { ask: false, text: t('Unlock your wallet to continue.') };
  return { ask: false, text: error };
}

export function statusLabel(status: Status, t: Display['t']): string {
  switch (status) {
    case 'waiting': return t('Waiting for payment');
    case 'locking': return t('Locking on Solana');
    case 'live': return t('Live on the order book');
    case 'filling': return t('Settling');
    case 'closing': return t('Cancelling');
    case 'done': return t('Done');
    case 'cancelled': return t('Cancelled');
    case 'reserving': return t('Reserving the order');
    case 'sending': return t('Locking your ORN');
    case 'reporting': return t('Finishing the sale');
  }
}

/** When to look again quickly: the order is moving. */
export const moving = (order: Pick<Order, 'stage'> | undefined) =>
  !!order && !['open', 'done', 'cancelled'].includes(order.stage);
