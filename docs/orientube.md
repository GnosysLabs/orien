# OrienTube beta

OrienTube is in every Orien Wallet app: under Community on computers, on Home
on phones. The player needs a web address as its referrer. The packaged apps don't
send one (`tauri://localhost`, or `tauri.localhost` on Windows), and Bunny then
returns HTTP 403 even with a valid token. So they frame
`https://orien.network/embed/orientube/` (`web/public/embed/orientube`), which holds
the player and passes its messages on. The grant comes after the `#`, so it never
reaches our web server. Nginx lets the apps frame everything under `/embed/`, and
`frame-src` in `tauri.conf.json` allows the page. Without that page on the site, the
apps show a blank player.

Orien Wallet 2.0 Live on Mac frames Bunny's player directly instead, and its server
sets `VITE_ORIEN_LIVE_VIDEO` for YouTube. Use `pnpm build:live` in
`apps/wallet/frontend` after changes to native routes, then quit and reopen Live.

On phones OrienTube is on Home's first page (`V1OrienTube.svelte`, with Settings on
the second), and shared videos open it from posts and chats. Its Market routes are
allowed in `apps/wallet/src/board.rs`.

OrienTube opens inside Orien Wallet, and on the website's Portal (orien.network/portal/, the same pages in a browser). Both show videos only to a signed-in member with a verified wallet: Market decides, not the page, and answers no other website. It has no public page or search listing. The wallet asks Market for the feed and individual playback grants
using its existing signed-in session. Members need a verified wallet, and any of
them can publish. The wallet sends the video from the creator’s device to Bunny
Stream, which stores, encodes and delivers it. Market handles metadata, signing
and cleanup. The validator host does not have to process or relay video.
If WebKit cannot connect, Mac Live retries through its own loopback server.
Restart Live after updating its server scripts. An upload runs in the app, not
in the OrienTube page, so members can leave the page while it goes. Quitting the
app stops it. My videos shows its progress, and Try again after a lost connection.
A video whose file never fully reached Bunny says so there, and counts as failed
once its two-hour upload permission is over.
Latest shows playable videos only. Unfinished attempts appear in My videos.

## Watch and comment

Back returns to the previous feed tab, search and scroll position. The 16:9
Bunny player stays mounted while members browse the discussion.

Leaving a playing video, for the list or any other wallet page, shrinks the
same player into a corner: top right until it's dragged to another one. Its
bar opens the video's page again or closes it. A paused or finished video
just closes. The frame never moves in the document, since that would restart
it; `OrienTube.svelte` stays mounted, hidden, for as long as it plays.

Phones have no corner player; the system's picture in picture does that job.
On iPhone (`gen/apple/Sources/orien-wallet/Pip.m`) a silent, lowest-quality copy of
the stream runs behind the page while a video plays, because iOS won't start picture
in picture for a video inside a web page. It takes over when the app is left or the
video's page is closed (`orien-video-leave`), and its return button opens the page
again (`orien-video`). Its audio session must stay mixed: otherwise starting the copy
pauses the page's video. Android shrinks a whole activity, so there are two ways.
When the app is left, `MainActivity.kt` shrinks and the page shows just the video
(`orien-pip`). When the video's page is closed inside the app, `VideoActivity.kt`, a
window of its own with only the player, pops out and the wallet stays full screen.
Its return button opens the page again at the same second (`orien-video`).

Market stores comments and likes separately from Community posts. Members
who can watch a video can comment and reply. Top comments sorts by likes,
then reply count, then recency. Newest first sorts by recency alone.
Replies are one level deep. Authors, the video owner and moderators can remove comments.
Removing a thread deletes its replies and likes. Removing a video clears
its discussion. Blocks and suspensions also apply to replies and counts.

Comments are limited to 2,000 characters. Market checks posting restrictions,
screens text when enabled and rejects duplicate submissions in the same
thread within a minute.

## Moderation

Every finished video is looked at before anyone can watch it. The Market's worker
(`orientube/review.rs`) reads the sheets of small frames Bunny makes for free
(`seek/_0.jpg` and on, 36 frames each, about one for every two seconds) and asks the same
decision model that checks posts and pictures. That costs about $0.0005 a video.
The sound is not checked. A refused video is held: hidden from everyone but its owner
and the moderators, never deleted by itself. If the model or the frames can't be reached
the worker tries again, and after half an hour the video waits for a moderator.
Videos finished before this was added stay up unchecked.

