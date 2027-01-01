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
    title: 'Collector', story: 'Owned an Orien Collectable.' },
  { key: 'team', label: 'TEAM', caption: 'ORIEN', ink: '#80411f',
    title: 'Orien team', story: 'Part of the team building Orien.' },
  { key: 'validator', label: 'VALIDATOR', caption: 'NETWORK', ink: '#234978',
    title: 'Validator', story: 'Ran a validator on the Orien network.' },
  { key: 'holder', label: 'HOLDER', caption: '10,000 ORN', ink: '#725413',
    title: 'Holder', story: 'Held at least 10,000 ORN across linked wallets.' },
] as const;

// Display order for the private Life on Orien register.
export const life = [
  { key: 'words', label: 'FIRST WORDS', caption: 'COMMUNITY', ink: '#026763', shape: 'round',
    title: 'First Words', story: 'Publish an original Community post and keep it visible for 24 hours. Replies and reposts don’t count.' },
  { key: 'reply', label: 'THE REPLY', caption: 'DIALOGUE', ink: '#ac4129', shape: 'oval',
    title: 'The Reply', story: 'Reply to another member’s original post and get a direct reply from the author. Both replies need to stay visible for 24 hours.' },
  { key: 'snapshot', label: 'SNAPSHOT', caption: 'PHOTOGRAPH', ink: '#344887', shape: 'scalloped',
    title: 'Through the Lens', story: 'Publish an original photo post in Community and keep it visible for 24 hours.' },
  { key: 'hatch', label: 'HATCH DAY', caption: 'ORIENVERSE', ink: '#925a0c', shape: 'oval',
    title: 'Hatch Day', story: 'Hatch your first Orien. Both active Oriens and those living at home count.' },
  { key: 'help', label: 'HELPING HAND', caption: 'VILLAGE', ink: '#25663c', shape: 'round',
    title: 'Helping Hand', story: 'Make a successful contribution to a village project in the Orienverse.' },
  { key: 'voice', label: 'HAVE YOUR SAY', caption: 'COMMUNITY', ink: '#65398a', shape: 'ticket',
    title: 'Have Your Say', story: 'Vote in another member’s Community poll. Your choice stays private.' },
  { key: 'spark', label: 'FIRST SPARK', caption: 'MINING', ink: '#9f4724', shape: 'hexagon',
    title: 'First Spark', story: 'Receive a mining reward at a settled checkpoint on a verified linked wallet.' },
  { key: 'together', label: 'ALL TOGETHER', caption: 'CREW', ink: '#1c4c76', shape: 'oval',
    title: 'All Together', story: 'Participate in a weekly Crew goal and earn credit for completing it.' },
  { key: 'film', label: 'TAKE ONE', caption: 'ORIENTUBE', ink: '#922740', shape: 'ticket',
    title: 'Take One', story: 'Publish an OrienTube video that stays ready and visible to members for 24 hours.' },
] as const;

