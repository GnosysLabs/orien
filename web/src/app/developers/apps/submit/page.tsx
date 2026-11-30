import type { Metadata } from 'next'
import { pageMeta } from '@/lib/seo'
import { SubmitApp } from '../submit-app'

export const metadata: Metadata = {
  ...pageMeta({
    title: 'Submit an app: Orien Mini Apps',
    description: 'Send a mini app or a new version for review, follow its decision, and read the rules every Orien Wallet app follows.',
    path: '/developers/apps/submit/',
  }),
}

const RULES: { title: string; points: string[] }[] = [
  {
    title: 'Be clear about payments',
    points: [
      'Say in your description and about text what people pay for and how much.',
      'Ask for ORN only through the wallet’s own prompt, once per thing bought, to an address you control.',
      'No surprise, repeated or hidden payment prompts.',
    ],
  },
  {
    title: 'Never imitate the wallet',
    points: [
      'No look-alike wallet prompts, and never ask for a recovery phrase, a password or a private key.',
      'Never tell people to send ORN anywhere outside the wallet’s prompt.',
    ],
  },
  {
    title: 'Respect people’s data',
    points: [
      'List every server your app talks to in orien-app.json; the wallet blocks all others.',
      'Send only what the app needs, and say in the about text what leaves the computer and why.',
    ],
  },
  {
    title: 'Readable code',
    points: [
      'No obfuscated or packed code of your own, and no running code downloaded after review.',
      'If your files are built from other code, include it in a source folder. It stays private and is only used for review.',
      'Stay in your sandbox: never try to reach the wallet’s inner workings.',
    ],
  },
  {
    title: 'Content',
    points: ['Nothing illegal, harmful, hateful, deceptive or adult.', 'Use only names, art, music and code you have the right to use.'],
  },
  {
    title: 'A finished app, shown honestly',
    points: [
      'It works as described: no placeholders or empty shells.',
      'A square icon of at least 512 × 512 pixels, and 1 to 8 screenshots of the real app.',
      'A one-line description of up to 80 characters, and the category it truly belongs in.',
    ],
  },
  {
    title: 'Updates and review',
    points: [
      'Only approved Orien developers can submit apps. Apply once, with a short application and an ID check.',
      'Orien reviews every version in depth, code included, before anyone gets it.',
      'Each update needs a higher version number. One version per app can wait for review at a time, and up to 5 submissions in all.',
      'An app’s id is yours once you first send it.',
      'Orien may change an app’s category, decline a version, or take an app out of Discover if it breaks these rules. People who added it keep their copy.',
    ],
  },
]

export default function SubmitAppPage() {
  return (
    <main className="mx-auto max-w-[860px] px-5 pb-24 pt-14">
      <a
        href="/developers/apps/"
        className="inline-flex h-9 items-center rounded-full border border-line px-4 text-sm font-semibold text-muted transition hover:text-ink"
      >
        ← Orien Mini Apps
      </a>
      <h1 className="mt-8 text-3xl font-bold tracking-tight text-ink sm:text-4xl">Submit an app</h1>
      <p className="mt-4 max-w-[640px] text-base leading-relaxed text-muted">
        Send your app or a new version for review, follow its decision, and see your apps in Discover. Every app follows the rules for apps.
      </p>

      <div className="mt-10">
        <SubmitApp>
          <section className="space-y-6">
            <div className="space-y-1.5">
              <h2 className="text-xl font-semibold text-ink">Rules for apps</h2>
              <p className="text-sm leading-relaxed text-muted">What every app in Discover follows. Reviews check each one.</p>
            </div>
            <ol className="space-y-4">
              {RULES.map((rule, i) => (
                <li key={rule.title} className="flex gap-4 rounded-2xl border border-line bg-surface p-6">
                  <span className="flex h-8 w-8 flex-none items-center justify-center rounded-full bg-raised text-sm font-semibold text-ink">
                    {i + 1}
                  </span>
                  <div className="min-w-0">
                    <h3 className="text-base font-semibold text-ink">{rule.title}</h3>
                    <ul className="mt-2.5 space-y-2">
                      {rule.points.map((p) => (
                        <li key={p} className="flex gap-2.5 text-sm leading-relaxed text-muted">
                          <span className="mt-2 h-1 w-1 flex-none rounded-full bg-muted" aria-hidden="true" />
                          {p}
                        </li>
                      ))}
                    </ul>
                  </div>
                </li>
              ))}
            </ol>
          </section>
        </SubmitApp>
      </div>
    </main>
  )
}
