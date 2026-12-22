import type { Metadata } from 'next'
import { notFound } from 'next/navigation'
import { ArrowLeftRight, Ban, Check, Eye, MessageCircle, type LucideIcon } from 'lucide-react'
import { CopyText } from '@/components/CopyText'
import { Faq, type Question } from '@/components/Faq'
import { AI_AGENT_LIVE } from '@/lib/brand'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = AI_AGENT_LIVE
  ? pageMeta({
      title: 'Connect Your AI Agent',
      description:
        'Let Claude, ChatGPT, Codex or another AI agent manage your Exchange orders and post to the Community through Orien Wallet: how to set it up, what to ask for, and the limits that keep your coins safe.',
      path: '/advanced/ai/',
    })
  : {}

/** The steps, in the words Orien Wallet's own screen uses. */
const STEPS: [string, React.ReactNode][] = [
  [
    'Open Connect your AI',
    <>In Orien Wallet on your computer, go to <strong>Settings</strong>, then <strong>Connect your AI</strong>. It is off until you turn it on.</>,
  ],
  [
    'Pick your AI app',
    <>Press <strong>Connect</strong> beside the app you use. Orien Wallet adds itself to that app’s settings, so there is nothing else to download.</>,
  ],
  [
    'Choose what it may do',
    <>Allow it to look, to trade, to post, or any mix of them, and set the most it may spend in a day. Then approve once with Touch ID or your password.</>,
  ],
  [
    'Restart the AI app and ask',
    <>Close the AI app fully and open it again so it finds Orien. Then ask it, “What’s in my Orien wallet?”</>,
  ],
]

const APPS: [string, string][] = [
  ['Claude desktop app', 'One click'],
  ['Claude Code', 'One click'],
  ['ChatGPT desktop app', 'One click, shared with Codex'],
  ['Codex', 'One click, for its command line and editor extension'],
  ['Cursor and other agents that support MCP', 'Copy one line from Orien Wallet into the app’s settings'],
]

/** What each permission lets an agent do, with things to say to it. */
const PERMISSIONS: { icon: LucideIcon; name: string; what: string; say: string[] }[] = [
  {
    icon: Eye,
    name: 'Look',
    what: 'See your balances, your open orders, the order book and what has sold. It can’t change anything.',
    say: ['What sold overnight, and for how much?', 'How do my sell orders compare with the cheapest ones?'],
  },
  {
    icon: ArrowLeftRight,
    name: 'Trade',
    what: 'Place, cancel and reprice your orders on the Exchange, up to your daily limit.',
    say: ['Reprice my sells to 0.0072 SOL.', 'Cancel my highest buy order and place it again a little lower.'],
  },
  {
    icon: MessageCircle,
    name: 'Post',
    what: 'Write posts, reply and react in the Community, and upload videos, all under your name.',
    say: ['Post this photo to the Community with a short caption.', 'Upload this video and write a good title for it.'],
  },
]

const NEVER = [
  'See your recovery words, your keys or your password',
  'Send your coins to anyone',
  'Raise its own limit or give itself more permissions',
  'Do anything while Orien Wallet is closed or locked',
]

const SAFEGUARDS: [string, string][] = [
  ['A daily limit', 'You choose the most it may spend in a day. Orien Wallet does the counting and refuses anything over it, whatever the AI says.'],
  ['Ask me every time', 'Turn this on to approve each action yourself. It’s a good way to start.'],
  ['A log', 'Orien Wallet lists everything your agent did and everything it was refused.'],
  ['A stop button', 'One press cuts the agent off. Orders it already placed stay open until you cancel them.'],
]

const QUESTIONS: Question[] = [
  {
    q: 'My AI app says it can’t find Orien. What do I do?',
    a: 'Check that Orien Wallet is open and unlocked on the same computer, then close the AI app fully and open it again. If it still can’t find Orien, press Connect again in Settings, Connect your AI.',
  },
  {
    q: 'Can I use ChatGPT or Claude in my browser, or on my phone?',
    a: 'No. The AI app has to run on the same computer as Orien Wallet. That also means nobody can reach your wallet from the internet through it.',
  },
  {
    q: 'Why did it say no to an order?',
    a: 'Most often the order would go over your daily limit, or the agent doesn’t have the Trade permission. The log in Orien Wallet gives the reason. You can change both in Settings, Connect your AI.',
  },
  {
    q: 'Does it keep working while I’m away?',
    a: 'It works while Orien Wallet is open and unlocked and your AI app is running. Most AI apps act only when you ask them to, unless you have set up a scheduled task in the app.',
  },
  {
    q: 'What does the AI company see?',
    a: 'Whatever your agent looks up, such as your balances and orders, becomes part of your conversation with it, so the company behind the AI app handles it under its own privacy terms. Your keys and recovery words are never part of it.',
  },
  {
    q: 'Does it cost anything?',
    a: 'Orien charges nothing for it. Orders have the same costs as when you place them yourself, and your AI app may need its own plan.',
  },
]

function Heading({ children, intro }: { children: React.ReactNode; intro?: React.ReactNode }) {
  return (
    <div className="mb-6 mt-16">
      <h2 className="text-balance text-2xl font-bold tracking-tight text-ink">{children}</h2>
      {intro && <p className="mt-3 max-w-[65ch] leading-relaxed text-muted">{intro}</p>}
    </div>
  )
}

/** One ask, start to finish: what you say, what the wallet checks and does,
 * and what the agent tells you. */
