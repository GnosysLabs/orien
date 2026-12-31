import type { Person } from '../../services/community.ts';

// Keep a stable page order even when the network shuffles the badge list.
// Public profiles don't expose award dates, so the lower inscription describes the award.
const designs = [
  { key: 'early', label: 'FIRST LIGHT', caption: 'MONTH ONE', ink: '#9c411f',
    title: 'Early member', story: 'Linked a wallet during Orien’s first month.' },
  { key: 'bughunter', label: 'BUG HUNTER', caption: 'RESOLVED', ink: '#1a6157',
    title: 'Bug hunter', story: 'Reported an issue that was fixed.' },
  { key: 'streak', label: 'MINING', caption: '168 HOURS', ink: '#384c81',
    title: 'Mining streak', story: 'Mined for 168 hours in a row.' },
  { key: 'verified', label: 'LINKED', caption: 'WALLET', ink: '#22577a',
    title: 'Linked wallet', story: 'Proved ownership of a linked wallet.' },
  { key: 'referrer', label: 'REFERRER', caption: 'INVITATION', ink: '#993f39',
    title: 'Referrer', story: 'Invited a member who linked a wallet and met the mining requirement.' },
  { key: 'collector', label: 'COLLECTOR', caption: 'COLLECTION', ink: '#76447e',
    title: 'Collector', story: 'Owns an Orien Collectable.' },
  { key: 'team', label: 'TEAM', caption: 'ORIEN', ink: '#80411f',
    title: 'Orien team', story: 'Part of the team building Orien.' },
  { key: 'validator', label: 'VALIDATOR', caption: 'NETWORK', ink: '#234978',
    title: 'Validator', story: 'Runs a validator on the Orien network.' },
  { key: 'holder', label: 'HOLDER', caption: '10,000 ORN', ink: '#725413',
    title: 'Holder', story: 'Holds at least 10,000 ORN across linked wallets.' },
] as const;

export type Achievement = typeof designs[number];

function arrange(stamps: readonly Achievement[]) {
  const columns = stamps.length <= 4 ? 2 : 3;
  const width = columns === 2 ? 43 : 34;
  return stamps.map((stamp, i) => {
    const row = Math.floor(i / columns);
    const inRow = Math.min(stamps.length - row * columns, columns);
    const x = 50 - width / 2 + (i % columns - (inRow - 1) / 2) * (width - 3);
    // Stagger whole columns together so touching borders don't cross the lettering.
    const y = columns === 2 ? 12 + row * 36 + (i % 2) * 1.7
      : 9.4 + row * 27.6 + [0, .9, .3][i % columns]!;
    return { ...stamp, x, y, width, tilt: [-10, 8, -5, 7, -11, 6, -7, 9, -5][i]! };
  });
}

export const catalogue = arrange(designs);

export function achievements(person: Person) {
  const ids = new Set(person.badges);
  if (person.wallet_verified) ids.add('verified');
  return arrange(designs.filter(({ key }) => ids.has(key)));
}
