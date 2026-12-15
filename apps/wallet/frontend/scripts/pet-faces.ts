// The Market draws each Orien's face as its profile picture, for wallets
// that can't draw Oriens (1.x, the iPhone and Android apps), by running this
// app's own drawing code: orien.ts and outfits.ts, types stripped, in
// crates/market/src/pet_draw.js. Run this after changing either file:
//   node --experimental-strip-types scripts/pet-faces.ts
// It also writes pet_faces.json, faces drawn here that the Market's engine
// must draw the same. tests/pet-face.test.ts fails until both are current.
import { writeFileSync } from 'node:fs';
import { drawScript, faceCases, MARKET } from '../tests/pet-face-cases.ts';

writeFileSync(new URL('pet_draw.js', MARKET), drawScript());
writeFileSync(new URL('pet_faces.json', MARKET), JSON.stringify({ about: 'Made by apps/wallet/frontend/scripts/pet-faces.ts; the Market must draw the same.', cases: faceCases() }, null, 1) + '\n');
console.log('wrote pet_draw.js and pet_faces.json in', MARKET.pathname);
