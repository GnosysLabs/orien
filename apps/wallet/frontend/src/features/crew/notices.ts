import type { CrewGoal } from '../../services/community.ts';
import type { Label } from '../../labels.ts';

export const goalText = {
  recruit: ['Welcome new members', 'Invite a newcomer who mines 10 qualifying hours or stakes 100 ORN for 72 hours within 7 days.'],
  together: ['Pool your hours', 'Share the work. Everyone’s mining hours add up.'],
  clock: ['Cover all 24 hours', 'Have someone mining each hour of one UTC day.'],
  full_house: ['Everyone counts', 'Get 80% of the crew active by mining or staking.'],
  stake_hold: ['Stay staked', 'Only stake kept on the same validator since Monday or since joining counts.'],
  stake_spread: ['Back multiple validators', 'A {0} split works. We count the stake your crew held all week.'],
  stake_more: ['Keep it going', 'Bring back 80% of last week’s active members, at least 3 people.'],
} satisfies Record<CrewGoal['goal'], [Label, Label]>;

export const grantNames: Label[] = [
  goalText.recruit[0], goalText.together[0], goalText.clock[0], goalText.full_house[0],
  goalText.stake_hold[0], goalText.stake_spread[0], goalText.stake_more[0],
  'Welcome three new members', 'Three newcomers returned',
];

// These lines are stored as English system messages by Market. Only parse
// system entries, never member text, and substitute names in a single pass.
type Translate = (key: Label) => string;
const notices: [RegExp, Label][] = [
  [/^(.+) started the crew “(.+)”$/, '{0} started the crew “{1}”'],
  [/^(.+) renamed the crew “(.+)”$/, '{0} renamed the crew “{1}”'],
  [/^(.+) joined, invited by (.+)$/, '{0} joined, invited by {1}'],
  [/^(.+) joined$/, '{0} joined'],
  [/^(.+) left$/, '{0} left'],
  [/^(.+) removed (.+)$/, '{0} removed {1}'],
  [/^(.+) is now a captain$/, '{0} is now a captain'],
  [/^(.+) is now public: anyone can find it and join$/, '{0} is public. Anyone can find it and join.'],
  [/^(.+) is now private: invite links only$/, '{0} is private. Invite links only.'],
  [/^🎉 (.+) qualified, invited by (.+)\. (\d+) newcomers this week$/, '🎉 {0} qualified via {1}. New this week · {2}'],
  [/^🎉 (.+) qualified\. (\d+) newcomers this week$/, '🎉 {0} qualified. New this week · {1}'],
  [/^🏅 Perfect participation! Every member mined or staked this week\.$/, '🏅 Perfect participation! Every member mined or staked this week.'],
  [/^🌱 Monthly milestone! The crew kept its extra stake through the end of the week\.$/, '🌱 Monthly milestone! The crew kept its extra stake through the end of the week.'],
];

const fill = (template: string, values: string[]) => template.replace(/\{(\d+)\}/g, (slot, n) => values[Number(n)] ?? slot);

export function crewNotice(body: string, t: Translate): string {
  for (const [pattern, key] of notices) {
    const match = pattern.exec(body);
    if (match) return fill(t(key), match.slice(1));
  }
  const level = /^🎉 (.+) reached Level (\d+): (\d+) seats(, and a crew tag|, and an animated banner)?$/.exec(body);
  if (level) {
    const perk = level[4] ? ' · ' + t(level[4].endsWith('tag') ? 'Crew tag' : 'Animated banner') : '';
    return fill(t('🎉 {0} reached Level {1} · {2} seats'), level.slice(1)) + perk;
  }
  const win = /^🏆 Goal met: (.+)\. Up to (\d+) Rays for eligible members(?: after the 3-day hold)?$/.exec(body);
  if (win) {
    const goal = grantNames.find(title => title === win[1]);
    if (goal) return fill(t('🏆 {0} · Up to {1} Rays per eligible member.'), [t(goal), win[2]!]);
  }
  return body;
}

export function crewWin(goal: string | null, rays: number | null, t: Translate) {
  const label = goal && Object.prototype.hasOwnProperty.call(goalText, goal) ? goalText[goal as CrewGoal['goal']][0] : 'Goal complete';
  return t(label) + (rays ? ' · ' + fill(t('{0} Rays each'), [String(rays)]) : '');
}
