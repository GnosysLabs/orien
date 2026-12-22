import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import test from 'node:test';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { createServer } from 'vite';
import { styleOrder } from '../scripts/style-order.ts';

test('styles asked for before their component are the component\'s own, not its whole file', async () => {
  const root = resolve(import.meta.dirname, '..');
  const server = await createServer({
    root, configFile: false, logLevel: 'silent', plugins: [styleOrder(), svelte()],
    server: { middlewareMode: true, ws: false, watch: null }, optimizeDeps: { noDiscovery: true },
  });
  try {
    const style = await server.environments.client.transformRequest('/src/features/exchange/OrderBook.svelte?svelte&type=style&lang.css');
    assert.ok(style?.code.includes('section.svelte-'), 'scoped to its component');
    assert.ok(!style?.code.includes('<script'), 'no source in the CSS');
  } finally {
    await server.close();
  }
});