Members report a video or a comment with **Report**. Moderators are the group chat's
(`room_moderators`). They get a **Review** tab with a count: held videos, reported videos
and comments, and what was taken down. They can watch a held video, **Allow** it,
**Take down** (it can be allowed again, and its owner sees the reason) or **Delete** it
for good. Take down is on the watch page too. Every decision is in the group chat's log.
Held videos and reports also go to the Discord alerts and the dashboard's Reports.

All of it rides on `/orientube/feed` (`report`, `review`, `decide`), so an app needs no
new native route.

## Uploads from China

China's firewall gives false addresses for `video.bunnycdn.com` (on 2026-12-22, 5 of 15
test points there reached it; `orien.network` and the video files answered at all 15). When an
upload can't start there within 12 seconds, the wallet starts it at
`https://orien.network/api/market/orientube/send`, and nginx passes each piece on to Bunny.
Nothing is kept on the server. Install the nginx file before a wallet that has this; until then
such an upload fails as it did before.

## Share a video

**Share** on the watch page posts the video to Community or sends it to the
Orien Group Chat, with an optional caption. The post is ordinary text whose last
line is `https://orien.network/community/?video=<id>`. Wallets that know the link
draw a card from the viewer's own feed (thumbnail, title, creator, length). Older
wallets and the website show the link, which opens Community. The link gives no
access: playback still needs a grant for a signed-in, verified member. A removed
or blocked video shows Not available. One past the latest 200 is read by its `id`.
The card opens OrienTube. Market needs no change.

**Send in DM** lists the people last written with, or finds a member by name, and
sends the same link as a direct message. Shared videos and collectables show as
cards in every chat; Back from a video returns to the chat it was opened in.
Apps from before this show the link in direct messages.

## Creator pages

A creator's name on a card, the latest video or the watch page opens their page:
banner, picture, look, bio, followers and links from their Orien profile, with
Follow, Tip and Message, above their finished videos. Back returns to the video
or list it was opened from. The profile comes from the same Community reads the
profile card uses. The feed holds everyone's newest 200 videos. A creator page and
My videos ask it for one account's list instead (`creator` or `mine`), 200 at a
time with `before`, and get the `total`. With a Market from before this, they
show the ones in the feed. Search covers the videos loaded so far.

## Following

Following someone is also subscribing to their videos. It is the one follow Orien
Network has: from Community, a creator page or the button under the player.
**Following** lists finished videos by everyone the viewer follows (`following`
on the feed, paged as above). A video that finishes processing after they
followed rings the bell with its title, and the line plays it. Market sends those
lines only to wallets that ask (`videos=1` on `/notices`), and only a wallet that
plays OrienTube shows them. Phones get no push. Videos finished before Market kept
the time (`published`) ring nothing.

## Translation

Titles, descriptions, creators' bios and comments show in the reader's wallet
language, with "Show original" beside them. The Market translates each once per
language with the same service, switch ("Translate messages") and daily spending
limit as Community, and keeps it until the words change. Only what the reader
may see is translated.

## Subtitles

Once a video is up, the Market writes down its speech or singing and translates
that into every wallet language (`orientube/captions.rs`), then gives Bunny one
subtitle file per language. The sound comes straight out of Bunny's smallest
stream, so the server needs no media tools. ElevenLabs Scribe v3 writes it down,
and the chat's translation model translates it, both through OpenRouter: about
half a cent a minute for all languages together. Bunny's own
transcription would cost $0.10 a minute per language; keep it off.

- Creators say which language is spoken, their wallet's unless they choose another.
  The model hears it for itself; theirs counts where it isn't certain. Correcting
  it under Edit makes the subtitles again, at most five times.
- The player opens with subtitles when the reader's wallet is in another language
  than the video, unless they turned "Translate messages" off. Anyone can turn
  them on or off in the player. `watch` takes the reader's `lang` and answers
  with the track to open (`captions`), which goes on the player's address.
- Bunny's codes have at most three letters: Traditional Chinese is `zht`.
  Its network keeps a subtitle file for 30 days, whatever replaces it, so ones made
  again go by another name (`ja`, then `jaa`).
- Subtitles have their own limit of $3 a day; the rest waits for the next day, newest
  videos first. Videos over two hours, and ones without words, get none. A failed try
  is repeated up to eight times, and what was already made is kept.
