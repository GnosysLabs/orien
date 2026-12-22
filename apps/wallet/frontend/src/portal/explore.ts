import type { ExplorerRead } from '../services/explorer.ts';
import { explorer, post } from './network.ts';

export const explore: ExplorerRead = query => {
  switch (query.kind) {
    case 'overview': case 'top': return explorer(query.kind);
    case 'checkpoints': return explorer('checkpoints?before=' + query.before);
    case 'checkpoint': return explorer('checkpoints/' + query.epoch);
    case 'address': return /^[0-9a-f]{64}$/i.test(query.address) ? explorer('address/' + query.address.toLowerCase()) : Promise.reject('invalid');
    case 'names': return post('wallets/lookup', { addresses: query.addresses.slice(0, 100).map(a => a.toLowerCase()) })
      .catch(() => { throw 'unavailable'; });
  }
};
