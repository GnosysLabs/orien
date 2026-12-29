# The Orien marketplace

A place on the website, at orien.network/marketplace, where people offer
work and things for ORN, and find them.

## In plain words

1. Maya signs in with a passkey (Face ID, a fingerprint, or her computer's
   own lock), so there is no password to remember and none to leak.
2. She posts a listing: "Logo design, 200 ORN", a description, and her Orien
   address, which is where she gets paid.
3. Sam browses, finds her listing and agrees the details with her.
4. Sam pays from his own wallet: the listing shows the amount and address,
   ready to copy, and later a button that opens Orien Wallet with the
   payment filled in.
5. Afterwards Sam leaves a review, so the next buyer can see Maya's record.

The marketplace never holds anyone's coins. It is a noticeboard with
accounts and reviews; every payment goes straight from one wallet to
another, so the site cannot lose or take anyone's money.

Nobody has to prove they own the address on their listing. Putting someone
else's address there only sends buyers' payments to its real owner, so
there is nothing to gain. Reviews belong to the marketplace account, not
the address, so a track record cannot be borrowed either.

## How it is built

- **`orien-market`**, a small server in this repository
  (`crates/market`). It keeps accounts, passkeys, listings and reviews in
  one SQLite file, and answers the website's pages at
  `orien.network/api/market/`. On cyphers-vps, behind nginx, like the site.
- **The pages** are part of the website (`web/src/app/marketplace`). The
  site stays static; the pages ask the server for listings as they load.
- **Passkeys** follow the WebAuthn standard (the `webauthn-rs` crate): the
  server keeps each account's public key only.

## Sellers' wallets

Listings are always paid to the wallet linked to the seller's account.
Nothing has to be proven: naming someone else's wallet only sends that
person the buyers' payments, so there is nothing to gain from it, and any
number of accounts may name the same wallet (nobody can block its owner).

- Signing in from Orien Wallet links the app's own address, for free. It
  cannot be mistyped and may be brand new.
- An address pasted on the website is accepted once the network shows it
  has held ORN before. A mistyped address never has, so this catches typos.

Until 2026-11-15 sellers proved their wallet by paying a tiny exact amount
to the marketplace's own wallet,
`74fa1ab82c45ebeed539b03146243ddfc6f0ccb5163f45ea87d21692ba774b7a`. Its file
is kept on the founder's Mac; nothing uses it now.

## The swap board

Swaps of ORN for Bitcoin run in Orien Wallet, which holds the keys and
watches the Bitcoin network; the website never touches either. What the
website adds, at orien.network/swap, is a place to find someone to swap
with, using the marketplace's accounts.

1. **An offer.** A seller with a verified wallet posts "500 ORN for 0.01
   BTC". Nothing is locked yet.
2. **Taking it.** A buyer, signed in and with a verified wallet too,
   presses Take in Orien Wallet. The offer is held for them alone for 30
   minutes.
3. **The codes pass through the board.** The seller's wallet sees the
   taker, locks the ORN for them and posts its offer code; the buyer's
   wallet reads it, pays the Bitcoin and posts its reply code; the seller's
   wallet reads that and the swap runs as it does today. Nobody copies
   anything. The board only carries the codes: it cannot take or move
   anyone's coins, and a dishonest board can only waste time.
4. **When the seller's wallet is not open**, nothing happens until it is;
   the hold lapses and the offer reopens.

The one cost a stranger can impose is a seller's ORN locked for 48 hours by
a buyer who takes and never pays. So: only verified wallets take offers, an
account holds one offer at a time, and an account that lets takes lapse
repeatedly is stopped from taking for a while. Profiles show completed
swaps, so sellers can see who has a record.

Swap offers launch with the marketplace.

## Launch

The marketplace, the swap board and the board in Orien Wallet go live
together, with the founder's yes for what is installed:

1. **Build** `orien-market` for Linux (`cargo zigbuild --release --target
   x86_64-unknown-linux-gnu.2.31 -p orien-market`).
2. **On cyphers-vps**, nothing touching the validators:
   - a system user `orien-market`, and `/var/lib/orien-market` for its
     database and pictures;
   - `/usr/local/bin/orien-market`;
   - `/etc/orien-market/` holding the mail configuration described below,
     the OpenRouter key and a copy of the genesis file, readable only by
     the service and administrators;
   - the service `deploy/orien-market.service`, enabled and started;
   - nginx: `deploy/nginx-orien-market-limits.conf` into `conf.d`, the two
     `orien-market*.conf` snippets into `snippets`, and one `include` line
     in the HTTPS server block; `nginx -t`, then a reload.
