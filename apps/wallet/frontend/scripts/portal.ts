import { resolve } from 'node:path';
import type { Plugin } from 'vite';
import { readPacks } from './packs.ts';

const src = resolve(import.meta.dirname, '../src');
// Pages only the wallet has. The Portal never opens them, so it doesn't make everyone download them.
const wallet = ['apps/Apps', 'explorer/Explorer', 'exchange/Exchange', 'exchange/Others', 'home/Portfolio', 'home/SolanaSwap', 'home/SolanaAssets',
  'home/Inspector', 'home/WalletMenu', 'miner/Mining', 'phone/PhoneMore', 'phone/PhoneTabs', 'settings/LinkDevice', 'settings/Wallets',
  'staking/Staking', 'walletconnect/WalletConnect'].map(page => resolve(src, 'features', page + '.svelte'));
const swaps = new Map([
  ...wallet.map(page => [page, resolve(src, 'portal/Empty.svelte')] as const),
  // The app's `market_call`, asked by the page itself.
  [resolve(src, 'features/orienverse/market.ts'), resolve(src, 'portal/door.ts')],
]);

/** The Portal (`--mode portal`): the wallet's pages in a browser, without the wallet. */
export function portal(): Plugin {
  // One file per language (src/portal/packs.svelte.ts).
  const packs = readPacks();
  const words = 'virtual:orien-packs';
  return {
    name: 'orien-portal',
    enforce: 'pre',
    async resolveId(source, importer, options) {
      if (source.startsWith(words)) return '\0' + source;
      if (!importer || !source.startsWith('.')) return;
      const found = await this.resolve(source, importer, { ...options, skipSelf: true });
      const swap = found && swaps.get(found.id);
      return swap ? { id: swap } : undefined;
    },
    load(id) {
      if (id === '\0' + words) {
        const codes = Object.keys(packs);
        return `export const names = ${JSON.stringify(Object.fromEntries(codes.map(code => [code, packs[code]!.name])))};
export const load = {${codes.map(code => `${JSON.stringify(code)}: () => import('${words}/${code}')`)}};`;
      }
      if (id.startsWith('\0' + words + '/')) return 'export default ' + JSON.stringify(packs[id.split('/')[1]!]);
    },
    transformIndexHtml: {
      order: 'pre',
      handler: html => html.replace('/src/preview/main.ts', '/src/portal/main.ts')
        .replace('Orien Wallet 2.0 · Sample data', 'Orien Portal').replace('id="preview"', 'id="portal"'),
    },
  };
}
