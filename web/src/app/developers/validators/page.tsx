import type { Metadata } from 'next'
import { AgentPrompt } from '@/components/AgentPrompt'
import { CopyText } from '@/components/CopyText'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = pageMeta({
  title: 'Run a validator',
  description:
    'How to run an Orien validator: the stake it needs, installing and starting it, the one port that must be open to the internet, keeping its key safe, people staking behind it, commission, the health checks Orien Wallet runs, staying up to date, and how to reach the Orien team.',
  path: '/developers/validators/',
})

const FIGURES: [string, React.ReactNode][] = [
  ['Stake', <>At least 10,000 ORN, from your own wallet. Up to 33 validators take part: those with the largest stakes.</>],
  ['Joining', <>At the next checkpoint after staking, within the hour.</>],
  ['Earnings', <>A share of the hour’s fees at every checkpoint, in proportion to your stake, paid to the wallet that staked.</>],
  [
    'Leaving',
    <>
      Unstaking takes 168 checkpoints, a week. The stake stays locked meanwhile, and can still be taken for cheating.
    </>,
  ],
  [
    'Server',
    <>
      A Linux server rented in a data centre, not a home computer. It needs a public internet address that stays the
      same, one open TCP port and about 45,000 open files: each connection uses a thread and two.
    </>,
  ],
]

/** The server to get. The sizes are suggestions, with room over what the
 * four launch validators were measured to use on 23 December 2026. */
const SERVER: [string, string][] = [
  ['Processor', '4 cores. Ours use 1 to 2 on average, and over 3 at moments.'],
  ['Memory', '4 GB, or 8 GB for comfort. Ours use about 1.1 GB, and 1.5 GB at their highest.'],
  ['Disk', 'A 40 GB SSD, mostly for the system. The validator’s own records are small: 13 MB after more than a month.'],
  ['Connection', '100 Mbit/s or faster, both ways. Ours sent 40 Mbit/s in their busiest ten minutes.'],
  [
    'Monthly traffic',
    '5 TB a month, or a plan without a limit. Orien sets no traffic limit, but your host may. Ours usually send and receive less than 1 TB a month in all.',
  ],
]

/** Each check Orien Wallet runs before it offers a validator, and what to
 * do about one that fails. */
const CHECKS: [string, React.ReactNode, React.ReactNode][] = [
  [
    'Wallets can reach it',
    <>The address in your stake answers a wallet’s request from the Orien Network server.</>,
    <>Open the port to every address (step 3), and stake with your public address, not a home network one.</>,
  ],
  [
    'It keeps up',
    <>It holds at least 22 of the last 24 checkpoints it was a validator for, and has been one for at least 3.</>,
    <>Keep it running and online. A new validator passes after its third checkpoint.</>,
  ],
  [
    'It runs a current release',
    <>It runs the newest release among the validators, or that release came out less than a day ago.</>,
    <>Leave automatic updates on, or update by hand: <Code>orien update</Code></>,
  ],
  [
    'It is one of this hour’s validators',
    <>It is among the 33 chosen for the hour, which takes 10,000 ORN of your own.</>,
    <>Stake at least 10,000 ORN of your own. Coins behind a validator that is not chosen earn nothing.</>,
  ],
  [
    'It has room',
    <>
      What others have behind it is under 20 times your own stake, and it has less than an eighth of the vote.
    </>,
    <>
      At 20 times your own stake, stake more of your own to make room. At an eighth of the vote it is full until its
      share falls.
    </>,
  ],
  [
    'It has a name',
    <>You have linked the wallet that staked to an Orien Network account, in Orien Wallet.</>,
    <>Sign in to Orien Network in Orien Wallet with the wallet that staked, and link it to your profile.</>,
  ],
  [
    'Its commission is set',
    <>You have set your commission at least once.</>,
    <>Set your commission, in Orien Wallet or with the orien command. It passes after the next checkpoint.</>,
  ],
  [
    'No commission raise is on the way',
    <>No raise of your commission is waiting to take effect.</>,
    <>It passes again once the raise has taken effect, or after the next checkpoint if you set the current rate again.</>,
  ],
]

