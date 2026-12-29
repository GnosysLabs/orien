//! Runs the Orien marketplace's server.

use anyhow::{Context, Result};
use clap::Parser;
use orien_market::api::{App, router};
use orien_market::images::Folder;
use orien_market::mail::Mailer;
use orien_market::screen::Screener;
use orien_market::wallets::Network;
use orien_market::store::Store;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "orien-market", version, about = "The server for Orien Network accounts, the Market and the Exchange")]
struct Args {
    /// The database file, made if it does not exist.
    #[arg(long, default_value = "market.db")]
    db: PathBuf,
    /// Where to listen: behind nginx, on this computer only.
    #[arg(long, default_value = "127.0.0.1:7200")]
    listen: String,
    /// The website's address, for links in emails.
    #[arg(long, default_value = "https://orien.network")]
    origin: String,
    /// Also serve the website from this folder (web/out), to try the
    /// marketplace on this computer. On the server, nginx serves the site.
    #[arg(long)]
    site: Option<PathBuf>,
    /// Cloudflare account ID file for outbound Email Sending.
    #[arg(long, requires = "cloudflare_token_file", conflicts_with = "resend_key")]
    cloudflare_account_id_file: Option<PathBuf>,
    /// File containing a Cloudflare token with Email Sending edit permission.
    #[arg(long, requires = "cloudflare_account_id_file", conflicts_with = "resend_key")]
    cloudflare_token_file: Option<PathBuf>,
    /// Use Resend instead, reading its sending key from this file.
    #[arg(long)]
    resend_key: Option<PathBuf>,
    /// A file holding the OpenRouter key that checks listings and names
    /// before they are saved. Without it nothing is checked: for trying it
    /// on this computer.
    #[arg(long)]
    openrouter_key: Option<PathBuf>,
    /// A file holding the Didit API key, for developer ID checks; with
    /// --didit-workflow, the ID-check workflow to run.
    #[arg(long, requires = "didit_workflow")]
    didit_key: Option<PathBuf>,
    #[arg(long)]
    didit_workflow: Option<String>,
    /// A file holding the KLIPY key for GIFs in the community composer.
    /// Without it, GIFs can't be searched.
    #[arg(long)]
    klipy_key: Option<PathBuf>,
    /// Private Bunny Stream library settings for OrienTube. Omit for read-only mode.
    #[arg(long, env = "ORIEN_MARKET_ORIENTUBE_CONFIG")]
    orientube_config: Option<PathBuf>,
    /// Creator codes with no limit on how many videos, how large, or (almost)
    /// how long one takes to upload. Kept out of the settings file, which an
    /// older program would refuse to read with a field it doesn't know.
    #[arg(long, env = "ORIEN_MARKET_ORIENTUBE_UNLIMITED", value_delimiter = ',')]
    orientube_unlimited: Vec<String>,
    /// The Discord bot's alert inbox, such as http://127.0.0.1:7301/alert:
    /// problems (screening failing, for one) are posted in its private
    /// #network-alerts channel. Without it, they're only written to the log.
    #[arg(long)]
    alerts: Option<String>,
    /// Where Orien AI Support is answered: the Discord bot's expert on this
    /// computer. Empty turns it off.
    #[arg(long, default_value = "http://127.0.0.1:7300/support")]
    support: String,
    /// Apple's push key (.p8), for notifications on iPhone; without it,
    /// notifications are written to the log
    #[arg(long)]
    apns_key: Option<PathBuf>,
    /// The Apple push key's id, as Apple shows it
    #[arg(long, default_value = "")]
    apns_key_id: String,
    /// The Apple developer team the key belongs to
    #[arg(long, default_value = "4PDUNTF69S")]
    apns_team: String,
    /// The Firebase service account key (.json) for Android notifications;
    /// without it, they are written to the log
    #[arg(long)]
    fcm_key: Option<PathBuf>,
    /// Turn away takes from wallets on swap rules older than this (2 for
    /// Orien Wallet 1.8.0's shorter locks); 0 lets any wallet take
    #[arg(long, default_value_t = 0)]
    min_swap_version: u32,
    /// The Orien network's genesis file, for asking its validators.
    #[arg(long, default_value = "/var/lib/orien/genesis.json")]
    genesis: PathBuf,
    /// The marketplace's own Orien address: sellers prove their wallets by
    /// paying a small amount to it. Needed to run the server.
    #[arg(long)]
    address: Option<String>,
    /// Also serve the founder's dashboard here, such as 127.0.0.1:7201, for
    /// `tailscale serve` to put on the tailnet. Never behind the public site.
    #[arg(long)]
    admin_listen: Option<String>,
    /// The website's folder, for the dashboard's page (/admin/).
    #[arg(long)]
    admin_site: Option<PathBuf>,
    /// Let anyone signed in register websites for Sign in with Orien.
    #[arg(long)]
    sign_in_open: bool,
    /// Until then, the account names that may, comma-separated.
    #[arg(long, value_delimiter = ',')]
    sign_in_developers: Vec<String>,
    /// Tailscale logins allowed to use the dashboard, comma-separated.
    /// Without any, everyone on the tailnet may.
    #[arg(long, value_delimiter = ',')]
    admin_logins: Vec<String>,
    /// An email for App Store review that signs in with a fixed code, never
    /// emailed; the code is read from --review-code-file.
    #[arg(long, requires = "review_code_file")]
    review_email: Option<String>,
    #[arg(long)]
    review_code_file: Option<PathBuf>,
    /// Who the codes come from.
    #[arg(long, default_value = "Orien Network <noreply@orien.network>")]
    from: String,
    /// Solana `orien-order` program ID for funded buy orders.
    #[arg(long)]
    order_program: Option<String>,
    /// Solana `orien-book` program ID for buy orders that fill in parts.
    #[arg(long)]
    book_program: Option<String>,
    /// Solana `orien-lock` program ID the sell offers' SOL are locked in,
    /// where the trades goal checks that a swap was really paid.
    #[arg(long, default_value = orien_swap::solana::MAINNET_LOCK_PROGRAM)]
    lock_program: String,
    /// Solana RPC endpoints of your own, asked before the free public ones
    /// (comma-separated). Without any, only the free ones are asked.
    #[arg(long, value_delimiter = ',')]
    solana_rpc: Vec<String>,
    /// The same, read from a file: one address a line. For a service whose
    /// address holds a key, which mustn't be in the command line. Without
    /// this, "solana-rpc" beside --solana-relayer-key is read if it's there.
    /// If it can't be used, that is logged and the free ones are asked.
    #[arg(long, conflicts_with = "solana_rpc")]
    solana_rpc_file: Option<PathBuf>,
    /// The free public Solana RPC endpoints, asked when there are none above
    /// or those fail (comma-separated; "none" for only the ones above).
    /// Their answers are trusted less: an order is never closed
    /// on their word alone (see order_solana.rs).
    #[arg(long, value_delimiter = ',', default_values = orien_market::order_solana::PUBLIC)]
    solana_fallback: Vec<String>,
    /// Path to a Solana JSON keypair file paying tiny relay fees for `claim` /
    /// `reopen` / `expire` on funded buy orders.
    #[arg(long)]
    solana_relayer_key: Option<PathBuf>,
    /// The file with the key the secrets of locked sell orders are sealed
    /// with in the database: 64 hex characters, made once and never changed
    /// (default: "sale-key" beside --solana-relayer-key).
    #[arg(long)]
    sale_key: Option<PathBuf>,
    /// The Earn campaign's own wallet file, which pays its rewards. Needs
    /// --orien.
    #[arg(long)]
    earn_wallet: Option<PathBuf>,
    /// The Rays wallet file (the X promo's wallet, handed over), which pays
    /// Rays every Sunday and any X promo reward still owed. Needs --orien.
    /// Use it instead of --earn-wallet, never with the same wallet.
    #[arg(long)]
    rays_wallet: Option<PathBuf>,
    /// Where `orien` keeps the Rays wallet's files (default: "orien-home"
    /// beside it, where the X promo kept them).
    #[arg(long)]
    rays_home: Option<PathBuf>,
    /// The referral campaign's wallet file, which pays its rewards as they
    /// qualify. Needs --orien, and must be the campaign's own wallet.
    #[arg(long)]
    referral_wallet: Option<PathBuf>,
    /// Where `orien` keeps the referral wallet's files (default: beside it).
    #[arg(long)]
    referral_home: Option<PathBuf>,
    /// Only say which referral rewards would be paid, without paying.
    #[arg(long)]
    referral_dry_run: bool,
    /// The lucky wheel's own wallet file, which pays its prizes. Needs
    /// --orien.
    #[arg(long)]
    wheel_wallet: Option<PathBuf>,
    /// Where `orien` keeps the wheel wallet's files (default: beside it).
    #[arg(long)]
    wheel_home: Option<PathBuf>,
    /// The Orien Pets wallet, which took adoption and food paid in ORN
    /// before Oriens took Rays only: it settles orders from then and
    /// refunds unused amounts to their original payers. Needs --orien.
    /// Adopting with Rays doesn't need it.
    #[arg(long)]
    pets_wallet: Option<PathBuf>,
    /// Where `orien` keeps the Pets wallet's files (default: beside it).
    #[arg(long)]
    pets_home: Option<PathBuf>,
    /// The Orien Red Envelope wallet file, which holds envelopes and pays
    /// out their shares and refunds. Needs --orien.
    #[arg(long)]
    envelope_wallet: Option<PathBuf>,
    /// Where `orien` keeps the envelope wallet's files (default: beside it).
    #[arg(long)]
    envelope_home: Option<PathBuf>,
    /// The `orien` program that pays from it, and the folder it keeps its
    /// files in.
    #[arg(long)]
    orien: Option<PathBuf>,
    #[arg(long)]
    orien_home: Option<PathBuf>,
    /// Per-order SOL cap for funded buy orders (default 10 SOL).
    #[arg(long, default_value_t = 10.0)]
    max_order_sol: f64,
    /// Look after the marketplace instead of running it.
    #[command(subcommand)]
    admin: Option<Admin>,
}

