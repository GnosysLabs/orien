import type { Label, Pack } from '../../labels.ts';
import type { Display } from '../../preferences.svelte.ts';

// What the exchange engine (Rust) says, as templates: `{0}`, `{1}`… stand for
// the amounts, names and reasons it fills in. Kept in the same order as the
// Rust that says them, so a new sentence there is easy to add here.
export const engineTexts = [
  // exchange.rs: buy orders
  'Enter an amount of SOL, like 0.5',
  'That amount is too large.',
  "Buy orders that fill in parts aren't on mainnet yet.",
  "The swap board isn't available here.",
  'could not save the buy order: {0}',
  "Orien Wallet can't read {0} ({1}). It was left exactly as it is and nothing in it was changed; the exchange steps that need it are stopped. Update Orien Wallet, or contact Orien support.",
  'Could not read {0}: {1}',
  "Orien Wallet couldn't save this approval because its approvals file can't be read just now. Try again in a moment.",
  'a saved Solana key is damaged',
  "Solana isn't answering right now",
  "Only one Solana service is answering right now, and it doesn't show this yet",
  'Could not reach Solana: {0}',
  'no free buy order number',
  'Could not find a free buy order number. Use Find my funds, then try again.',
  'That is not a SOL address.',
  "This wallet's Solana address can't receive SOL just now. Try again in a moment.",
  "This wallet's Solana balance is empty. Add SOL to this wallet's Solana address, then try again.",
  'Enter an amount of ORN to buy.',
  'Smallest buy order is {0} SOL.',
  'Buy orders are limited to {0} SOL per order for now.',
  'The Market has no order book open right now.',
  "Order not placed. The wallet couldn't reach Solana. Try again later.",
  "Order not placed. Solana's services gave different answers. Try again later.",
  "Order not placed. The wallet couldn't reach Orien Network. Try again later.",
  "Order not placed. Solana didn't accept the payment. Try again later. If any SOL left this wallet, it comes back by itself.",
  "could not make the order's secrets",
  "This wallet has {0} SOL. Besides the order's {1} SOL, Solana needs about {2} SOL for its deposit and fees (most of it comes back) and keeps {3} SOL in the wallet. The most this order can be is {4} SOL.",
  "Couldn't send the SOL just now ({0}). Trying again shortly.",
  'That order has an invalid Solana address.',
  'Invalid buyer Orien address.',
  'You cannot fill your own buy order.',
  'Could not check Solana: {0}',
  'That buy order is no longer open on Solana.',
  "That buy order does not match Solana's on-chain record.",
  "That SOL address is the buyer's own. Give your own SOL wallet address.",
  'Sell at least {0} SOL worth, and leave at least that much of the order (or sell all of it).',
  'The Market did not return the part.',
  'The Market returned a damaged part.',
  "A seller is filling part of this order, or gave that part up. Its SOL comes back when the part's time runs out, in {0} min; cancel after that.",
  "Sellers can't fill this order any more: it has too little time left for a sale. Cancel it to get the SOL back, and place a new one if you like.",
  "This wallet signed an ORN lock for a sale that reached Orien too late, so Orien refuses it, and Orien takes an account's payments strictly in order. Until that is sorted out, this wallet can't send ORN. Your ORN are safe: nothing has moved. Contact Orien support to free it (docs/locked-payments.md, \"A lock that reached Orien too late\").",
  'Could not send cancel transaction: {0}',
  'Could not find that buy order.',
  'Only the buyer can cancel a buy order.',
  'Your payment to this order is on its way. It can be cancelled once it lands or runs out, within a minute or two.',
  'cancelled before funding; anything sent goes back to your SOL wallet',
  'cancelled before it went live; your SOL goes back to your SOL wallet',
  'order already closed on Solana',
  'That order cannot be cancelled right now.',
  '{0} after {1} ORN were bought; the rest of your SOL went back to your wallet',
  '{0}; SOL returned to your wallet',
  'order expired',
  'cancelled',
  'Could not open buy order on Solana: {0}',
  'that buy order closed before your ORN were locked',
  'your part of the order lapsed before your ORN were locked',
  "that part on Solana doesn't match what you agreed",
  "that part's time is too short to settle safely",
  "the part's time ran out before its SOL was claimed, so the SOL went back to the buyer",
  'the part lapsed before it settled; your ORN come back when the lock ends',
  // exchange/offers.rs: swaps over sell offers
  'could not save the swap: {0}',
  'could not save the offer: {0}',
  'no free offer number',
  "could not make the swap's secret: {0}",
  'Could not find a free offer number. Try again.',
  'That is not an Orien address.',
  "This is a sell offer from this same wallet. A wallet can't buy from itself.",
  'a saved key is damaged',
  'Enter an amount of ORN to sell.',
  'Smallest sell offer is {0} SOL.',
  'The swap board did not say which offer it posted.',
  "The SOL in the swap's lock can come back once Orien Wallet is open, to pay Solana's small fee from your Solana balance.",
  "Couldn't ask for the refund just now ({0}). Trying again shortly.",
  'The swap board did not say the price.',
  "Your SOL is already paid into this swap, so it can't be cancelled. It finishes by itself, or if the seller doesn't lock their ORN in time, the SOL comes back to this wallet by itself.",
  "The seller has already locked the ORN for you, so this can't be cancelled now. It finishes by itself, or your SOL comes back.",
  "The seller's wallet has already locked the ORN for you, so this take can't be cancelled now. It finishes by itself.",
  "the buyer didn't go on; your ORN come back when the lock ends",
  "the buyer didn't go on; none of your ORN were locked",
  "that part's time on Solana is shorter than your ORN lock would be",
  "The Market hasn't paid this part's SOL yet. Your wallet can claim it itself, but its Solana address {0} needs 0.00001 SOL for the fee first.",
  "Couldn't reach Orien Network to cancel this. Try again in a moment.",
  "This sale's secret was used before; it will start again with a new one.",
  'This wallet could not be opened with the approval kept for this offer. Approve it again.',
  'Locking your ORN for the buyer.',
  'Accepted: your ORN are locked for the buyer. Waiting for them to pay.',
  "The buyer is paying. This app takes the SOL as soon as it's locked, usually within a minute.",
  'Paid: {0} SOL is on its way to your SOL address.',
  'Done: {0} SOL is in your SOL wallet.',
  'The seller accepted. Send exactly {0} SOL from your SOL wallet to the address below. This app sees it by itself.',
  'Payment received. Locking it for the swap.',
  'Your SOL is locked for the seller. Their wallet takes it and your ORN arrive, usually within a minute.',
  'The seller took the SOL. Claiming your ORN.',
  "The seller didn't take the SOL in time. Sending it back to your SOL wallet.",
  'Done: the ORN are in your wallet, and anything left over went back to your SOL wallet.',
  'Done: your SOL went back to your SOL wallet.',
  'Stopped: {0}.',
  'On the swap board. A buyer can take it while Orien Wallet is running.',
  "This wallet doesn't hold enough ORN for the offer, so it is off the board until it does.",
  "Off the swap board until you approve it here, so this wallet locks the ORN by itself when someone takes it.",
  "The seller's wallet didn't lock its ORN in time, so this take lapsed and nothing was bought. Any SOL sent for it came back to this wallet.",
  'A buyer took your offer. Locking your ORN for them; nothing to do.',
  'A buyer took your offer. Finish to lock the ORN for them.',
  'Cancelled. No SOL was paid.',
  'Cancelled. Your SOL was sent back to this wallet.',
  'The price just changed. Look at it again before you buy.',
  'Someone just bought part of this order, so less of it is left. Look at it again before you buy.',
  'The price changed before anything was paid, so nothing was bought.',
  'the price changed; nothing was bought',
  'Cancelled. It is off the Exchange, and none of its ORN were locked.',
  "Off the Exchange, because this wallet's ORN are locked for a newer sell order. You can cancel this one.",
  'Posted before this app or on another computer. Approve it here so this wallet locks the ORN by itself when someone takes it.',
  'Your offer to sell {0} ORN needs your approval in Orien Wallet, or a buyer who takes it will wait.',
  "The seller's ORN are locked.",
  "Waiting for the seller's wallet to lock their ORN.",
  "This wallet's Solana balance is {0} SOL short. Add it to this wallet's Solana address and this app pays by itself.",
  '{0} Your SOL is paid from this wallet; nothing to do.',
  '{0} Paying from your wallet; nothing to do.',
  '{0} Then this wallet pays by itself; nothing to do.',
  '{0} Approve this buy here so this wallet pays for it.',
  // exchange/offers/sales.rs: sell offers that lock their ORN
  'Selling opens soon, when the Orien network has finished updating. Nothing was listed.',
  "The Exchange can't take sell orders just now. Nothing was listed. Try again later.",
  "The Exchange couldn't open this order, so your ORN are coming back.",
  "This wallet has {0} ORN free, too little for a sell order and the network's fees.",
  "This wallet has {0} ORN free. The most it can list is {1} ORN: the rest covers the network's fees.",
  "That sell order isn't open any more.",
  "Someone just bought part of this order. Check what is left, then set the price again.",
  'This order already has a newer price. Check it, then set the price again.',
  'The price of this order changed {0} times, the most one order can. Cancel it and list the ORN again.',
  'That was asked a lot just now. Try again in a moment.',
  "You already took {0} parts of this order that aren't paid yet. Let them finish before you take more of it.",
  'Your last {0} sell orders are still waiting for their ORN. Try again in an hour.',
  "A buyer didn't pay. {0} ORN are for sale again by themselves within a few hours.",
  'This order was placed before ORN were locked. Cancel it and place it again.',
  'Locking your ORN. It is on the Exchange in a moment.',
  'On the Exchange. Your ORN are locked until they sell or you cancel. You can close the wallet.',
  'Cancelled. Your ORN come back within the hour.',
  'Cancelled. Your ORN come back in a moment.',
  'Approve here to take your ORN back.',
  'Approve here to finish locking your ORN.',
  'A buyer is paying {0} SOL. It arrives by itself, also with this app closed.',
  // orien_swap: why a swap stopped
  'no reply came; the ORN came back',
  "your payout address can't be paid: {0}",
  "that address is a program or a special Solana address, not a wallet: give your own wallet's address",
  'it was not started in time',
  'the SOL did not arrive in time; your ORN came back',
  'the SOL went back to the buyer; your ORN came back',
  'the SOL did not arrive in time; anything sent goes back to your wallet',
  'the seller did not take the SOL; they went back to your wallet',
  // exchange_cmd.rs: the commands
  "Orien Network sent an answer this app can't read.",
  'Orien Network refused that.',
  "Orien Network can't be reached. Check your internet connection.",
  'The Market did not return the order ID.',
  'this wallet is busy with another payment; trying again shortly',
  'no validator could be reached',
  'the validators have not proven the locked ORN yet; trying again',
  'Open the bundled Mac app to approve this.',
  'Approval cancelled.',
  'Could not open the selected wallet.',
  'Could not unlock this wallet. Check your password.',
  'The wallet changed. Try again.',
  'The selected wallet is no longer available.',
  'Could not find that order.',
  'That buy order is no longer open.',
  'Could not find that sale.',
  "A swap that is under way can't be cancelled. It ends by itself.",
  "That page isn't available here.",
  "This wallet's Solana balance has {0} SOL free (after what your other buys still owe), and buying this needs about {1} SOL, with {2} SOL left in the wallet as Solana requires. Add SOL to this wallet's Solana address, then try again.",
  'Could not find that swap.',
  'Choose ORN or SOL.',
  "This wallet's Solana balance is {0} SOL, and taking an offer needs about {1} SOL besides the ORN. Add SOL to this wallet's Solana address, then try again.",
  "Couldn't read this wallet's sell orders from the Orien network just now. Try again in a moment.",
  'Could not find that sell order.',
  // exchange/news.rs: alerts
  '{0} is buying {1} of your ORN for {2} SOL. It finishes by itself.',
  'Open Orien Wallet and approve: the {0} ORN of your sell order wait for it.',
  '{0} took your offer to sell {1} ORN. Open Orien Wallet and approve to lock your ORN for them.',
  '{0} took your offer to sell {1} ORN. Your wallet is locking the ORN for them.',
  'Someone',
  "Sold {0} ORN for {1} SOL. It's in your Solana balance.",
  'Your SOL went back to your Solana balance.',
  'Your buy order is filled: {0} ORN are in your wallet.',
  "Your buy order bought {0} ORN. That's {1} of {2} ORN so far.",
  'Your buy order stopped.',
  'Your buy order stopped. {0}',
  'A swap stopped.',
  'A swap stopped. {0}',
  'Approve in Orien Wallet to get your {0} ORN.',
  'Open Orien Wallet and approve to lock the {0} ORN you sold.',
  'Open Orien Wallet and approve to collect the {0} SOL for your sale.',
  "This buy order doesn't have enough time left to sell into.",
  'Your last try to take this offer may still go through. Wait a few minutes, then try again.',
  "Add {0} SOL to this wallet's Solana balance to pay for your {1} ORN.",
  'Your offer to sell {0} ORN is no longer on the board.',
  'Your order stopped.',
  'Your order stopped. {0}',
  "Bought {0} ORN for {1} SOL. They're in your wallet.",
  // exchange_cmd.rs: the Mac and Windows approval prompts
  'Unlock your wallet to {0}.',
  'place a buy order for {0} ORN at {1} SOL',
  'sell {0} ORN into a buy order',
  'lock {0} ORN for the buyer to finish your sale',
  'sell {0} ORN for {1} SOL. They are locked until they sell or you cancel',
  'buy {0} ORN from a sell offer',
  'finish your swap on the swap board',
  // ai.rs: Connect your AI. The approval prompt, the notice, and why the log says "Not done."
  'let your AI trade with this wallet',
  '{0} wants to change your orders. Open Orien Wallet to answer.',
  '{0} wants to use Community. Open Orien Wallet to answer.',
  'You didn’t allow it.',
  'You didn’t answer in time.',
  'You took this out of the list.',
  'You pressed Stop.',
  'Trading was off.',
  'Community was off for AI apps.',
  'Another wallet was open.',
  'The wallet was locked or closed.',
  // exchange_cmd/ai.rs: found only while an order was being changed
  'That order was filled or cancelled first.',
  "That order's price was changed. Its id is now {0}.",
  'The sell orders at that price were gone.',
  'The buy orders at that price were gone.',
  'The price went up before it could be bought.',
  'The old order was cancelled, but the new one was not placed. {0}',
  "The old order was cancelled, but the Market didn't say how much of it was left.",
  'It was filled first, so nothing was left to place again.',
  'Its SOL is still on the way back. Place the order again once it is here.',
  'This wallet has {0} SOL free. That order needs about {1} SOL: {2} SOL for the ORN, and a deposit and fees, most of which come back.',
  "Couldn't read this wallet's balance just now. Try again in a moment.",
  // ai.rs: in Settings
  "Orien Wallet doesn't know that app.",
  "Orien Wallet couldn't save that. Try again.",
  // ai/connect.rs: an AI app's own settings file couldn't be changed
  "Orien couldn't tell where it is on this computer.",
  "Orien couldn't find your home folder.",
  "Orien couldn't find {0} on this computer.",
  "Orien couldn't read {0}'s settings file, so nothing was changed. {1}",
  "Orien couldn't change {0}'s settings file. {1}",
  '{0} keeps saving its settings file. Close {0}, then try again.',
  'Use the line under Another app instead.',
  'Remove "orien" in that app\'s own settings.',
  // alerts/stops.rs, and the bell: a validator the person staked behind stopped
  '{0} is no longer a validator. Your ORN behind it has stopped earning. Unstake it to stake elsewhere.',
  '{0} has been down for a day. Your ORN behind it has stopped earning. Unstake it to stake elsewhere.',
  'A validator you staked behind has left. Your ORN there has stopped earning. Unstake it to stake elsewhere.',
  'A validator you staked behind has been down for a day. Your ORN there has stopped earning. Unstake it to stake elsewhere.',
] as const;

