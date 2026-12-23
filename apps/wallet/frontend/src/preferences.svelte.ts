import { createContext } from 'svelte';
import type { Label, Pack, Template } from './labels.ts';
import { filters, type Filter } from './features/activity/activity.ts';

declare const __ORIEN_PACKS__: Record<string, Pack>;
export const packs = __ORIEN_PACKS__;
export const themes = {
  obsidian: 'Obsidian', moonrise: 'Moonrise', 'san-francisco': 'San Francisco',
  alpenglow: 'Alpenglow', lagoon: 'Lagoon', nebula: 'Nebula', canopy: 'Canopy',
  gilded: 'Gilded', koi: 'Koi', mesa: 'Mesa', groove: 'Groove',
  sakura: 'Sakura', riviera: 'Riviera', citrus: 'Citrus', drift: 'Drift',
} as const;

/** How large the words in chats are, as a multiple of their usual size. */
export const chatSizes = [1, 1.2, 1.4, 1.7] as const;
export type ChatSize = typeof chatSizes[number];

export type Theme = keyof typeof themes;
export interface Preferences {
  language: string;
  theme: Theme;
  hidden: boolean;
  filter: Filter;
  collapsed: boolean;
  chatText: ChatSize;
}

export class Display {
  settings: Preferences = $state({ language: 'en', theme: 'obsidian', hidden: false, filter: 'All', collapsed: false, chatText: 1 });
  expanded = $state(false);

  constructor(initial: Partial<Omit<Preferences, 'theme'>> & { theme?: Theme | 'tokyo' }) {
    this.settings.hidden = initial.hidden === true;
    this.settings.collapsed = initial.collapsed === true;
    if (initial.chatText && chatSizes.includes(initial.chatText)) this.settings.chatText = initial.chatText;
    if (initial.language) this.settings.language = initial.language;
    const theme = initial.theme === 'tokyo' ? 'san-francisco' : initial.theme;
    if (theme && Object.prototype.hasOwnProperty.call(themes, theme)) this.settings.theme = theme;
    if (initial.filter && filters.includes(initial.filter)) this.settings.filter = initial.filter;
    if (!Object.prototype.hasOwnProperty.call(packs, this.settings.language)) this.settings.language = 'en';
  }

  get pack() {
    return packs[this.settings.language]!;
  }

  t = (key: Label) => this.pack.labels[key] ?? key;

  /** Text made at run time (a server's or a service's own words): translated
   *  when it is one of the labels, otherwise shown as it came. */
  tr = (text: string) => this.pack.labels[text as Label] ?? text;

  /** A Rays shop word from looks.ts: an item, its group, a tab or a slot. */
  lookName = (text: string) => this.pack.looks?.[text] ?? text;

  /** Sentences in a row: Chinese and Japanese put no space between them. */
  join = (...sentences: (string | false | undefined)[]) =>
    sentences.filter(Boolean).join(/^(zh|ja)/.test(this.settings.language) ? '' : ' ');

  format = (key: Template, ...values: (number | string | undefined)[]) =>
    this.t(key).replace(/\{(\d+)\}/g, (_, index) => {
      const value = values[Number(index)];
      return typeof value === 'number' ? value.toLocaleString(this.settings.language) : value ?? '—';
    });
}

export const [display, setDisplay] = createContext<Display>();
