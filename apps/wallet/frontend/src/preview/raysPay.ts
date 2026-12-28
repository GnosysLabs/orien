import type { RaysAsk, RaysAskHost } from '../services/raysPay.ts';

const developer = { name: 'spaceface', picture: null };
const asks: Record<string, Omit<RaysAsk, 'id'>> = {
  enough: { app: { name: 'Dust and Doom', icon: null }, rays: 25, item: '50 gems and a fresh sword', developer, balance: 182.5, test: false, short: null },
  test: { app: { name: 'Dust and Doom', icon: null }, rays: 25, item: '50 gems and a fresh sword', developer, balance: 182.5, test: true, short: null },
  short: { app: { name: 'Dust and Doom', icon: null }, rays: 250, item: 'The golden armour, for keeps', developer, balance: 182.5, test: false, short: 'rays' },
  today: { app: { name: 'Dust and Doom', icon: null }, rays: 1000, item: 'The whole castle', developer, balance: 5200, test: false, short: 'today' },
};
/** ?pay=enough|test|short|today asks to pay in an app; ?pay=enough,test one after the other. Nothing is paid. */
export function sampleRaysPay(names: string | null, icon: string): RaysAskHost | undefined {
  let waiting: RaysAsk[] = (names ?? '').split(',').flatMap((name, i) => {
    const ask = asks[name];
    return ask ? [{ ...ask, id: i + 1, app: { ...ask.app, icon } }] : [];
  });
  if (!waiting.length) return;
  return {
    next: async after => waiting.find(item => item.id > after) ?? new Promise(() => {}),
    open: async () => waiting.map(item => item.id),
    answer: async id => { waiting = waiting.filter(item => item.id !== id); },
  };
}
