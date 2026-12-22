import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { uploadVideo } from '../src/features/orientube/upload.ts'
import { middle } from '../src/features/orientube/poster.ts'
import type { Display } from '../src/preferences.svelte.ts'
import { age, duration, findVideo, playerUrl, recommended, sharedVideo, videoLink, views } from '../src/features/orientube/share.ts'

const english: Pick<Display, 't' | 'format' | 'settings'> = { t: key => key, format: (key, ...values) => key.replace('{0}', String(values[0])),
  settings: { language: 'en' } as Display['settings'] }
const german: typeof english = { ...english, settings: { language: 'de' } as Display['settings'] }
const ticket = { id: 'guid', library: 123, signature: 'scoped-ticket', expires: 1800000000 }
const small = new File(['test'], 'test.mp4', { type: 'video/mp4' })
const location = '/tusupload/example'
const started = () => new Response(null, { status: 201, headers: { Location: location } })
const acknowledged = (n: number) => new Response(null, { status: 204, headers: { 'Upload-Offset': String(n) } })

test('direct upload sends UTF-8 metadata and confirms each chunk with Bunny', async t => {
  const size = 8 * 1024 * 1024
  const file = new File([new Uint8Array(size + 10)], 'video.mp4', { type: 'video/mp4' })
  const calls: string[] = []
  const progress: number[] = []
  t.mock.method(globalThis, 'fetch', async (url: string, init: any) => {
    assert.equal(new URL(url).origin, 'https://video.bunnycdn.com')
    assert.equal(init.credentials, 'omit')
    assert.equal(init.redirect, 'error')
    assert.equal(init.headers.AuthorizationSignature, ticket.signature)
    assert.equal(init.headers.VideoId, ticket.id)
    calls.push(init.method)
    if (init.method === 'POST') {
      assert.equal(init.headers['Upload-Length'], String(file.size))
      assert.equal(init.headers['Upload-Metadata'], 'filetype dmlkZW8vbXA0,title ' + Buffer.from('你好').toString('base64'))
      return started()
    }
    const offset = Number(init.headers['Upload-Offset'])
    assert.equal(init.body.size, offset === 0 ? size : 10)
    return acknowledged(offset + init.body.size)
  })
  await uploadVideo(file, '你好', ticket, new AbortController().signal, n => progress.push(n))
  assert.deepEqual(calls, ['POST','PATCH','PATCH'])
  assert.deepEqual(progress, [99,100])
})

test('lost acknowledgement checks the server position before sending any more data', async t => {
  const calls: string[] = []
  t.mock.method(globalThis, 'fetch', async (_: string, init: any) => {
    calls.push(init.method)
    if (init.method === 'POST') return started()
    if (init.method === 'PATCH') throw Error('network failure')
    return acknowledged(small.size)
  })
  await uploadVideo(small, 'Title', ticket, new AbortController().signal, () => {})
  assert.deepEqual(calls, ['POST','PATCH','HEAD'])
})

test('an upload Bunny cannot be reached for goes through orien.network, all of it', async t => {
  const calls: string[] = []
  t.mock.method(globalThis, 'fetch', async (url: URL, init: any) => {
    calls.push(init.method + ' ' + url)
    if (url.origin === 'https://video.bunnycdn.com') throw new TypeError('Failed to fetch')
    assert.equal(init.headers.AuthorizationSignature, ticket.signature)
    assert.equal(init.redirect, 'error')
    return init.method === 'POST' ? started() : acknowledged(small.size)
  })
  await uploadVideo(small, 'Title', ticket, new AbortController().signal, () => {})
  const relay = 'https://orien.network/api/market/orientube/send'
  assert.deepEqual(calls, ['POST https://video.bunnycdn.com/tusupload', 'POST ' + relay, 'PATCH ' + relay + '/example'])
})

test('an address that never answers is given up on, and stopping the upload stays a stop', async t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const silent = (init: any) => new Promise<Response>((_, fail) =>
    init.signal.addEventListener('abort', () => fail(new DOMException('Aborted', 'AbortError'))))
  const hosts: string[] = []
  t.mock.method(globalThis, 'fetch', (url: URL, init: any) => {
    hosts.push(url.host)
    if (url.host === 'video.bunnycdn.com') return silent(init)
    return Promise.resolve(init.method === 'POST' ? started() : acknowledged(small.size))
  })
  const sent = uploadVideo(small, 'Title', ticket, new AbortController().signal, () => {})
  t.mock.timers.tick(12_000)
  await sent
  assert.deepEqual(hosts, ['video.bunnycdn.com', 'orien.network', 'orien.network'])
  hosts.length = 0
  const stop = new AbortController()
  const stopped = uploadVideo(small, 'Title', ticket, stop.signal, () => {})
  stop.abort()
  await assert.rejects(stopped, { name: 'AbortError' })
  assert.deepEqual(hosts, ['video.bunnycdn.com'])
})

