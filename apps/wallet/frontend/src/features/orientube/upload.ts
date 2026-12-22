// Bunny Stream's TUS endpoint. Credentials only authorize this one video.
// Send tickets only to Bunny or the Mac Live loopback helper. Refuse redirects.
export type Ticket = { id: string; library: number; signature: string; expires: number }
const endpoint = 'https://video.bunnycdn.com/tusupload'
const chunk = 8 * 1024 * 1024

function encode(value: string) {
  return btoa(String.fromCharCode(...new TextEncoder().encode(value)))
}

function offsetOf(response: Response, size: number) {
  const value = response.headers.get('Upload-Offset')
  if (!value || !/^\d+$/.test(value) || Number(value) > size) throw Error('Invalid upload position.')
  return Number(value)
}

export async function uploadVideo(file: File, title: string, ticket: Ticket, signal: AbortSignal, progress: (n: number) => void) {
  const headers = {
    'Tus-Resumable': '1.0.0',
    AuthorizationSignature: ticket.signature,
    AuthorizationExpire: String(ticket.expires),
    VideoId: ticket.id,
    LibraryId: String(ticket.library),
  }
  const options = { signal, redirect: 'error', credentials: 'omit' } as const
  let local = false
  async function send(url: URL, init: RequestInit) {
    // WebKit may report only "Load failed" for a cross-origin network error.
    // Live can retry through its own loopback process with the same ticket.
    if (!local) {
      try {
        return await fetch(url, init)
      } catch (e) {
        if (signal.aborted || globalThis.location?.origin !== 'http://127.0.0.1:14202') throw e
        local = true
        // The server might already have this chunk. Check HEAD before retrying.
        if (init.method === 'PATCH') throw e
      }
    }
    const body = init.body instanceof Blob ? await init.body.arrayBuffer() : init.body
    const response = await fetch('/__orien/tus', {
      ...init, body, headers: { ...init.headers, 'X-Orien-Tus-Path': url.pathname + url.search },
    })
    if (response.status === 404 || response.headers.get('content-type')?.includes('text/html')) {
      throw Error('Quit and reopen Orien Wallet Live to enable the upload fallback.')
    }
    return response
  }
  const response = await send(new URL(endpoint), {
    ...options, method: 'POST',
    headers: {
      ...headers, 'Upload-Length': String(file.size),
      'Upload-Metadata': `filetype ${encode(file.type)},title ${encode(title)}`,
    },
  }).catch(e => {
    if (signal.aborted || !(e instanceof TypeError)) throw e
    throw Error('Could not connect to Bunny to start the upload. Check your connection, then retry.')
  })
  const location = response.headers.get('Location')
  if (!response.ok || !location) throw Error('Bunny could not start this upload.')
  const url = new URL(location, endpoint)
  if (url.origin !== new URL(endpoint).origin || url.username || url.password || !url.pathname.startsWith('/tusupload/')) throw Error('Unexpected video upload destination.')
  let offset = 0
  let retries = 0
  while (offset < file.size) {
    if (signal.aborted) throw new DOMException('Upload stopped.', 'AbortError')
    const end = Math.min(offset + chunk, file.size)
    const part = await send(url, {
      ...options, method: 'PATCH',
      headers: { ...headers, 'Content-Type': 'application/offset+octet-stream', 'Upload-Offset': String(offset) },
      body: file.slice(offset, end),
    }).catch(() => null)
    if (part?.ok) {
      if (offsetOf(part, file.size) !== end) throw Error('Bunny did not confirm the full video chunk.')
      offset = end
      retries = 0
    } else {
      if (signal.aborted) throw new DOMException('Upload stopped.', 'AbortError')
      if (part?.status === 401 || part?.status === 403) throw Error('Upload permission expired. Please start again.')
      if (++retries > 3) throw Error('Upload interrupted. Check your connection and try again.')
      // The last chunk might have arrived even if we lost the response.
      await new Promise(resolve => setTimeout(resolve, 1000 * retries))
      const status = await send(url, { ...options, method: 'HEAD', headers, cache: 'no-store' }).catch(e => {
        if (signal.aborted || !(e instanceof TypeError)) throw e
        throw Error('Lost the connection to Bunny. Retry this upload.')
      })
      if (!status.ok) throw Error('Could not resume the upload.')
      offset = offsetOf(status, file.size)
    }
    progress(Math.floor(100 * offset / file.size))
  }
}
