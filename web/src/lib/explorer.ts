// Read-only Explorer types and numeric formatting shared with the desktop wallet.
export * from './explorer-data'

export type WalletProfile = {
  id: number
  name: string
  picture: string | null
  wallet_name?: string | null
  official?: boolean
  official_note?: string
  /** A nickname the explorer gave the wallet (no profile shows it), drawn
   * with its identicon from `address`. */
  nickname?: boolean
  address?: string
  /** Its owner's badges, in the order they're shown. */
  badges?: string[]
}

/** Orien's own wallets, recognized by their exact addresses. */
const OFFICIAL: Record<string, { name: string; official_note: string }> = {
  '74fa1ab82c45ebeed539b03146243ddfc6f0ccb5163f45ea87d21692ba774b7a': {
    name: 'Orien Verify',
    official_note: 'Older wallet versions send verification payments to this address.',
  },
  'a597e2f8dd3e4502ef6c8f7dc6a19e0387598ca33f124d59828a9694f56b7684': {
    name: 'Orien Referrals',
    official_note: 'Referral rewards are paid from this address.',
  },
  'ba3fae1cf412288929f49018874c6c9559bf8eeaac8c1223acfc5cc8d026b8ad': {
    name: 'Orien Rays',
    official_note: 'The Rays shop’s wallet. ORN paid for shop items goes to this address, and refunds for items that can’t be given come from it.',
  },
  'c5020fd3c69c5c275bf47fccc5201518adeadee94697ed0f4f3ab9f60aa1343b': {
    name: 'Orien Red Envelope',
    official_note: 'Red envelopes in the group chat and messages are paid into and out of this address.',
  },
  '88669a21c16750bfc457e38c4b0adbe45ab7b0d75c7e71613ad44832e09263d6': {
    name: 'Orien Lucky Wheel',
    official_note: 'Lucky wheel prizes in the group chat are paid from this address.',
  },  '0e4cf809da027e9a04eb45f0c9481590b96b7d676b13f9d9e10485b0d7ec2607': {
    name: 'Orien Pets',
    official_note: 'This wallet receives Orien adoption and food payments and refunds unused amounts to the original payer.',
  },
}

/** Orien's own name for an address, if it's one of its wallets. */
export function officialProfile(address: string): WalletProfile | null {
  const key = address.toLowerCase()
  return Object.hasOwn(OFFICIAL, key) ? { id: 0, ...OFFICIAL[key], picture: null, official: true } : null
}

/** "Chris – Savings", or "Chris": as Orien Wallet names people it pays. */
export const label = (profile: { name: string; wallet_name?: string | null }) =>
  profile.wallet_name ? `${profile.name} – ${profile.wallet_name}` : profile.name

/** A Market profile with wallets it showed it holds, as the name search finds it. */
export type NamedProfile = {
  id: number
  name: string
  picture: string | null
  wallets: { address: string; name: string | null }[]
}

/** Market profiles whose name holds `query`, with their wallets. */
export async function findNames(query: string): Promise<NamedProfile[]> {
  const text = query.trim().replace(/^@/, '')
  if (text.length < 2) return []
  try {
    const response = await fetch(`/api/market/profiles?q=${encodeURIComponent(text)}`)
    if (!response.ok) return []
    const data = await response.json()
    return (data.profiles ?? []).filter((p: NamedProfile) => p.wallets.length > 0)
  } catch {
    return []
  }
}

export class ExplorerError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message)
  }
}

export async function explore<T>(path: string): Promise<T> {
  const response = await fetch(`/api/explorer${path}`)
  const data = await response.json().catch(() => ({}))
  if (!response.ok) {
    throw new ExplorerError(
      response.status === 404 ? 'Not found.' : (data.error ?? 'The network is not answering right now. Try again in a moment.'),
      response.status,
    )
  }
  return data as T
}

/** Market names for the verified wallets among `addresses`, and the
 * explorer's nicknames for the others. */