test('refuse an unexpected upload host without forwarding credentials', async t => {
  const mock = t.mock.method(globalThis, 'fetch', async () => new Response(null, {status: 201, headers: { Location: 'https://example.org/p' }}))
  await assert.rejects(uploadVideo(small,'Title',ticket,new AbortController().signal,()=>{}), /destination/)
  assert.equal(mock.mock.callCount(), 1)
})

test('a partial acknowledgement cannot report success', async t => {
  t.mock.method(globalThis, 'fetch', async (_: string,init: any) => init.method === 'POST' ? started() : acknowledged(1))
  await assert.rejects(uploadVideo(small,'Title',ticket,new AbortController().signal,()=>{}), /confirm/)
})

test('a thumbnail keeps the middle of the picture at 16:9', () => {
  assert.deepEqual(middle(1920, 1080), { x: 0, y: 0, w: 1920, h: 1080 })
  assert.deepEqual(middle(1000, 1000), { x: 0, y: 218.75, w: 1000, h: 562.5 })
  assert.deepEqual(middle(3200, 900), { x: 800, y: 0, w: 1600, h: 900 })
})

const guid = '0f8fad5b-d9cb-469f-a165-70867728950e'
test('a shared video is an exact link on the last line, with the caption above it', () => {
  const url = videoLink(guid)
  assert.deepEqual(sharedVideo('Watch this\nnow\n' + url), { video: guid, url, caption: 'Watch this\nnow' })
  assert.deepEqual(sharedVideo(url), { video: guid, url, caption: '' })
  for (const body of ['', null, 'see ' + url, url + ' ', url + '\nmore', url + '&x=1', url.replace('orien.network', 'orien.network.evil.com'),
    url.replace('https', 'http'), videoLink('../../x'), videoLink(guid.toUpperCase())]) assert.equal(sharedVideo(body), undefined)
})

test('cards of one account share one read, and look again only for a video that is missing', async t => {
  t.mock.timers.enable({ apis: ['Date'], now: 1_000_000 })
  let calls = 0
  let videos = [{ id: guid, title: 'One', creator: 'Ada', poster: null, seconds: 65, state: 'ready' }]
  const ask = async (_: string, path: string, body: any) => { calls++; assert.equal(path, '/orientube/feed'); return { viewer: body.viewer, videos } }
  const [a, b] = await Promise.all([findVideo(71, guid, ask), findVideo(71, guid, ask)])
  assert.equal(a?.title, 'One')
  assert.equal(b, a)
  assert.equal(calls, 1)
  const other = guid.replace('0f', '1f')
  assert.equal(await findVideo(71, other, ask), undefined)
  assert.equal(calls, 1)
  videos = [...videos, { ...videos[0]!, id: other, title: 'New' }]
  t.mock.timers.tick(20_000)
  assert.equal((await findVideo(71, other, ask))?.title, 'New')
  assert.equal(calls, 2)
  assert.equal((await findVideo(72, guid, ask))?.title, 'One')
  assert.equal(calls, 3)
  await assert.rejects(findVideo(73, guid, async () => ({ viewer: 1, videos })))
  assert.equal(duration(65), '1:05')
})

test('a shared video older than the list is asked for by itself, once a minute at most', async t => {
  t.mock.timers.enable({ apis: ['Date'], now: 9_000_000 })
  const video = (id: string) => ({ id, title: id, creator: 'Ada', poster: null, seconds: 5, state: 'ready' })
  const full = Array.from({ length: 200 }, (_, i) => video('v' + i))
  const asked: string[] = []
  const ask = async (_: string, __: string, body: any) => {
    if (body.id) asked.push(body.id)
    return { viewer: body.viewer, videos: body.id ? (body.id === guid ? [video(guid)] : []) : full }
  }
  assert.equal((await findVideo(81, 'v7', ask))?.title, 'v7')
  assert.deepEqual(asked, [])
  assert.equal((await findVideo(81, guid, ask))?.title, guid)
  assert.equal((await findVideo(81, guid, ask))?.title, guid)
  assert.equal(await findVideo(81, 'gone', ask), undefined)
  assert.deepEqual(asked, [guid, 'gone'])
  // A Market that doesn't know the question answers with its list.
  assert.equal(await findVideo(82, guid, async (_, __, body: any) => ({ viewer: body.viewer, videos: full })), undefined)
})

