import labels from './glyph-labels.json' with { type: 'json' };

// Lucide aliases remain stable on the wire. A full name wins over a sequence
// of keywords so compound names such as "paw-print" read naturally.
const dictionaries: Record<string, Record<string, string>> = labels;
const words = (name: string) => name.replaceAll('-', ' ').replace(/^./, first => first.toUpperCase());
export function glyphLabel(name: string, language: string): string {
  const dictionary = dictionaries[language];
  if (!dictionary) return words(name);
  return dictionary[name] ?? name.split('-').map(token => dictionary[token] ?? words(token)).join(' · ');
}

function fold(text: string) {
  return text.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '')
    .replaceAll('œ', 'oe').replaceAll('ı', 'i').replaceAll('đ', 'd').replace(/[\s·-]+/g, ' ').trim();
}

export function glyphMatches(names: readonly string[], term: string, language: string, limit: number) {
  const q = fold(term);
  if (!q) return [];
  const rank = (text: string) => text === q ? 0 : text.split(' ').includes(q) ? 1 : text.startsWith(q) ? 2 : text.includes(q) ? 3 : 9;
  return names.map(name => {
    const score = Math.min(rank(fold(name)), rank(fold(glyphLabel(name, language))));
    return { name, score };
  }).filter(({ score }) => score < 9)
    .sort((a, b) => a.score - b.score || a.name.length - b.name.length || a.name.localeCompare(b.name))
    .slice(0, limit).map(({ name }) => name);
}
