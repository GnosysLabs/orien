// App signing on the dashboard. The founder's browser holds an Ed25519 key
// made here with WebCrypto, kept in IndexedDB and never extractable: no one,
// not even this site, can copy it out. Approving a version signs its app,
// version and package hash; Orien Wallet installs only versions signed by a
// key it carries (miniapps.rs APP_SIGNERS), so a version the founder didn't
// approve never reaches anyone, even if the server is taken over.

const DB = 'orien-admin-signing'
const STORE = 'keys'
const NAME = 'apps'

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB, 1)
    request.onupgradeneeded = () => request.result.createObjectStore(STORE)
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
}

async function kept(): Promise<CryptoKeyPair | null> {
  const db = await open()
  return new Promise((resolve) => {
    const request = db.transaction(STORE).objectStore(STORE).get(NAME)
    request.onsuccess = () => resolve((request.result as CryptoKeyPair) ?? null)
    request.onerror = () => resolve(null)
  })
}

async function keep(pair: CryptoKeyPair): Promise<void> {
  const db = await open()
  await new Promise<void>((resolve, reject) => {
    const tx = db.transaction(STORE, 'readwrite')
    tx.objectStore(STORE).put(pair, NAME)
    tx.oncomplete = () => resolve()
    tx.onerror = () => reject(tx.error)
  })
}

const hex = (bytes: ArrayBuffer) => Array.from(new Uint8Array(bytes), (b) => b.toString(16).padStart(2, '0')).join('')

/** Whether this browser can make Ed25519 keys (Safari 17+, Chrome 137+, Firefox 129+). */
export async function canSign(): Promise<boolean> {
  try {
    await crypto.subtle.generateKey({ name: 'Ed25519' }, false, ['sign', 'verify'])
    return true
  } catch {
    return false
  }
}

/** This browser's signing key, as 64 hex characters, or null before it's set up. */
export async function signingKey(): Promise<string | null> {
  const pair = await kept().catch(() => null)
  return pair ? hex(await crypto.subtle.exportKey('raw', pair.publicKey)) : null
}

/** Makes this browser's signing key (once) and gives its public half. */
export async function makeSigningKey(): Promise<string> {
  const existing = await signingKey()
  if (existing) return existing
  const pair = (await crypto.subtle.generateKey({ name: 'Ed25519' }, false, ['sign', 'verify'])) as CryptoKeyPair
  await keep(pair)
  return hex(await crypto.subtle.exportKey('raw', pair.publicKey))
}

/** Signs what the server says a version is (the text `orien-app/1`, app, version, hash). */
export async function sign(message: string): Promise<{ key: string; signature: string }> {
  const pair = await kept()
  if (!pair) throw new Error('Set up app signing on this browser first (at the top of this page).')
  const signature = await crypto.subtle.sign({ name: 'Ed25519' }, pair.privateKey, new TextEncoder().encode(message))
  return { key: hex(await crypto.subtle.exportKey('raw', pair.publicKey)), signature: hex(signature) }
}