const orienverse = ([
  { key: 'local', label: 'LOCAL', caption: '7 DAYS', ink: '#86511b', shape: 'scalloped',
    title: 'Local', story: 'Feed the same Orien on 7 different days. They don’t have to be consecutive.' },
  { key: 'regular', label: 'REGULAR', caption: '30 DAYS', ink: '#9e3a57', shape: 'scalloped',
    title: 'Regular', story: 'Feed the same Orien on 30 different days. A missed day won’t reset your progress.' },
  { key: 'legend', label: 'LEGEND', caption: '100 DAYS', ink: '#423583', shape: 'scalloped',
    title: 'Legend', story: 'Reach 100 days of feeding one Orien. Each Orien’s days count separately.' },
  { key: 'family', label: 'FAMILY TREE', caption: 'NESTING', ink: '#396130', shape: 'oval',
    title: 'Family Tree', story: 'Hatch an egg from nesting. The stamp marks the day the new Orien arrives.' },
  { key: 'builder', label: 'VILLAGE', caption: 'BUILDER', ink: '#146060', shape: 'round',
    title: 'Village Builder', story: 'Contribute to three different types of village project. Helping with the same type in another district counts only once.' },
  { key: 'split', label: 'THE SPLIT', caption: 'CH. I', ink: '#ab3923', shape: 'hexagon',
    title: 'The Split', story: 'Calm The Split in Back Through the Checkpoints, chapter 1, stage 10.' },
  { key: 'rewind', label: 'THE REWIND', caption: 'CHAPTER II', ink: '#633a78', shape: 'round',
    title: 'The Rewind', story: 'Calm The Rewind in Back Through the Checkpoints, chapter 2, stage 10.' },
  { key: 'checkpoint', label: 'FIRST', caption: 'CHECKPOINT', ink: '#244779', shape: 'arch',
    title: 'The First Checkpoint', story: 'Finish Back Through the Checkpoints by calming The First Checkpoint in chapter 3, stage 10.' },
  { key: 'carnival', label: 'BIG TOP', caption: 'ARENA', ink: '#94293c', shape: 'ticket',
    title: 'Under the Big Top', story: 'Finish a Carnival Arena season with at least 10 ranked battles. Wins and losses count, defences don’t.' },
] as const).map(stamp => ({ ...stamp, series: 'orienverse' as const }));

const makers = ([
  { key: 'poll', label: 'LISTENING', caption: 'POST', ink: '#875215', shape: 'round',
    title: 'Listening Post', story: 'Run a Community poll. When it closes, at least five other members must have voted.' },
  { key: 'story', label: 'STORYTELLER', caption: '5 DAYS', ink: '#972845', shape: 'arch',
    title: 'Storyteller', story: 'Publish an original Community post on five different days (UTC). Keep each visible for 24 hours. Replies and reposts don’t count.' },
  { key: 'curator', label: 'THE CURATOR', caption: 'GALLERY', ink: '#156063', shape: 'scalloped',
    title: 'The Curator', story: 'Feature a Collectable you own on your profile.' },
  { key: 'clock', label: 'ROUND THE CLOCK', caption: '24 EPOCHS', ink: '#29497c', shape: 'round',
    title: 'Round the Clock', story: 'Earn mining rewards in 24 settled epochs after verifying your wallet. Gaps are fine.' },
  { key: 'vein', label: 'DEEP VEIN', caption: '30 DAYS', ink: '#a34223', shape: 'hexagon',
    title: 'Deep Vein', story: 'Earn mining rewards on 30 different UTC dates after verifying your wallet. Multiple rigs on one day count once.' },
  { key: 'seasons', label: 'FOUR SEASONS', caption: 'MINING', ink: '#376534', shape: 'round',
    title: 'Four Seasons', story: 'Earn mining rewards on verified wallets in four consecutive calendar quarters, measured in UTC.' },
  { key: 'knots', label: 'OLD HANDS', caption: '4 WEEKS', ink: '#663775', shape: 'oval',
    title: 'Old Hands', story: 'Qualify for a Crew goal in four different completed weeks. Changing Crews keeps your progress.' },
  { key: 'pennant', label: 'FULL HOUSE', caption: 'CREW', ink: '#a12939', shape: 'ticket',
    title: 'Full House', story: 'Personally qualify for three different goals with the same Crew in one week. The stamp arrives when the week settles.' },
  { key: 'anniversary', label: 'A YEAR HERE', caption: 'YEAR ONE', ink: '#156055', shape: 'round',
    title: 'A Year Here', story: 'Return to Orien on or after the first anniversary of the day you joined.' },
] as const).map(stamp => ({ ...stamp, series: 'makers' as const }));

