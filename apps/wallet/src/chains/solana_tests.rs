use super::*;
use net::{Instruction, Pubkey};
use std::cell::Cell;
use std::sync::{Arc, MutexGuard};

const TOKEN: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const ASSOCIATED: &str = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";
const MEMO: &str = "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr";
const ORIGIN: &str = "https://shop.example";
const BINDING: &str = "topic:1";
const RENT: u64 = 2_039_280;
// The wallet's token account, the shop's, and the shop's wallet.
const OURS: Pubkey = [21; 32];
const THEIRS: Pubkey = [22; 32];

fn shop() -> Pubkey {
    Keypair::from_secret(&[2; 32]).pubkey()
}

/// A pretend Solana: accounts before and after the test run, by address.
#[derive(Default)]
struct World {
    before: HashMap<String, Value>,
    after: HashMap<String, Value>,
    lapsed: bool,
    /// Takes what is sent, and what it says became of it.
    accepts: bool,
    status: Value,
    sent: Vec<String>,
    /// The record that must be on disk before anything is sent.
    record: PathBuf,
}

impl World {
    fn answer(&mut self, asked: &Value) -> Value {
        let params = &asked["params"];
        let read = |all: &HashMap<String, Value>, names: &Value| -> Vec<Value> {
            names
                .as_array()
                .unwrap()
                .iter()
                .map(|k| all.get(k.as_str().unwrap()).cloned().unwrap_or_default())
                .collect()
        };
        let result = match asked["method"].as_str().unwrap() {
            "getMultipleAccounts" => json!({"value": read(&self.before, &params[0])}),
            "simulateTransaction" => {
                json!({"value": {"err": null, "fee": 5000, "accounts": read(&self.after, &params[1]["accounts"]["addresses"])}})
            }
            "getMinimumBalanceForRentExemption" => json!(RENT),
            "isBlockhashValid" => json!({"value": !self.lapsed}),
            "getSignatureStatuses" => json!({"value": [self.status]}),
            "sendTransaction" => {
                let wire = params[0].as_str().unwrap();
                let saved: Value =
                    serde_json::from_slice(&fs::read(&self.record).unwrap()).unwrap();
                assert_eq!(saved["wire"], wire, "saved before it is sent");
                self.sent.push(wire.into());
                if !self.accepts {
                    return json!({"error": {"message": "lost"}});
                }
                let wire = STANDARD.decode(wire).unwrap();
                // Version 1 has its one signature last.
                json!(if wire[0] == 0x81 {
                    net::text(&wire[wire.len() - 64..])
                } else {
                    net::signature_of(&wire)
                })
            }
            other => panic!("asked {other}"),
        };
        json!({"result": result})
    }
}

fn serve(world: &Arc<Mutex<World>>) -> Solana {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let world = world.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (mut request, mut chunk) = (Vec::new(), [0u8; 4096]);
            let asked: Value = loop {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break Value::Null,
                    Ok(read) => request.extend_from_slice(&chunk[..read]),
                }
                let text = String::from_utf8_lossy(&request);
                if let Some((_, body)) = text.split_once("\r\n\r\n")
                    && let Ok(asked) = serde_json::from_str(body)
                {
                    break asked;
                }
            };
            let body = world.lock().unwrap().answer(&asked).to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    Solana::with(&[&at], None)
}

fn plain(lamports: u64) -> Value {
    json!({"lamports": lamports, "owner": net::text(&net::SYSTEM_PROGRAM), "executable": false, "data": ["", "base64"]})
}

fn tokens(mint: &str, owner: Pubkey, units: u64) -> Value {
    let mut data = vec![0; 165];
    data[..32].copy_from_slice(&net::address(mint).unwrap());
    data[32..64].copy_from_slice(&owner);
    data[64..72].copy_from_slice(&units.to_le_bytes());
    data[108] = 1;
    json!({"lamports": RENT, "owner": TOKEN, "executable": false, "data": [STANDARD.encode(data), "base64"]})
}

