import { readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { additionalLabels } from '../src/additions.ts';
import { labels, type Pack } from '../src/labels.ts';
import { lookWords } from '../src/features/looks/looks.ts';

const shared = resolve(import.meta.dirname, '../../ui/lang');
const desktop = resolve(import.meta.dirname, '../src/locales');

function slots(text: string) {
  return (text.match(/\{\d+\}/g) ?? []).sort().join();
}

// Import only the shared copy that applies to 2.0. The older UI matched
// patterns against rendered English. Here we look up the template directly
// so localized numbers, including narrow spaces, never affect the match.
export function readPacks(): Record<string, Pack> {
  const packs: Record<string, Pack> = {};
  for (const file of readdirSync(shared).filter(name => name.endsWith('.json'))) {
    const raw = JSON.parse(readFileSync(resolve(shared, file), 'utf8'));
    const { code, native } = raw._meta;
    const pattern = (source: string) => raw._patterns?.find(([key]: string[]) => key === source)?.[1];
    const strings: Pack['labels'] = {};
    // The Rays shop's items, groups, tabs and slots, from their own file per language.
    const looks: Record<string, string> = {};
    if (code !== 'en') {
      const words = JSON.parse(readFileSync(resolve(desktop, 'looks', file), 'utf8'));
      for (const word of lookWords) {
        if (typeof words[word] !== 'string' || !words[word].trim()) throw new Error(`Missing ${code} shop word for "${word}"`);
        looks[word] = words[word];
      }
    }
    if (code !== 'en') {
      const guide = raw._guides;
      const dictionary = {
        ...additionalLabels(code),
        ...raw,
        '{0} ORN of this starts earning next hour.': pattern('^(.+) ORN of this starts earning next hour\\.$'),
        'New validator: {0} of {1} hourly checkpoints done.': pattern('^New validator: (\\d+) of (\\d+) hourly checkpoints done\\.$'),
        'Missed {0} of its last {1} checkpoints.': pattern('^Missed (\\d+) of its last (\\d+) checkpoints\\.$'),
        'in about {0} days': pattern('^in about (\\d+) days?$'),
        'in about {0} hours': pattern('^in about (\\d+) hours?$'),
        'About {0} days': pattern('^About (\\d+) days?$'),
        'About {0} hours': pattern('^About (\\d+) hours?$'),
        'Its commission rises to {0}% in about {1} days': pattern('^Its commission rises to ([0-9.,]+)% in about (\\d+) days?$'),
        'Its commission rises to {0}% in about {1} hours': pattern('^Its commission rises to ([0-9.,]+)% in about (\\d+) hours?$'),
        'Rises to {0}% in about {1} days': pattern('^Rises to ([0-9.,]+)% in about (\\d+) days?$'),
        'Rises to {0}% in about {1} hours': pattern('^Rises to ([0-9.,]+)% in about (\\d+) hours?$'),
        'They return to your balance in about {0} days': pattern('^They return to your balance in about (\\d+) days?$'),
        'They return to your balance in about {0} hours': pattern('^They return to your balance in about (\\d+) hours?$'),
        '{0} ORN staked': pattern('^([0-9.,]+) ORN staked$'),
        '{0} ORN on their way back': pattern('^([0-9.,]+) ORN on their way back$'),
        'Commission set to {0}%': pattern('^Commission set to ([0-9.,]+)%$'),
        'Run by {0}': pattern('^Run by (.+)$'),
        'The least you can stake is {0} ORN.': pattern('^The least you can stake is ([0-9.,]+) ORN\\.$'),
        'Enter a commission from 0 to {0}.': pattern('^Enter a commission from 0 to (\\d+)\\.$'),
        'Only {0} ORN fits.': pattern('^Only ([0-9.,]+) ORN fits\\.$'),
        'The last checkpoint shows {0} behind that validator. Coins staked since then can be released after the next one.': pattern('^The last checkpoint shows ([0-9.,]+) behind that validator\\. Coins staked since then can be released after the next one\\.$'),
        'That is more than this wallet holds once the fee of {0} is added. It holds {1}.': pattern('^That is more than this wallet holds once the fee of ([0-9.,]+) is added\\. It holds ([0-9.,]+)\\.$'),
        'This wallet needs {0} ORN for the fee, and holds {1}.': pattern('^This wallet needs ([0-9.,]+) ORN for the fee, and holds ([0-9.,]+)\\.$'),
        '{0} ORN available': pattern('^([0-9.,]+) ORN available$'),
        'From {0}': pattern('^From (.+)$'),
        'You got {0} ORN': pattern('^You got ([0-9.,]+) ORN$'),
        '{0} red envelopes to open': pattern('^([0-9]+) red envelopes to open$'),
        'What’s happening?': raw["What's happening?"],
        'Add contact': raw['Add a contact'],
        'Check for updates': raw['Check for Updates'],
        'About one try in {0} makes a share.': pattern('^About one try in ([0-9,]+) makes a share\\.$'),
        '{0} / {1} mining hours': pattern('^(\\d+) / (\\d+) mining hours$'),
        'Under <b>To</b>, type a name or address, pick someone under <b>Recents</b>, or click <b>Paste</b>.': guide.send.steps[1],
        'Type the amount, or click <b>Max</b> to send all you can after the fee.': guide.send.steps[2],
        'Set the <b>Processor</b> slider, or click <b>Benchmark</b> to find your computer’s sweet spot.': guide.mine.steps[1],
        'Click <b>Start mining</b>. Each hour you earn a share of the new ORN.': guide.mine.steps[2],
        'Sign in to Orien Network. Every computer running Orien Wallet and signed in to the same account joins the list by itself.': guide.rigs.steps[0],
        'In <b>Your rigs</b>, click <b>Add a rig</b>. It shows your pairing code and the command to run.': guide['rig-add'].steps[0],
        'Under a post you like, click <b>Tip</b>.': guide.tip.steps[1],
        'Chat with everyone': guide.chat.title,
        'Anyone can read along. To write, reply or react, sign in and link a wallet.': guide.chat.steps[1],
        'Everything in the group chat is public. Be kind.': guide.chat.note,
        'Look up the network': guide.explorer.title,
        'The figures at the top show the network right now: ORN released, the next checkpoint, miners and hashrate.': guide.explorer.steps[1],
        'Below them, click <b>Checkpoints</b>, <b>Top wallets</b> or <b>Validators</b>, and click any row to open it.': guide.explorer.steps[2],
        'To find something, type an address, a name or a checkpoint number in the search box.': guide.explorer.steps[3],
        ...JSON.parse(readFileSync(resolve(desktop, file), 'utf8')),
        ...JSON.parse(readFileSync(resolve(desktop, 'passport', file), 'utf8')),
      };
      for (const key of labels) {
        const value = dictionary[key];
        if (typeof value !== 'string' || !value.trim() || slots(key) !== slots(value)) {
          throw new Error(`Missing or invalid ${code} translation for "${key}"`);
        }
        strings[key] = value;
      }
    }
    packs[code] = { name: native, labels: strings, looks, behind: pattern('^Behind (.+)$') ?? 'Behind {0}' };
  }
  return packs;
}
