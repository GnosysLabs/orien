import { readFileSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Plugin } from 'vite';
import type { Pack } from '../src/labels.ts';
import { readPacks } from './packs.ts';

const src = resolve(import.meta.dirname, '../src');
const icons = resolve(import.meta.dirname, '../node_modules/@lucide/svelte/dist/icons');
type Node = [string, Record<string, string>][];

/** Every Lucide icon's drawing, and the name each alias stands for. */
export function readIcons() {
  const drawings: Record<string, Node> = {}, aliases: Record<string, string> = {};
  for (const file of readdirSync(icons)) {
    if (!file.endsWith('.js') || file === 'index.js') continue;
    const name = file.slice(0, -'.js'.length);
    const real = /export \{ default \} from "\.\/(.+)\.svelte"/.exec(readFileSync(resolve(icons, file), 'utf8'))?.[1];
    const data = real && /export const __iconData = (\{.*\});/.exec(readFileSync(resolve(icons, real + '.svelte'), 'utf8'))?.[1];
    if (!data) throw new Error('No drawing for the Lucide icon ' + name);
    // JSON but for the keys' quotes, which Lucide writes too.
    const icon = JSON.parse(data) as { name: string; node: Node };
    drawings[icon.name] = icon.node;
    if (name !== icon.name) aliases[name] = icon.name;
  }
  return { drawings, aliases };
}

const once = 'const once = read => { let value; return () => value ??= read(); };\n';
const text = (value: unknown) => 'JSON.parse(' + JSON.stringify(JSON.stringify(value)) + ')';

/** The 1.x add-ons are one script, read whole each time the phone app starts.
 *  Its 15 languages and 2,000 crew icons go in as text, turned into objects
 *  only when one is used: as program text they were most of the work. */
export function lazy(): Plugin {
  const sources: Record<string, () => string> = {
    'virtual:v1-words': () => {
      const packs = readPacks();
      return once + 'export default {' + Object.entries(packs).map(([code, { name, ...pack }]: [string, Pack]) =>
        `${JSON.stringify(code)}: [${JSON.stringify(name)}, once(() => ${text(pack)})]`).join(',\n') + '};';
    },
    'virtual:v1-icons': () => {
      const { drawings, aliases } = readIcons();
      return once + `export const names = once(() => ${text([...Object.keys(drawings), ...Object.keys(aliases)].sort())});
export const drawings = once(() => ${text(drawings)});
export const aliases = once(() => ${text(aliases)});`;
    },
    'virtual:v1-icon-labels': () => {
      const labels = JSON.parse(readFileSync(resolve(src, 'features/crew/glyph-labels.json'), 'utf8')) as Record<string, unknown>;
      return once + 'export default Object.defineProperties({}, {' + Object.entries(labels).map(([code, words]) =>
        `${JSON.stringify(code)}: { enumerable: true, get: once(() => ${text(words)}) }`).join(',\n') + '});';
    },
  };
  return {
    name: 'orien-v1-lazy',
    enforce: 'pre',
    async resolveId(source, importer) {
      if (source in sources) return '\0' + source;
      if (!importer) return;
      if (source.endsWith('/glyphs.ts') && importer.includes('/features/crew/')) return resolve(src, 'v1/glyphs.ts');
      if (source.endsWith('/glyph-labels.json')) return '\0virtual:v1-icon-labels';
    },
    load(id) { if (id.startsWith('\0') && id.slice(1) in sources) return sources[id.slice(1)]!(); },
  };
}
