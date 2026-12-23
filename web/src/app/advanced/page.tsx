import type { Metadata } from 'next'
import Link from 'next/link'
import { ArrowRight, Bot, Container, Server, ShieldCheck, Terminal } from 'lucide-react'
import { CopyText } from '@/components/CopyText'
import { AI_AGENT_LIVE } from '@/lib/brand'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = pageMeta({
  title: 'Advanced: the orien command line, HiveOS, Docker and validators',
  description:
    'Mine ORN from a terminal, on HiveOS rigs or on any Linux server with Docker, and run a validator.',
  path: '/advanced/',
})

/** For people running servers and rigs: the command line, HiveOS, Docker and validators. */
export default function AdvancedPage() {
  return (
    <div className="mx-auto mb-8 max-w-[760px]">
      <header className="pb-6 pt-5 text-center sm:pt-7">
        <p className="mb-4 text-xs font-semibold uppercase tracking-[0.2em] text-muted">Advanced</p>
        <h1 className="text-balance text-4xl font-bold leading-[1.1] tracking-tight text-ink sm:text-5xl">
          Servers, rigs and the command line
        </h1>
        <p className="mx-auto mt-6 max-w-xl text-lg leading-relaxed text-muted">
          Mine on many machines at once, from a terminal, or run a validator.
        </p>
      </header>

      <section id="cli" className="mt-6 scroll-mt-24 rounded-2xl border border-line bg-surface">
        <div className="flex items-center gap-4 p-6 sm:px-8">
          <Terminal className="h-5 w-5 shrink-0 text-pearl" strokeWidth={1.75} aria-hidden />
          <div className="min-w-0 flex-1">
            <h2 className="block text-lg font-bold text-ink">The command line</h2>
            <span className="block text-sm text-muted">
              The orien program does everything in a terminal, and runs validators.
            </span>
          </div>
        </div>

        <div className="space-y-10 border-t border-line p-6 leading-relaxed text-muted sm:p-8 [&_strong]:font-semibold [&_strong]:text-ink">
          <div className="space-y-4">
            <h3 className="text-lg font-bold tracking-tight text-ink">Install orien</h3>
            <p>Paste one line into a terminal. It picks the right version for your computer and checks it first.</p>
            <CopyText label="Mac and Linux" text="curl -fsSL https://orien.network/install.sh | sh" />
            <CopyText label="Windows (PowerShell)" text="irm https://orien.network/install.ps1 | iex" />
            <p className="text-sm">
              Then open a new terminal window. orien uses the same wallet as Orien Wallet, so you can use both.
            </p>
          </div>

          <div className="space-y-4">
            <h3 className="text-lg font-bold tracking-tight text-ink">Everyday commands</h3>
            <CopyText label="Make a wallet" text="orien wallet new" />
            <CopyText label="Restore one with its 24 words" text="orien wallet restore" />
            <CopyText label="Find how many cores earn the most, once" text="orien benchmark" />
            <CopyText label="Mine (press Ctrl-C to stop)" text="orien mine" />
            <CopyText label="Mine and show in Orien Wallet's Your rigs (the code is under Mining, Your rigs, Add a rig)" text="orien mine YOUR_ORN_ADDRESS --pair YOUR_CODE" />
            <CopyText label="Your balance" text="orien balance" />
            <CopyText label="Your address, to share with whoever pays you" text="orien wallet address" />
            <CopyText label="Pay someone" text="orien send --to THEIR_ADDRESS --amount 5" />
            <CopyText label="Update, only to releases signed by Orien" text="orien update" />
          </div>

        </div>
      </section>

      <section id="hiveos" className="mt-6 scroll-mt-24 rounded-2xl border border-line bg-surface">
        <div className="flex items-center gap-4 p-6 sm:px-8">
          <Server className="h-5 w-5 shrink-0 text-pearl" strokeWidth={1.75} aria-hidden />
          <div className="min-w-0 flex-1">
            <h2 className="block text-lg font-bold text-ink">Mining rigs on HiveOS</h2>
            <span className="block text-sm text-muted">
              Orien is a HiveOS custom miner: one flight sheet sets every rig mining.
            </span>
          </div>
        </div>

        <div className="space-y-10 border-t border-line p-6 leading-relaxed text-muted sm:p-8 [&_strong]:font-semibold [&_strong]:text-ink">
          <div className="space-y-4">
            <h3 className="text-lg font-bold tracking-tight text-ink">Make a flight sheet</h3>
            <p>
              In the HiveOS dashboard, add a wallet for the coin ORN with your ORN address. Then make a flight sheet with
              that wallet, the pool “Configure in miner” and the miner “Custom”, press “Setup Miner Config”, and fill it
              in:
            </p>
            <CopyText label="Installation URL" text="https://orien.network/downloads/hiveos/orien-1.3.tar.gz" />
            <CopyText label="Hash algorithm" text="randomx" />
            <CopyText label="Wallet and worker template" text="%WAL%" />
            <CopyText label="Pool URL" text="orien.network" />
            <CopyText label="Extra config arguments: empty mines on every core; this uses 8" text="--threads 8" />
            <CopyText label="Add to Extra config arguments to show each rig in Orien Wallet's Your rigs, by its worker name" text="--pair YOUR_CODE" />
          </div>

          <div className="space-y-4">
            <h3 className="text-lg font-bold tracking-tight text-ink">Apply it to your rigs</h3>
            <p>
              Choose the rigs, as many as you like, and apply the flight sheet. Each shows its hashrate and uptime in the
              dashboard, and all of them mine for your address. The miner keeps itself up to date with each signed
              release.
            </p>
            <p className="text-sm">
              It needs about 2.5 GB of memory for full speed; with less, it mines in a slower mode.
            </p>
          </div>
        </div>
      </section>

      <section id="docker" className="mt-6 scroll-mt-24 rounded-2xl border border-line bg-surface">
        <div className="flex items-center gap-4 p-6 sm:px-8">
          <Container className="h-5 w-5 shrink-0 text-pearl" strokeWidth={1.75} aria-hidden />
          <div className="min-w-0 flex-1">
            <h2 className="block text-lg font-bold text-ink">Servers with Docker</h2>
            <span className="block text-sm text-muted">
              One command sets any Linux server mining, on x86 or ARM.
            </span>
          </div>
        </div>

        <div className="space-y-10 border-t border-line p-6 leading-relaxed text-muted sm:p-8 [&_strong]:font-semibold [&_strong]:text-ink">
          <div className="space-y-4">
            <h3 className="text-lg font-bold tracking-tight text-ink">Start mining</h3>
            <p>
              Run this with your ORN address. It mines on every core, starts again after a restart, and keeps itself up
              to date with each signed release.
            </p>
            <CopyText label="Command" text="docker run -d --restart unless-stopped --name orien oriennetwork/miner YOUR_ORN_ADDRESS" />
            <CopyText label="Or using half the processor" text="docker run -d --restart unless-stopped --name orien oriennetwork/miner YOUR_ORN_ADDRESS --cpu 50" />
            <CopyText label="Mine and show in Orien Wallet's Your rigs (the code is under Mining, Your rigs, Add a rig)" text="docker run -d --restart unless-stopped --name orien oriennetwork/miner YOUR_ORN_ADDRESS --pair YOUR_CODE" />
          </div>

          <div className="space-y-4">
            <h3 className="text-lg font-bold tracking-tight text-ink">Check on it</h3>
            <CopyText label="See how it's doing" text="docker logs -f orien" />
            <CopyText label="Stop mining" text="docker rm -f orien" />
            <p className="text-sm">
              It needs about 2.5 GB of memory for full speed; with less, it mines in a slower mode.
            </p>
          </div>
        </div>
      </section>

      <section id="validator" className="mt-6 scroll-mt-24 rounded-2xl border border-line bg-surface">
        <div className="flex items-center gap-4 p-6 sm:px-8">
          <ShieldCheck className="h-5 w-5 shrink-0 text-pearl" strokeWidth={1.75} aria-hidden />
          <div className="min-w-0 flex-1">
            <h2 className="block text-lg font-bold text-ink">Run a validator</h2>
            <span className="block text-sm text-muted">Check payments for the network and earn its fees.</span>
          </div>
        </div>
        <div className="space-y-4 border-t border-line p-6 leading-relaxed text-muted sm:p-8">
          <p>
              Validators check payments and earn the network’s fees, shared by stake. It takes at least 10,000 ORN and a
              server that stays on.
            </p>
            <Link
              href="/developers/validators/"
              className="inline-flex h-11 items-center gap-2 rounded-xl border border-line bg-bg px-5 text-sm font-semibold text-ink transition hover:border-pearl"
            >
              Read the validator guide <ArrowRight className="h-4 w-4" aria-hidden />
            </Link>
        </div>
      </section>

      {AI_AGENT_LIVE && (
        <section id="ai" className="mt-6 scroll-mt-24 rounded-2xl border border-line bg-surface">
          <div className="flex items-center gap-4 p-6 sm:px-8">
            <Bot className="h-5 w-5 shrink-0 text-pearl" strokeWidth={1.75} aria-hidden />
            <div className="min-w-0 flex-1">
              <h2 className="block text-lg font-bold text-ink">Connect Your AI Agent</h2>
              <span className="block text-sm text-muted">Let Claude, ChatGPT or Codex trade and post for you.</span>
            </div>
          </div>
          <div className="space-y-4 border-t border-line p-6 leading-relaxed text-muted sm:p-8">
            <p>
              Your agent can look after your Exchange orders and use Community through Orien Wallet. Nothing is traded or posted without your OK.
            </p>
            <Link
              href="/advanced/ai/"
              className="inline-flex h-11 items-center gap-2 rounded-xl border border-line bg-bg px-5 text-sm font-semibold text-ink transition hover:border-pearl"
            >
              How to connect it <ArrowRight className="h-4 w-4" aria-hidden />
            </Link>
          </div>
        </section>
      )}
    </div>
  )
}