const encounters = ([
  { key: 'signature', label: 'SIGNATURE', caption: 'MY SEAL', ink: '#974622', shape: 'arch',
    title: 'Signature', story: 'Choose My stamp, design your personal seal and save it. You can keep your country blank.' },
  { key: 'exchange', label: 'FIRST', caption: 'SWAP', ink: '#a13935', shape: 'scalloped',
    title: 'First Swap', story: 'Complete a stamp swap with another member. Either of you can send the request.' },
  { key: 'dedication', label: 'KIND WORDS', caption: 'DEDICATION', ink: '#633b78', shape: 'round',
    title: 'Kind Words', story: 'Receive a stamp with a personal note in a completed swap.' },
  { key: 'circle', label: 'SMALL CIRCLE', caption: '5 PEOPLE', ink: '#356438', shape: 'oval',
    title: 'Small Circle', story: 'Swap stamps with five different people. Each person counts once.' },
  { key: 'bottle', label: 'ACROSS', caption: 'THE WATER', ink: '#096263', shape: 'round',
    title: 'Across the Water', story: 'Collect stamps representing five different countries from five different people.' },
  { key: 'album', label: 'FULL ALBUM', caption: '25 PEOPLE', ink: '#985127', shape: 'ticket',
    title: 'Full Album', story: 'Swap stamps with 25 different people. Stamps without a country count too.' },
  { key: 'globe', label: 'AROUND', caption: 'THE WORLD', ink: '#27497f', shape: 'round',
    title: 'Around the World', story: 'Collect stamps representing 25 different countries from 25 different people.' },
  { key: 'friends', label: 'OLD FRIENDS', caption: '365 DAYS', ink: '#8f3652', shape: 'oval',
    title: 'Old Friends', story: 'Complete another swap with the same person at least 365 days after your first.' },
  { key: 'telescope', label: 'NIGHT SHIFT', caption: 'ORIENVERSE', ink: '#383886', shape: 'round',
    title: 'Night Shift', story: 'You found the hidden seal above a completed observatory during village night.' },
] as const).map(stamp => ({ ...stamp, series: 'encounters' as const }));

export type EncounterStamp = typeof encounters[number];
export type MakerStamp = typeof makers[number];
export type OrienverseStamp = typeof orienverse[number];
export type LifeAwards = Partial<Record<typeof life[number]['key'], number | null>>;
type LifeStamp = typeof life[number] & { earnedAt?: number | null };
export type IllustratedStamp = LifeStamp | OrienverseStamp | MakerStamp | EncounterStamp;
export type Achievement = typeof designs[number] | IllustratedStamp;

const catalogue: readonly Achievement[] = [...designs, ...life, ...orienverse, ...makers, ...encounters];
export const achievementLabels = catalogue.flatMap(({ title, story }) => [title, story]);
export const awardByKey = (key: string) => catalogue.find(s => s.key === key);

