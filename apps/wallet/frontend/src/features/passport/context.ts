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

// Colour choices are a local preview for this session only.
export const covers = new SvelteMap<number, typeof bindings[number]>();
export const coverFor = (id: number) => covers.get(id) ?? bindings[0]!;
