import type { Display } from '../../preferences.svelte.ts';

/** Why a SOL send was stopped, in the person's language. The wallet says it in English (src/solana_send/transfer.rs). */
export function sendMessage(text: string, t: Display['t'], format: Display['format']) {
  const all = 'This leaves too little SOL in your wallet. Press Max to send it all.';
  if (text === all) return t(all);
  const most = /^This leaves too little SOL in your wallet\. Press Max to send it all, or send ([0-9.]+) SOL or less\.$/.exec(text);
  if (most) return format('This leaves too little SOL in your wallet. Press Max to send it all, or send {0} SOL or less.', most[1]!);
  const least = /^That wallet is empty\. Send it at least ([0-9.]+) SOL\.$/.exec(text);
  return least ? format('That wallet is empty. Send it at least {0} SOL.', least[1]!) : text;
}