/// A wallet on this computer, its host, and a pretend Solana.
struct Fixture {
    root: PathBuf,
    owner: String,
    addresses: Addresses,
    key: Keypair,
    world: Arc<Mutex<World>>,
    network: Solana,
    unlocks: Cell<usize>,
    /// Which wallet file unlocking opens, and how long it takes.
    file: Cell<&'static str>,
    slow: Cell<u64>,
    /// One review waits at a time, for every test here.
    _turn: MutexGuard<'static, ()>,
}

static TURN: Mutex<()> = Mutex::new(());

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Host for Fixture {
    fn root(&self) -> &Path {
        &self.root
    }
    fn check(&self) -> Result<()> {
        Ok(())
    }
    fn can_send(&self) -> bool {
        true
    }
    fn solana_address(&self) -> Option<String> {
        None
    }
    fn writer(&self, payment: bool) -> Result<fs::File> {
        assert!(payment);
        fs::File::open(self.root.join("wallet")).map_err(|e| e.to_string())
    }
    fn unlock(&self, prompt: &str) -> Result<Wallet> {
        assert!(prompt.contains(ORIGIN) && prompt.contains("Solana"));
        self.unlocks.set(self.unlocks.get() + 1);
        std::thread::sleep(Duration::from_secs(self.slow.get()));
        Wallet::open(&self.root.join(self.file.get()), None).map_err(|e| e.to_string())
    }
    fn available(&self) -> Result<()> {
        Ok(())
    }
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let root =
            std::env::temp_dir().join(format!("orien-solana-dapp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir(&root).unwrap();
        let wallet = Wallet::from_master(&root.join("wallet"), [31; 32], 1).unwrap();
        Wallet::from_master(&root.join("other"), [32; 32], 1).unwrap();
        let world = Arc::new(Mutex::new(World {
            accepts: true,
            record: root.join("sends/solana"),
            ..World::default()
        }));
        Fixture {
            owner: wallet.address().to_string(),
            addresses: Addresses::new(&wallet).unwrap(),
            key: Keypair::from_secret(&wallet.solana_devnet_secret()),
            network: serve(&world),
            world,
            root,
            unlocks: Cell::new(0),
            file: Cell::new("wallet"),
            slow: Cell::new(0),
            _turn: turn,
        }
    }

    /// The wallet pays the shop 8.4 of `mint` out of 100.
    fn pays(&self, mint: &str) -> Vec<Instruction> {
        let me = self.key.pubkey();
        let mut world = self.world.lock().unwrap();
        let state = |lamports, ours, theirs| {
            HashMap::from([
                (net::text(&me), plain(lamports)),
                (net::text(&OURS), tokens(mint, me, ours)),
                (net::text(&THEIRS), tokens(mint, shop(), theirs)),
            ])
        };
        world.before = state(1_000_000_000, 100_000_000, 0);
        world.after = state(999_995_000, 91_600_000, 8_400_000);
        vec![Instruction {
            program: net::address(TOKEN).unwrap(),
            accounts: vec![
                (OURS, false, true),
                (net::address(mint).unwrap(), false, false),
                (THEIRS, false, true),
                (me, true, false),
            ],
            data: [&[12][..], &8_400_000_u64.to_le_bytes(), &[6]].concat(),
        }]
    }

    /// The transaction as the website gives it, and as it must be signed.
    fn wires(&self, steps: &[Instruction]) -> (Vec<u8>, Vec<u8>) {
        let signed = net::transaction(&self.key, &[], steps, [5; 32]).unwrap();
        let mut unsigned = signed.clone();
        unsigned[1..65].fill(0);
        (unsigned, signed)
    }

    fn call(&self, method: &str, params: Value) -> Call {
        Call {
            method: format!("solana_{method}"),
            account: self.addresses.solana.clone(),
            origin: ORIGIN.into(),
            params,
            binding: BINDING.into(),
            expires: now().unwrap() + 100,
        }
    }

    fn record(&self) -> PathBuf {
        self.root.join("sends/solana")
    }

    fn review(&self, call: Call) -> Result<Value> {
        review(
            &self.network,
            self,
            &self.owner,
            1,
            Some(self.addresses.clone()),
            &self.record(),
            call,
        )
    }

    fn approve(&self, id: &Value) -> Result<Value> {
        self.approve_as(&self.owner, 1, Some(self.addresses.clone()), id, BINDING)
    }

    fn approve_as(
        &self,
        owner: &str,
        generation: u64,
        addresses: Option<Addresses>,
        id: &Value,
        binding: &str,
    ) -> Result<Value> {
        approve(
            &self.network,
            self,
            owner,
            generation,
            addresses,
            &self.record(),
            id.as_u64().unwrap(),
            binding,
        )
    }
}

fn with_transaction(wire: &[u8]) -> Value {
    json!({"transaction": STANDARD.encode(wire)})
}

#[test]
fn usdc_and_usdt_are_reviewed_then_signed_once() {
    let f = Fixture::new("sign");
    for (mint, coin) in [(MAINNET_USDC, "USDC"), (MAINNET_USDT, "USDT")] {
        let (unsigned, signed) = f.wires(&f.pays(mint));
        // As sent alone, wrapped in a list, and beside the older fields.
        let mut older = with_transaction(&unsigned);
        (older["feePayer"], older["instructions"]) = (json!("x"), json!([{"programId": "y"}]));
        for params in [
            with_transaction(&unsigned),
            json!([with_transaction(&unsigned)]),
            older,
        ] {
            let view = f.review(f.call("signTransaction", params)).unwrap();
            assert_eq!(
                view["summary"],
                json!({"network": "Solana", "unit": coin, "amount": "8.4", "recipient": net::text(&shop()), "fee": "0.000005 SOL", "estimate": false})
            );
            assert_eq!(
                view["details"],
                format!("You pay 8.4 {coin}\nTo {}", net::text(&shop()))
            );
            let answer = f.approve(&view["id"]).unwrap();
            assert_eq!(
                answer,
                json!({"signature": net::signature_of(&signed), "transaction": STANDARD.encode(&signed)})
            );
            assert_eq!(f.approve(&view["id"]).unwrap_err(), EXPIRED, "one use");
        }
    }
    // Signing alone sends and saves nothing.
    assert!(f.world.lock().unwrap().sent.is_empty() && !f.record().exists());
}

#[test]
fn an_approval_fits_only_its_own_fresh_review() {
    let f = Fixture::new("fresh");
    let (unsigned, _) = f.wires(&f.pays(MAINNET_USDC));
    let ask = || f.call("signTransaction", with_transaction(&unsigned));
    let prepare = || f.review(ask()).unwrap()["id"].clone();
    let mine = || Some(f.addresses.clone());
    let mut elsewhere = f.addresses.clone();
    elsewhere.solana = net::text(&shop());
    assert_eq!(
        f.approve_as(&f.owner, 1, mine(), &prepare(), "topic:2")
            .unwrap_err(),
        EXPIRED
    );
    assert_eq!(
        f.approve_as(&f.owner, 2, mine(), &prepare(), BINDING)
            .unwrap_err(),
        EXPIRED
    );
    assert_eq!(
        f.approve_as("someone", 1, mine(), &prepare(), BINDING)
            .unwrap_err(),
        EXPIRED
    );
    assert_eq!(
        f.approve_as(&f.owner, 1, Some(elsewhere), &prepare(), BINDING)
            .unwrap_err(),
        EXPIRED
    );
    assert_eq!(
        f.approve_as(&f.owner, 1, None, &prepare(), BINDING)
            .unwrap_err(),
        EXPIRED
    );
    let id = prepare();
    assert_eq!(
        f.approve(&json!(id.as_u64().unwrap() + 1)).unwrap_err(),
        EXPIRED
    );
    assert_eq!(
        f.approve(&id).unwrap_err(),
        EXPIRED,
        "a wrong try uses it up"
    );
    // A newer review replaces the one before it.
    let first = prepare();
    prepare();
    assert_eq!(f.approve(&first).unwrap_err(), EXPIRED);
    // Too old, and past what the website allowed.
    for age in [120, 500] {
        let id = prepare();
        PENDING.lock().unwrap().as_mut().unwrap().at = Instant::now()
            .checked_sub(Duration::from_secs(age))
            .unwrap();
        assert_eq!(f.approve(&id).unwrap_err(), EXPIRED);
    }
    let id = prepare();
    PENDING.lock().unwrap().as_mut().unwrap().call.expires = 1;
    assert_eq!(f.approve(&id).unwrap_err(), EXPIRED);
    assert_eq!(f.unlocks.get(), 0, "never asked to unlock for any of these");
    // Another wallet unlocked, and time running out while unlocking.
    f.file.set("other");
    assert_eq!(f.approve(&prepare()).unwrap_err(), EXPIRED);
    f.file.set("wallet");
    f.slow.set(2);
    let id = prepare();
    PENDING.lock().unwrap().as_mut().unwrap().call.expires = now().unwrap() + 1;
    assert_eq!(f.approve(&id).unwrap_err(), EXPIRED);
    assert_eq!(f.unlocks.get(), 2);
}

#[test]
fn requests_are_bounded_and_for_this_wallet() {
    let f = Fixture::new("bounds");
    let (unsigned, _) = f.wires(&f.pays(MAINNET_USDC));
    let good = || f.call("signTransaction", with_transaction(&unsigned));
    let refused = |call: Call| f.review(call).unwrap_err();
    assert_eq!(
        refused(Call {
            account: net::text(&shop()),
            ..good()
        }),
        dapp::NOT_OURS
    );
    assert_eq!(
        refused(Call {
            expires: now().unwrap(),
            ..good()
        }),
        EXPIRED
    );
    for origin in [
        "http://shop.example",
        "https://shop.example/",
        "https://shop.example/pay",
        "shop.example",
        "",
    ] {
        assert_eq!(
            refused(Call {
                origin: origin.into(),
                ..good()
            }),
            BAD
        );
    }
    for binding in [String::new(), "x".repeat(121)] {
        assert_eq!(refused(Call { binding, ..good() }), BAD);
    }
    for method in ["signAllTransactions", "getAccounts", "signtransaction", ""] {
        assert_eq!(refused(f.call(method, with_transaction(&unsigned))), BAD);
    }
    let wire = with_transaction(&unsigned);
    for params in [
        json!([]),
        json!([wire, wire]),
        json!([[wire]]),
        json!("x"),
        Value::Null,
        json!({}),
        json!({"transaction": 1}),
        json!({"transaction": wire["transaction"], "x": "y".repeat(65536)}),
    ] {
        assert_eq!(refused(f.call("signTransaction", params)), BAD);
    }
    for transaction in [
        "",
        "!",
        &"A".repeat(1648),
        &"A".repeat(5468),
        &STANDARD.encode([&unsigned[..], &[0]].concat()),
        &STANDARD.encode(&unsigned[..99]),
    ] {
        assert_eq!(
            refused(f.call("signTransaction", json!({"transaction": transaction}))),
            dapp::UNREADABLE
        );
    }
    assert_eq!(
        refused(f.call(
            "signAndSendTransaction",
            json!({"transaction": wire["transaction"], "sendOptions": "fast"})
        )),
        BAD
    );
    let strict = json!({"kind": "solana_dapp_review", "call": {"method": "m", "account": "a", "origin": "o", "params": {}, "binding": "b", "expires": 1}});
    assert!(serde_json::from_value::<Request>(strict.clone()).is_ok());
    assert!(
        serde_json::from_value::<Request>(
            json!({"kind": "solana_dapp_approve", "id": 1, "binding": "b"})
        )
        .is_ok()
    );
    let mut extra = strict;
    extra["call"]["chain"] = json!(1);
    assert!(serde_json::from_value::<Request>(extra).is_err());
}

#[test]
fn a_payment_is_saved_before_it_is_sent_and_never_sent_twice() {
    let f = Fixture::new("send");
    let (unsigned, signed) = f.wires(&f.pays(MAINNET_USDT));
    let hash = net::signature_of(&signed);
    let ask = || {
        f.call("signAndSendTransaction", json!([{"transaction": STANDARD.encode(&unsigned), "sendOptions": {"skipPreflight": true}}]))
    };
    // Accepted: Pending. The pretend Solana checks the record is there.
    let id = f.review(ask()).unwrap()["id"].clone();
    assert_eq!(
        f.approve(&id).unwrap(),
        json!({"hash": hash, "status": "Pending"})
    );
    assert_eq!(f.approve(&id).unwrap_err(), EXPIRED);
    assert_eq!(f.world.lock().unwrap().sent, [STANDARD.encode(&signed)]);
    let saved: Value = serde_json::from_slice(&fs::read(f.record()).unwrap()).unwrap();
    assert_eq!(
        (
            &saved["hash"],
            &saved["status"],
            &saved["origin"],
            &saved["summary"]["amount"]
        ),
        (
            &json!(hash),
            &json!("Unknown"),
            &json!(ORIGIN),
            &json!("8.4")
        )
    );

    // While it could still land, nothing else is sent; signing is fine.
    assert_eq!(f.review(ask()).unwrap_err(), WAITING);
    assert!(
        f.review(f.call("signTransaction", with_transaction(&unsigned)))
            .is_ok()
    );
    // Once it landed, or failed, or its time ran out, another may go.
    let set = |status: Value| f.world.lock().unwrap().status = status;
    set(json!({"confirmationStatus": "processed", "err": null}));
    assert_eq!(f.review(ask()).unwrap_err(), WAITING);
    set(json!({"confirmationStatus": "confirmed", "err": null}));
    let id = f.review(ask()).unwrap()["id"].clone();
    // It is looked at again when approved.
    set(Value::Null);
    assert_eq!(f.approve(&id).unwrap_err(), WAITING);
    set(json!({"confirmationStatus": "processed", "err": {"InstructionError": [0, "x"]}}));

    // No answer: Unknown, and the same bytes stay on record.
    f.world.lock().unwrap().accepts = false;
    let id = f.review(ask()).unwrap()["id"].clone();
    assert_eq!(
        f.approve(&id).unwrap(),
        json!({"hash": hash, "status": "Unknown"})
    );
    set(Value::Null);
    let aged = |by: u64| {
        let mut saved: Value = serde_json::from_slice(&fs::read(f.record()).unwrap()).unwrap();
        saved["time"] = json!(now().unwrap() - by);
        fs::write(f.record(), saved.to_string()).unwrap();
    };
    aged(149);
    f.world.lock().unwrap().lapsed = true;
    assert_eq!(f.review(ask()).unwrap_err(), WAITING);
    aged(160);
    let id = f.review(ask()).unwrap()["id"].clone();
    // Its blockhash ran out before it was approved: not sent, not saved.
    let before = (
        fs::read(f.record()).unwrap(),
        f.world.lock().unwrap().sent.len(),
    );
    assert_eq!(f.approve(&id).unwrap_err(), dapp::LAPSED);
    assert_eq!(
        (
            fs::read(f.record()).unwrap(),
            f.world.lock().unwrap().sent.len()
        ),
        before
    );
    // A record that can't be read stops a payment rather than being ignored.
    fs::write(f.record(), "{}").unwrap();
    assert_eq!(f.review(ask()).unwrap_err(), RECORD);
}

#[test]
fn a_version_1_payment_is_signed_and_sent_whole() {
    let f = Fixture::new("version-1");
    let steps = f.pays(MAINNET_USDC);
    // The wallet, both token accounts, then the mint and the token program.
    let (me, step) = (f.key.pubkey(), &steps[0]);
    let mut wire = vec![0x81, 1, 0, 2, 0b11, 0, 0, 0];
    wire.extend([5; 32]);
    wire.extend([1, 5]);
    wire.extend([me, OURS, THEIRS, step.accounts[1].0, step.program].concat());
    wire.extend(0_u64.to_le_bytes());
    wire.extend([4, 4, 10, 0, 1, 3, 2, 0]);
    wire.extend(&step.data);
    let end = wire.len();
    wire.extend([0; 64]);
    let ask = |method: &str| f.review(f.call(method, with_transaction(&wire))).unwrap();
    let view = ask("signTransaction");
    assert_eq!(
        view["details"],
        format!("You pay 8.4 USDC\nTo {}", net::text(&shop()))
    );
    let answer = f.approve(&view["id"]).unwrap();
    let signed = STANDARD
        .decode(answer["transaction"].as_str().unwrap())
        .unwrap();
    assert_eq!(signed[..end], wire[..end]);
    assert_eq!(answer["signature"], net::text(&signed[end..]));
    let view = ask("signAndSendTransaction");
    assert_eq!(
        f.approve(&view["id"]).unwrap(),
        json!({"hash": answer["signature"], "status": "Pending"})
    );
    assert_eq!(f.world.lock().unwrap().sent, [STANDARD.encode(&signed)]);
    let again = f.call("signAndSendTransaction", with_transaction(&wire));
    assert_eq!(f.review(again).unwrap_err(), WAITING);
}

#[test]
fn a_checkouts_own_program_is_shown_as_one() {
    let f = Fixture::new("details");
    let me = f.key.pubkey();
    let program = Instruction {
        program: [77; 32],
        accounts: vec![(me, true, true), (OURS, false, true)],
        data: vec![1],
    };
    let warned = format!("Program {}\n{OWN_PROGRAM}", net::text(&[77; 32]));
    let review = |steps: &[Instruction]| {
        let view = f
            .review(f.call("signTransaction", with_transaction(&f.wires(steps).0)))
            .unwrap();
        (
            view["details"].as_str().unwrap().to_owned(),
            view["summary"].clone(),
        )
    };
    // Paid through the program: the recipient isn't known.
    f.pays(MAINNET_USDC);
    let (details, summary) = review(std::slice::from_ref(&program));
    assert_eq!(details, format!("You pay 8.4 USDC\n\n{warned}"));
    assert_eq!(
        (&summary["recipient"], &summary["amount"]),
        (&json!(ORIGIN), &json!("8.4"))
    );
    // A coin this wallet doesn't know, and SOL coming back.
    let odd = net::text(&[42; 32]);
    f.pays(&odd);
    f.world
        .lock()
        .unwrap()
        .after
        .insert(net::text(&me), plain(1_999_995_000));
    let (details, summary) = review(std::slice::from_ref(&program));
    assert_eq!(
        details,
        format!("You pay 8400000 raw units\nToken {odd}\n\nYou receive 1 SOL\n\n{warned}")
    );
    assert_eq!(
        (&summary["unit"], &summary["amount"]),
        (&json!("raw units"), &json!("8400000"))
    );
    // Two coins paid: no one amount to show.
    f.world
        .lock()
        .unwrap()
        .after
        .insert(net::text(&me), plain(499_995_000));
    let (details, summary) = review(std::slice::from_ref(&program));
    assert!(details.starts_with(&format!(
        "You pay 0.5 SOL\nYou pay 8400000 raw units\nToken {odd}\n"
    )));
    assert_eq!(
        (&summary["unit"], &summary["amount"]),
        (&json!(""), &json!(""))
    );
    // Nothing moves.
    {
        let mut world = f.world.lock().unwrap();
        world.after = world.before.clone();
        world.after.insert(net::text(&me), plain(999_995_000));
    }
    assert_eq!(review(&[program]).0, format!("{NOTHING}\n\n{warned}"));

    // The shop's account opened first, with a memo.
    let mut steps = f.pays(MAINNET_USDC);
    let key = |text: &str| net::address(text).unwrap();
    let accounts = [
        me,
        THEIRS,
        shop(),
        key(MAINNET_USDC),
        net::SYSTEM_PROGRAM,
        key(TOKEN),
    ];
    steps.insert(
        0,
        Instruction {
            program: key(ASSOCIATED),
            accounts: accounts
                .iter()
                .enumerate()
                .map(|(i, k)| (*k, i == 0, i < 2))
                .collect(),
            data: vec![1],
        },
    );
    steps.push(Instruction {
        program: key(MEMO),
        accounts: vec![],
        data: b"order\n7".to_vec(),
    });
    {
        let mut world = f.world.lock().unwrap();
        world.before.remove(&net::text(&THEIRS));
        world
            .after
            .insert(net::text(&me), plain(999_995_000 - RENT));
    }
    let (details, summary) = review(&steps);
    assert_eq!(
        details,
        format!(
            "You pay 8.4 USDC\nTo {}\n\nOpens a token account. Deposit 0.00203928 SOL\n\nMemo order 7",
            net::text(&shop())
        )
    );
    assert_eq!(
        (&summary["amount"], &summary["unit"], &summary["fee"]),
        (&json!("8.4"), &json!("USDC"), &json!("0.000005 SOL"))
    );
}

#[test]
fn messages_are_readable_and_sign_ins_are_for_this_site() {
    let f = Fixture::new("message");
    let me = f.addresses.solana.clone();
    let encode = |text: &str| net::text(text.as_bytes());
    let ask = |text: &str| {
        f.call(
            "signMessage",
            json!({"message": encode(text), "pubkey": me}),
        )
    };
    let view = f.review(ask("Hello\nshop")).unwrap();
    assert_eq!(view["details"], "Hello\nshop");
    assert_eq!(
        view["summary"],
        json!({"network": "Solana", "unit": "", "amount": "", "recipient": ORIGIN, "fee": "", "estimate": false})
    );
    let answer = f.approve(&view["id"]).unwrap();
    assert_eq!(
        answer,
        json!({"signature": dapp::sign_message(&f.key, "Hello\nshop").unwrap()})
    );
    assert!(f.approve(&view["id"]).is_err());

    let sign_in = |domain: &str, account: &str, rest: &str| {
        f.review(ask(&format!(
            "{domain} wants you to sign in with your Solana account:\n{account}\n\nWelcome{rest}"
        )))
        .map(|_| ())
    };
    let no = || Err(SIGN_IN.to_owned());
    assert_eq!(sign_in("shop.example", &me, ""), Ok(()));
    assert_eq!(
        sign_in(
            "shop.example",
            &me,
            "\n\nURI: https://shop.example/login\nVersion: 1"
        ),
        Ok(())
    );
    assert_eq!(sign_in("other.example", &me, ""), no());
    assert_eq!(sign_in("https://shop.example", &me, ""), no());
    assert_eq!(sign_in("Hi\nshop.example", &me, ""), no());
    assert_eq!(sign_in("shop.example", &net::text(&shop()), ""), no());
    assert_eq!(
        sign_in("shop.example", &me, "\nURI: https://other.example/"),
        no()
    );
    assert_eq!(
        sign_in(
            "shop.example",
            &me,
            "\nURI: https://shop.example\nURI:https://other.example"
        ),
        no()
    );

    let refused = |params: Value| f.review(f.call("signMessage", params)).unwrap_err();
    assert_eq!(
        refused(json!({"message": encode("hi"), "pubkey": net::text(&shop())})),
        dapp::NOT_OURS
    );
    assert_eq!(refused(json!({"message": encode("hi")})), BAD);
    assert_eq!(
        refused(json!({"message": encode("hi"), "pubkey": me, "display": "hex"})),
        BAD
    );
    for hidden in ["a\u{202e}b", "a\u{200b}", "a\u{7}", "a\r\nb", "  \n "] {
        assert_eq!(
            refused(json!({"message": encode(hidden), "pubkey": me})),
            BAD
        );
    }
    assert_eq!(
        refused(json!({"message": "hello world", "pubkey": me})),
        dapp::UNREADABLE
    );
    // The bytes a transaction would have the wallet sign.
    let (unsigned, _) = f.wires(&f.pays(MAINNET_USDC));
    assert_eq!(
        refused(json!({"message": net::text(&unsigned[65..]), "pubkey": me})),
        dapp::UNREADABLE
    );
}
