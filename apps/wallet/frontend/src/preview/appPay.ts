import type { OrnAsk, PayAsk, PayAskHost, RaysAsk } from '../services/appPay.ts';

const app = { name: 'Dust and Doom', icon: null };
const developer = { name: 'spaceface', picture: null };
const rays = (ask: Partial<RaysAsk>): RaysAsk =>
  ({ id: 0, kind: 'rays', app, rays: 25, item: '50 gems and a fresh sword', developer, balance: 182.5, test: false, short: null, ...ask });
const orn = (ask: Partial<OrnAsk>): OrnAsk => ({ id: 0, kind: 'orn', app, item: 'Season pass', amount: '12.5', fee: '0.00125', total: '12.50125',
  to: '4be1f02c9a77d35e81b6c04f92ad5e3708cb16f4e2d95a7b30c8e41f6a2d97b5', name: null, wallet: 'Main', short: null, missing: null, signsIn: false, dev: false, ...ask });
const asks: Record<string, PayAsk> = {
  enough: rays({}),
  test: rays({ test: true }),
  short: rays({ rays: 250, item: 'The golden armour, for keeps', short: 'rays' }),
  today: rays({ rays: 1000, item: 'The whole castle', balance: 5200, short: 'today' }),
  orn: orn({ name: '@spaceface' }),
  'orn-short': orn({ name: '@spaceface', amount: '1,250.5', fee: '0.12505', total: '1,250.62505', short: 'orn', missing: '438.12505' }),
  'orn-new': orn({ item: '', signsIn: true }),
  'orn-dev': orn({ dev: true, signsIn: true }),
  'orn-paying': orn({ name: '@spaceface' }),
  'orn-long': orn({ name: 'Dust and Doom, the treasury wallet', item: 'The whole castle, its moat, both dragons and everything they have been sleeping on since the first age',
    amount: '1,250,000.123456789', fee: '125', wallet: 'Savings for a rainy day' }),
};
/**
 * ?pay=enough|test|short|today asks to pay Rays in an app, and
 * ?pay=orn|orn-short|orn-new|orn-dev|orn-long to pay ORN; ?pay=enough,orn one after
 * the other. ORN takes a few seconds to go through (orn-paying: for ever). Nothing is paid.
 */
export function samplePay(names: string | null, icon: string): PayAskHost | undefined {
  const named = (names ?? '').split(',');
  let waiting: PayAsk[] = named.flatMap((name, i) => {
    const ask = asks[name];
    return ask ? [{ ...ask, id: i + 1, app: { ...ask.app, icon } }] : [];
  });
  if (!waiting.length) return;
  const gone = (id: number) => { waiting = waiting.filter(item => item.id !== id); };
  return {
    next: async after => waiting.find(item => item.id > after) ?? new Promise(() => {}),
    open: async () => waiting.map(item => item.id),
    answer: async (id, yes) => {
      if (!yes || waiting.find(item => item.id === id)?.kind !== 'orn') gone(id);
      else if (named[id - 1] !== 'orn-paying') setTimeout(() => gone(id), 3000);
    },
  };
}
