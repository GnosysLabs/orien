// Only the local Live server uses this fallback. Keep video bytes on the path
// from the creator's Mac to Bunny, without forwarding Wallet cookies or URLs.
import { request } from 'node:https';

const fields = ['tus-resumable', 'authorizationsignature', 'authorizationexpire',
  'videoid', 'libraryid', 'upload-length', 'upload-metadata', 'upload-offset'];
const route = '/__orien/tus';

export function tubeUpload(port) {
  const host = '127.0.0.1:' + port;
  return (req, res, next) => {
    if (req.url !== route) return next();
    const h = req.headers;
    function end(code) {
      res.writeHead(code, { 'Cache-Control': 'no-store' });
      res.end();
    }
    if (h.host !== host || (h.origin && h.origin !== 'http://' + host)
      || (h['sec-fetch-site'] && h['sec-fetch-site'] !== 'same-origin')) return end(403);
    // A custom header requires a preflight from other origins. Never accept
    // a destination host, redirect, or a path outside the TUS upload service.
    const path = h['x-orien-tus-path'];
    const start = req.method === 'POST' && path === '/tusupload';
    const chunk = req.method === 'PATCH';
    if (!start && (!(chunk || req.method === 'HEAD') || typeof path !== 'string'
      || !/^\/tusupload\/[a-zA-Z0-9_-]+$/.test(path))) return end(400);
    const size = Number(h['content-length'] ?? 0);
    if (h['transfer-encoding'] || !Number.isSafeInteger(size) || size < 0
      || size > (chunk ? 8 * 1024 * 1024 : 0)) return end(413);
    if (!h.authorizationsignature || !h.videoid || !h.libraryid || !h.authorizationexpire) return end(400);
    const headers = Object.fromEntries(fields.filter(key => h[key]).map(key => [key, h[key]]));
    if (chunk) headers['content-type'] = 'application/offset+octet-stream';
    if (req.method !== 'HEAD') headers['content-length'] = String(size);
    const upload = request({ hostname: 'video.bunnycdn.com', path, method: req.method, headers }, upstream => {
      for (const key of ['location', 'upload-offset']) {
        if (upstream.headers[key]) res.setHeader(key, upstream.headers[key]);
      }
      upstream.resume();
      end(upstream.statusCode);
    });
    upload.setTimeout(90000, () => upload.destroy());
    upload.on('error', () => { if (!res.headersSent && !res.destroyed) end(502); });
    res.on('close', () => { if (!res.writableEnded) upload.destroy(); });
    req.pipe(upload);
  };
}
