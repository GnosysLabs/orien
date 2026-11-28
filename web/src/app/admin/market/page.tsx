'use client'

import Link from 'next/link'
import { ago, formatOrn } from '@/lib/market'
import { Action, Card, DailyChart, Frame, Table, usePoll, type Overview } from '../parts'

/** Market: sign-ups, messages and swaps by day, and the newest listings. */
export default function AdminMarket() {
  const overview = usePoll<Overview>('/overview', 30_000)
  const reload = () => void overview.reload()
  return (
    <Frame title="Market" overview={overview}>
      {(data) => {
        const m = data.market
        return (
          <>
            <section className="grid gap-3 lg:grid-cols-3">
              <DailyChart title="Sign-ups per day" data={m.daily.map((d) => ({ date: d.date, value: d.signups }))} />
              <DailyChart title="Messages per day" data={m.daily.map((d) => ({ date: d.date, value: d.messages }))} />
              <DailyChart title="Swaps done per day" data={m.daily.map((d) => ({ date: d.date, value: d.swaps }))} />
            </section>
            <Card title="Newest listings">
              <Table
                head={['Listing', 'Seller', 'Price', 'Posted', '']}
                rows={m.recent_listings.map((l) => [
                  <Link key="t" href={`/marketplace/listing/?id=${l.id}`} className="font-semibold text-ink hover:text-pearl">
                    {l.title}
                    {l.removed ? <span className="ml-1.5 text-xs font-normal text-stop">taken down</span> : !l.open && <span className="ml-1.5 text-xs font-normal text-muted">closed</span>}
                  </Link>,
                  l.seller_name,
                  `${formatOrn(l.price)} ORN`,
                  ago(l.created),
                  l.removed ? '' : <Action key="a" label="Take down" ask="Why is it being taken down? (shown to no one but you)" path={`/listings/${l.id}/remove`} onDone={reload} />,
                ])}
                empty="No listings yet."
              />
            </Card>
          </>
        )
      }}
    </Frame>
  )
}
