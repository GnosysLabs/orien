import { addressProblem, amountProblem, destinations, isSolanaAddress, stillCurrent, type Payments, type PaymentState, type Quote } from '../services/payments.ts';
import type { ActivityEntry, Snapshot } from '../services/wallet.ts';

// Only the offline fixture calculates money in JS. Mirror the bundled genesis
// in integer billionths, including floor rounding, minimum and cap.
const coin = 1_000_000_000n;
function units(value: string) {
  const [whole, fraction = ''] = value.replaceAll(',', '').split('.');
  return BigInt(whole || '0') * coin + BigInt(fraction.padEnd(9, '0'));
}
function show(value: bigint) {
  const fraction = String(value % coin).padStart(9, '0').replace(/0+$/, '');
  return (value / coin).toLocaleString('en-US') + (fraction ? '.' + fraction : '');
}
function fee(amount: bigint) {
  const share = amount / 1000n;
  return share < 1000n ? 1000n : share > coin ? coin : share;
}
export function most(balance: string) {
  const available = units(balance);
  let low = 0n;
  let high = available;
  while (low < high) {
    const middle = (low + high + 1n) / 2n;
    if (middle + fee(middle) <= available) low = middle;
    else high = middle - 1n;
  }
  return show(low);
}

export function sampleQuote(text: string, balance: string | null): Quote {
  if (amountProblem(text) || units(text) > (1n << 64n) - 1n) {
    return { amount: null, fee: null, total: null, after: null, problem: 'Enter an amount, such as 12 or 0.25.' };
  }
  const amount = units(text);
  const charge = fee(amount);
  const total = amount + charge;
  const after = balance === null ? null : units(balance) - total;
  return {
    amount: show(amount), fee: show(charge), total: show(total),
    after: after === null || after < 0n ? null : show(after),
    problem: after !== null && after < 0n ? 'Not enough ORN for this amount and fee. Max is ' + most(balance!) + ' ORN.' : null,
  };
}

export function samplePayments(accounts: Snapshot[], selected: () => Snapshot, pending: boolean, interrupt: boolean): Payments {
  for (const [index, account] of accounts.entries()) {
    const balance = account.overview.balance;
    const state: PaymentState = account.payment = {
      sequence: '129', most: balance === null ? null : most(balance), approval: 'preview',
    };
    if (pending && !index) {
      state.pending = { digest: 'sample-pending', to: 'sample-orn-mira-39fa7322', amount: '3', fee: '0.003', total: '3.003' };
    }
  }

  function check(owner: string) {
    const account = selected();
    if (account.overview.address !== owner) throw 'Wallet changed.';
    return account;
  }
  let busy = false;
  return {
    async quote(amount, balance) { return sampleQuote(amount, balance); },
    async submit(owner, review) {
      if (busy) throw 'Another payment is in progress.';
      busy = true;
      try {
        await new Promise(resolve => setTimeout(resolve, 650));
        const account = check(owner);
        if (!stillCurrent(review, account) || addressProblem(review.to, account, destinations(account))) throw 'Check Activity and review again.';
        const { amount, fee, total, after, problem } = sampleQuote(review.amount, account.overview.balance);
        if (problem || !amount || !fee || !total || after === null || fee !== review.fee) throw problem || 'Invalid payment.';
        const payment = { to: review.to, amount, fee, total };
        const state = account.payment!;
        if (interrupt && !review.resume) {
          interrupt = false;
          account.payment = { ...state, pending: { ...payment, digest: 'sample-interrupted' } };
          throw 'Confirmation interrupted. Resume the same payment to finish it.';
        }
        const reference = owner + '/' + review.sequence;
        const row: ActivityEntry = {
          direction: 'sent', amount, fee, total, reference, kind: 'payment', note: null,
          counterparty: review.to, time: Math.floor(Date.now() / 1000), finalized: true,
        };
        account.overview = { ...account.overview, balance: after };
        account.entries = [row, ...account.entries];
        account.payment = { ...state, pending: null, sequence: String(BigInt(state.sequence) + 1n), most: most(after) };
        const other = accounts.find(a => a.overview.address === review.to);
        if (other) {
          other.entries = [{ ...row, direction: 'received', fee: null, total: undefined, counterparty: owner }, ...other.entries];
          if (other.overview.balance !== null) {
            const balance = show(units(other.overview.balance) + units(amount));
            other.overview = { ...other.overview, balance };
            other.payment = { ...other.payment!, most: most(balance) };
          }
        }
        return { ...payment, reference, seconds: 0.65 };
      } finally { busy = false; }
    },
    async save(owner, address, name) {
      const account = check(owner);
      name = name.trim();
      const invalid = isSolanaAddress(address, true) ? address === account.solanaAddress : addressProblem(address, account, destinations(account));
      if (!name || name.length > 40 || account.contacts?.[address] || invalid) throw 'Invalid contact.';
      if (Object.values(account.contacts ?? {}).some(n => n.toLowerCase() === name.toLowerCase())) throw 'That name is already saved.';
      for (const data of accounts) data.contacts = { ...data.contacts, [address]: name };
    },
  };
}
