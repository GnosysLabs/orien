// Bunny Stream's TUS endpoint. Credentials only authorize this one video.
// Keep the headers off every other origin, including redirected requests.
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
  const response = await fetch(endpoint, {
    ...options, method: 'POST',
    headers: {
      ...headers, 'Upload-Length': String(file.size),
      'Upload-Metadata': `filetype ${encode(file.type)},title ${encode(title)}`,
    },
  })
  const location = response.headers.get('Location')
  if (!response.ok || !location) throw Error('Bunny could not start this upload.')
  const url = new URL(location, endpoint)
  if (url.origin !== new URL(endpoint).origin) throw Error('Unexpected video upload destination.')
  let offset = 0
  let retries = 0
  while (offset < file.size) {
    if (signal.aborted) throw new DOMException('Upload stopped.', 'AbortError')
    const end = Math.min(offset + chunk, file.size)
    const part = await fetch(url, {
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
      const status = await fetch(url, { ...options, method: 'HEAD', headers, cache: 'no-store' })
      if (!status.ok) throw Error('Could not resume the upload.')
      offset = offsetOf(status, file.size)
    }
    progress(Math.floor(100 * offset / file.size))
  }
}
