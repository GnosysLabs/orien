import type { Metadata } from 'next'
import { OPERATOR } from '@/lib/brand'
import { pageMeta } from '@/lib/seo'

export const metadata: Metadata = pageMeta({
  title: 'Privacy',
  description:
    'What orien.network keeps about you, why, and how to delete it.',
  path: '/privacy/',
})

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="space-y-3">
      <h2 className="text-xl font-bold tracking-tight text-ink">{title}</h2>
      <div className="space-y-3 leading-relaxed text-muted [&_strong]:font-semibold [&_strong]:text-ink [&_ul]:list-disc [&_ul]:space-y-1.5 [&_ul]:pl-5">
        {children}
      </div>
    </section>
  )
}

export default function PrivacyPage() {
  return (
    <div className="mx-auto max-w-[760px] space-y-10 pb-16">
      <header className="pt-5 sm:pt-7">
        <p className="mb-4 text-xs font-semibold uppercase tracking-[0.2em] text-muted">Privacy</p>
        <h1 className="text-balance text-4xl font-bold leading-[1.1] tracking-tight text-ink sm:text-5xl">
          What we keep, and why
        </h1>
        <p className="mt-6 text-lg leading-relaxed text-muted">
          orien.network is run by {OPERATOR}. We keep as little as we can, never sell it, and show no ads.
        </p>
      </header>

      <Section title="Reading the website">
        <p>
          Reading these pages needs no account and sets no cookies. The website does not record who you are or follow you
          elsewhere.
        </p>
        <p>
          To see how many people visit, each page you open is counted: which page, the site that sent you, your country
          and whether you are on a phone or a computer. To count each visitor once a day, your internet address and
          browser are scrambled with a code that is thrown away at the end of the day; the address itself is never kept.
          Only the day&apos;s totals remain. Nobody else sees them.
        </p>
      </Section>

      <Section title="Writing to us">
        <p>
          The contact form emails your name, your email address and your message to us, so we can reply. The website
          keeps no copy.
        </p>
      </Section>

      <Section title="Notifications on iPhone">
        <p>
          If you turn on notifications in Orien Wallet on iPhone, the app sends us the code Apple gave your phone for
          notifications and the addresses of the wallets in the app, so we can tell you when one receives ORN. What an
          address receives is public on the Orien network anyway. Turning notifications off deletes both; if you
          remove the app instead, they are deleted once Apple tells us the phone no longer has it.
        </p>
      </Section>

      <Section title="Browser extensions">
        <p>
          Orien Wallet&apos;s extensions for Chrome, Firefox and Safari hold no keys and store nothing except the theme you choose.
          They talk only to Orien Wallet on the same computer, over its own address (127.0.0.1), which never leaves the
          computer, and to orien.network when you sign in with Orien Wallet.
        </p>
        <p>
          They show your wallet&apos;s balance, your contacts and the people you know on Orien Network, all read from
          Orien Wallet, and send a payment only after you approve it in Orien Wallet. We collect nothing through them,
          and nothing is sold or shared.
        </p>
      </Section>

      <Section title="Your Orien Network account">
        <p>When you have an Orien Network account, for your profile, the Community or the swap board, we keep:</p>
        <ul>
          <li>
            <strong>Your email address,</strong> to send you sign-in codes and tell you about new messages and taken swap
            offers. Nobody else sees it.
          </li>
          <li>
            <strong>What you choose to show:</strong> your name, picture, bio, the ways to reach you that you add, your
            listings and swap offers, and the Orien address you are paid at. Everyone can see these.
          </li>
          <li>
            <strong>The wallets you verify.</strong> When you link a wallet, its ORN, Solana, Bitcoin and shared EVM
            addresses appear on your public profile. Your name, your picture and the wallet&apos;s name in your
            Orien Wallet show beside its address in other people&apos;s Orien Wallet, for example when they pay you.
            Anyone can then see that wallet&apos;s balance and payments are yours. Unlink the wallet under Your wallets to remove those addresses from your profile.
          </li>
          <li>
            <strong>Your messages,</strong> so both of you can read them. We do not read them as a matter of course, but we
            can, for example to look into a report of a scam.
          </li>
          <li>
            <strong>The names and addresses of the wallets in your Orien Wallet apps,</strong> when you sign in to Orien
            Network from them, so the swap board can let you choose which wallet sells. Only you see them, unless you
            verify a wallet.
          </li>
          <li>
            <strong>Which Community posts were on your screen in the last week,</strong> so For you can start with the
            ones you haven&apos;t seen. Nobody else sees it, and it is deleted after about a week.
          </li>
          <li>
            <strong>Reports you make,</strong> and what we did about them.
          </li>
          <li>
            <strong>Sign-in cookies.</strong> One keeps you signed in. When you sign in with a linked wallet,
            a separate cookie ties the request to your browser for up to two minutes.
          </li>
        </ul>
      </Section>

      <Section title="Who else sees some of it">
        <ul>
          <li>
            <strong>WalletConnect</strong> relays requests between your browser and wallet when you use it.
            Your browser remembers the connection after you sign out. Each sign-in still requires wallet approval.
            To end the connection, disconnect ORIEN Network in your wallet.
          </li>
          <li>
            We use <strong>Cloudflare Email Sending</strong> or <strong>Resend</strong> to deliver email. The provider we
            use receives your email address and the contents of the email.
          </li>
          <li>
            <strong>OpenRouter</strong> and the AI model it runs check everything posted before anyone else sees it:
            listings, names, bios, pictures and messages. They see what is checked, not who you are.
          </li>
          <li>
            <strong>Translation:</strong> to show messages in your language, the text of group chat and direct messages
            may be sent to a translation model through OpenRouter. You can turn this off in Orien Wallet under Settings ›
            Language › Translate messages; then nothing you send or receive is translated.
          </li>
          <li>
            <strong>Link previews:</strong> when a post, a group chat message or a direct message contains a link, our
            server opens that page once to show its title, description and picture, which are checked like a post. The
            site sees our server, not you, and the picture is shown from orien.network.
          </li>
          <li>
            <strong>YouTube</strong> plays a video someone links to in the community, through its player that sets no
            cookies. YouTube’s servers see your connection when such a post is on your screen, as on any page with a
            video.
          </li>
          <li>
            Payments in ORN are on the Orien network, which is public by design: anyone can see an address&apos;s balance
            and payments. That is true of every cryptocurrency, and not something this website controls.
          </li>
        </ul>
      </Section>

      <Section title="Deleting it">
        <p>
          You can delete your account at any time, from the bottom of Your account. That deletes your profile, listings,
          pictures, conversations, messages and swap offers. Your Orien wallet and coins are yours alone and are never
          touched. Payments already made on the Orien network cannot be undone by anyone.
        </p>
      </Section>
    </div>
  )
}