3. **Check** from outside: the board answers at
   `https://orien.network/api/market/swaps`, and a sign-in code arrives.
4. **Publish the site** with `MARKETPLACE=1 bash deploy/site.sh`: the pages,
   the Marketplace link in the menus and the Privacy link in the footer.
5. **Release Orien Wallet** with the board (the wallet session), and add
   changelog entries for both.
6. **Push** to GitHub.

Undoing it: stop the service and publish the site without `MARKETPLACE=1`.

## Updating the server

`deploy/market.sh` deploys a commit (origin/main unless named) in one
command: it builds in a build folder kept between deploys and runs the tests
alongside, backs up the program and the database, installs, restarts, and
puts the old program back by itself if the new one doesn't answer within a
minute. `deploy/market.sh --rollback` goes back to the program from before;
`--build-only` builds and tests without touching the server. It refuses a
commit that lacks code the live server runs, so one deploy can't quietly
undo another's.

## Switching outbound email

The website and wallets call Market. Only Market needs the sending token.
The same templates, `--from` identity and contact form Reply-To work with
either provider. Select one provider at startup. Market never retries a
submission through the other provider, since the first may have accepted it.

1. Check the account's [Email Sending limits](https://developers.cloudflare.com/email-service/platform/limits/)
   and allow for login peaks. Sending to arbitrary users requires Workers
   Paid. In [Email Sending](https://developers.cloudflare.com/email-service/get-started/send-emails/),
   verify the existing sender domain `orien.network`. Leave Email Routing
   off. Keep the apex MX records pointing to iCloud and preserve Apple
   verification, SPF, DKIM, DMARC and Resend records. Review the proposed
   MX and SPF records on `cf-bounce` and DKIM on `cf-bounce._domainkey`.
   Check any proposed new DMARC policy against all senders before approving.
   Stop if setup would replace incoming mail records. Wait for sending
   domain verification before switching.
2. Provision two files under `/etc/orien-market/`, owned by root with the
   service group and mode `0640`. See [first-time setup](#first-time-mail-file-setup).
   Put only the account ID in
   `cloudflare-account-id` and only a token scoped to that account with
   **Email Sending: Edit** in `cloudflare-email.token`. Keep the existing
   Resend file and unit backup for rollback. Never pass tokens on the command line.
3. From the reviewed, pushed commit, run `bash deploy/market.sh <commit>`
   with the existing Resend unit still active. The script updates the binary
   and leaves the installed unit alone. Publish the matching admin UI and
   privacy page with `MARKETPLACE=1 bash deploy/site.sh` from the release
   checkout with the site assets. No wallet release is needed.
4. In the installed `/etc/systemd/system/orien-market.service` replace only
   the `--resend-key` argument and its path with these two arguments, keeping
   the line continuations as in `deploy/orien-market.service`.

   ```text
   --cloudflare-account-id-file /etc/orien-market/cloudflare-account-id
   --cloudflare-token-file /etc/orien-market/cloudflare-email.token
   ```

   Run `systemctl daemon-reload`, `systemctl restart orien-market` and
   `systemctl is-active orien-market`. Check the public listings endpoint
   and the private admin Server page. After approval for live mail, verify
   sign-in with a controlled account and a contact form message received
   in iCloud with the submitter as Reply-To. Confirm receipt and sender
   authentication. Check the [Activity log](https://developers.cloudflare.com/email-service/observability/logs/)
   for delivery. The dashboard counts this process's submissions since
   restart. [API acceptance](https://developers.cloudflare.com/email-service/api/send-emails/rest-api/)
   includes queued mail and cannot guarantee final delivery. A request
   failure warning clears on the next successful submission.

For rollback restore the previous unit with only `--resend-key` for mail,
reload systemd and restart Market. Verify service health and the Resend
dashboard. Restore the unit **before** any binary rollback, since older
binaries do not recognize the Cloudflare flags. No database change is needed.

### First-time mail file setup

Run this personally in a private Mac Terminal session without input recording.
Use the known SSH host key and your usual SSH key. The default destination
comes from `deploy/market.sh`. The unit runs as user and group `orien-market`,
so `root:orien-market` and `0640` give the service read access without write
access. This assumes the existing service directory is accessible to that group.

Copy the entire block unchanged. Enter each value only at its hidden prompt.
Python's [getpass](https://docs.python.org/3/library/getpass.html) aborts here
if it cannot hide input. The values go to SSH over [standard input](https://docs.python.org/3/library/subprocess.html).
They are absent from the shell command, command arguments and environment.
The remote command refuses to replace files and prints only ownership, modes
and names. If a file already exists, stop and check the installation separately.

```sh
python3 -I - <<'PY'
import getpass, re, subprocess, warnings
warnings.simplefilter("error", getpass.GetPassWarning)
account = getpass.getpass("Cloudflare account ID (hidden): ").strip()
if not re.fullmatch(r"[0-9a-fA-F]{32}", account):
    raise SystemExit("Expected a 32-digit hexadecimal account ID")
token = getpass.getpass("Email Sending token (hidden): ").strip()
if not re.fullmatch(r"[!-~]+", token):
    raise SystemExit("Expected a single nonempty token")
remote = r"""
set -eu
umask 077
cd /etc/orien-market
a=cloudflare-account-id
t=cloudflare-email.token
for f in "$a" "$t"; do
    if [ -e "$f" ] || [ -L "$f" ]; then echo "$f already exists" >&2; exit 1; fi
done
d=$(mktemp -d .mail.XXXXXXXX)
trap 'rm -f "$d/$a" "$d/$t"; rmdir "$d"' EXIT
IFS= read -r account
printf '%s\n' "$account" > "$d/$a"
cat > "$d/$t"
test -s "$d/$t"
chown root:orien-market "$d/$a" "$d/$t"
chmod 0640 "$d/$a" "$d/$t"
ln -T "$d/$a" "$a"
ln -T "$d/$t" "$t"
stat -c '%U:%G %a %n' "$a" "$t"
"""
subprocess.run(["ssh", "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes",
                "root@cyphers-vps", remote], input=(account + "\n" + token).encode(), check=True)
PY
```

Expect two lines beginning with `root:orien-market 640`. This step does not
activate the files or restart the service. If SSH cannot verify the host key,
verify the host independently before trying again.

## In pieces

1. The server: accounts with passkey sign-in, and listings to post, edit,
   remove and browse. Tested on its own.
2. The pages: browse, a listing, sign in, post and edit your own.
3. Paying and reviews: the amount and address to copy, and reviews by
   buyers. Then an `orien:` link that opens Orien Wallet with the payment
   filled in (a change to the app).
4. Live on cyphers-vps, with the founder's yes for what gets installed.

Later: messages between buyer and seller (spam and abuse make them the
hardest part to run well, so at first a listing says how to reach the
seller), pictures, reporting listings and removing them, and Bitcoin trades
as listings, using swaps.

## The 2026 recap cards

OrienBot can send each member a picture of their year one (14 November to
31 December 2026) in Messages: a sunrise with a ray for each day, longer the
more they mined, or posted if they never mined. It needs no new wallet. The
code is `crates/market/src/recap.rs`; deploying it sends nothing. On the
server, `recap` runs beside the service, as its user:

```
sudo -u orien-market orien-market --db /var/lib/orien-market/market.db \
  --genesis /etc/orien-market/genesis.json recap count
```

It starts from the checkpoints the explorer keeps beside the database, and
stops if they aren't there: reading them all again would use up what each
validator hands this server in a day.

- `recap count` says how many members have a card, and how far back the
  mining records go;
- `recap preview <member> /tmp/recap` saves one member's pictures to look at;
- `recap send <member>` sends one member theirs. Before 2027's first
  checkpoint this is a trial, and they still get the finished ones;
- `recap send-all` sends everyone theirs, once each. It refuses until 2027's
  first checkpoint, and is safe to run again if it stops part way.

A member is a number, an email or a username. Suspended accounts and people
who blocked OrienBot are passed over. No phone alert goes out: the message
shows as unread in the app. Pictures say how much ORN was mined (with a second
one that doesn't), and leave out staking rewards and Rays.

## The admin dashboard

https://cyphers-vps.yakalo-lizard.ts.net:8448/admin/, from any device on the
founder's tailnet. It shows reports (with take down, suspend and "dealt
with"), the validators and the epoch, mining difficulty, signing keys left,
marketplace and swap numbers, account search, the server's disk and
services, and tokenomics: ORN in existence and per hour, wallets holding
ORN, staking, how holdings are spread, and the largest holders (named when
a marketplace account linked the wallet). Tokenomics comes from the
validators' snapshot of every account at the last checkpoint (the one they
use to catch up with each other), so it changes once an hour.

- `orien-market` serves it on 127.0.0.1:7201 (`--admin-listen`), with the
  page from the published site (`--admin-site`).
- `tailscale serve --bg --https=8448 http://127.0.0.1:7201` puts it on the
  tailnet only. Tailscale adds the visitor's login as Tailscale-User-Login;
  a release build refuses any request without it. `--admin-logins` can
  narrow it to named logins.
- The public site answers 404 for /admin (deploy/nginx-orien-market.conf),
  and never forwards to port 7201.
