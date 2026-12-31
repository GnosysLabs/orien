import type { Person } from '../../services/community.ts';
import { SvelteMap } from 'svelte/reactivity';
import { getContext, setContext } from 'svelte';
import type { StampActivity } from './activity.svelte.ts';

const key = Symbol('Live passport');
const activityKey = Symbol('Stamp activity');
export function stampActivity() { return getContext<StampActivity | undefined>(activityKey); }
type Open = (member?: Person, exchange?: boolean, stamp?: string) => void;

// The Live desktop and phone hosts opt in. Other screens keep their existing profile actions.
export function providePassport(open: Open, activity: StampActivity) {
  setContext(key, open);
  setContext(activityKey, activity);
}
export function passport() { return getContext<Open | undefined>(key); }

export const bindings = [
    { name: 'Midnight', color: '#162f48' }, { name: 'Bordeaux', color: '#642936' },
    { name: 'Evergreen', color: '#174539' }, { name: 'Onyx', color: '#28262c' },
  ];

// Keep an open profile in sync with a cover change made in the overlay.
export const covers = new SvelteMap<number, typeof bindings[number]>();
export const bindingFor = (name?: string) => bindings.find(b => b.name === name) ?? bindings[0]!;
export const coverFor = (id: number, name?: string) => covers.get(id) ?? bindingFor(name);