function Conversation() {
  const did = ['Cancelled 3 sell orders at 0.0075 SOL', 'Placed them again at 0.0072 SOL', 'Within today’s limit']
  return (
    <figure className="mt-10">
      <div className="space-y-4 rounded-2xl border border-line bg-surface p-5 sm:p-8">
        <p className="ml-auto w-fit max-w-[85%] rounded-2xl rounded-br-md bg-raised px-4 py-3 text-ink">
          Reprice my sells to 0.0072 SOL.
        </p>
        <div className="rounded-xl border border-line bg-bg p-4 sm:p-5">
          <p className="flex items-center gap-2 text-sm font-semibold text-ink">
            <span className="orien-mark pearl-fill text-base" aria-hidden />
            Orien Wallet
          </p>
          <ul className="mt-3 space-y-2 text-sm text-muted">
            {did.map((line) => (
              <li key={line} className="flex items-start gap-2.5">
                <Check className="mt-0.5 h-4 w-4 shrink-0 text-go" strokeWidth={2.5} aria-hidden />
                <span className="min-w-0">{line}</span>
              </li>
            ))}
          </ul>
        </div>
        <p className="w-fit max-w-[85%] rounded-2xl rounded-bl-md border border-line px-4 py-3 text-ink">
          Done. Your three sell orders are now at 0.0072 SOL.
        </p>
      </div>
      <figcaption className="mt-3 text-center text-sm text-muted">An example. Your agent asks, and Orien Wallet decides.</figcaption>
    </figure>
  )
}

/** How to let an AI agent use Orien Wallet: set up, what to ask, and what
 * keeps the coins safe. Off the site until the wallet that has it is out. */
export default function ConnectAiPage() {
  if (!AI_AGENT_LIVE) notFound()
  return (
    <div className="mx-auto mb-8 max-w-[760px]">
      <header className="pt-5 text-center sm:pt-7">
        <h1 className="text-balance text-4xl font-bold leading-[1.1] tracking-tight text-ink sm:text-5xl">
          Connect Your AI Agent
        </h1>
        <p className="mx-auto mt-6 max-w-xl text-lg leading-relaxed text-muted">
          Let Claude, ChatGPT or Codex manage your Exchange orders and post to the Community for you. You set the limits,
          and your wallet enforces them.
        </p>
      </header>

      <Conversation />

      <Heading intro="You need Orien Wallet on a Mac, Windows or Linux computer, and an AI app on that same computer.">
        Set it up
      </Heading>
      <ol className="divide-y divide-line rounded-2xl border border-line bg-surface">
        {STEPS.map(([title, body], index) => (
          <li key={title} className="flex gap-5 p-6 sm:p-8">
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-raised text-sm font-bold text-ink">
              {index + 1}
            </span>
            <div className="min-w-0 flex-1 pt-1">
              <h3 className="text-lg font-bold tracking-tight text-ink">{title}</h3>
              <p className="mt-2 leading-relaxed text-muted [&_strong]:font-semibold [&_strong]:text-ink">{body}</p>
            </div>
          </li>
        ))}
      </ol>

      <Heading>Apps it works with</Heading>
      <dl className="divide-y divide-line rounded-2xl border border-line bg-surface">
        {APPS.map(([app, how]) => (
          <div key={app} className="grid gap-x-6 gap-y-1 px-6 py-4 sm:grid-cols-2 sm:px-8">
            <dt className="font-semibold text-ink">{app}</dt>
            <dd className="text-muted">{how}</dd>
          </div>
        ))}
      </dl>

      <Heading intro="You turn each of these on or off on its own. Ask in your own words, or start with one of these.">
        What it can do
      </Heading>
      <div className="divide-y divide-line rounded-2xl border border-line bg-surface">
        {PERMISSIONS.map(({ icon: Icon, name, what, say }) => (
          <section key={name} className="p-6 sm:p-8">
            <h3 className="flex items-center gap-3 text-lg font-bold tracking-tight text-ink">
              <Icon className="h-5 w-5 shrink-0 text-pearl" strokeWidth={1.75} aria-hidden />
              {name}
            </h3>
            <p className="mt-2 leading-relaxed text-muted">{what}</p>
            <div className="mt-4 space-y-2">
              {say.map((text) => (
                <CopyText key={text} text={text} words />
              ))}
            </div>
          </section>
        ))}
      </div>

      <Heading>What it can never do</Heading>
      <ul className="grid gap-x-8 gap-y-4 rounded-2xl border border-line bg-surface p-6 sm:grid-cols-2 sm:p-8">
        {NEVER.map((line) => (
          <li key={line} className="flex items-start gap-3 text-ink">
            <Ban className="mt-1 h-4 w-4 shrink-0 text-stop" strokeWidth={2.25} aria-hidden />
            <span className="min-w-0">{line}</span>
          </li>
        ))}
      </ul>

      <Heading
        intro="An AI agent reads posts and web pages, and someone could write one meant to trick it. So the limits live in your wallet, where the agent can’t change them. The most a tricked agent could spend is what is left of that day’s limit, so set one you’re comfortable with."
      >
        How your coins stay safe
      </Heading>
      <dl className="grid gap-x-8 gap-y-6 rounded-2xl border border-line bg-surface p-6 sm:grid-cols-2 sm:p-8">
        {SAFEGUARDS.map(([name, what]) => (
          <div key={name}>
            <dt className="font-semibold text-ink">{name}</dt>
            <dd className="mt-1 leading-relaxed text-muted">{what}</dd>
          </div>
        ))}
      </dl>

      <Heading>Questions</Heading>
      <Faq questions={QUESTIONS} />
    </div>
  )
}