test('an upload outlives its page, says why it stopped, and can be sent again', async t => {
  (globalThis as any).$state = Object.assign((v: unknown) => v, { raw: (v: unknown) => v });
  const { uploads } = await import('../src/features/orientube/uploads.svelte.ts');
  let online = false;
  t.mock.method(globalThis, 'fetch', async (_: string, init: any) => {
    if (!online) throw new TypeError('Load failed');
    return init.method === 'POST' ? started() : acknowledged(small.size);
  });
  const upload = uploads.start(small, 'Title', ticket);
  assert.equal(uploads.busy(), true);
  await upload.running;
  assert.match(upload.error, /Could not connect to Bunny/);
  assert.equal(uploads.busy(), false);
  online = true;
  upload.send();
  await upload.running;
  assert.deepEqual([upload.error, upload.done, upload.progress], ['', true, 100]);
  upload.send();
  assert.equal(uploads.busy(), false, 'a finished one is never sent twice');
  uploads.drop(ticket.id);
  assert.equal(uploads.of(ticket.id), undefined);
});

test('view counts are short, and absent when the Market has none', () => {
  assert.deepEqual([undefined, 0, 1, 999, 1234, 2500000].map(n => views(n, english)), ['', '0 views', '1 view', '999 views', '1.2K views', '2.5M views']);
});

test('how long ago is said in the reader\'s language', () => {
  const now = Date.now() / 1000
  assert.deepEqual([5, 60, 7300, 86400 * 3].map(s => age(now - s, english)), ['Just now', '1 minute ago', '2 hours ago', '3 days ago'])
  assert.equal(age(now - 7300, german), 'vor 2 Stunden')
})

test('the player address is the one the app lets through', () => {
  const guard = readFileSync(new URL('../src-tauri/src/live.rs', import.meta.url), 'utf8')
  const id = '11111111-1111-4111-8111-111111111111', token = 'a'.repeat(64)
  const url = playerUrl(123, id, token, 1800000000)
  const [start, between, before, end] = ['strip_prefix\\("(https://player[^"]+)"', 'split_once\\("(\\?token=)"', 'split_once\\("(&expires=)"', 'expiry\\.strip_suffix\\("([^"]+)"']
    .map(part => new RegExp(part).exec(guard)?.[1])
  assert.equal(url, `${start}123/${id}${between}${token}${before}1800000000${end}`)
  assert.ok(guard.includes('split_once("&captions=")'))
  assert.equal(playerUrl(123, id, token, 1800000000, 'zht'), url + '&captions=zht')
  for (const odd of ['', null, 'zh-TW', 'x&y']) assert.equal(playerUrl(123, id, token, 1800000000, odd), url)
  // The bundled phone app goes through our own page, which must take the same grant apart.
  const page = readFileSync(new URL('../../../../web/public/embed/orientube/index.html', import.meta.url), 'utf8')
  const hash = new RegExp(/var m = \/(.+)\/\.exec/.exec(page)![1]!)
  for (const at of [{ protocol: 'tauri:', hostname: 'localhost' }, { protocol: 'http:', hostname: 'tauri.localhost' }]) {
    const wrapped = new URL(playerUrl(123, id, token, 1800000000, undefined, at))
    assert.equal(wrapped.origin + wrapped.pathname, 'https://orien.network/embed/orientube/')
    assert.deepEqual(hash.exec(wrapped.hash)?.slice(1), ['123', id, token, '1800000000', undefined])
    assert.equal(hash.exec(new URL(playerUrl(123, id, token, 1800000000, 'ja', at)).hash)?.[5], 'ja')
  }
})

test('beside a video: its creator first, then what is new or watched, never itself or one that can\'t play', () => {
  const day = 86_400
  const video = (id: string, creator: string, days: number, views = 0, state = 'ready') => ({ id, creator, state, created: 1_800_000_000 - days * day, views })
  const all = [video('playing', 'ana', 0), video('a1', 'ana', 9), video('a2', 'ana', 2), video('a3', 'ana', 4), video('a4', 'ana', 30),
    video('new', 'bo', 1), video('loved', 'cy', 6, 999), video('old', 'bo', 20, 9), video('waiting', 'bo', 0, 0, 'processing')]
  assert.deepEqual(recommended(all, all[0]!).map(v => v.id), ['a2', 'a3', 'a1', 'loved', 'new', 'old', 'a4'])
  assert.deepEqual(recommended(all, all[0]!, 2).map(v => v.id), ['a2', 'a3'])
  assert.deepEqual(recommended([all[0]!], all[0]!), [])
})
