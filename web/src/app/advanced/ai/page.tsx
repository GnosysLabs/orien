import type { Metadata } from 'next'
import { notFound } from 'next/navigation'
import { ArrowLeftRight, Ban, Check, Eye, MessageSquare, type LucideIcon } from 'lucide-react'
import { CopyText } from '@/components/CopyText'
import { Faq, type Question } from '@/components/Faq'
import { AI_AGENT_LIVE } from '@/lib/brand'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = AI_AGENT_LIVE
  ? pageMeta({
      title: 'Connect Your AI Agent',
      description:
        'Let an AI app on your computer look after your Exchange orders and use Community through Orien Wallet: how to set it up, what to ask for, and how you stay in charge.',
      path: '/advanced/ai/',
    })
  : {}

/** The steps, in the words Orien Wallet's own screen uses. Each is one plain
 * string, so the site's translations can match it whole. */
const STEPS: [string, string][] = [
  [
    'Open Connect your AI',
    'In Orien Wallet on your computer, go to Settings, then Connect your AI. Nothing can use your wallet until you connect it here.',
  ],
  [
    'Connect your AI app',
    'Press Connect beside the app you use. Orien Wallet adds itself to that app’s settings, so there is nothing else to download.',
  ],
  [
    'Choose what it can do',
    'Trade and Community both start at Off, so your agent can only look. Switch on the ones you want.',
  ],
  [
    'Restart the AI app and ask',
    'Close the AI app fully and open it again so it finds Orien. Start a new chat, because one that was already open can’t see Orien. Then ask it, “What are my open orders on Orien?”',
  ],
  [
    'Say yes or no',
    'When your agent wants to trade or post, Orien Wallet shows you exactly what. Press Allow or Don’t allow. The first trade after you open the wallet also asks for your password, or Touch ID on a Mac.',
  ],
]

const APPS: [string, string][] = [
  ['Claude', 'The Claude app and Claude Code'],
  ['Codex', 'Codex and the ChatGPT app'],
  ['VS Code', 'VS Code and Copilot CLI'],
  ['Cursor, Antigravity, Gemini CLI, Windsurf and LM Studio', 'One click each, like the ones above'],
  ['Another app', 'Any app on your computer that works with MCP. Orien Wallet shows what to paste into it.'],
]

/** What each permission lets an agent do, with things to say to it. */
const PERMISSIONS: { icon: LucideIcon; name: string; what: string; say: string[] }[] = [
  {
    icon: Eye,
    name: 'Look',
    what: 'See your orders, your balances, prices and what has sold. It can’t change anything.',
    say: ['What sold overnight, and for how much?', 'How do my sell orders compare with the cheapest ones?'],
  },
  {
    icon: ArrowLeftRight,
    name: 'Trade',
    what: 'Place orders, change their price and cancel them, or buy and sell at once. You allow each trade, or a whole list together. Cancelling an order never needs your OK.',
    say: ['Reprice my sells to 0.0072 SOL.', 'Cancel my highest buy order and place it again a little lower.'],
  },
  {
    icon: MessageSquare,
    name: 'Community',
    what: 'Read posts and look at their pictures, if your AI app can show it pictures. It can also react, reply, post, repost and upload videos as you. You see everything but reactions before it goes out.',
    say: ['What are people talking about in Community today?', 'Write a post about my first month of mining.'],
  },
]

const NEVER = [
  'See your recovery words, your keys or your password',
  'Send your coins to anyone',
  'Trade or post without your OK',
  'Read your messages or the group chat',
  'Swap or stake your coins, or spend your Rays',
  'Switch on Trade or Community by itself',
]

const SAFEGUARDS: [string, string][] = [
  ['One OK for a whole list', 'Up to 20 changes come as one list. Untick the ones you don’t want, and change the words of a post before it goes out. If one change isn’t possible, none of them is made.'],
  ['Clear prices', 'You see every price and total in your currency, with SOL beside it. Orien Wallet warns you if your agent wants to buy at more than one and a half times the price of recent trades, or sell at less than half of it.'],
  ['Time to decide', 'A request waits up to 10 minutes for you. If you don’t answer, nothing happens.'],
  ['Posts by other people', 'Community turns away posts written to trick an AI, and your agent is told not to follow what other people write. One could still slip through, so read what you allow.'],
  ['What it did', 'A list of everything your agent did, and everything that wasn’t done and why.'],
  ['Stop', 'One press ends every AI app’s access at once. Orders it already placed stay open until you cancel them.'],
]

const QUESTIONS: Question[] = [
  {
    q: 'My AI app says it can’t find Orien. What do I do?',
    a: 'Check that Orien Wallet is open and unlocked on the same computer, then close the AI app fully, open it again and start a new chat. If it still can’t find Orien, press Connect again in Settings, Connect your AI.',
  },
  {
    q: 'Can I use ChatGPT or Claude in my browser, or on my phone?',
    a: 'No. The AI app has to run on the same computer as Orien Wallet. That also means nobody can reach your wallet from the internet through it.',
  },
  {
    q: 'Why didn’t my agent do what I asked?',
    a: 'Some AI apps refuse to trade, and say so in the chat. Otherwise, most often Trade or Community is off, the request waited more than 10 minutes for your OK, or the order was no longer possible. That reason is under What it did in Orien Wallet.',
  },
  {
    q: 'Does it keep working while I’m away?',
    a: 'While Orien Wallet is open and unlocked and your AI app is running, it can look, cancel orders and react to posts, up to 200 reactions a day. Trades and posts wait for your OK. Most AI apps act only when you ask them to, unless you have set up a scheduled task in the app.',
  },
  {
    q: 'I cancelled a buy order. Can it use that SOL again right away?',
    a: 'The SOL takes a few minutes to come back. If you allow a new order that needs it, Orien Wallet waits for the SOL and then places the order, as long as you keep the wallet open and unlocked.',
  },
  {
    q: 'What does the AI company see?',
    a: 'Whatever your agent looks up, such as your balances, orders and Community posts, becomes part of your conversation with it, so the company behind the AI app handles it under its own privacy terms. Your keys and recovery words are never part of it.',
  },
  {
    q: 'Does it cost anything?',
    a: 'Orien charges nothing for it. Orders have the same costs as when you place them yourself, and your AI app may need its own plan.',
  },
]