/// For the founder, on the server, beside the running marketplace.
#[derive(clap::Subcommand)]
enum Admin {
    /// List reports nobody has dealt with yet.
    Reports,
    /// Read every checkpoint from the network into a file the explorer
    /// starts from (explorer-checkpoints.bin beside the database).
    Checkpoints { file: std::path::PathBuf },
    /// Mark a report dealt with, without taking anything down.
    Handled { report: i64 },
    /// Take a listing down for good.
    RemoveListing {
        listing: i64,
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Suspend an account: signed out everywhere, its listings and offers
    /// taken down, its profile hidden.
    Suspend {
        account: i64,
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Lift a suspension.
    Unsuspend { account: i64 },
    /// Take an account's profile picture away (it shows the robot face),
    /// without suspending it.
    RemovePicture { account: i64 },
    /// Take an account's profile banner away, without suspending it.
    RemoveBanner { account: i64 },
    /// Show an account, by its number or the email it signs in with.
    Account { who: String },
    /// Make an account (by number or email) a group chat moderator, or with
    /// --remove stop it being one. Kept in the database, never in the code.
    Moderator {
        who: String,
        #[arg(long)]
        remove: bool,
    },
    /// Give an account (by number or email) a badge by hand, such as team or
    /// validator, or with --remove take a given one away. The rest are
    /// worked out by themselves.
    /// Set the exchange list that waits for the founder's signature in Orien
    /// Approvals (the text exactly as wallets will read it).
    ExchangesDraft { file: std::path::PathBuf },
    /// Show the exchange list waiting to be signed and the one served.
    Exchanges,
    Badge {
        who: String,
        kind: String,
        #[arg(long)]
        remove: bool,
    },
    /// Let an account (by number or email) share themes without the daily
    /// and live limits, or with --remove put the limits back. Kept in the
    /// database, never in the code.
    ThemesUnlimited {
        who: String,
        #[arg(long)]
        remove: bool,
    },
    /// Publish a mini app's package (a zip with orien-app.json at its top):
    /// it's checked, kept as it is, and offered in Orien Wallet's Discover.
    AppPublish { file: std::path::PathBuf },
    /// Take a mini app out of Discover at once.
    AppPull { id: String },
    /// Take away an account's Orien (by the owner's number, email or
    /// username) so they can adopt and hatch a new one: its own account,
    /// group chat messages, chat and memories go; its name is free again.
    /// Payments stay on record.
    PetReset { who: String },
    /// The 2026 recap cards: count them, look at one, or have OrienBot send
    /// them. Asks the validators in --genesis for the year's mining.
    Recap {
        #[command(subcommand)]
        ask: orien_market::recap::Ask,
    },
}

fn admin(store: &Store, images: &Folder, db: &std::path::Path, genesis: &std::path::Path, command: Admin) -> Result<()> {
    match command {
        Admin::Checkpoints { .. } => unreachable!("done before the database is opened"),
        Admin::Recap { ask } => {
            let kept = db.parent().unwrap_or(std::path::Path::new(".")).join("explorer-checkpoints.bin");
            orien_market::recap::run(store, images, &kept, &Network::open(genesis)?, ask)?;
        }
        Admin::Reports => {
            let reports = store.open_reports()?;
            if reports.is_empty() {
                println!("no reports waiting");
            }
            for r in reports {
                let by = r.reporter_name.unwrap_or_else(|| "someone gone".into());
                println!("report {}: {} {} \"{}\", reported by {by}", r.id, r.kind, r.target, r.about);
                if !r.reason.is_empty() {
                    println!("    why: {}", r.reason);
                }
            }
        }
        Admin::Handled { report } => {
            store.mark_handled(report)?;
            println!("report {report} marked dealt with");
        }
        Admin::RemoveListing { listing, reason } => {
            store.remove_listing(listing, &reason)?;
            println!("listing {listing} taken down");
        }
        Admin::Suspend { account, reason } => {
            store.suspend(account, &reason)?;
            println!("account {account} suspended");
        }
        Admin::RemovePicture { account } => {
            if let Some(old) = store.clear_picture(account)? {
                images.remove(&old);
            }
            println!("account {account}'s picture removed");
        }
        Admin::RemoveBanner { account } => {
            if let Some(old) = store.set_banner(account, None)? {
                images.remove(&old);
            }
            println!("account {account}'s banner removed");
        }
        Admin::Unsuspend { account } => {
            store.unsuspend(account)?;
            println!("account {account} may sign in again");
        }
        Admin::Moderator { who, remove } => {
            let id = match who.parse::<i64>() {
                Ok(id) => Some(id),
                Err(_) => store.account_by_email(&who.trim().to_lowercase())?,
            };
            let account = id.and_then(|id| store.account(id).ok().flatten());
            let Some(account) = account else { anyhow::bail!("no account {who}") };
            store.room_set_moderator(account.id, !remove)?;
            println!("{} ({}) is {} a group chat moderator", account.name, account.id, if remove { "no longer" } else { "now" });
        }
        Admin::ExchangesDraft { file } => {
            let list = std::fs::read_to_string(&file)?;
            orien_market::exchanges::check_logos(&list)?;
            store.exchanges_draft(&list, orien_market::store::now())?;
            println!("The exchange list waits for your signature in Orien Approvals.");
        }
        Admin::Exchanges => {
            println!("waiting: {}", store.exchanges_to_sign()?.unwrap_or_else(|| "nothing".into()));
            println!("served:  {}", store.exchanges_file()?.map(|f| f["list"].to_string()).unwrap_or_else(|| "nothing".into()));
        }
        Admin::Badge { who, kind, remove } => {
            let id = match who.parse::<i64>() {
                Ok(id) => Some(id),
                Err(_) => store.account_by_email(&who.trim().to_lowercase())?,
            };
            let account = id.and_then(|id| store.account(id).ok().flatten());
            let Some(account) = account else { anyhow::bail!("no account {who}") };
            store.give_badge(account.id, kind.trim(), !remove)?;
            println!("{} ({}) {} the {kind} badge; their badges: {}", account.name, account.id, if remove { "no longer has" } else { "now has" }, store.badges(account.id)?.join(", "));
        }
        Admin::ThemesUnlimited { who, remove } => {
            let id = match who.parse::<i64>() {
                Ok(id) => Some(id),
                Err(_) => store.account_by_email(&who.trim().to_lowercase())?,
            };
            let account = id.and_then(|id| store.account(id).ok().flatten());
            let Some(account) = account else { anyhow::bail!("no account {who}") };
            store.set_theme_unlimited(account.id, !remove)?;
            println!(
                "{} ({}) {} share themes without limits",
                account.name,
                account.id,
                if remove { "no longer may" } else { "may now" }
            );
        }
        Admin::AppPublish { file } => {
            let zipped = std::fs::read(&file)?;
            let m = orien_market::apps::publish(store, &images.parent_dir(), &zipped)?;
            println!("published {} {} ({}): it's in Discover now", m.name, m.version, m.id);
        }
        Admin::AppPull { id } => {
            store.app_pull(&id)?;
            println!("{id} is out of Discover");
        }
        Admin::PetReset { who } => {
            let id = match who.parse::<i64>() {
                Ok(id) => Some(id),
                Err(_) => match store.account_by_email(&who.trim().to_lowercase())? {
                    Some(id) => Some(id),
                    None => store.account_by_name(who.trim_start_matches('@'))?,
                },
            };
            let account = id.and_then(|id| store.account(id).ok().flatten());
            let Some(account) = account else { anyhow::bail!("no account {who}") };
            if store.pet_of_account(account.id)?.is_some() {
                anyhow::bail!("{} is an Orien itself; name its owner", account.name);
            }
            match store.pet_reset(account.id)? {
                Some(name) => println!("{} ({}) no longer has an Orien: {name} is gone and its name is free", account.name, account.id),
                None => println!("{} ({}) has no Orien", account.name, account.id),
            }
        }
        Admin::Account { who } => {
            let id = match who.parse::<i64>() {
                Ok(id) => Some(id),
                Err(_) => store.account_by_email(&who.trim().to_lowercase())?,
            };
            let account = id.and_then(|id| store.account(id).ok().flatten());
            let Some(account) = account else { anyhow::bail!("no account {who}") };
            println!("account {}: {}", account.id, account.name);
            println!("  email:     {}", store.email_of(account.id)?.unwrap_or_default());
            println!("  wallet:    {}", account.wallet.unwrap_or_else(|| "not linked".into()));
            println!("  suspended: {}", if store.is_suspended(account.id)? { "yes" } else { "no" });
            println!("  listings:  {}", store.listings_of(account.id)?.len());
            println!("  swaps done: {}", store.swaps_done(account.id)?);
        }
    }
    Ok(())
}

impl Args {
    fn mailer(&self, secure: bool) -> Result<Mailer> {
        let read = |path: &PathBuf| -> Result<String> {
            let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
            anyhow::ensure!(!text.trim().is_empty(), "empty mail configuration file {}", path.display());
            Ok(text.trim().to_owned())
        };
        match (&self.cloudflare_account_id_file, &self.cloudflare_token_file, &self.resend_key) {
            (Some(account), Some(token), None) => Mailer::cloudflare(&read(account)?, read(token)?, &self.from),
            (None, None, Some(path)) => Ok(Mailer::resend(read(path)?, &self.from)
                .keeping_usage_in(self.db.parent().unwrap_or(std::path::Path::new(".")).join("resend-usage.json"))),
            (None, None, None) if !secure => Ok(Mailer::log_only()),
            _ => anyhow::bail!("configure --cloudflare-account-id-file and --cloudflare-token-file together, or --resend-key alone"),
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    // Needs no database, so that a file can be filled on another computer.
    if let Some(Admin::Checkpoints { file }) = &args.admin {
        let (last, epoch) = orien_market::explorer::Explorer::keeping(file.clone()).fill(&Network::open(&args.genesis)?)?;
        println!("{} holds the checkpoints up to {last:?}; the network is in epoch {epoch}", file.display());
        anyhow::ensure!(last.is_some_and(|last| last + 2 >= epoch), "some are missing: run it again");
        return Ok(());
    }
    if let Some(command) = args.admin {
        let images = Folder::open(&args.db.parent().unwrap_or(std::path::Path::new(".")).join("images"))?;
        return admin(&Store::open(&args.db)?, &images, &args.db, &args.genesis, command);
    }
    let address = args.address.clone().ok_or_else(|| anyhow::anyhow!("say the marketplace's own Orien address with --address"))?;
    let secure = args.origin.starts_with("https://");
    let mailer = args.mailer(secure)?;
    let mut translator = orien_market::translate::Translator::Off;
    let mut pets_brain = orien_market::pets::Brain::Off;
    let screener = match &args.openrouter_key {
        Some(path) => {
            let key = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
            translator = orien_market::translate::Translator::OpenRouter(key.trim().to_string());
            pets_brain = orien_market::pets::Brain::OpenRouter(key.trim().to_string());
            Screener::openrouter(key.trim().to_string())
        }
        None if secure => anyhow::bail!("a live marketplace needs --openrouter-key to check listings"),
        None => Screener::off(),
    };
    // Pictures are kept beside the database.
    let images = args.db.parent().unwrap_or(std::path::Path::new(".")).join("images");
    // So are the website's traffic counts.
    let traffic = args.db.parent().unwrap_or(std::path::Path::new(".")).join("traffic");
    // How far the checkpoints were followed is kept beside the database too,
    // so a restart does not show an old hour's validators while it catches up.
    let head = args.db.parent().unwrap_or(std::path::Path::new(".")).join("checkpoint-head.bin");
    let payments = Arc::new(Network::open_keeping(&args.genesis, Some(head))?);
    let app = App::new(
        Store::open(&args.db)?,
        Folder::open(&images)?,
        &args.origin,
        secure,
        mailer,
        screener,
        payments,
        &address,
    )?
    .with_orientube(args.orientube_config.as_deref(), args.orientube_unlimited.clone())?
    .with_traffic(orien_market::traffic::Traffic::open(traffic))
    // And the checkpoints, for the explorer.
    .with_explorer(orien_market::explorer::Explorer::keeping(args.db.parent().unwrap_or(std::path::Path::new(".")).join("explorer-checkpoints.bin")))
    .with_min_swap_version(args.min_swap_version)
    .with_alerts(args.alerts.clone())
    .with_support(Some(args.support.clone()))
    .with_translator(translator)
    .with_pets_brain(pets_brain)
    .with_klipy_key(match &args.klipy_key {
        Some(path) => std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?.trim().to_string(),
        None => String::new(),
    })
    .with_sign_in(args.sign_in_open, args.sign_in_developers.iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect());
    let app = app.with_max_order_lamports((args.max_order_sol.max(0.01) * 1e9) as u64);
    // Where this server reads Solana and sends its own transactions: the free
    // public services, after any of its own (see order_solana.rs).
    let fallback: Vec<&str> = if args.solana_fallback.iter().any(|f| matches!(f.trim(), "" | "none" | "off")) {
        Vec::new()
    } else {
        args.solana_fallback.iter().map(|f| f.trim()).collect()
    };
    let beside = args.solana_relayer_key.as_ref().map(|key| key.with_file_name("solana-rpc")).filter(|path| path.exists());
    let named = match args.solana_rpc_file.clone().or(beside.filter(|_| args.solana_rpc.is_empty())) {
        Some(path) => match std::fs::read_to_string(&path).map_err(anyhow::Error::from).and_then(|text| orien_market::order_solana::addresses(&text)) {
            Ok(named) => {
                println!("Solana is asked through the {} service(s) in {} first", named.len(), path.display());
                named
            }
            Err(error) => {
                eprintln!("no Solana service of its own is used: {}: {error:#}", path.display());
                Vec::new()
            }
        },
        None => args.solana_rpc.clone(),
    };
    let own: Vec<&str> = named.iter().map(String::as_str).collect();
    anyhow::ensure!(!own.is_empty() || !fallback.is_empty(), "--solana-fallback none needs --solana-rpc: there is no other Solana to ask");
    let order_solana = Arc::new(orien_market::order_solana::OrderSolana::new(&own, &fallback));
    let app = app.with_swap_chain(Arc::new(orien_market::trades_goal::LiveSwapChain::new(order_solana.clone(), &args.lock_program)?));
    // Sell orders whose ORN are locked: this server takes the SOL for their
    // sellers, and its relayer key pays those claims' fees.
    let app = match &args.solana_relayer_key {
        Some(path) => app.with_seller(orien_market::locked::Seller {
            sol: Arc::new(orien_market::locked::LiveSol::new(order_solana.clone(), &args.lock_program)?),
            fee_secret: orien_market::orders::load_relayer_keypair(path)?,
            cluster: "mainnet".into(),
        })
        .with_sale_key(orien_market::locked::SaleKey::read(&args.sale_key.clone().unwrap_or_else(|| path.with_file_name("sale-key")))),
        None => app,
    };
    let app = match &args.order_program {
        Some(program_id) => {
            let relayer = match &args.solana_relayer_key {
                Some(path) => Some(orien_market::orders::load_relayer_keypair(path)?),
                None => None,
            };
            let chain = Arc::new(orien_market::orders::LiveOrderChain::new(order_solana.clone(), program_id, relayer)?);
            println!("funded buy orders enabled for program {program_id}");
            app.with_order_chain(chain)
        }
        None => app,
    };
    let app = match &args.book_program {
        Some(program_id) => {
            let relayer = match &args.solana_relayer_key {
                Some(path) => Some(orien_market::orders::load_relayer_keypair(path)?),
                None => anyhow::bail!("--book-program needs --solana-relayer-key: it fills the parts"),
            };
            let chain = Arc::new(orien_market::books::LiveBookChain::new(order_solana.clone(), program_id, relayer)?);
            println!("part-filling buy orders enabled for program {program_id}");
            app.with_book_chain(chain)
        }
        None => app,
    };
    let app = Arc::new(match (&args.review_email, &args.review_code_file) {
        (Some(email), Some(file)) => {
            let code = std::fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))?;
            app.with_review(email, &code)?
        }
        _ => app,
    });
    let apns = match &args.apns_key {
        Some(key) => orien_market::push::Apns::load(key, &args.apns_key_id, &args.apns_team)?,
        None => {
            println!("no --apns-key: iPhone notifications go to this log instead");
            orien_market::push::Apns::off()
        }
    };
    let fcm = match &args.fcm_key {
        Some(key) => orien_market::push::Fcm::load(key)?,
        None => {
            println!("no --fcm-key: Android notifications go to this log instead");
            orien_market::push::Fcm::off()
        }
    };
    orien_market::push::watch(app.clone(), orien_market::push::Phones { apple: apns, android: fcm });
    orien_market::community::watch(app.clone());
    orien_market::validator_stops::watch(app.clone());
    orien_market::orientube::watch(app.clone());
    orien_market::proofs::watch(app.clone());
    orien_market::orders::watch(app.clone());
    orien_market::books::watch(app.clone());
    orien_market::locked::watch(app.clone());
    orien_market::badges::watch(app.clone());
    orien_market::trades_goal::watch(app.clone());
    if let Some(wallet) = &args.earn_wallet {
        let Some(program) = &args.orien else { anyhow::bail!("--earn-wallet needs --orien: it pays with it") };
        let home = args.orien_home.clone().unwrap_or_else(|| wallet.with_file_name("orien-home"));
        std::fs::create_dir_all(&home)?;
        let payer = orien_market::earn::Payer { program: program.clone(), wallet: wallet.clone(), genesis: args.genesis.clone(), home };
        orien_market::earn::watch(app.clone(), payer);
    }
    if let Some(wallet) = &args.rays_wallet {
        let Some(program) = &args.orien else { anyhow::bail!("--rays-wallet needs --orien: it pays with it") };
        anyhow::ensure!(args.earn_wallet.as_ref() != Some(wallet), "--rays-wallet and --earn-wallet can't share a wallet: Rays pays what the X promo still owes");
        let home = args.rays_home.clone().unwrap_or_else(|| wallet.with_file_name("orien-home"));
        std::fs::create_dir_all(&home)?;
        let payer = orien_market::earn::Payer { program: program.clone(), wallet: wallet.clone(), genesis: args.genesis.clone(), home };
        orien_market::rays::watch(app.clone(), payer);
    }
    if let Some(wallet) = &args.referral_wallet {
        let Some(program) = &args.orien else { anyhow::bail!("--referral-wallet needs --orien: it pays with it") };
        let home = args.referral_home.clone().unwrap_or_else(|| wallet.with_file_name("orien-referral-home"));
        std::fs::create_dir_all(&home)?;
        let payer = orien_market::earn::Payer { program: program.clone(), wallet: wallet.clone(), genesis: args.genesis.clone(), home };
        orien_market::referrals::watch(app.clone(), orien_market::referrals::Payer { payer, dry_run: args.referral_dry_run });
    }
    if let Some(wallet) = &args.wheel_wallet {
        let Some(program) = &args.orien else { anyhow::bail!("--wheel-wallet needs --orien: it pays with it") };
        let home = args.wheel_home.clone().unwrap_or_else(|| wallet.with_file_name("orien-wheel-home"));
        std::fs::create_dir_all(&home)?;
        let payer = orien_market::earn::Payer { program: program.clone(), wallet: wallet.clone(), genesis: args.genesis.clone(), home };
        orien_market::wheel::watch(app.clone(), payer);
    }
    orien_market::pets::watch_notes(app.clone());
    orien_market::battle::watch_arena(app.clone());
    if let Some(wallet) = &args.pets_wallet {
        let Some(program) = &args.orien else { anyhow::bail!("--pets-wallet needs --orien: it pays with it") };
        let home = args.pets_home.clone().unwrap_or_else(|| wallet.with_file_name("orien-pets-home"));
        std::fs::create_dir_all(&home).with_context(|| format!("cannot make {}", home.display()))?;
        let payer = orien_market::earn::Payer { program: program.clone(), wallet: wallet.clone(), genesis: args.genesis.clone(), home };
        orien_market::pets::watch(app.clone(), payer);
    }
    if let Some(wallet) = &args.envelope_wallet {
        let Some(program) = &args.orien else { anyhow::bail!("--envelope-wallet needs --orien: it pays with it") };
        let home = args.envelope_home.clone().unwrap_or_else(|| wallet.with_file_name("orien-envelope-home"));
        std::fs::create_dir_all(&home)?;
        let payer = orien_market::earn::Payer { program: program.clone(), wallet: wallet.clone(), genesis: args.genesis.clone(), home };
        orien_market::envelopes::watch(app.clone(), payer);
    }
    let openrouter = match &args.openrouter_key {
        Some(path) => Some(std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?.trim().to_string()),
        None => None,
    };
    if openrouter.is_some() {
        orien_market::api::watch_screening(app.clone());
        orien_market::ai_check::watch(app.clone());
    }
    orien_market::alerts::watch(app.clone(), openrouter);
    if let (Some(path), Some(workflow)) = (&args.didit_key, &args.didit_workflow) {
        let key = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?.trim().to_string();
        orien_market::developers::set_id_checks(key, workflow.clone());
    }
    let listener = tokio::net::TcpListener::bind(&args.listen).await?;
    println!("marketplace server for {} listening on {}", args.origin, args.listen);
    if let Some(at) = &args.admin_listen {
        let admins = orien_market::admin::Admins(args.admin_logins.iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect());
        let routes = orien_market::admin::admin_router(app.clone(), admins, args.admin_site.as_deref());
        let listener = tokio::net::TcpListener::bind(at).await?;
        println!("dashboard listening on {at}");
        tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, routes).await {
                eprintln!("the dashboard stopped: {error}");
            }
        });
    }
    let mut routes = router(app);
    if let Some(site) = &args.site {
        // As nginx does on the server: each /articles/NAME/ is the one article page.
        let article = tower_http::services::ServeFile::new(site.join("articles/read/index.html"));
        routes = routes
            .route_service("/articles/{slug}/", article.clone())
            .route_service("/articles/{slug}", article)
            .fallback_service(tower_http::services::ServeDir::new(site));
    }
    axum::serve(listener, routes)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod mail_tests {
    use super::*;

    #[test]
    fn require_one_complete_provider_for_https() {
        let args = Args::try_parse_from(["market"]).unwrap();
        assert!(args.mailer(true).is_err());
        assert!(args.mailer(false).is_ok());
        let account = "--cloudflare-account-id-file";
        let token = "--cloudflare-token-file";
        assert!(Args::try_parse_from(["market", account, "a"]).is_err());
        assert!(Args::try_parse_from(["market", token, "b"]).is_err());
        assert!(Args::try_parse_from(["market", account, "a", token, "b", "--resend-key", "c"]).is_err());
        assert!(Args::try_parse_from(["market", account, "a", token, "b"]).is_ok());
        assert!(Args::try_parse_from(["market", "--resend-key", "c"]).is_ok());
    }
}
