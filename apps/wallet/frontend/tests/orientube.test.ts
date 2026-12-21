import test from 'node:test'
import assert from 'node:assert/strict'
import { uploadVideo } from '../src/features/orientube/upload.ts'
import { middle } from '../src/features/orientube/poster.ts'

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