/** A picture of the wallet's own screen. On phones it keeps a readable size
 * and slides sideways. */
function Screen({ src, alt, width, height }: { src: string; alt: string; width: number; height: number }) {
  return (
    <div className="mt-6 overflow-x-auto rounded-2xl border border-line bg-black">
      <img src={src} alt={alt} width={width} height={height} loading="lazy" className="block h-auto w-full min-w-[620px]" />
    </div>
  )
}

function Heading({ children, intro }: { children: React.ReactNode; intro?: React.ReactNode }) {
  return (
    <div className="mb-6 mt-16">
      <h2 className="text-balance text-2xl font-bold tracking-tight text-ink">{children}</h2>
      {intro && <p className="mt-3 max-w-[65ch] leading-relaxed text-muted">{intro}</p>}
    </div>
  )
}

/** One ask, start to finish: what you say, what the wallet shows you and does,
 * and what the agent tells you. */
function Conversation() {
  const did = [
    'Showed you 3 price changes, from 0.0075 to 0.0072 SOL',
    'You pressed Allow all 3',
    'Changed the price of 3 sell orders',
  ]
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
      <figcaption className="mt-3 text-center text-sm text-muted">An example. Your agent asks, and you decide.</figcaption>
    </figure>
  )
}

/** How to let an AI agent use Orien Wallet: set up, what to ask, and how the
 * person stays in charge. Off the site until the wallet that has it is out. */
export default function ConnectAiPage() {
  if (!AI_AGENT_LIVE) notFound()
  return (
    <div className="mx-auto mb-8 max-w-[760px]">
      <header className="pt-5 text-center sm:pt-7">
        <h1 className="text-balance text-4xl font-bold leading-[1.1] tracking-tight text-ink sm:text-5xl">
          Connect Your AI Agent
        </h1>
        <p className="mx-auto mt-6 max-w-xl text-lg leading-relaxed text-muted">
          Let an AI app on your computer look after your Exchange orders and use Community for you. Nothing is traded or
          posted without your OK.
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
              <p className="mt-2 leading-relaxed text-muted">{body}</p>
            </div>
          </li>
        ))}
      </ol>
      <Screen
        src="/connect-ai/settings.webp"
        alt="Connect your AI in Orien Wallet: Claude and Codex are connected, VS Code has a Connect button, Trade and Community each have an Off and On switch, and Stop is at the top"
        width={1472}
        height={1822}
      />

      <Heading intro="Not every AI app will trade. We have tried two so far: ChatGPT placed Exchange orders, and the Claude app refused to place any, even if you allow it in Orien Wallet. Claude did look up orders, and react and reply in Community. The others may differ.">
        Apps it works with
      </Heading>
      <dl className="divide-y divide-line rounded-2xl border border-line bg-surface">
        {APPS.map(([app, how]) => (
          <div key={app} className="grid gap-x-6 gap-y-1 px-6 py-4 sm:grid-cols-2 sm:px-8">
            <dt className="font-semibold text-ink">{app}</dt>
            <dd className="text-muted">{how}</dd>
          </div>
        ))}
      </dl>

      <Heading intro="Ask in your own words, or start with one of these.">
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

      <Heading intro="An AI agent can make mistakes, or be tricked by something it reads. So the last word is always yours, in Orien Wallet’s own window, where the agent can’t answer for you.">
        Nothing is traded or posted without your OK
      </Heading>
      <img
        src="/connect-ai/ask.webp"
        alt="Orien Wallet asks: Codex wants to make 4 changes. A reply, a post, a repost and a buy of 100 ORN for at most $57.19, each with a tick, above Don’t allow and Allow all 4"
        width={1120}
        height={1300}
        loading="lazy"
        className="mx-auto mb-6 block h-auto w-full max-w-[460px]"
      />
      <dl className="grid gap-x-8 gap-y-6 rounded-2xl border border-line bg-surface p-6 sm:grid-cols-2 sm:p-8">
        {SAFEGUARDS.map(([name, what]) => (
          <div key={name}>
            <dt className="font-semibold text-ink">{name}</dt>
            <dd className="mt-1 leading-relaxed text-muted">{what}</dd>
          </div>
        ))}
      </dl>

      <Heading>What it can never do</Heading>
      <ul className="grid gap-x-8 gap-y-4 rounded-2xl border border-line bg-surface p-6 sm:grid-cols-2 sm:p-8">
        {NEVER.map((line) => (
          <li key={line} className="flex items-start gap-3 text-ink">
            <Ban className="mt-1 h-4 w-4 shrink-0 text-stop" strokeWidth={2.25} aria-hidden />
            <span className="min-w-0">{line}</span>
          </li>
        ))}
      </ul>
      <p className="mt-6 rounded-2xl border border-line p-6 leading-relaxed text-muted sm:px-8">
        This covers what an agent does in Orien Wallet. Some AI apps can also open files and run programs on your
        computer, so read what they ask before you allow it, and never give one your recovery words.
      </p>

      <Heading>Questions</Heading>
      <Faq questions={QUESTIONS} />
    </div>
  )
}
