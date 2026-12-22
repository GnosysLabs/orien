declare module 'virtual:orien-packs' {
  export const names: Record<string, string>;
  export const load: Record<string, () => Promise<{ default: import('../labels.ts').Pack }>>;
}
