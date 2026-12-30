'use client'

import { BadgeRow } from '@/components/market/Badges'
import { WalletNetworkGlyph } from '@/components/WalletNetworkGlyph'
import { useEffect, useRef, useState } from 'react'
import { ArrowDownLeft, ArrowLeftRight, ArrowUpRight, ChevronLeft, ChevronRight, HandCoins, Pickaxe, Unlock } from 'lucide-react'
import { CopyText } from '@/components/CopyText'
import { Avatar } from '@/components/market/Avatar'
import { profileHref } from '@/lib/market'
import {
  type AddressInfo,
  type Entry,
  type ValidatorName,
  type WalletProfile,
  addressHref,
  ago,
  checkpointHref,
  entryTitle,
  entryValidator,
  explore,
  isExchange,
  label,
  namesFor,
  officialProfile,
  opened,
  orn,
  short,
  validatorNames,
  when,
} from '@/lib/explorer'
import { Card, Loading, Problem, Stat } from './Parts'
import { Identicon, NameMark, OfficialTag, WalletFace } from './Official'

const ICONS: Record<Entry['kind'], typeof Pickaxe> = {
  received: ArrowDownLeft,
  sent: ArrowUpRight,
  mined: Pickaxe,
  fees: HandCoins,
  claimed: ArrowLeftRight,
  refunded: ArrowLeftRight,
  unstaked: Unlock,
}

/** How much of a wallet's activity one page lists. */
const PER_PAGE = 25

/** The page in the address bar, so a reload or the back button returns to it. */
function openedPage(): number {
  const page = Number(new URLSearchParams(window.location.search).get('page'))
  return Number.isInteger(page) && page > 0 ? page : 1
}

function rememberPage(page: number) {
  const url = new URL(window.location.href)
  if (page > 1) url.searchParams.set('page', String(page))
  else url.searchParams.delete('page')
  window.history.replaceState(null, '', url)
}

const TURN =
  'flex h-10 items-center gap-1 rounded-xl border border-line bg-bg px-3 text-sm font-semibold text-ink transition hover:border-pearl disabled:pointer-events-none disabled:opacity-40'

/** Which entries are showing, and the way to the pages either side. */
function Pager({ page, pages, total, onTurn }: { page: number; pages: number; total: number; onTurn: (page: number) => void }) {
  return (
    <nav aria-label="Activity pages" className="flex items-center justify-between gap-3 border-t border-line px-5 py-4 sm:px-6">
      <span className="num text-sm text-muted">
        {(page - 1) * PER_PAGE + 1}–{Math.min(page * PER_PAGE, total)} of {total}
      </span>
      <span className="flex gap-2">
        <button type="button" disabled={page === 1} onClick={() => onTurn(page - 1)} className={`${TURN} pr-4`}>
          <ChevronLeft className="h-4 w-4" aria-hidden /> Newer
        </button>
        <button type="button" disabled={page === pages} onClick={() => onTurn(page + 1)} className={`${TURN} pl-4`}>
          Older <ChevronRight className="h-4 w-4" aria-hidden />
        </button>
      </span>
    </nav>
  )
}

function Who({ address, names }: { address: string; names: Record<string, WalletProfile> }) {
  const profile = address ? officialProfile(address) ?? names[address] : undefined
  return (
    <a href={addressHref(address)} className="num text-ink underline decoration-line underline-offset-4 hover:decoration-pearl">
      {profile ? <><NameMark profile={profile} />{label(profile)}<span className="ml-1 inline-flex align-middle"><BadgeRow badges={profile.badges} className="h-3.5 w-3.5" /></span></> : short(address)}
      {profile?.official && <OfficialTag />}
    </a>
  )
}

/** The validator behind a staking entry, by its own page's name. */
function ByValidator({ address, name }: { address: string; name: string }) {
  return (
    <a href={addressHref(address)} data-no-i18n className="text-ink underline decoration-line underline-offset-4 hover:decoration-pearl">
      {name}
    </a>
  )
}

