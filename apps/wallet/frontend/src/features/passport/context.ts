import type { Person } from '../../services/community.ts';
import { SvelteMap } from 'svelte/reactivity';
import { getContext, setContext } from 'svelte';

const key = Symbol('Live passport');
type Open = (member?: Person, exchange?: boolean) => void;

// Only the isolated Live host provides this. Shared screens elsewhere stay unchanged.
export function providePassport(open: Open) { setContext(key, open); }
export function passport() { return getContext<Open | undefined>(key); }

export const bindings = [
    { name: 'Midnight', color: '#162f48' }, { name: 'Bordeaux', color: '#642936' },
    { name: 'Evergreen', color: '#174539' }, { name: 'Onyx', color: '#28262c' },
  ];

// Keep an open profile in sync with a cover change made in the overlay.
export const covers = new SvelteMap<number, typeof bindings[number]>();
export const bindingFor = (name?: string) => bindings.find(b => b.name === name) ?? bindings[0]!;
export const coverFor = (id: number, name?: string) => covers.get(id) ?? bindingFor(name);