- Videos from before subtitles get them too, once the Market starts with this.
- Publish the website before a wallet that sends a fifth part to
  `/embed/orientube/`: an older page plays nothing then.

## Edit a video

Creators can change the title, description and thumbnail of their own
processing or finished videos. A new thumbnail needs a finished video. Market
screens changed text and the picture again, cuts the picture to 1280×720 and
sends it to Bunny. The footage itself cannot be replaced. Editing needs the updated Market service and a
rebuilt wallet, because `/orientube/edit` is a new native route.

## Connect a private library

1. Run the updated Market service and wallet. With no Bunny configuration,
   a member can open **OrienTube → Upload** to
   preview a local video. Previewing does not send the file anywhere.
2. Use a dedicated Bunny Stream library. In its Security settings enable
   **Embed view token authentication** and **CDN token authentication**.
   Keep both enabled. The wallet embeds the Bunny player and uses signed
   thumbnail URLs. Allow the Live app’s local origin to embed the player.
   Keep transcription and translations off: Bunny charges $0.10 a minute per language.
3. Run `python3 deploy/setup-orientube.py` from the repository root in a
   private terminal. Enter the numeric library ID, default CDN hostname,
   creator codes (blank is fine), library write API key and token authentication key.
   If the CDN uses a separate signing key, supply it at the last prompt.
   Use the library API key only. Keep the account API key out of this setup.
   The script creates `~/.config/orien/orientube.json` with mode 0600 and
   refuses to overwrite an existing file. The creator codes date from when
   uploads were by invitation; only a Market from before this reads them. Run `python3 deploy/setup-orientube.py --check` to verify library
   read access without uploading media. Playback and write permissions need
   their own test.
4. For local testing add `--orientube-config "$HOME/.config/orien/orientube.json"`
   to the Market command. In production provision that file outside Git, readable
   only by the service owner. Set the path in a systemd drop-in for
   `orien-market.service` so that a rollback to an older binary can ignore it.

   ```ini
   [Service]
   Environment=ORIEN_MARKET_ORIENTUBE_CONFIG=/etc/orien-market/orientube.json
   ```

   Reload systemd before deploying Market. Keep secrets out of the unit,
   wallet builds, screenshots and chat.
5. Use a short, non-sensitive test clip. Verify upload progress and processing
   in **My videos**, then check playback from another verified wallet. Confirm
   a signed-out wallet cannot browse. Check that unsigned player, thumbnail
   and playlist URLs fail in a private browser window and an expired player
   URL fails to start a new session. Resolve any access failures before
   opening it to members. Delete the test clip and verify removal in Bunny.

## Scope and limits

- Anyone signed in with a verified Orien wallet can browse. This is a membership
  check, not device attestation. There is no end-to-end encryption. A copied
  playback grant can be reused for up to five minutes. Signed thumbnails last
  15 minutes. Playback already in progress can continue after a grant expires.
  Access to the underlying assets depends on Bunny's security settings.
- The feed and its filters cover the latest 200 visible entries. Suspensions and
  blocks are checked again on playback. Only the owner sees unfinished uploads.
- View counts are Bunny's own, read every five minutes. Its player counts them,
  so they can lag behind and include repeat and creators' own plays.
- Each member can start 10 uploads per rolling day. Someone banned from the group
  chat, or whose posting is paused, can't upload.
  Creators whose codes are in `ORIEN_MARKET_ORIENTUBE_UNLIMITED` (comma
  separated, in the systemd drop-in) have no daily or size limit, and 24 hours
  to finish an upload.
  The picker checks 1 GB locally. This is not a provider-enforced spending cap.
  Upload permissions expire after two hours. Set billing alerts at Bunny.
- Market screens titles and optional descriptions together when its screener
  is enabled. Descriptions are limited to 2,000 characters and returned only
  with authorized playback, or in the feed for the creator's own videos. A worker checks pending items and handles cleanup
  after account deletion. Keep the library configured for cleanup.
- No live streaming, separate Contabo archive or paid playback.
  Keep independent copies of originals.

## Checks

Run `cargo test --offline -p orien-market --lib orientube` from the repository,
then `pnpm check`, `pnpm test`, `pnpm build:v1-addons`, `pnpm build:desktop` and
`pnpm build:phone` from `apps/wallet/frontend`.
