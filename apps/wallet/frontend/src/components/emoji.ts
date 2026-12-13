import type { Label } from '../labels.ts';
import data from '../../../ui/vendor/emoji.js?raw';

type Item = [emoji: string, name: string, keywords: string];
export type Category = [id: string, items: Item[]];
export const sections: Record<string, Label> = {
  often: 'Frequently used', people: 'Smileys & People', nature: 'Animals & Nature', foods: 'Food & Drink',
  activity: 'Activity', places: 'Travel & Places', objects: 'Objects', symbols: 'Symbols', flags: 'Flags',
};

const key = 'orien.emoji.used';
function catalogue() {
  const categories = JSON.parse(data.slice(data.indexOf('[['), data.lastIndexOf(';'))) as Category[];
  const all = categories.flatMap(([, list]) => list);
  const lookup = new Map(all.map(item => [item[0], item]));
  return { categories, all, lookup };
}
let cached: ReturnType<typeof catalogue> | undefined;

// The feed and chat share the offline v1 catalogue and usage counts.
export function emojiPicker(quick: string[]) {
  const { categories, all, lookup } = cached ??= catalogue();
  let used: Record<string, number> = {};
  try { used = JSON.parse(localStorage.getItem(key) || '{}') || {}; } catch { /* Optional history. */ }
  const often = Object.keys(used).filter(emoji => used[emoji] && lookup.has(emoji))
    .sort((a, b) => used[b]! - used[a]!).slice(0, 18);
  const first = (often.length ? often : quick).map<Item>(e => lookup.get(e) ?? [e, e, '']);
  const groups: Category[] = [['often', first], ...categories];

  function search(query: string): Category[] {
    const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    return terms.length ? [['search', all.filter(([emoji,,words]) =>
      terms.every(q => emoji === q || words.includes(q)))]] : groups;
  }
  function remember(emoji: string) {
    used[emoji] = (used[emoji] ?? 0) + 1;
    try { localStorage.setItem(key, JSON.stringify(used)); } catch { /* Private browsing. */ }
  }
  return { groups, search, remember };
}