type Labels = Pack['labels'];
type Pattern = { template: Label; slots: number[]; regex: RegExp; literal: number };

const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Each template as a pattern, the most specific (most fixed words) first. */
const patterns: Pattern[] = engineTexts
  .filter(template => /\{\d+\}/.test(template))
  .map(template => {
    const slots: number[] = [];
    const source = template.split(/(\{\d+\})/).map(part => {
      const slot = /^\{(\d+)\}$/.exec(part);
      if (!slot) return escape(part);
      slots.push(Number(slot[1]));
      return '(.+?)';
    }).join('');
    return { template, slots, regex: new RegExp('^' + source + '$', 's'), literal: template.replace(/\{\d+\}/g, '').length };
  })
  .sort((a, b) => b.literal - a.literal);

/** How a sentence ends in the language of `text`. */
const stop = (text: string) => /[\u0900-\u097f]/.test(text) ? '।' : /[\u3040-\u30ff\u4e00-\u9fff]/.test(text) ? '。' : '.';

function lookup(text: string, labels: Labels, depth: number): string | null {
  const exact = labels[text as Label];
  if (exact) return exact;
  if (depth > 3) return null;
  for (const { template, slots, regex } of patterns) {
    const found = regex.exec(text);
    if (!found) continue;
    const target = labels[template];
    if (!target) return null;
    const values: Record<number, string> = {};
    slots.forEach((slot, i) => { values[slot] = found[i + 1]!; });
    // A filled-in reason is itself engine text: translated too, or kept as it came.
    return target.replace(/\{(\d+)\}/g, (_, n) => {
      const value = values[Number(n)] ?? '';
      return lookup(value, labels, depth + 1) ?? value;
    });
  }
  // A reason the alerts capitalised and ended with a full stop.
  const inner = /^\p{Lu}.*\.$/su.test(text) ? text[0]!.toLowerCase() + text.slice(1, -1) : null;
  const said = inner && inner !== text ? lookup(inner, labels, depth + 1) : null;
  if (!said) return null;
  const capital = said[0]!.toLocaleUpperCase() + said.slice(1);
  return /[.。!?！？।]$/.test(capital) ? capital : capital + stop(capital);
}

/** What the engine said, in the person's language: the exact sentence, or
 *  its template with the amounts and names put back. Unknown text stays as it came. */
export function engineText(text: string | null | undefined, d: Pick<Display, 'pack'>): string {
  if (!text) return '';
  return lookup(text, d.pack.labels, 0) ?? text;
}

/** The engine's templates in the person's language, for the alerts the
 *  Rust side sends itself. */
export function engineTranslations(d: Display): Record<string, string> {
  const texts: Record<string, string> = {};
  for (const key of engineTexts) {
    const value = d.pack.labels[key];
    if (value) texts[key] = value;
  }
  return texts;
}
