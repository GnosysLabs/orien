'use client'

import { AccountTable, Card, FindAccount, Frame, GroupChat, usePoll, type Overview } from '../parts'

/** People: finding an account, the newest ones, and the group chat's moderation. */
export default function AdminPeople() {
  const overview = usePoll<Overview>('/overview', 30_000)
  const reload = () => void overview.reload()
  return (
    <Frame title="People" overview={overview}>
      {(data) => (
        <>
          <FindAccount onChange={reload} />
          <Card title="Newest accounts">
            <AccountTable accounts={data.market.recent_accounts} onChange={reload} empty="No accounts yet." />
          </Card>
          <GroupChat />
        </>
      )}
    </Frame>
  )
}
