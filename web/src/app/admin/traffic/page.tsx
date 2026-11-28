'use client'

import { DailyChart, Frame, Traffic, usePoll, type Overview } from '../parts'

/** Traffic: the website's visitors, pages, downloads and ads, and sign-ups,
 * messages and swaps by day. */
export default function AdminTraffic() {
  const overview = usePoll<Overview>('/overview', 30_000)
  return (
    <Frame title="Traffic" overview={overview}>
      {(data) => {
        const m = data.market
        return (
          <>
            <section className="grid gap-3 lg:grid-cols-3">
              <DailyChart title="Sign-ups per day" data={m.daily.map((d) => ({ date: d.date, value: d.signups }))} />
              <DailyChart title="Messages per day" data={m.daily.map((d) => ({ date: d.date, value: d.messages }))} />
              <DailyChart title="Swaps done per day" data={m.daily.map((d) => ({ date: d.date, value: d.swaps }))} />
            </section>
            <Traffic />
          </>
        )
      }}
    </Frame>
  )
}
