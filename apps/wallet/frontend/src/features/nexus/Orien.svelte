<script lang="ts">
  import { bookRows, bookUnit, dayStats, offerSales, ornText, priceIn } from '../../services/market.ts';
  import { hashrate, orn, type Overview } from '../../services/explorer.ts';
  import { toUnits, plain } from '../../services/staking.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import type { Rays } from '../../services/community.ts';
  import type { Destination } from '../home/panels.ts';
  import type { MiningSession } from '../miner/session.svelte.ts';
  import type { ExchangeSession } from '../exchange/session.svelte.ts';
  import Spark from './Spark.svelte';

  let { kind, full, now, exchange, overview, snapshot, miner, rays, open, signedIn }: {
    kind:'orn' | 'network' | 'mining' | 'staking' | 'rays'; full:boolean; now:number;
    exchange?: ExchangeSession; overview?: Overview; snapshot:Snapshot; miner?: MiningSession; rays?: Rays;
    open:(d:Destination) => void; signedIn:boolean;
  } = $props();
  const trades = $derived(exchange?.trades ?? []);
  const recent = $derived(trades.filter(t => t.at > now/1000 - 86400));
  const day = $derived(dayStats(recent));
  const book = $derived(exchange && bookRows(exchange.book?.offers ?? [], exchange.offersKnown ? offerSales(exchange.offers) : exchange.sales));
  const price = (v?:number) => v && exchange ? priceIn(v, exchange.money, exchange.rates) : '—';
  const unit = (v?:number) => v ? bookUnit(v) + ' SOL' : '—';
  const status = $derived(miner?.view?.status);
  const start = $derived(new Date(now).setHours(0,0,0,0)/1000);
  const rewards = $derived(snapshot.entries.filter(e => e.kind === 'mining' && e.time >= start));
  const total = $derived(plain(rewards.reduce((n,e) => n + (toUnits(e.amount) ?? 0n), 0n)));
  const until = $derived(overview && Math.ceil((overview.epoch_started + overview.epoch_seconds - now/1000)/60));
  async function toggle() {
    if (!miner?.view) return;
    await miner.act(miner.active ? {kind:'stop'} : {kind:'start',threads:miner.view.threads});
    if (miner.error) open('Mining');
  }
</script>
{#if kind === 'orn'}
  {#if trades[0]}
    <div class="lead"><strong>{price(trades[0].price)}</strong><small>per ORN</small>
      {#if day.change !== null}<span class:loss={day.change < 0} class:gain={day.change >= 0}>{day.change > 0 ? '+' : ''}{day.change.toFixed(2)}% · 24h</span>{/if}
    </div>
    <Spark tall values={recent.slice().reverse().map(t => t.price)}/>
    {#if full || !recent.length}<small>Last trade · {new Date(trades[0].at*1000).toLocaleString()}</small>{/if}
  {:else}<p>{exchange?.loading ? 'Reading the exchange…' : 'No recent trades available'}</p>{/if}
  <div class="facts">
    <div><small>Best bid</small><b>{unit(book?.bids[0]?.price)}</b></div>
    <div><small>Best ask</small><b>{unit(book?.asks[0]?.price)}</b></div>
    <div><small>24h volume</small><b>{trades.length ? ornText(day.orn) + ' ORN' : '—'}</b></div>
  </div>
  {#if exchange?.problem}<small>Exchange data may be out of date</small>{/if}
  {#if full}
    <div class="line"><b>Last trades</b><button class="action" onclick={() => open('Exchange')}>Open Exchange</button></div>
    {#each trades.slice(0,30) as trade}
      <div class="line"><small>{new Date(trade.at * 1000).toLocaleString()}</small><span>{ornText(trade.orn)} ORN</span><span>{unit(trade.price)}</span><b>{price(trade.price)}</b></div>
    {/each}
  {/if}
{:else if kind === 'network'}
  <div class="facts pairs">
    <div><small>Hashrate</small><b>{overview?.hashrate ? hashrate(overview.hashrate.per_second) : '—'}</b></div>
    <div><small>Miners · 1h</small><b>{overview?.miners?.last_hour ?? '—'}</b></div>
    <div><small>Validators up</small><b>{overview ? overview.validators.filter(v => v.up).length + ' of ' + overview.validators.length : '—'}</b></div>
    <div><small>Epoch</small><b>{overview?.epoch.toLocaleString() ?? '—'}</b></div>
  </div>
  {#if full}
    <div class="line"><b>Validators</b><button class="action" onclick={() => open('Explorer')}>Open Explorer</button></div>
    {#each overview?.validators ?? [] as v}<div class="line">{v.name} <span class:gain={v.up}>{v.up ? 'Online' : 'Offline'}</span></div>{/each}
  {/if}
{:else if kind === 'staking'}
  <div class="lead"><strong>{snapshot.overview.staked ?? '—'}</strong> ORN staked</div>
  <div class="facts pairs">
    <div><small>Network stake</small><b>{overview?.supply ? orn(overview.supply.staked, 1) + ' ORN' : '—'}</b></div>
    <div><small>Next epoch</small><b>{until && until > 0 ? 'In ' + until + ' min' : '—'}</b></div>
  </div>
  {#if full}<div class="line">{overview?.supply?.stakers ?? '—'} stakers <button class="action" onclick={() => open('Staking')}>Open Staking</button></div>{/if}
{:else if kind === 'mining'}
  {#if miner?.view && status}
    <div class="lead"><strong>{miner.stale ? '—' : hashrate(miner.total)}</strong><small>{status.threads} threads</small></div>
    {#if miner.active && miner.points.length > 1}<Spark neutral tall values={miner.points.slice(-60).map(p => p.speed)}/>{/if}
    <div class="line">
      <small>{status.running && status.epoch !== null ? status.taken + ' shares this hour' : 'Idle'} · {full ? total : ornText(Number(total),undefined,4)} ORN today</small>
      {#if miner.active || miner.view.configured}
        <button class="action" disabled={!!miner.pending || miner.stale || (!miner.active && snapshot.overview.offline)} onclick={toggle}>{miner.active ? 'Stop' : 'Start'}</button>
      {:else}<button class="action" onclick={() => open('Mining')}>Set up</button>{/if}
    </div>
    {#if full}
      <div class="line"><b>Today’s mining activity</b><button class="action" onclick={() => open('Mining')}>Open Mining</button></div>
      {#each rewards as r}<div class="line">{new Date(r.time * 1000).toLocaleTimeString()} <span class="gain">+{r.amount} ORN</span></div>
      {:else}<p>No mining rewards yet today.</p>{/each}
    {/if}
  {:else}<p>Miner unavailable</p>{/if}
{:else if rays}
  <div class="lead"><strong>{rays.balance}</strong> Rays</div>
  <div class="facts pairs">
    <div><small>Today</small><b>{rays.today} Rays</b></div>
    <div><small>Pending</small><b>{rays.pending} Rays</b></div>
    <div><small>Active days</small><b>{rays.streak.filter(Boolean).length} of 7</b></div>
    <div><small>Next payout</small><b>{rays.settles ? new Date(rays.settles * 1000).toLocaleDateString() : '—'}</b></div>
  </div>
  {#if full}
    {#each rays.events.slice(0,10) as e}<div class="line">{new Date(e.at * 1000).toLocaleDateString()}<span>{e.kind}</span><b>{e.rays} Rays</b></div>{/each}
  {/if}
{:else}<p>{signedIn ? 'Rays unavailable' : 'Sign in to see your Rays.'}</p>{/if}