export function arrange<T>(stamps: readonly T[]) {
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

export function achievements(person: Person, granted = person.passportPages?.achievements) {
  // Older Market profiles have only the live badge list. A current Passport
  // response is authoritative, including an empty list after role removal.
  const ids = new Set(granted ?? person.badges);
  if (!granted && person.wallet_verified) ids.add('verified');
  return arrange(designs.filter(({ key }) => ids.has(key)));
}

export type OrienverseProgress = {
  awards: Partial<Record<OrienverseStamp['key'], number | null>>;
  fedDays: number; projects: number; chapters: [number, number, number]; battles: number;
};

export type MakerProgress = {
  awards: Partial<Record<MakerStamp['key'], number | null>>;
  epochs: number; days: number; quarters: number; weeks: number; goals: number;
};

export type DiscoveryProgress = {
  awards: Partial<Record<EncounterStamp['key'], number | null>>;
  people: number; countries: number;
};

export type RegisterEntry = (LifeStamp | OrienverseStamp | MakerStamp | EncounterStamp) & {
  index: number; earnedAt: number | null | undefined; progress?: string; hidden?: boolean;
};

// Missing keys are unearned. A null timestamp is a confirmed historical award.
function register(title: string, loaded: boolean, entries: RegisterEntry[]) {
  const stamps = arrange(entries.filter(item => item.earnedAt !== undefined));
  return { title, loaded, entries, stamps, tally: loaded ? stamps.length + ' / ' + entries.length : '…' };
}

export function lifeRegister(awards?: LifeAwards) {
  return register('Life on Orien', !!awards,
    life.map((stamp, index) => ({ ...stamp, index, earnedAt: awards?.[stamp.key] })));
}

// The register uses translated units. Dates on the stamp artwork keep the original postmark.
export type ProgressText = (value: number, goal: number, unit: string) => string;
const english: ProgressText = (value, goal, unit) => value + ' / ' + goal + ' ' + unit.toLowerCase();

export function orienverseRegister(data?: OrienverseProgress | Pick<OrienverseProgress, 'awards'>, progressText = english) {
  const progress: Partial<Record<OrienverseStamp['key'], string>> = data && 'fedDays' in data ? {
    local: progressText(data.fedDays, 7, 'Days'),
    regular: progressText(data.fedDays, 30, 'Days'),
    legend: progressText(data.fedDays, 100, 'Days'),
    builder: progressText(data.projects, 3, 'Types'),
    split: progressText(data.chapters[0], 10, 'Stages'),
    rewind: progressText(data.chapters[1], 10, 'Stages'),
    checkpoint: progressText(data.chapters[2], 10, 'Stages'),
    carnival: data.battles >= 10 ? 'Season end' : progressText(data.battles, 10, 'Battles'),
  } : {};
  return register('Orienverse', !!data, orienverse.map((stamp, index) => ({
    ...stamp, index, earnedAt: data?.awards[stamp.key], progress: progress[stamp.key],
  })));
}

export function makerRegister(data?: MakerProgress | Pick<MakerProgress, 'awards'>, joined?: number, progressText = english, available = (day: number) => 'From ' + stampDay(day)) {
  const progress: Partial<Record<MakerStamp['key'], string>> = data && 'epochs' in data ? {
    clock: progressText(data.epochs, 24, 'Epochs'),
    vein: progressText(data.days, 30, 'Days'),
    seasons: progressText(data.quarters, 4, 'Quarters'),
    knots: progressText(data.weeks, 4, 'Weeks'),
    pennant: progressText(data.goals, 3, 'Goals'),
  } : {};
  if (joined) {
    const first = new Date(joined * 1000);
    const month = first.getUTCMonth();
    first.setUTCFullYear(first.getUTCFullYear() + 1);
    // Match Market's 28 February anniversary for a leap-day account.
    if (first.getUTCMonth() !== month) first.setUTCDate(0);
    progress.anniversary = available(first.getTime() / 1000);
  }
  return register('Makers & Network', !!data, makers.map((stamp, index) => ({
    ...stamp, index, earnedAt: data?.awards[stamp.key], progress: progress[stamp.key],
  })));
}

export function discoveryRegister(data?: DiscoveryProgress | Pick<DiscoveryProgress, 'awards'>, progressText = english) {
  const progress: Partial<Record<EncounterStamp['key'], string>> = data && 'people' in data ? {
    circle: progressText(data.people, 5, 'People'),
    album: progressText(data.people, 25, 'People'),
    bottle: progressText(data.countries, 5, 'Countries'),
    globe: progressText(data.countries, 25, 'Countries'),
  } : {};
  return register('Encounters & Discoveries', !!data, encounters.map((stamp, index) => ({
    ...stamp, index, earnedAt: data?.awards[stamp.key], progress: progress[stamp.key],
    hidden: stamp.key === 'telescope' && data?.awards.telescope === undefined,
  })));
}

export const dateFormatter = (locale: string) => new Intl.DateTimeFormat(locale === 'en' ? 'en-GB' : locale, {
  day: '2-digit', month: 'short', year: 'numeric', timeZone: 'UTC'
});
const utcDay = dateFormatter('en');
export const stampDay = (seconds: number) => utcDay.format(seconds * 1000).toUpperCase();