const SERVICE = `[Unit]
Description=Orien validator
After=network-online.target
Wants=network-online.target

[Service]
User=orien
ExecStart=/home/orien/.orien/bin/orien node -k /home/orien/validator.key -d /home/orien/data --listen 0.0.0.0:7100
Restart=always
RestartSec=5
LimitNOFILE=45000
LimitNPROC=24000
TasksMax=24000

[Install]
WantedBy=multi-user.target`

/** What people give their AI agent so that it sets a validator up for them.
 * It follows the steps below, so change both together. Everything that uses
 * the wallet is left to the person, and the rules that protect the stake come
 * first. */
const AGENT_PROMPT = `Set up an Orien validator for me on a Linux server rented in a data centre. Orien is a cryptocurrency and its coin is ORN. Read the guide first: https://orien.network/developers/validators/ If it says something other than this prompt, tell me before you go on.

RULES
- Never ask for my wallet's 24-word recovery phrase or its password, and never open my wallet file. I run every command that uses my wallet myself, in a terminal you can't read.
- Never run two copies of a validator with the same key, not even for a moment. Never start one with an older copy of its data folder, and never restore its server from a snapshot or backup. Any of these can cost me my stake.
- If the server already has an Orien validator, a validator.key or a validator data folder, stop and ask me. Never delete, move or replace them.
- Never print or share what is inside validator.key.
- A validator doesn't belong on a home computer or a home internet connection. If that is what I give you, stop and tell me to rent a server.
- Don't lock me out of the server: allow the SSH port before you turn on or change a firewall.
- Do one step at a time and check that it worked. If you can't run commands yourself, give them to me one at a time and wait for what they print.

ASK ME FIRST, all in one message, then wait for my answers
1. How do you reach the server, or are you already on it? It needs a fixed public address. Suggested: 4 processor cores, 4 GB of memory or more, a 40 GB SSD, 100 Mbit/s and 5 TB of traffic a month.
2. Which public address or domain name will others reach it at? Below, HOST stands for it.
3. How much ORN will I stake? At least 10,000, all of it mine, with a little more in the wallet for fees. Unstaking takes a week. Below, AMOUNT stands for it.
4. What commission do I want, from 0 to 50 percent? Below, PERCENT stands for it.

STEPS
1. Check the server: Linux on x86_64 or arm64, the sizes above, a clock set from the network (timedatectl), nothing on TCP port 7100, and no miner running.
2. Create a user named orien with the home folder /home/orien. As that user, run: curl -fsSL https://orien.network/install.sh | sh
   The program is then /home/orien/.orien/bin/orien. It must keep belonging to that user, because it installs its own updates. Leave those on.
3. As that user, make the validator's key: /home/orien/.orien/bin/orien keygen /home/orien/validator.key
   Only that user may read it (chmod 600).
4. Open TCP port 7100 to every address in the server's firewall. If my hosting company has a firewall of its own, tell me exactly what to open there.
5. Save this as /etc/systemd/system/orien-validator.service:

${SERVICE}

   Then run: sudo systemctl daemon-reload && sudo systemctl enable --now orien-validator
   Read its log: journalctl -u orien-validator -n 50
   As the orien user, run: /home/orien/.orien/bin/orien validator health --data /home/orien/data
   Fix what it warns about. "Public access unknown" is normal before staking.
6. Check it from outside, on my own computer. Have me install orien there with the same command as in step 2 (on Windows, in PowerShell: irm https://orien.network/install.ps1 | iex), open a new terminal and run: orien ping HOST:7100
   It must answer before I stake. If it doesn't, find out why and fix it.
7. Staking, on my own computer, never on the server. Help me copy validator.key there. Then give me these commands one at a time, say what each one does, and let me run them myself:
   orien wallet restore
   (asks for my recovery phrase; skip it if orien already has my wallet there)
   orien wallet password
   orien balance
   orien stake --amount AMOUNT --validator-key validator.key --address HOST:7100
   orien commission --percent PERCENT
   Tell me not to send anything from this wallet in another app meanwhile. HOST must be the public address, never 0.0.0.0 or a home network address. Once the stake is final, have me delete the copy of validator.key from my computer. The one on the server stays.
8. After the next checkpoint, within the hour, have me run: orien status
   My validator must be in the list. It joins if its stake is among the 33 largest. Then run the health check from step 5 again.
9. Tell me what is left for me in Orien Wallet: sign in to Orien Network with the wallet that staked, link it to my profile, then open Staking, "Your validator", and add a name. Suggest that I say hello in the Orien Network group chat, under Messages in Orien Wallet, with the validator's address.

Finish with a short summary: where the key and the data folder are, how to read the log and check the validator's health, and the rules above that protect my stake.`

