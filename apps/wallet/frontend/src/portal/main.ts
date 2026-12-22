import { packs } from './packs.svelte.ts';
import { mount } from 'svelte';
import words from '../../../../../crates/net/src/words.txt?raw';
import { learn } from './guard.ts';
import { saved } from './start.ts';
import Portal from './Portal.svelte';

learn(words);
// The page opens in the person's language at once, instead of changing under them.
await Promise.race([packs[saved().language ?? 'en']?.ready(), new Promise(done => setTimeout(done, 4000))]);
mount(Portal, { target: document.getElementById('portal')! });
