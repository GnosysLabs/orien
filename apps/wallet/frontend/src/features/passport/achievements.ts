import type { Person } from '../../services/community.ts';

// Ordered here because the network shuffles badges. Dates are absent from the public profile.
const designs = [
  ['verified', 'LINKED', 'WALLET', 'Linked wallet', 'Proved ownership of a linked wallet.', '#165f59',
    '<path d="M39 47H96V89H39ZM39 47L88 34V47M95 60H76V75H100V60Z"/><circle cx="83" cy="67" r="2"/><path d="M48 66L55 73L68 57" stroke-width="4"/>'],
  ['team', 'TEAM', 'ORIEN', 'Orien team', 'Part of the team building Orien.', '#994128',
    '<circle cx="70" cy="47" r="10"/><circle cx="44" cy="54" r="8"/><circle cx="96" cy="54" r="8"/><path d="M49 88Q49 63 70 63T91 88ZM30 81Q30 62 49 68M110 81Q110 62 91 68"/>'],
  ['early', 'FIRST LIGHT', 'MONTH ONE', 'Early member', 'Linked a wallet during Orien’s first month.', '#ad4821',
    '<path d="M41 75A29 29 0 0 1 99 75ZM33 82H107M51 90H89M70 26V36M34 39L43 48M106 39L97 48" stroke-width="4" fill="currentColor"/>'],
  ['collector', 'COLLECTOR', 'EDITION', 'Collector', 'Owns an Orien Collectable.', '#64468c',
    '<path d="M43 38H97V90H43ZM37 47H31V96H85M70 46L76 58L90 60L80 69L82 83L70 76L58 83L60 69L50 60L64 58Z"/>'],
  ['validator', 'VALIDATOR', 'NETWORK', 'Validator', 'Runs a validator on the Orien network.', '#275081',
    '<path d="M70 32L97 42V60Q97 81 70 96Q43 81 43 60V42ZM55 62L66 73L87 51" stroke-width="3.5"/>'],
  ['streak', 'MINING', '168 HOURS', 'Mining streak', 'Mined for 168 hours in a row.', '#8d352f',
    '<path d="M42 86L87 41M62 35Q86 27 102 61M95 86L51 41M77 35Q54 27 37 61" stroke-width="5"/><path d="M34 93H106"/>'],
  ['holder', 'HOLDER', '10K ORN', 'Holder', 'Holds at least 10,000 ORN across linked wallets.', '#8c5126',
    '<ellipse cx="70" cy="46" rx="31" ry="11"/><path d="M39 46V79C39 93 101 93 101 79V46M39 57C39 71 101 71 101 57M39 68C39 82 101 82 101 68"/>'],
  ['referrer', 'REFERRER', 'INVITE', 'Referrer', 'Invited a member who linked a wallet and mined.', '#1b6974',
    '<path d="M31 59L105 34L83 93L65 72L53 85V68ZM53 68L105 34L65 72M28 78H43M35 87H45"/>'],
  ['bughunter', 'BUG HUNTER', 'RESOLVED', 'Bug hunter', 'Reported an issue that was fixed.', '#4e4583',
    '<rect x="51" y="46" width="38" height="43" rx="17"/><path d="M60 47L55 35M80 47L85 35M51 62H89M70 63V89M51 56L38 46M50 68H33M51 78L39 88M89 56L102 46M90 68H107M89 78L101 88"/>'],
] as const;

export function achievements(person: Person) {
  const ids = new Set(person.badges);
  if (person.wallet_verified) ids.add('verified');
  const owned = designs.filter(([key]) => ids.has(key));
  return owned.map(([key, label, caption, title, story, ink, drawing], i) => {
    const columns = owned.length <= 4 ? 2 : 3;
    const width = columns === 2 ? 43 : 34;
    const row = Math.floor(i / columns);
    const inRow = Math.min(owned.length - row * columns, columns);
    const x = 50 - width / 2 + (i % columns - (inRow - 1) / 2) * (width - 3);
    const y = 12 + row * (columns === 2 ? 36 : 26) + (i % 2 ? 1.7 : 0);
    return { label, caption, title, story, ink, drawing, square: ['team','collector','streak','referrer'].includes(key),
      x, y, width, tilt: [-12, 9, -6, 8, -13, 10, 7, -6, 12][i]! };
  });
}
