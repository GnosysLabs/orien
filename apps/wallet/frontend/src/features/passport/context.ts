import { getContext, setContext } from 'svelte';

const key = Symbol('Live passport');
type Open = (visitor?: string, exchange?: boolean) => void;

// Only the isolated Live host provides this. Shared screens elsewhere stay unchanged.
export function providePassport(open: Open) { setContext(key, open); }
export function passport() { return getContext<Open | undefined>(key); }
