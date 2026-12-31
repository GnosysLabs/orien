// The Live app owns this server. Never attach a wallet to an existing listener.
import { createServer } from 'vite';
import { tubeUpload } from './orientube-tus.mjs';
import config from '../src-tauri/tauri.conf.json' with { type: 'json' };

const port = Number(process.argv[2]);
// Match the environment used for the Live bundle's embedded fallback.
process.env.VITE_ORIEN_LIVE = 'true';
const csp = config.app.security.csp
  .replace('https://orien.network/embed/youtube/', 'https://www.youtube-nocookie.com/embed/')
  .replace('connect-src ', `connect-src 'self' ws://127.0.0.1:${port} `);
const server = await createServer({
  mode: 'desktop',
  plugins: [{
    name: 'orien-live',
    // After a restart of this server (an update with new texts restarts it), the open window waits for
    // it in a worker made from a blob, which the wallet's CSP refuses: the window then stayed on its
    // old code for good. Vite's other way, waiting in the page itself, is allowed.
    transform(code, id) {
      if (!id.split('?', 1)[0].endsWith('/vite/dist/client/client.mjs')) return;
      const waits = 'typeof SharedWorker === "undefined"';
      if (!code.includes(waits)) this.error('Vite reconnects another way now: check that Live still reloads after a restart (scripts/live.mjs).');
      return { code: code.replace(waits, 'true'), map: null };
    },
    configureServer(server) {
      // Vite hashes the HTML alone. A 304 omits the CSP, so WebKit can keep
      // an old frame-src or connect-src even after a Live rebuild.
      server.middlewares.use((req, _res, next) => {
        const path = req.url?.split('?', 1)[0];
        if (path === '/' || path === '/index.html') {
          delete req.headers['if-none-match'];
          delete req.headers['if-modified-since'];
        }
        next();
      });
      server.middlewares.use(tubeUpload(port));
    },
  }],
  logLevel: 'error',
  // The ordinary dev server scans the sample app. Keep its dependency cache separate.
  cacheDir: 'node_modules/.vite-desktop',
  optimizeDeps: { entries: ['src/desktop/main.ts'] },
  server: {
    host: '127.0.0.1',
    port,
    strictPort: true,
    cors: false,
    headers: { 'Content-Security-Policy': csp, 'Cross-Origin-Resource-Policy': 'same-origin' },
    watch: { ignored: ['**/src-tauri/**', '**/dist*/**'] },
  },
});

// The stdin pipe also closes if the app crashes or is force-quit.
process.stdin.once('end', async () => {
  await server.close();
  process.exit(0);
});
process.stdin.resume();
await server.listen();
process.stdout.write('ready\n');
