declare module 'virtual:v1-words' {
  import type { Pack } from '../labels.ts';
  const words: Record<string, [name: string, read: () => Omit<Pack, 'name'>]>;
  export default words;
}
declare module 'virtual:v1-icons' {
  export const names: () => string[];
  export const drawings: () => Record<string, [string, Record<string, string>][]>;
  export const aliases: () => Record<string, string>;
}