export async function namesFor(addresses: string[]): Promise<Record<string, WalletProfile>> {
  const unique = [...new Set(addresses)].slice(0, 100)
  if (unique.length === 0) return {}
  // Orien's own wallets are named here, over anything a profile says.
  const official: Record<string, WalletProfile> = {}
  for (const address of unique) {
    const named = officialProfile(address)
    if (named) official[address] = named
  }
  try {
    const response = await fetch('/api/market/wallets/lookup', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ addresses: unique }),
    })
    if (!response.ok) return official
    const data = await response.json()
    const nicknames: Record<string, WalletProfile> = {}
    for (const [address, name] of Object.entries((data.nicknames ?? {}) as Record<string, string>)) {
      nicknames[address] = { id: 0, name, picture: null, nickname: true, address }
    }
    return { ...nicknames, ...(data.profiles ?? {}), ...official }
  } catch {
    return official
  }
}

/** A validator's own name and logo, as its page shows them. */
export type ValidatorName = { name: string; picture: string | null }

/** The validators people can stake behind, by the account that runs each. */
export async function validatorNames(): Promise<Record<string, ValidatorName>> {
  try {
    const response = await fetch('/api/market/validators')
    if (!response.ok) return {}
    const data = await response.json()
    const found: Record<string, ValidatorName> = {}
    for (const { account, profile } of data.validators ?? []) {
      if (profile?.name) found[account] = { name: profile.name, picture: profile.picture ?? null }
    }
    return found
  } catch {
    return {}
  }
}

/** "a3f9c2…8b41". */
export const short = (address: string) => `${address.slice(0, 6)}…${address.slice(-4)}`

/** On explorer.orien.network, short addresses (/address/ABC/); anywhere
 * else, such as on this computer, the pages' own (/explorer/address/?a=ABC). */
const own = () => typeof window !== 'undefined' && window.location.hostname.startsWith('explorer.')

export const EXPLORER_URL = 'https://explorer.orien.network/'
export const homeHref = () => (own() ? '/' : '/explorer/')
export const addressHref = (address: string) => (own() ? `/address/${address}/` : `/explorer/address/?a=${address}`)
export const topHref = () => (own() ? '/top/' : '/explorer/top/')
export const mapHref = () => (own() ? '/map/' : '/explorer/map/')
export const apiHref = () => (own() ? '/api/' : '/explorer/api/')
export const checkpointHref = (epoch: number) => (own() ? `/checkpoint/${epoch}/` : `/explorer/checkpoint/?n=${epoch}`)

/** What an explorer page was opened for: the part after /address/ or
 * /checkpoint/ on explorer.orien.network, or the `key` in the query. */
export function opened(kind: 'address' | 'checkpoint', key: string): string {
  if (typeof window === 'undefined') return ''
  const match = window.location.pathname.match(new RegExp(`^/${kind}/([^/]+)`))
  return decodeURIComponent(match?.[1] ?? new URLSearchParams(window.location.search).get(key) ?? '')
}

/** "just now", "5 min ago", "3 h ago", or a date. */
export function ago(seconds: number): string {
  const gone = Date.now() / 1000 - seconds
  if (gone < 60) return 'just now'
  if (gone < 3600) return `${Math.floor(gone / 60)} min ago`
  if (gone < 86400) return `${Math.floor(gone / 3600)} h ago`
  return when(seconds)
}

/** "18 Nov, 15:12". */
export const when = (seconds: number) =>
  new Date(seconds * 1000).toLocaleString('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })

/** What the search box was given: an address, a checkpoint number, or neither. */
export function searchTarget(text: string): string | null {
  const query = text.trim().toLowerCase()
  if (/^[0-9a-f]{64}$/.test(query)) return addressHref(query)
  if (/^\d{1,12}$/.test(query)) return checkpointHref(Number(query))
  return null
}
