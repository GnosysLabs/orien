'use client'

import { Frame, Traffic, usePoll, type Overview } from '../parts'

/** Traffic: the website's visitors, pages, downloads and ads. */
export default function AdminTraffic() {
  const overview = usePoll<Overview>('/overview', 30_000)
  return (
    <Frame title="Traffic" overview={overview}>
      {() => <Traffic />}
    </Frame>
  )
}