function Code({ children }: { children: string }) {
  return <code className="num [overflow-wrap:anywhere] rounded-md border border-line bg-bg px-1.5 py-0.5 text-[0.85em] text-ink">{children}</code>
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="space-y-4 rounded-2xl border border-line bg-surface p-6 sm:p-8">
      <h2 className="text-2xl font-bold tracking-tight text-ink">{title}</h2>
      <div className="space-y-4 leading-relaxed text-muted [&_strong]:font-semibold [&_strong]:text-ink">{children}</div>
    </section>
  )
}

function Step({ n, title, children }: { n: number; title: string; children: React.ReactNode }) {
  return (
    <li className="grid grid-cols-[2rem_minmax(0,1fr)] gap-x-3">
      <span className="num pearl-fill flex h-8 w-8 items-center justify-center rounded-full text-sm font-bold">{n}</span>
      <div className="min-w-0 space-y-3 pt-1">
        <h3 className="font-semibold text-ink">{title}</h3>
        {children}
      </div>
    </li>
  )
}

function Link({ href, children }: { href: string; children: React.ReactNode }) {
  return (
    <a href={href} className="font-semibold text-ink underline underline-offset-4">
      {children}
    </a>
  )
}

/** /developers/validators/: everything an operator needs to run a
 * validator, on one page, from the orien command's own rules. */
