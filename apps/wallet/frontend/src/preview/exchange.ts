import type { Book, Offer, OrienExchange, Order } from '../services/exchange.ts';

// Synthetic orders for the stand-alone preview. Nothing is signed or sent;
// an order advances each time the list is read, as the real one does.
const now = () => Math.floor(Date.now() / 1000);
const fake = (seed: string) => ('sample-' + seed).padEnd(44, 'x');
export function sampleExchange(open = true): OrienExchange {
  const offer = (id: number, name: string | null, orn: string, sol: string, ornTotal = orn, solTotal = sol, mine = false): Offer => ({
    id, seller: fake('buyer' + id), name, orn, sol, ornTotal, solTotal,
    price: String(Number(sol) / Number(orn)), orderPubkey: fake('order' + id), expiry: now() + 86_400, mine,
  });
  const book: Book = {
    open, signedIn: true, solUsd: 148.2, maxOrderSol: '25', minPartSol: '0.001', fillerReady: true,
    offers: [
      offer(1, 'Mira Lin', '4200', '0.84'),
      offer(2, 'Northstar', '1500', '0.33', '3000', '0.66'),
      offer(3, null, '800', '0.152'),
      offer(4, 'You', '250', '0.04', '250', '0.04', true),
    ],
  };
  let sampleRecovered: { sol: string; to: string } | null = { sol: '0.05', to: fake('refund') };
  const orders: Order[] = [{
    id: 'sample-sell-1', role: 'sell', stage: 'done', orn: '300', sol: '0.06', ornBought: null, payAddress: null, payAmount: null,
    payLink: null, arrived: null, refund: null, payout: fake('me'), expiry: null, created: now() - 86_400 * 2,
    cancelledWhy: null, problem: null, needsApproval: false, canCancel: false, finished: true, other: 'Mira Lin', sentSig: null,
  }, {
    id: 'sample-buy-1', role: 'buy', stage: 'open', orn: '1000', sol: '0.2', ornBought: '350', payAddress: null, payAmount: null,
    payLink: null, arrived: '0.2', refund: fake('me'), payout: null, expiry: null, created: now() - 3600,
    cancelledWhy: null, problem: null, needsApproval: false, canCancel: true, finished: false, other: null, sentSig: null,
  }];
  const steps = new Map<string, number>();
  const stages = ['pay', 'pay', 'opening', 'registering', 'open'] as const;
  const advance = () => {
    for (const order of orders) {
      const n = steps.get(order.id);
      if (n === undefined || order.role !== 'buy' || order.finished) continue;
      const next = Math.min(n + 1, stages.length - 1);
      steps.set(order.id, next);
      order.stage = stages[next]!;
      if (order.stage === 'opening') order.arrived = order.payAmount;
      order.canCancel = order.stage === 'open' || order.stage === 'pay';
    }
  };
  return {
    async book() { return structuredClone(book); },
    async mine() {
      advance();
      const recovered = sampleRecovered; sampleRecovered = null;
      return { signedIn: true, orders: structuredClone(orders), recovered };
    },
    async buy(orn, sol, refund) {
      const id = 'sample-buy-' + (orders.length + 1);
      orders.unshift({
        id, role: 'buy', stage: 'pay', orn, sol, ornBought: null, payAddress: fake('pay' + id), payAmount: sol,
        payLink: null, arrived: null, refund, payout: null, expiry: now() + 1800, created: now(), cancelledWhy: null,
        problem: null, needsApproval: false, canCancel: true, finished: false, other: null, sentSig: null,
      });
      steps.set(id, 0);
      return { id };
    },
    async sell(serverId, orn, payout) {
      const found = book.offers.find(o => o.id === serverId);
      const id = 'sample-sell-' + (orders.length + 1);
      orders.unshift({
        id, role: 'sell', stage: 'reporting', orn, sol: found?.sol ?? '0', ornBought: null, payAddress: null, payAmount: null,
        payLink: null, arrived: null, refund: null, payout, expiry: null, created: now(), cancelledWhy: null,
        problem: null, needsApproval: true, canCancel: false, finished: false, other: found?.name ?? null, sentSig: null,
      });
      return { id };
    },
    async cancel(id) {
      const order = orders.find(o => o.id === id);
      if (order) { order.stage = 'cancelled'; order.finished = true; order.canCancel = false; order.cancelledWhy = 'You cancelled it.'; }
    },
    async finish(id) {
      const order = orders.find(o => o.id === id)!;
      order.stage = 'done'; order.finished = true; order.needsApproval = false;
      return structuredClone(order);
    },
  };
}
