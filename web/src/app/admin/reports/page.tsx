'use client'

import { AppReports, Frame, Reports, usePoll, type Overview, type Report } from '../parts'

/** Reports: what people reported on the Market and the community, and problems sent from Orien Wallet. */
export default function AdminReports() {
  const overview = usePoll<Overview>('/overview', 30_000)
  const reports = usePoll<{ reports: Report[] }>('/reports', 30_000)
  return (
    <Frame title="Reports" overview={overview}>
      {() => (
        <>
          <Reports reports={reports.data?.reports ?? null} onChange={() => void reports.reload()} />
          <AppReports />
        </>
      )}
    </Frame>
  )
}