export function AddressView() {
  const [address, setAddress] = useState<string | null>(null)
  useEffect(() => setAddress(opened('address', 'a').trim().toLowerCase()), [])
  const [info, setInfo] = useState<AddressInfo | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [names, setNames] = useState<Record<string, WalletProfile>>({})
  const [validators, setValidators] = useState<Record<string, ValidatorName>>({})
  const [asked, setAsked] = useState(1)
  useEffect(() => setAsked(openedPage()), [])
  const list = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (address === null) return
    setInfo(null)
    setError(null)
    if (!/^[0-9a-f]{64}$/.test(address)) {
      setError('That is not an Orien address. An address is 64 letters and digits, 0-9 and a-f.')
      return
    }
    let live = true
    explore<AddressInfo>(`/address/${address}`)
      .then((found) => {
        if (live) setInfo(found)
      })
      .catch((e: Error) => live && setError(e.message))
    return () => {
      live = false
    }
  }, [address])

  const total = info?.activity.length ?? 0
  const pages = Math.max(1, Math.ceil(total / PER_PAGE))
  const page = Math.min(asked, pages)
  const start = (page - 1) * PER_PAGE

  // Names for this page's wallets, kept as the pages turn.
  useEffect(() => {
    if (!info) return
    let live = true
    const others = info.activity
      .slice(start, start + PER_PAGE)
      .map((e) => e.counterparty)
      .filter((a): a is string => !!a)
    void namesFor([info.address, ...others]).then((n) => live && setNames((had) => ({ ...had, ...n })))
    return () => {
      live = false
    }
  }, [info, start])

  // The validators' own names and logos, once there is staking to show.
  const stakes = !!info?.activity.some((e) => entryValidator(e, info.address))
  useEffect(() => {
    if (!stakes) return
    let live = true
    void validatorNames().then((found) => live && setValidators(found))
    return () => {
      live = false
    }
  }, [stakes])

  const turn = (to: number) => {
    setAsked(to)
    rememberPage(to)
    list.current?.scrollIntoView({ block: 'start' })
  }

  const profile = address ? names[address] : undefined
  const empty = info && info.activity.length === 0 && info.balance === '0' && info.staked === '0'

  return (
    <div className="space-y-10">
      <div className="space-y-4">
        <h1 className="text-3xl font-bold tracking-tight text-ink">Address</h1>
        {profile?.official ? (
          <div className="flex w-fit items-center gap-3 rounded-xl border border-line bg-surface py-2 pl-2 pr-4">
            <WalletFace profile={profile} size={36} />
            <span>
              <span className="block font-semibold text-ink">
                {profile.name}
                <OfficialTag />
              </span>
              <span className="block text-sm text-muted">{profile.official_note}</span>
            </span>
          </div>
        ) : profile?.nickname && address ? (
          <div className="flex w-fit items-center gap-3 rounded-xl border border-line bg-surface py-2 pl-2 pr-4">
            <Identicon address={address} size={36} />
            <span>
              <span className="block font-semibold text-ink">{profile.name}</span>
              <span className="block text-sm text-muted">Nickname from the explorer, by when this wallet first appeared</span>
            </span>
          </div>
        ) : (
          profile && (
            <a
              href={profileHref(profile.name)}
              className="flex w-fit items-center gap-3 rounded-xl border border-line bg-surface py-2 pl-2 pr-4 transition hover:border-pearl"
            >
              <Avatar name={profile.name} picture={profile.picture} size={36} />
              <span>
                <span className="block font-semibold text-ink"><WalletNetworkGlyph />{label(profile)}<span className="ml-1.5 inline-flex align-middle"><BadgeRow badges={profile.badges} all className="h-4 w-4" /></span></span>
                <span className="block text-sm text-muted">Showed on Orien Network that they hold this wallet</span>
              </span>
            </a>
          )
        )}
        {address && <CopyText text={address} />}
      </div>

      {error && <Problem text={error} />}
      {!error && !info && <Loading />}

      {info && (
        <>
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <Stat label="Balance" value={`${orn(info.balance, 4)} ORN`} />
            {(info.staked !== '0' || info.returning !== '0') && (
              <Stat
                label="Staked"
                value={`${orn(info.staked, 4)} ORN`}
                note={info.returning !== '0' && `${orn(info.returning, 4)} ORN on its way back`}
              />
            )}
            <Stat label="Transactions sent" value={info.payments_made.toLocaleString('en')} />
          </div>

          <div ref={list} className="scroll-mt-32">
            <Card title="Activity" aside={info.more && <span className="text-sm text-muted">The latest 500</span>}>
              {empty ? (
                <p className="px-6 py-10 text-center text-muted">Nothing has happened at this address yet.</p>
              ) : info.activity.length === 0 ? (
                <p className="px-6 py-10 text-center text-muted">No activity is recorded for this address.</p>
              ) : (
                <ul className="divide-y divide-line">
                  {info.activity.slice(start, start + PER_PAGE).map((entry, index) => {
                    const title = entryTitle(entry)
                    const out = entry.kind === 'sent'
                    const trade = isExchange(entry)
                    const Icon = trade ? ArrowLeftRight : ICONS[entry.kind]
                    const staked = entryValidator(entry, info.address)
                    const validator = staked ? validators[staked] : undefined
                    return (
                      <li key={start + index} className="flex items-center gap-4 px-5 py-4 sm:px-6">
                        {validator ? (
                          <Avatar name={validator.name} picture={validator.picture} size={36} />
                        ) : (
                          <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-raised">
                            <Icon className={`h-4 w-4 ${out ? 'text-muted' : 'text-go'}`} aria-hidden />
                          </span>
                        )}
                        <span className="min-w-0 flex-1">
                          <span className="block text-ink">
                            <span>{title}</span>
                            {trade && entry.counterparty ? (
                              <>
                                {' '}
                                <span className="text-muted">·</span>{' '}
                                <a href={addressHref(entry.counterparty)} title={entry.counterparty} className="text-muted hover:text-ink">
                                  Exchange
                                </a>
                              </>
                            ) : validator && staked ? (
                              <>
                                {' '}
                                <span className="text-muted">·</span> <ByValidator address={staked} name={validator.name} />
                              </>
                            ) : (
                              entry.counterparty && (
                                <>
                                  {' '}
                                  <span className="text-muted">{title === 'Received' ? 'from' : title === 'Sent' ? 'to' : '·'}</span>{' '}
                                  <Who address={entry.counterparty} names={names} />
                                </>
                              )
                            )}
                          </span>
                          <span className="block text-sm text-muted">
                            {entry.time ? ago(entry.time) : 'This hour'} ·{' '}
                            <a href={checkpointHref(entry.epoch)} className="hover:text-ink">
                              checkpoint {entry.epoch}
                            </a>
                          </span>
                        </span>
                        <span className={`num shrink-0 text-right font-semibold ${out ? 'text-ink' : 'text-go'}`}>
                          {out ? '−' : '+'}
                          {orn(entry.amount)}
                        </span>
                      </li>
                    )
                  })}
                </ul>
              )}
              {pages > 1 && <Pager page={page} pages={pages} total={total} onTurn={turn} />}
            </Card>
          </div>

          {info.since > 0 && (
            <p className="text-center text-sm text-muted">
              Activity is listed from checkpoint {info.since}
              {info.since_time ? ` (${when(info.since_time)})` : ''}, when validators began keeping these records.
            </p>
          )}
        </>
      )}
    </div>
  )
}
