import type { Display } from '../../preferences.svelte.ts';
import type { Raise } from '../../services/staking.ts';
import { labels, type Template } from '../../labels.ts';

// Translate the whole sentence, including the unit. Some languages put
// the wait before the new rate. Keep the existing two-day threshold.
export function stakingTime(t: Display['t'], format: Display['format']) {
  const days = (hours: number) => Math.round(hours / 24);
  return {
    when: (hours: number) => hours <= 1 ? t('in about an hour') : hours < 48
      ? format('in about {0} hours', hours) : format('in about {0} days', days(hours)),
    long: (hours: number) => hours <= 1 ? t('About an hour') : hours < 48
      ? format('About {0} hours', hours) : format('About {0} days', days(hours)),
    returned: (hours: number) => hours <= 1 ? t('They return to your balance in about an hour') : hours < 48
      ? format('They return to your balance in about {0} hours', hours)
      : format('They return to your balance in about {0} days', days(hours)),
    rise: ({ hours, percent }: Raise, card = false) => {
      if (hours <= 1) return format(card ? 'Its commission rises to {0}% in about an hour' : 'Rises to {0}% in about an hour', percent);
      return hours < 48
        ? format(card ? 'Its commission rises to {0}% in about {1} hours' : 'Rises to {0}% in about {1} hours', percent, hours)
        : format(card ? 'Its commission rises to {0}% in about {1} days' : 'Rises to {0}% in about {1} days', percent, days(hours));
    },
  };
}

// Native checks and Orien Network's validator diagnostics arrive as sentences.
// Only substitute captured data, keeping exact values and unknown messages.
const diagnostics: [RegExp, Template][] = [
  [/^The most you can stake here is ([0-9.,]+) ORN\. Past that this validator can't earn more, so everyone behind it gets less\.$/,
    "The most you can stake here is {0} ORN. Past that this validator can't earn more, so everyone behind it gets less."],
  [/^The last checkpoint shows ([0-9.,]+) behind that validator\. Coins staked since then can be released after the next one\.$/,
    'The last checkpoint shows {0} behind that validator. Coins staked since then can be released after the next one.'],
  [/^That is more than this wallet holds once the fee of ([0-9.,]+) is added\. It holds ([0-9.,]+)\.$/,
    'That is more than this wallet holds once the fee of {0} is added. It holds {1}.'],
  [/^This wallet needs ([0-9.,]+) ORN for the fee, and holds ([0-9.,]+)\.$/, 'This wallet needs {0} ORN for the fee, and holds {1}.'],
  [/^The least you can stake is ([0-9.,]+) ORN\.$/, 'The least you can stake is {0} ORN.'],
  [/^Wallets can't reach this validator at (\S+)\. Open that port to the internet, or check the firewall\.$/,
    'Check the port and firewall for {0}.'],
  [/^(\d+) of (\d+) miners \((\d+)% of the mining\) could not reach this validator at (\S+) this hour\. Open that port to everyone, and allow enough connections for all of them\.$/,
    '{0} of {1} miners ({2}% of the mining) could not reach {3} this hour. Open that port to everyone, and allow enough connections for all of them.'],
  [/^Miners in (\d+) of (\d+) reports could not reach this validator at (\S+) this hour\. Open that port to everyone, and allow enough connections for all of them\.$/,
    'Miners in {0} of {1} reports could not reach {2} this hour. Open that port to everyone, and allow enough connections for all of them.'],
  [/^New: it has been a validator for (\d+) checkpoint\(s\)\. It needs (\d+) to show it keeps up\.$/,
    'New validator. It has served at {0} of the {1} checkpoints needed to assess reliability.'],
  [/^Agreed on only (\d+) of its last (\d+) checkpoints\. It is often offline or behind\.$/,
    'It agreed on {0} of the last {1} checkpoints. It is often offline or behind.'],
  [/^It runs release (\S+); the newest is (\S+)\. Update it with `orien update`\.$/,
    'It runs {0}. The latest version is {1}. Run orien update.'],
  [/^Its own stake is ([0-9.,]+) ORN, under the ([0-9.,]+) ORN a validator needs\. Coins behind it would earn nothing\.$/,
    'Its own stake is {0} ORN. A validator needs {1} ORN to earn rewards.'],
  [/^Full: coins behind it count up to (\d+) times its own stake, and it is there\. More would not count or earn\.$/,
    'It has reached the limit of {0} times its own stake.'],
  [/^Its operator has not set a commission, so it would take the most allowed, ([0-9.,]+)%\. Set one in Orien Wallet, under Staking, or with `orien commission`\. It shows here after the next checkpoint\.$/,
    'The maximum rate of {0}% applies. Set a rate under Staking or with orien commission. It will appear after the next checkpoint.'],
  [/^Its commission rises from ([0-9.,]+)% to ([0-9.,]+)% with epoch (\d+)\. Staking opens again once it has\.$/,
    'The rate rises from {0}% to {1}% at epoch {2}. Staking resumes then.'],
];

/** Says that a validator can't pay in full on what is about to go behind it. */
export function crowdedMessage(crowded: { full: true } | { full: false; room: string }, t: Display['t'], format: Display['format']) {
  return crowded.full ? t('It already earns the most it can. More ORN behind it only lowers what everyone there earns.')
    : format("The most you can stake here is {0} ORN. Past that this validator can't earn more, so everyone behind it gets less.", crowded.room);
}

export function stakingMessage(text: string, t: Display['t'], format: Display['format']) {
  switch (text) {
    case 'It runs a release from before staking behind validators. Update it with `orien update`.':
      return t('This version predates staking. Run orien update.');
    case "It is not one of this hour's validators, so coins behind it would earn nothing.":
      return t("It isn't one of this hour's validators, so ORN behind it would earn nothing.");
    case "Nobody has put a name to it. Its operator verifies the validator's wallet in Orien Wallet, and their profile shows here.":
      return t('Link this wallet to your profile first. That shows the validator is yours.');
    case "Full: a validator earns on at most an eighth of the vote, and it is there. More behind it won't earn more, and lowers what everyone behind it earns.":
      return t('A validator can earn on at most an eighth of the vote, and this one is there.');
    case 'Whether its operator has set a commission could not be read just now.':
      return t('The commission status is temporarily unavailable.');
  }
  const label = labels.find(key => key === text);
  if (label) return t(label);
  for (const [pattern, template] of diagnostics) {
    const match = pattern.exec(text);
    if (match) return format(template, ...match.slice(1));
  }
  return text;
}
