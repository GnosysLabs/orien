// WalletConnect's words in the reader's language. The wallet's own code (protocol.ts, pay.ts,
// src/chains) speaks English: what it says is matched here to a label, whole, and anything
// unknown is shown as it came.
import type { Display } from '../../preferences.svelte.ts';
import type { Template } from '../../labels.ts';

type Words = Pick<Display, 'tr' | 'format'>;

const other: Record<string, string> = {
  image: 'No WalletConnect QR code found in this image.',
  'password: needed': 'Could not unlock this wallet. Check your password.',
};
const unconfirmed = /^(Broadcast not confirmed\. Check Activity before trying again\.) (0x[0-9a-f]+|[1-9A-HJ-NP-Za-km-z]{64,88})$/i;

/** An error or a notice, as the reader reads it. */
export function say(text: string, { tr }: Words) {
  const sent = unconfirmed.exec(text);
  return sent ? tr(sent[1]!) + ' ' + sent[2] : tr(other[text] ?? text);
}

// What `describe` in src/chains/evm/dapp.rs and `details` in src/chains/solana.rs write about a decoded contract call, a line each.
// Every value it puts in is an address, a number or a coin's symbol.
const lines: [RegExp, Template][] = [
  [/^Send (.+) to$/, 'Send {0} to'],
  [/^Transfer (.+) to$/, 'Transfer {0} to'],
  [/^Transfer from (0x\w+)$/, 'Transfer from {0}'],
  [/^From (0x\w+)$/, 'From {0}'],
  [/^To (0x\w+)$/, 'To {0}'],
  [/^Raw amount or NFT ID (\d+)$/, 'Raw amount or NFT ID {0}'],
  [/^Withdraw (\d+ raw units)$/, 'Withdraw {0}'],
  [/^Pool fee (\d+)$/, 'Pool fee {0}'],
  [/^Recipient (0x\w+)$/, 'Recipient {0}'],
  [/^Input (\d+ raw units)$/, 'Input {0}'],
  [/^Minimum output (\d+ raw units)$/, 'Minimum output {0}'],
  [/^Price limit (\d+)$/, 'Price limit {0}'],
  [/^Deadline (\d+)$/, 'Deadline {0}'],
  [/^Native value (.+)$/, 'Native value {0}'],
  [/^Selector (0x\w+)$/, 'Selector {0}'],
  [/^(\d+) raw units$/, '{0} raw units'],
  [/^You pay (.+)$/, 'You pay {0}'],
  [/^You receive (.+)$/, 'You receive {0}'],
  [/^To ([1-9A-HJ-NP-Za-km-z]{32,44})$/, 'To {0}'],
  [/^Token ([1-9A-HJ-NP-Za-km-z]{32,44})$/, 'Token {0}'],
  [/^Program ([1-9A-HJ-NP-Za-km-z]{32,44})$/, 'Program {0}'],
  [/^Opens a token account\. Deposit (.+)$/, 'Opens a token account. Deposit {0}'],
  [/^Memo (.+)$/, 'Memo {0}'],
];

/** A decoded contract call. Never for a message to sign: that is shown exactly as it is signed. */
export function callDetails(text: string, words: Words): string {
  return text.split('\n').map(line => {
    for (const [pattern, template] of lines) {
      const value = pattern.exec(line)?.[1];
      if (value !== undefined) return words.format(template, / raw units$/.test(value) ? callDetails(value, words) : value);
    }
    return words.tr(line);
  }).join('\n');
}

/**
 * A decoded transaction in three: the lines that move money, what else must be read before approving,
 * and the rest. Only a plain transfer of a coin the wallet knows has a rest, its contract and selector.
 * Nothing is ever left out: what isn't recognised here stays in the middle.
 */
export function callParts(text: string): { money: string[]; main: string; more: string } {
  const plain = /^(Transfer [\d.,]+ (?!raw units)\S+ to\n0x\w+)\n\n(Contract\n0x\w+\nNative value 0 \S+\nSelector [\s\S]*)$/.exec(text);
  const lines = (plain?.[1] ?? text).split('\n');
  const money: string[] = [];
  while (lines.length && /^(You pay|You receive|Send|Transfer) \d/.test(lines[0]!)) money.push(lines.shift()!);
  return { money, main: lines.join('\n').trim(), more: plain?.[2] ?? '' };
}
