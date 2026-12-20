# Publishing Orien collections

## One-time rollout

1. Deploy Market with the existing private admin listener. Make sure its service can run Bash, FFmpeg with libx264, FFprobe, and either the libwebp_anim encoder or img2webp. The private media directory defaults to `/var/lib/orien-market/collections`. Back it up with the database. A custom `ORIEN_COLLECTION_DIR` must also be writable by Market and outside the web root.
2. Install both nginx snippets (`nginx-orien-market-limits.conf` and `nginx-orien-market.conf`) together, validate the nginx configuration and reload. The media bucket keeps gallery loads separate from checkout. Route media through Market so it can enforce release dates.
3. Deploy the static website export including the private admin page. Keep public access to `/admin` and the admin listener blocked. Verify `/api/market/collectables/catalog` lists Genesis under ID `1` with 35 pieces. Existing Genesis URLs, prices, receipts and owners stay in place.
4. Release the updated wallet once for desktop, iOS and Android. Earlier versions only know Genesis. New wallets cache public metadata between launches and refresh on entry, on returning to the foreground, every minute while browsing, and at scheduled openings.

## Each collection

Open **Collectables** on the private dashboard, choose **New collection** and select one or more MP4 files. Use 16:9 landscape sources up to 64 MiB each, 1–30 seconds. The importer sorts numbered filenames naturally, center-crops to 16:9, removes audio and creates a large clip, a small clip, square and wide animated previews, matching posters and a cover still. The source upload is temporary. Keep your original masters separately.

Review the numbering before saving. A collection contains 1–999 pieces. To add another batch, choose **Edit draft → Add clips**, review the new titles and click **Save draft and process videos**. Each batch is sorted by filename and appended after the last piece. Existing numbers stay fixed. Use **Replace** on a specific row to change that clip instead. Keep the tab open while videos process. If interrupted, reopen the draft and select files for unfinished slots. Edit names, choose covers and set the ownership limit. Click a processed thumbnail to preview the video.

Before publishing, sign in to an updated wallet as **Cyph3r** or **SpaceFace** and open **Collectables**. Saved drafts appear at the top with a Draft badge. The gallery refreshes on entry and every minute. Processed pieces can be opened and played, while unfinished pieces are marked pending. Drafts cannot be listed, bought or featured. Market checks the signed-in reviewer on both the catalog and media requests. The wallet keeps draft data out of its persistent public cache.

Confirm publication only after review. The collection becomes immutable on confirmation, including the launch date. A scheduled collection immediately reveals its name, description, count, limit and selected cover stills. Its other media, piece names and trading open at the chosen time. Pieces start with the existing house account, unlisted. The owner sets prices from the wallet. A collection stays visible when there are no current listings, and resales appear in its statistics.
