// What the explorer pages read from the server. Amounts are in ORN's
// smallest units, sent as text so large figures stay exact.

export type Checkpoint = {
  epoch: number
  time: number
  payments: number
  released: string
  agreed: number[]
  of: number
  round: number
  state: string
  digest: string
}

export type Validator = {
  seat: number
  name: string
  up: boolean
  /** The hour (epoch) it is working on. */
  epoch: number
  /** Of the latest checkpoints, how many it holds too. */
  agreed: number
  of: number
  /** Its weight in the vote: next to nothing while its vote is suspended. */
  stake: string
  /** The ORN staked with it; none when no validator says. */
  staked?: string | null
  suspended?: boolean
  account: string | null
  /** The name its operator chose for it; none for the launch validators. */
  known_as?: string | null
}

/** What is staked with a validator, as far as the server says: null when all
 * it knows is the weight of a suspended vote, which says nothing of the stake. */
export function stakeOf(validator: Pick<Validator, 'stake' | 'staked' | 'suspended'>): string | null {
  return validator.staked ?? (validator.suspended ? null : validator.stake)
}

export type Overview = {
  epoch: number
  epoch_started: number
  epoch_seconds: number
  mining: string
  validators: Validator[]
  /** Wallets paid for mining at checkpoint `epoch`, and at least once in the
   * `hours` checkpoints up to it. */
  miners: { epoch: number; last_hour: number; last_day: number; hours: number } | null
  /** The network's mining speed, estimated: tries a second over `hours`
   * hours up to checkpoint `epoch`. */
  hashrate: { epoch: number; per_second: number; hours: number } | null
  supply: {
    cap: string
    released: string
    per_hour: string
    in_wallets: string
    staked: string
    stakers: number
    holding: number
    holding_one: number
    burned: string
  } | null
  checkpoints: Checkpoint[]
}

export type Entry = {
  epoch: number
  time: number | null
  kind: 'received' | 'sent' | 'mined' | 'fees' | 'claimed' | 'refunded' | 'unstaked'
  amount: string
  counterparty: string | null
}

export type AddressInfo = {
  address: string
  balance: string
  staked: string
  returning: string
  payments_made: number
  activity: Entry[]
  more: boolean
  since: number
  since_time: number | null
}

export type CheckpointInfo = {
  checkpoint: Checkpoint
  previous: string
  validators: { seat: number; stake: string; suspended?: boolean; account: string | null; known_as?: string | null; agreed: boolean }[]
  latest: number
  rewards?: Rewards
}

/** Who earned what at a checkpoint: mining rewards by work shares, and fee
 * shares to stakers. Amounts in units. */
export type Rewards = {
  /** Whether validators' records cover this checkpoint. */
  known: boolean
  /** The first checkpoint they cover. */
  since: number | null
  math: string | null
  /** How much harder mining got for the next hour (negative: easier). */
  harder: number | null
  mined: string
  miners: { address: string; amount: string; part: number }[]
  fees: string
  stakers: { address: string; amount: string }[]
}

export type Holder = { address: string; holds: string; staked: string; sent: number; share: number }
export type Top = { epoch: number; in_wallets: string; holding: number; holders: Holder[] }

const UNITS = BigInt(1_000_000_000)

/** Units as ORN, grouped, with at most `digits` decimals (all nine by default). */
export function orn(units: string | number, digits = 9): string {
  const value = BigInt(units)
  let whole = value / UNITS
  let fraction = value % UNITS
  if (digits < 9) {
    const step = BigInt(10) ** BigInt(9 - digits)
    fraction = (fraction + step / BigInt(2)) / step
    if (fraction >= BigInt(10) ** BigInt(digits)) {
      whole += BigInt(1)
      fraction = BigInt(0)
    }
  }
  const text = digits === 0 ? '' : fraction.toString().padStart(digits, '0').replace(/0+$/, '')
  const grouped = whole.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',')
  return text ? `${grouped}.${text}` : grouped
}

/** Tries a second as "3.16 MH/s". */
export function hashrate(perSecond: number): string {
  const units = ['H/s', 'kH/s', 'MH/s', 'GH/s', 'TH/s']
  let value = perSecond
  let unit = 0
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000
    unit += 1
  }
  const digits = value >= 100 ? 0 : value >= 10 ? 1 : 2
  return `${value.toFixed(digits)} ${units[unit]}`
}