export default function ValidatorsPage() {
  return (
    <div className="mx-auto max-w-[900px] space-y-8 pb-16 pt-5 sm:pt-7">
      <header className="space-y-4">
        <p className="text-xs font-semibold uppercase tracking-[0.14em] text-muted">For validator operators</p>
        <h1 className="text-balance text-4xl font-bold tracking-tight text-ink sm:text-5xl">Run a validator</h1>
        <p className="max-w-2xl text-lg leading-relaxed text-muted">
          Validators keep the Orien network running. They vote on every payment, agree on every balance once an hour,
          and share the fees. Anyone with enough ORN can run one, with the orien command, the network’s own program.
        </p>
        <p className="text-sm text-muted">Already running one? <Link href="#health">Check validator health</Link> · <Link href="#shut-down">Shut down your validator</Link></p>
        <p className="text-sm text-muted"><Link href="#agent">Have your AI agent set up your validator</Link></p>
      </header>

      <Section title="What it takes">
        <dl className="divide-y divide-line rounded-xl border border-line">
          {FIGURES.map(([name, meaning]) => (
            <div key={name} className="grid gap-1 px-4 py-3 sm:grid-cols-[9rem_1fr] sm:gap-4">
              <dt className="text-sm font-semibold text-ink">{name}</dt>
              <dd className="text-sm leading-relaxed text-muted">{meaning}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <section id="server" className="scroll-mt-24">
        <Section title="The server to get">
          <p>
            Rent a Linux server in a data centre. Don’t run a validator on a home computer: it has to stay online day and night, at an address that never changes, and it sends a lot of traffic.
          </p>
          <p>
            These are the sizes we suggest, with room to spare over what our own four validators used in December 2026.
          </p>
          <dl className="divide-y divide-line rounded-xl border border-line">
            {SERVER.map(([name, size]) => (
              <div key={name} className="grid gap-1 px-4 py-3 sm:grid-cols-[9rem_1fr] sm:gap-4">
                <dt className="text-sm font-semibold text-ink">{name}</dt>
                <dd className="text-sm leading-relaxed text-muted">{size}</dd>
              </div>
            ))}
          </dl>
          <p>
            A busier network needs more, so check your server’s load and traffic now and then.
          </p>
        </Section>
      </section>

      <section id="agent" className="scroll-mt-24">
        <Section title="Have your AI agent set up your validator">
          <p>
            Give this prompt to an AI agent that can run commands, such as Claude Code or Codex. It asks you a few questions, sets up the server and checks each step.
          </p>
          <AgentPrompt text={AGENT_PROMPT} talk="Talk to me in English." />
          <p>
            You run the commands that use your wallet yourself. Never give an AI agent your recovery phrase, and read what it wants to run before you allow it.
          </p>
        </Section>
      </section>

      <Section title="Set it up">
        <ol className="space-y-7">
          <Step n={1} title="Install orien">
            <p>On the server that will run the validator:</p>
            <CopyText text="curl -fsSL https://orien.network/install.sh | sh" />
            <p>
              It installs the orien command and the network’s genesis file in <Code>~/.orien</Code>, after checking
              the download against its published checksum. Open a new terminal with the same login before continuing.
            </p>
          </Step>

          <Step n={2} title="Make the validator’s key">
            <CopyText text="orien keygen validator.key" />
            <p>
              This key signs the validator’s votes. It is not a wallet: it holds no ORN, and your stake stays yours.
            </p>
          </Step>

          <Step n={3} title="Open its port to the internet">
            <p>
              A validator uses <strong>one TCP port</strong>, 7100 unless you choose another. Both other validators and
              wallets reach it there: wallets ask it for balances and status and send it payments to vote on. Allow
              incoming connections to that port <strong>from every address</strong>, in the server’s own firewall
              and, if it has one, in your hosting company’s.
            </p>
            <p>
              A validator that turns wallets away still signs checkpoints, but every wallet counts it as unreachable.
            </p>
            <p>
              Once staking behind validators opens, the other validators check that port too, and a validator they
              cannot reach there is paid nothing for the hour (see “What a validator earns” below).
            </p>
          </Step>

          <Step n={4} title="Start the validator">
            <CopyText text="orien node -k validator.key -d data --listen 0.0.0.0:7100" />
            <p>
              <Code>data</Code> is the folder where it keeps its records. Leave it running: to keep it going through
              restarts, see <Link href="#service">Keep it running</Link> below.
            </p>
            <section id="health" className="scroll-mt-24 space-y-3 pt-2">
              <h4 className="font-semibold text-ink">Check validator health</h4>
              <p>
                Open a second terminal on the validator server. Use the account that runs Orien or an administrator
                account that can read the validator’s data folder.
              </p>
              <CopyText text="orien validator health" />
              <p>
                The report shows the running version, current connections, recent refusals and, on Linux, file and
                task limits. <strong>Public access unknown</strong> means there’s no recent matching outside check.
                To test it yourself, see step 5.
              </p>
              <div className="space-y-2 rounded-xl border border-line bg-bg/60 px-4 py-3 text-sm">
                <p className="font-semibold text-ink">If the command doesn’t work</p>
                <p>
                  <strong>Command not found.</strong> Open a fresh terminal with the login that installed Orien.
                  Each account has its own command search path, including root.
                </p>
                <p>
                  <strong>Unrecognized command.</strong> Run <Code>orien --version</Code>. Your terminal can use
                  an older copy than the running validator. If it’s older than 1.11.5, run <Code>orien update</Code>{' '}
                  as the owner of that copy.
                </p>
                <p>
                  <strong>No health report.</strong> Check the service log. The running node also needs version
                  1.11.5 or later. Check that your login can read its data folder. For a custom folder or multiple
                  validators, add <Code>--data</Code> followed by the folder used to start that validator.
                </p>
              </div>
            </section>
          </Step>

          <Step n={5} title="Check it from outside">
            <p>From your own computer, not the server:</p>
            <CopyText text="orien ping HOST:7100" />
            <p>
              <Code>HOST</Code> is the validator’s public internet address or a domain name pointing to it. It must say
              the validator answers before you stake.
            </p>
            <div className="space-y-2 rounded-xl border border-line bg-bg/60 px-4 py-3 text-sm">
              <p className="font-semibold text-ink">If it doesn’t answer</p>
              <ul className="list-disc space-y-1.5 pl-5">
                <li>
                  <strong>Timed out, or connection refused:</strong> the port isn’t open yet. Check the server’s
                  firewall, your hosting company’s firewall, and that the validator is running.
                </li>
                <li>
                  <strong>Connection reset or closed.</strong> Check for refused connections in <Code>orien validator health</Code>.
                  Look for a firewall, proxy or security service in front of the validator that turns
                  connections away, and make sure orien is up to date with <Code>orien update</Code>. Then ping again
                  from another network.
                </li>
              </ul>
            </div>
          </Step>

          <Step n={6} title="Stake">
            <p>From the wallet holding your ORN, on any computer:</p>
            <CopyText text="orien stake --amount 10000 --validator-key validator.key --address HOST:7100" />
            <p>
              <Code>--address</Code> is where everyone will reach your validator, so use the same public address as in
              step 5, never <Code>0.0.0.0</Code> or a home network address like <Code>192.168.1.20</Code>. If the stake
              is among the 33 largest, the validator joins at the next checkpoint.
            </p>
            <p>
              To add to that stake later, run this from the same wallet. It needs no key file: your running validator
              signs for it, from orien 1.13.2 on.
            </p>
            <CopyText text="orien stake --amount 1000" />
          </Step>

          <Step n={7} title="See it join">
            <CopyText text="orien status" />
            <p>
              After the next checkpoint it lists your validator with the others. It shows on the{' '}
              <Link href="https://explorer.orien.network/">explorer</Link> too.
            </p>
          </Step>

          <Step n={8} title="Set your commission">
            <p>Orien Wallet offers your validator to people who want to stake only once you have set a commission. From the wallet that staked:</p>
            <CopyText text="orien commission --percent 5" />
            <p>Or in Orien Wallet: open Staking, then “Your validator”. Anything from 0 to 50%. The network takes it once staking behind validators opens, and it counts from the next checkpoint.</p>
          </Step>

          <Step n={9} title="Name your validator">
            <p>In Orien Wallet, sign in to Orien Network with the wallet that staked and link it to your profile. Then open Staking, then “Your validator”, and add a name, a few words about it, a website and a picture. People see them when they choose a validator.</p>
          </Step>
        </ol>
      </Section>

      <section id="service" className="scroll-mt-24">
        <Section title="Keep it running">
          <p>
            A systemd service starts the validator with the server and brings it back if it stops. Save this as <Code>/etc/systemd/system/orien-validator.service</Code>, with your own user and paths:
          </p>
          <pre className="num overflow-auto rounded-xl border border-line bg-bg p-4 text-xs leading-relaxed text-ink">{SERVICE}</pre>
          <CopyText text="sudo systemctl enable --now orien-validator" />
          <p>
            <Code>LimitNOFILE</Code> gives it the open files it needs. <Code>LimitNPROC</Code> and{' '}
            <Code>TasksMax</Code> give it the threads it needs. <Code>journalctl -u orien-validator -f</Code>{' '}
            shows what it is doing.
          </p>
        </Section>
      </section>

      <Section title="Keep the key safe">
        <p>
          A validator that signs two different things with the same one-time key, or votes for two conflicting
          payments, <strong>loses its whole stake</strong> at the next checkpoint. Honest validators never do, as long
          as these rules hold:
        </p>
        <ul className="list-disc space-y-2 pl-5">
          <li>
            <strong>Run one copy, ever.</strong> Never start the same key on two computers, even for a moment.
          </li>
          <li>
            <strong>The key file and the data folder belong together.</strong> The data folder records which one-time
            keys are used. Never go back to an older copy of it: keys could be used again.
          </li>
          <li>
            <strong>If your server is put back from a backup</strong>, the validator notices when it starts. Before it
            signs anything, it asks the other validators what they have seen from it. If its records are too old, it
            stops voting, makes a new key and votes again, normally within two hours. You don’t have to do anything.
            It costs the pay of about one checkpoint. Your stake and the coins behind you stay where they are. The
            other validators must be able to reach it at its usual address, so keep port 7100 open.
          </li>
          <li>
            <strong>Don’t count on that.</strong> A backup brings back the old orien program too, and older releases
            don’t check. Turn off automatic restores at your hosting company, ask them never to restore your server
            without asking you, and delete backups you no longer need.
          </li>
          <li>
            <strong>Moving to a new server:</strong> stop the old one for good first, then move the key file and the
            data folder together, and start it on the new one.
          </li>
          <li>
            <strong>Keep the key private</strong>, readable only by the user that runs the validator (
            <Code>chmod 600 validator.key</Code>).
          </li>
          <li>
            <strong>It renews its key by itself.</strong> Once half of its one-time keys are used, it makes the next key
            in its data folder and announces it at a checkpoint.
          </li>
        </ul>
        <div className="space-y-2 rounded-xl border border-line bg-bg/60 px-4 py-3 text-sm">
          <p className="font-semibold text-ink">If it says it can’t recover by itself</p>
          <p>
            This happens when the backup is from before your validator renewed its key. It then signs nothing, and says
            so in its log and in <Code>orien validator health</Code>. Your stake stays where it is. Give your
            validator a new key:
          </p>
          <ol className="list-decimal space-y-2 pl-5">
            <li>
              Stop the validator: <Code>sudo systemctl stop orien-validator</Code>
            </li>
            <li>
              Sign in as the user that runs it, and put the old data folder aside: <Code>mv data old-data</Code> Never
              start a validator with it again.
            </li>
            <li>
              Make a new key: <Code>orien keygen new.key</Code>
            </li>
            <li>
              In the service file, change <Code>validator.key</Code> to <Code>new.key</Code>. Then run{' '}
              <Code>sudo systemctl daemon-reload</Code> and <Code>sudo systemctl start orien-validator</Code>. The
              validator makes a new, empty data folder.
            </li>
            <li>
              Copy <Code>new.key</Code> to the computer with your wallet. From the wallet that staked, stake 1 ORN more
              with the new key and the same address, then delete that copy:
              <div className="my-2">
                <CopyText text="orien stake --amount 1 --validator-key new.key --address HOST:7100" />
              </div>
            </li>
          </ol>
          <p>
            That moves your whole stake to the new key, so you don’t have to unstake. Your validator votes again after
            the next checkpoint. Your commission and the coins behind you stay.
          </p>
        </div>
        <p>Once people can stake behind validators, the penalty changes. See “People staking behind you” below.</p>
        <p>
          Your stake belongs to the wallet that staked it, not to the key. If the validator is gone, release the stake
          from that wallet with <Code>orien unstake --amount 10000</Code>.
        </p>
      </Section>

      <section id="behind" className="scroll-mt-24">
        <Section title="People staking behind you">
          <p className="rounded-xl border border-line bg-bg/60 px-4 py-3 text-sm">
            <strong>From epoch 664.</strong> Staking behind validators opens with epoch 664, which begins on 12
            December 2026 at about 13:25 UTC, and needs orien 1.11.0 or newer. Before that epoch the network refuses these
            orders, and everything above applies as written.
          </p>
          <p>
            Once it opens, anyone can stake ORN behind your validator, from Orien Wallet or with the orien command.
            Their coins stay theirs: you can never spend them. They add to your validator’s weight in the vote, up to
            20 times your own stake, so 10,000 ORN of your own makes room for 200,000 more, as long as your validator stays
            under an eighth of the vote. Orien Wallet doesn’t let anyone stake past either limit.
          </p>
          <ul className="list-disc space-y-2 pl-5">
            <li>
              <strong>What a validator earns.</strong> At every checkpoint the hour’s fees and 25% of the hour’s new
              ORN are shared among the validators in proportion to weight (7% before epoch 881, 21 December 2026).
              You keep everything your own stake earns,
              and your commission on what the coins behind you earn. The rest goes straight to their owners.
            </li>
            <li>
              <strong>No work, no pay.</strong> An hour pays only the validators that were there for it. A validator
              that did not sign the hour’s checkpoint earns nothing for that hour, and neither do the coins behind it.
              The same goes for one the other validators could not reach at the address it staked with, the one
              wallets and miners use: after fifteen minutes without an answer its signature is left out of the
              checkpoint, and it earns nothing until it answers again. The others ask it the way a wallet does. What
              it would have earned goes to the validators that were there. Nothing is burned, and its stake and the
              coins behind it are untouched.
            </li>
            <li>
              <strong>Bad routes cost nothing.</strong> Miners report the validators they can’t reach. From orien
              1.13.4 that no longer costs a validator its pay, because a bad internet route between them isn’t the
              validator’s fault. If many miners can’t reach yours, check that its port is open to every address and
              that it allows enough connections.
            </li>
            <li>
              <strong>Gone for six hours, out of the vote.</strong> From epoch 779 (orien 1.11.4), a validator whose
              signature is missing from 6 checkpoints in a row keeps its place in the list but leaves the vote, until
              it has signed 6 in a row again. No validator outside the launch seats counts for more than an eighth of
              the vote; the part above is cut, and pay follows the cut weight. This keeps the network going when
              validators go down.
            </li>
            <li>
              <strong>Commission.</strong> Anything between 0 and 50%. Until you set one it counts as 50% and Orien
              Wallet does not offer your validator, so set it first:
              <div className="my-2">
                <CopyText text="orien commission --percent 5" />
              </div>
              A cut counts from the next checkpoint. A raise takes effect a week later, everyone can see it coming,
              and Orien Wallet stops offering your validator until it has, so people behind you can leave first.
            </li>
            <li>
              <strong>Leaving.</strong> Someone who unstakes from behind you earns for that hour, and gets the coins
              back a week later. If you unstake your own stake below 10,000 ORN, your validator leaves the list and
              the coins behind it earn nothing until their owners move them.
            </li>
            <li>
              <strong>The penalty is shared.</strong> A validator caught signing twice is barred for good, and a
              share of everything staked on it is burned: your stake and the coins behind you, at the same rate. The
              rate is three times the share of the vote caught cheating at the same checkpoint, at
              least 10% and at most everything. A validator with a twentieth of the vote slipping alone loses 15%;
              a third of the vote cheating together loses it all. What is left comes back after the usual week. Being offline costs
              nothing but the earnings you miss.
            </li>
          </ul>
          <p>
            <Code>orien delegate</Code> stakes behind a validator. <Code>orien validators</Code> lists every validator with its stake, what is behind it and its commission.{' '}
            <Code>orien staked</Code> shows what a wallet has staked and what is on its way back.
          </p>
        </Section>
      </section>

      <Section title="The checks Orien Wallet runs">
        <p>
          The network takes a stake behind any validator. Orien Wallet is stricter: it offers a validator only while
          it passes every check below. One that fails is shown greyed out with the reason, and nobody can stake behind
          it from the app. In Orien Wallet, the “Your validator” tab under Staking shows how yours stands, with what
          the server found.
        </p>
        <div className="divide-y divide-line rounded-xl border border-line">
          {CHECKS.map(([name, passes, fix]) => (
            <div key={name} className="space-y-1 px-4 py-3 text-sm leading-relaxed">
              <p className="font-semibold text-ink">{name}</p>
              <p>{passes}</p>
              <p>
                <strong>If it fails:</strong> {fix}
              </p>
            </div>
          ))}
        </div>
      </Section>

      <Section title="Give it a name">
        <p>
          A validator can have a name, a few words about it, a website and a picture of its own, apart from your profile. People
          see them when they choose a validator, so say where it runs, who looks after it and why they can rely on it.
        </p>
        <ol className="list-decimal space-y-2 pl-5">
          <li>
            Open the wallet that staked in Orien Wallet (restore it from its 24-word recovery phrase
            if you staked with the orien command), and sign in to Orien Network.
          </li>
          <li>
            Link that wallet to your profile. Approve the signature in ORIEN Wallet to show that the validator is yours.
          </li>
          <li>
            Open Staking, then “Your validator”, and fill in the name (3 to 32 letters, numbers and spaces), its website if it has one (an https address), up to 300 characters about it, and a picture.
          </li>
        </ol>
        <p>
          Until you do, your validator goes by your Orien Network profile. The list always names the profile behind a
          validator too. Names, words and pictures are screened like every profile’s, and a name that could pass for
          Orien’s own is refused.
        </p>
      </Section>

      <Section title="Tips for the server">
        <ul className="list-disc space-y-2 pl-5">
          <li>
            <strong>Don’t mine on it.</strong> Mining uses every processor core it can, and a validator that answers
            late misses checkpoints and fails the checks. Mine on another computer.
          </li>
          <li>
            <strong>One copy, one key.</strong> Never run two validators with the same key, not even as a backup that
            is “only standing by”. That is how honest operators get penalised.
          </li>
          <li>
            <strong>A fixed address.</strong> Rent a server with a fixed public address, or point a domain name at
            it, so wallets can always find the address you staked with.
          </li>
          <li>
            <strong>Keep the clock right.</strong> Checkpoints go by the hour, so let the system set its clock from
            the network (NTP), and watch that the disk does not fill up.
          </li>
          <li>
            <strong>Know when it stops.</strong> Run it as a service (above), and have something tell you when
            this stops answering: <Code>orien ping HOST:7100</Code> Run that check from another network than the
            server’s own: an hour in which the other validators cannot reach it pays nothing.
          </li>
          <li>
            <strong>Lock the door.</strong> Open only the validator’s port and the one you sign in on, sign in with
            keys instead of passwords, and keep the system updated.
          </li>
        </ul>
      </Section>

      <Section title="Stay up to date">
        <p>
          <strong>Validators check for signed updates automatically.</strong> Starting with orien 1.11.6,
          each voting seat gets a separate turn in the first five minutes after a checkpoint. It restarts only
          if other validators in the same epoch answer with more than two thirds of the total voting weight.
          Otherwise it waits for another opportunity. Leave automatic updates on.
        </p>
        <p>
          <strong>Upgrading from 1.11.5 or earlier?</strong> If a peer stays offline, the old updater can
          install the new file and keep running the old version. Compare <Code>orien --version</Code> with
          the running version in the logs. If they differ, coordinate one service restart with the other
          operators after a checkpoint, leaving more than two thirds of the vote online. Then
          {' '}<Link href="#health">check validator health</Link> to confirm the running version.
        </p>
        <p>
          <Code>--no-auto-update</Code> turns it off. Then follow the <Link href="/changelog/">changelog</Link> and
          update promptly with <Code>orien update</Code>, because a validator on an old release can fall behind the
          network’s rules.
        </p>
      </Section>

      <section id="shut-down" className="scroll-mt-24">
        <Section title="Shut down your validator">
          <ol className="space-y-7">
            <Step n={1} title="Tell the people staking behind you">
              <p>
                In Orien Wallet, open Staking, then “Your validator”, and say it in “About your validator”. Once your validator leaves, their ORN earns nothing. It comes back only if they unstake it, which takes a week.
              </p>
            </Step>

            <Step n={2} title="Unstake all your ORN">
              <p>From the wallet that staked. The first command shows your stake. Use that number in the second.</p>
              <CopyText text="orien staked" />
              <CopyText text="orien unstake --amount 10000" />
            </Step>

            <Step n={3} title="Keep it running until the next checkpoint">
              <p>
                That is within the hour. If it stays on, you and the people behind you are still paid for that hour. This command lists the hour’s validators: once yours is gone from the list, you can turn it off.
              </p>
              <CopyText text="orien status" />
            </Step>

            <Step n={4} title="Turn it off for good">
              <p>Run this on the server, then cancel the server.</p>
              <CopyText text="sudo systemctl disable --now orien-validator" />
            </Step>

            <Step n={5} title="Get your ORN back">
              <p>
                It is back in your wallet about a week after you unstaked. Never start this validator again, from an old copy or on another computer. To run one again later, make a new key.
              </p>
            </Step>
          </ol>
          <div className="space-y-2 rounded-xl border border-line bg-bg/60 px-4 py-3 text-sm">
            <p className="font-semibold text-ink">If the server is already gone or broken</p>
            <p>
              Do steps 1 and 2, from any computer with your wallet. There is no penalty for being offline. Your validator only stops earning, for you and the people behind you.
            </p>
          </div>
        </Section>
      </section>

      <Section title="Talk to us">
        <p>
          Once your validator runs, say hello in the Orien Network group chat, under Messages in Orien Wallet, with your
          validator’s address. Then we can tell you if something looks wrong with it, and you can ask anything. You can
          also write to{' '}
          <Link href="mailto:hello@orien.network">hello@orien.network</Link>.
        </p>
        <p>
          The <Link href="/paper/">technical paper</Link> states every rule validators follow, and{' '}
          <Link href="/developers/">Build with Orien</Link> covers the rest of the orien command.
        </p>
      </Section>
    </div>
  )
}
