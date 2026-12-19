// What an Orien remembers about you is one plain-text document it keeps
// rewriting as you chat: short headings ("About you", "Lately", in whatever
// language it writes), each with "- " points under it, blank lines between.

export type Remembered = { head?: string; lines: string[] };

const point = /^[-*•–](?:\s+|$)/;

/** The document in parts: a heading and its points. A short line that isn't
 *  a point is a heading; a long one shows as a line of its own, so a
 *  paragraph never turns into a heading. */
export function remembered(text: string): Remembered[] {
  const parts: Remembered[] = [];
  let part: Remembered | undefined;
  for (const raw of text.replace(/\r\n?/g, '\n').split('\n')) {
    const line = raw.trim();
    if (!line) { part = undefined; continue; }
    if (point.test(line)) {
      const body = line.replace(point, '').trim();
      if (!body) continue;
      if (!part) parts.push(part = { lines: [] });
      part.lines.push(body);
      continue;
    }
    const head = line.replace(/^#+\s*/, '').replace(/[:：]\s*$/, '').trim();
    if (!head) continue;
    if (Array.from(head).length <= 60) parts.push(part = { head, lines: [] });
    else {
      if (!part) parts.push(part = { lines: [] });
      part.lines.push(line);
    }
  }
  return parts;
}
