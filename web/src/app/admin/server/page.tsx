'use client'

import { bytes, Card, CloudflareEmailCard, EmailCard, Frame, NetworkView, Row, usePoll, type Overview } from '../parts'

/** Server: the validators, the disk, the emails and the services. */
export default function AdminServer() {
  const overview = usePoll<Overview>('/overview', 30_000)
  return (
    <Frame title="Server" overview={overview}>
      {(data) => (
        <>
          <h2 className="-mb-2 text-sm font-bold text-muted">Validators</h2>
          <NetworkView network={data.network} />
          <h2 className="-mb-2 text-sm font-bold text-muted">The server</h2>
          <section className="grid gap-3 lg:grid-cols-2">
            <Card title="Disk">
              {data.server.disk ? (
                <>
                  <Row label="Free">{bytes(data.server.disk.free)}</Row>
                  <Row label="Total">{bytes(data.server.disk.total)}</Row>
                  <Row label="Used">{Math.round((1 - data.server.disk.free / data.server.disk.total) * 100)}%</Row>
                </>
              ) : (
                <p className="text-sm text-muted">Could not read the disk.</p>
              )}
            </Card>
            <Card title="Validators">
              {data.validators ? (
                data.validators.map((v) => (
                  <Row key={v.seat} label={v.name}>
                    <span className={v.up ? 'text-go' : 'text-stop'}>{v.up ? `running · checkpoint ${v.epoch}` : 'not answering'}</span>
                  </Row>
                ))
              ) : (
                <p className="text-sm text-muted">The network did not answer.</p>
              )}
            </Card>
            {data.cloudflare_email && <CloudflareEmailCard email={data.cloudflare_email} />}
            {data.email && <EmailCard email={data.email} />}
            <Card title="Services on this server">
              {data.server.services.map((s) => (
                <Row key={s.name} label={s.name}>
                  <span className={s.state === 'active' ? 'text-go' : s.state === 'unknown' ? 'text-muted' : 'text-stop'}>{s.state}</span>
                </Row>
              ))}
            </Card>
          </section>
        </>
      )}
    </Frame>
  )
}
