import { createContext } from 'svelte';

export const [useWalletSettings, provideWalletSettings] = createContext<() => void>();
