//! Every rule of [`super`], against a pretend Solana on this computer.
use super::*;
use std::sync::{Arc, Mutex};

const SOL_FEE: u64 = 5_000;
const RENT: u64 = 2_039_280;

/// What the pretend Solana holds before and after the transaction.
#[derive(Default)]
struct World {
    before: HashMap<Pubkey, Account>,
    after: HashMap<Pubkey, Account>,
    err: Value,
    logs: Vec<String>,
    /// Left out by older services: then it is asked for separately.
    says_fee: bool,
    fee: u64,
    /// What `simulateTransaction` was asked.
    asked: Vec<Value>,
    methods: Vec<String>,
    /// What newer services say was there as the test began, when it is said.
    began: Option<HashMap<Pubkey, Account>>,
    /// Answers with an error of its own instead.
    broken: bool,
}

fn as_json(account: Option<&Account>, head: Option<usize>) -> Value {
    account.map_or(Value::Null, |a| {
        let data = &a.data[..head.unwrap_or(usize::MAX).min(a.data.len())];
        json!({ "lamports": a.lamports, "owner": text(&a.owner), "executable": a.executable, "data": [STANDARD.encode(data), "base64"] })
    })
}

impl World {
    fn answer(&mut self, asked: &Value) -> Value {
        let params = &asked["params"];
        let method = asked["method"].as_str().unwrap();
        self.methods.push(method.into());
        let named = |list: &Value| -> Vec<Pubkey> { list.as_array().unwrap().iter().map(|k| known(k.as_str().unwrap())).collect() };
        match method {
            "getMultipleAccounts" => {
                let head = params[1]["dataSlice"]["length"].as_u64().map(|n| n as usize);
                let found: Vec<Value> = named(&params[0]).iter().map(|k| as_json(self.before.get(k), head)).collect();
                json!({ "context": { "slot": 7 }, "value": found })
            }
            "simulateTransaction" => {
                self.asked.push(params.clone());
                let after: Vec<Value> = named(&params[1]["accounts"]["addresses"]).iter().map(|k| as_json(self.after.get(k), None)).collect();
                let mut value = json!({ "err": self.err, "logs": self.logs, "accounts": if self.err.is_null() { json!(after) } else { Value::Null } });
                if self.says_fee {
                    value["fee"] = json!(self.fee);
                }
                if let Some(began) = &self.began {
                    // Only a legacy message with one signer, as given here.
                    let wire = STANDARD.decode(params[0].as_str().unwrap()).unwrap();
                    let keys = Message::read(&wire[65..]).unwrap().keys;
                    value["preBalances"] = keys.iter().map(|k| json!(began.get(k).map_or(0, |a| a.lamports))).collect();
                    value["preTokenBalances"] = (keys.iter().enumerate())
                        .filter_map(|(i, k)| Some(json!({ "accountIndex": i, "uiTokenAmount": { "amount": began.get(k).and_then(Held::read)?.units.to_string() } })))
                        .collect();
                }
                json!({ "context": { "slot": 8 }, "value": value })
            }
            "getFeeForMessage" => json!({ "value": self.fee }),
            "getMinimumBalanceForRentExemption" => json!(RENT),
            other => panic!("asked {other}"),
        }
    }
}

/// A service on this computer that answers from `world`.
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
            let mut world = world.lock().unwrap();
            let body = if world.broken { json!({ "error": { "message": "down" } }) } else { json!({ "result": world.answer(&asked) }) }.to_string();
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    Solana::with(&[&at], None)
}

fn key(n: u8) -> Keypair {
    Keypair::from_secret(&[n; 32])
}

fn me() -> Pubkey {
    key(1).pubkey()
}

/// The shop's wallet.
fn shop() -> Pubkey {
    key(2).pubkey()
}

fn plain(lamports: u64) -> Account {
    Account { lamports, owner: SYSTEM_PROGRAM, data: Vec::new(), executable: false }
}

fn tokens(mint: Pubkey, owner: Pubkey, units: u64) -> Account {
    let mut data = vec![0; 165];
    data[..32].copy_from_slice(&mint);
    data[32..64].copy_from_slice(&owner);
    data[64..72].copy_from_slice(&units.to_le_bytes());
    data[108] = 1;
    Account { lamports: RENT, owner: known(devnet_usdc::TOKEN), data, executable: false }
}

fn ata(owner: Pubkey, mint: &str) -> Pubkey {
    devnet_usdc::associated(owner, known(mint), known(devnet_usdc::TOKEN), known(devnet_usdc::ASSOCIATED)).unwrap()
}

fn token_step(data: Vec<u8>, accounts: Vec<(Pubkey, bool, bool)>) -> Instruction {
    Instruction { program: known(devnet_usdc::TOKEN), accounts, data }
}

/// TransferChecked from the wallet's own account to the shop's.
fn pay(mint: &str, units: u64) -> Instruction {
    token_step([&[12][..], &units.to_le_bytes(), &[6]].concat(), vec![(ata(me(), mint), false, true), (known(mint), false, false), (ata(shop(), mint), false, true), (me(), true, false)])
}

fn open(payer: Pubkey, owner: Pubkey, mint: &str) -> Instruction {
    devnet_usdc::create_associated(payer, owner, ata(owner, mint), known(mint), known(devnet_usdc::TOKEN), known(devnet_usdc::ASSOCIATED))
}

fn memo(text: &str) -> Instruction {
    Instruction { program: known(MEMOS[0]), accounts: vec![], data: text.as_bytes().to_vec() }
}

fn budget() -> Instruction {
    Instruction { program: known(BUDGET), accounts: vec![], data: [&[3][..], &1_000_u64.to_le_bytes()].concat() }
}

/// A checkout's own program, with the wallet's account for `mint`.
fn checkout(mint: &str) -> Instruction {
    Instruction { program: [77; 32], accounts: vec![(me(), true, true), (ata(me(), mint), false, true), (ata(shop(), mint), false, true)], data: vec![9; 8] }
}

/// An unsigned transaction paid for by `payer`.
fn unsigned(payer: Pubkey, steps: &[Instruction]) -> Vec<u8> {
    let (message, signers) = legacy_message(&payer, steps, [5; 32]);
    let mut wire = Vec::new();
    compact(signers.len(), &mut wire);
    wire.resize(1 + 64 * signers.len(), 0);
    wire.extend(message);
    wire
}

/// Reads `wire` as one `who` is asked to sign and send.
fn read_for(wire: &[u8], who: &Pubkey, send: bool) -> Checked<Transaction> {
    let found = Transaction::read(wire)?;
    found.place(wire, who, send)?;
    Ok(found)
}

/// A legacy transaction's message as a version 1 one, with `mask` and its
/// `values`, unsigned.
fn version_1(legacy: &[u8], mask: u32, values: &[u8]) -> Vec<u8> {
    let found = Transaction::read(legacy).unwrap();
    let m = found.message;
    let mut wire = vec![VERSION_1, m.signers as u8, m.readonly_signers as u8, m.readonly_others as u8];
    wire.extend(mask.to_le_bytes());
    wire.extend(m.blockhash);
    wire.extend([m.steps.len() as u8, m.keys.len() as u8]);
    wire.extend(m.keys.concat());
    wire.extend(values);
    for step in &m.steps {
        wire.extend([step.program as u8, step.accounts.len() as u8]);
        wire.extend((step.data.len() as u16).to_le_bytes());
    }
    for step in &m.steps {
        wire.extend(step.accounts.iter().map(|&a| a as u8));
        wire.extend(&step.data);
    }
    wire.resize(wire.len() + 64 * m.signers, 0);
    wire
}

/// A priority fee, a compute limit and a loaded data limit: mask 0b1111.
fn limits(priority: u64) -> Vec<u8> {
    [&priority.to_le_bytes()[..], &200_000_u32.to_le_bytes(), &400_000_u32.to_le_bytes()].concat()
}

/// The wallet with 1 SOL and 100 USDC and USDT, and the shop with both
/// accounts open, unchanged by the transaction.
fn world() -> Arc<Mutex<World>> {
    let mut before = HashMap::from([(me(), plain(LAMPORTS_PER_SOL)), (shop(), plain(LAMPORTS_PER_SOL))]);
    for mint in [MAINNET_USDC, devnet_usdc::MAINNET_USDT] {
        before.insert(ata(me(), mint), tokens(known(mint), me(), 100_000_000));
        before.insert(ata(shop(), mint), tokens(known(mint), shop(), 0));
    }
    let after = before.clone();
    Arc::new(Mutex::new(World { before, after, err: Value::Null, says_fee: true, fee: SOL_FEE, ..World::default() }))
}

fn add_units(account: &mut Account, by: i64) {
    let units = number(&account.data[64..72]).checked_add_signed(by).unwrap();
    account.data[64..72].copy_from_slice(&units.to_le_bytes());
}

impl World {
    /// The test run moves `units` of `mint` from the wallet to the shop.
    fn paid(&mut self, mint: &str, units: i64) {
        add_units(self.after.get_mut(&ata(me(), mint)).unwrap(), -units);
        add_units(self.after.get_mut(&ata(shop(), mint)).unwrap(), units);
    }

    fn sol(&mut self, who: Pubkey, by: i64) {
        let held = &mut self.after.get_mut(&who).unwrap().lamports;
        *held = held.checked_add_signed(by).unwrap();
    }
}

/// Reviews `steps`, paid for by the wallet, once `set` has said what they do.
fn run(steps: &[Instruction], set: impl FnOnce(&mut World)) -> Checked<Review> {
    let world = world();
    {
        let mut world = world.lock().unwrap();
        world.sol(me(), -(SOL_FEE as i64));
        set(&mut world);
    }
    review(&serve(&world), me(), &unsigned(me(), steps), true)
}

fn refusal(steps: &[Instruction], set: impl FnOnce(&mut World)) -> &'static str {
    run(steps, set).err().expect("refused")
}

#[test]
fn usdc_and_usdt_checkouts_are_read_tested_and_signed() {
    for mint in [MAINNET_USDC, devnet_usdc::MAINNET_USDT] {
        let world = world();
        {
            let mut world = world.lock().unwrap();
            world.paid(mint, 8_400_000);
            world.sol(me(), -(SOL_FEE as i64));
        }
        let wire = unsigned(me(), &[budget(), pay(mint, 8_400_000), memo("order 7")]);
        let found = review(&serve(&world), me(), &wire, true).unwrap();
        assert_eq!(found.changes, [(Some(known(mint)), -8_400_000)]);
        assert_eq!((found.fee, found.recipient, &found.paid[..]), (SOL_FEE, Some(shop()), &[shop()][..]));
        assert_eq!((found.memos.as_slice(), found.programs.len(), found.deposits.len()), (&["order 7".to_owned()][..], 0, 0));
        assert_eq!(found.blockhash, [5; 32]);
        // The very bytes, unsigned, are what was tested, against every
        // account of the wallet's that could change.
        let asked = &world.lock().unwrap().asked[0];
        assert_eq!(asked[0], STANDARD.encode(&wire));
        assert_eq!((&asked[1]["sigVerify"], &asked[1]["replaceRecentBlockhash"], &asked[1]["commitment"], &asked[1]["minContextSlot"]), (&json!(false), &json!(false), &json!("confirmed"), &json!(7)));
        let watched = asked[1]["accounts"]["addresses"].as_array().unwrap();
        assert!(watched[0] == text(&me()) && watched.contains(&json!(text(&ata(me(), mint)))));

        // Only the wallet's signature changes, and it is over the message.
        let signed = found.signed(&key(1)).unwrap();
        assert_eq!((signed.wire[0], &signed.wire[65..]), (1, &wire[65..]));
        let signature = Signature::from_slice(&signed.wire[1..65]).unwrap();
        VerifyingKey::from_bytes(&me()).unwrap().verify_strict(&wire[65..], &signature).unwrap();
        assert_eq!((signed.signature.as_str(), signed.id), (text(&signature.to_bytes()).as_str(), signed.signature.clone()));
        assert_eq!(blockhash_of(&signed.wire), Some([5; 32]));
        assert_eq!(found.signed(&key(3)).err(), Some(NOT_OURS));
    }
}

#[test]
fn sol_payments_new_accounts_and_older_services() {
    // The fee isn't in the test run's answer: it is asked for.
    let found = run(&[transfer(&me(), &shop(), 250_000_000)], |w| {
        w.sol(me(), -250_000_000);
        w.sol(shop(), 250_000_000);
        (w.says_fee, w.fee) = (false, SOL_FEE);
    })
    .unwrap();
    assert_eq!((found.changes, found.fee, found.recipient), (vec![(None, -250_000_000)], SOL_FEE, Some(shop())));

    // The shop's USDC account is opened with the wallet's SOL: a deposit,
    // told apart from the payment.
    let steps = [open(me(), shop(), MAINNET_USDC), pay(MAINNET_USDC, 5)];
    let opens = |w: &mut World| {
        w.paid(MAINNET_USDC, 5);
        w.before.remove(&ata(shop(), MAINNET_USDC));
        w.sol(me(), -(RENT as i64));
    };
    let found = run(&steps, opens).unwrap();
    assert_eq!((found.changes, found.deposits, found.recipient), (vec![(Some(known(MAINNET_USDC)), -5)], vec![RENT], Some(shop())));
    // More than the deposit went into it.
    assert_eq!(
        refusal(&steps, |w| {
            opens(w);
            w.sol(me(), -10);
            w.sol(ata(shop(), MAINNET_USDC), 10);
        }),
        MISMATCH
    );
    // An account that is there already takes no deposit.
    let found = run(&steps, |w| w.paid(MAINNET_USDC, 5)).unwrap();
    assert!(found.deposits.is_empty());

    // SOL sent to the wallet itself.
    let found = run(&[transfer(&me(), &me(), 9)], |_| ()).unwrap();
    assert!(found.changes.is_empty() && found.paid.is_empty());
}

#[test]
fn a_sponsor_pays_the_fee_and_its_signature_is_kept() {
    let sponsor = key(9);
    let mut wire = unsigned(sponsor.pubkey(), &[pay(MAINNET_USDC, 8_400_000)]);
    let world = world();
    {
        let mut world = world.lock().unwrap();
        world.before.insert(sponsor.pubkey(), plain(1_000_000));
        world.after.insert(sponsor.pubkey(), plain(1_000_000 - 2 * SOL_FEE));
        world.paid(MAINNET_USDC, 8_400_000);
        world.fee = 2 * SOL_FEE;
    }
    let network = serve(&world);
    let start = 1 + 2 * 64;
    // To be signed only, the sponsor can come later.
    let found = review(&network, me(), &wire, false).unwrap();
    assert_eq!((found.fee, &found.changes), (0, &vec![(Some(known(MAINNET_USDC)), -8_400_000)]));
    let signed = found.signed(&key(1)).unwrap();
    assert_eq!((&signed.wire[1..65], &signed.wire[start..]), (&[0; 64][..], &wire[start..]));
    assert_eq!(&signed.wire[65..129], &key(1).sign(&wire[start..])[..]);

    // To be sent, it must be there, and right.
    assert_eq!(review(&network, me(), &wire, true).err(), Some(UNSIGNED));
    let forged = key(8).sign(&wire[start..]);
    wire[1..65].copy_from_slice(&forged);
    assert_eq!(review(&network, me(), &wire, true).err(), Some(UNSIGNED));
    let theirs = sponsor.sign(&wire[start..]);
    wire[1..65].copy_from_slice(&theirs);
    let signed = review(&network, me(), &wire, true).unwrap().signed(&key(1)).unwrap();
    assert_eq!(&signed.wire[1..65], &theirs);
    // The transaction's ID is the first signature, the sponsor's.
    assert_eq!((signed.id, signed.signature), (text(&theirs), text(&key(1).sign(&wire[start..]))));
}

/// A version 0 USDC payment whose token accounts and mint come from a
/// lookup table, at places 1, 3 (writable) and 0.
fn from_a_table(units: u64) -> (Vec<u8>, Pubkey, Account) {
    let mut message = vec![0x80, 1, 0, 1, 2];
    message.extend(me());
    message.extend(known(devnet_usdc::TOKEN));
    message.extend([5; 32]);
    message.extend([1, 1, 4, 2, 4, 3, 0, 10, 12]);
    message.extend(units.to_le_bytes());
    message.push(6);
    message.push(1);
    message.extend([66; 32]);
    message.extend([2, 1, 3, 1, 0]);
    let mut data = vec![0; 56];
    data[0] = 1;
    for listed in [known(MAINNET_USDC), ata(me(), MAINNET_USDC), [44; 32], ata(shop(), MAINNET_USDC)] {
        data.extend(listed);
    }
    let wire = [&[1][..], &[0; 64], &message].concat();
    (wire, [66; 32], Account { lamports: 1, owner: known(TABLES), data, executable: false })
}

#[test]
fn version_0_accounts_come_from_the_table_on_solana() {
    let (wire, at, table) = from_a_table(8_400_000);
    let check = |set: &dyn Fn(&mut World), wire: &[u8]| {
        let world = world();
        {
            let mut world = world.lock().unwrap();
            world.before.insert(at, table.clone());
            world.paid(MAINNET_USDC, 8_400_000);
            world.sol(me(), -(SOL_FEE as i64));
            set(&mut world);
        }
        review(&serve(&world), me(), wire, true)
    };
    let found = check(&|_| (), &wire).unwrap();
    assert_eq!((found.changes.as_slice(), found.recipient), (&[(Some(known(MAINNET_USDC)), -8_400_000)][..], Some(shop())));
    let signed = found.signed(&key(1)).unwrap();
    assert_eq!(&signed.wire[1..65], &key(1).sign(&wire[65..])[..]);

    // A table that isn't there, isn't one, isn't whole or is too short.
    let refused = |set: &dyn Fn(&mut World), wire: &[u8]| check(set, wire).err();
    assert_eq!(refused(&|w| drop(w.before.remove(&at)), &wire), Some(UNREADABLE));
    assert_eq!(refused(&|w| w.before.get_mut(&at).unwrap().owner = SYSTEM_PROGRAM, &wire), Some(UNREADABLE));
    assert_eq!(refused(&|w| w.before.get_mut(&at).unwrap().data[0] = 0, &wire), Some(UNREADABLE));
    assert_eq!(refused(&|w| w.before.get_mut(&at).unwrap().data.truncate(56 + 96), &wire), Some(UNREADABLE));
    assert_eq!(refused(&|w| w.before.get_mut(&at).unwrap().data.push(0), &wire), Some(UNREADABLE));
    assert_eq!(refused(&|w| w.before.get_mut(&at).unwrap().data.clear(), &wire), Some(UNREADABLE));
    // The table names an account the message already has, or one twice.
    assert_eq!(refused(&|w| w.before.get_mut(&at).unwrap().data[56..88].copy_from_slice(&me()), &wire), Some(UNREADABLE));
    let last = wire.len();
    let changed = |at: usize, byte: u8| {
        let mut wire = wire.clone();
        wire[at] = byte;
        wire
    };
    assert_eq!(refused(&|_| (), &changed(last - 1, 1)), Some(UNREADABLE));
    assert_eq!(refused(&|_| (), &changed(last - 1, 200)), Some(UNREADABLE));
    // Version 1 isn't laid out like this, and later ones aren't known. Then
    // a program or an account past the end.
    assert_eq!(refused(&|_| (), &changed(65, 0x81)), Some(UNREADABLE));
    assert_eq!(refused(&|_| (), &changed(65, 0x82)), Some(UNREADABLE));
    let steps = 65 + 5 + 64 + 32 + 1;
    assert_eq!(wire[steps], 1);
    for program in [0, 2, 9] {
        assert_eq!(refused(&|_| (), &changed(steps, program)), Some(UNREADABLE));
    }
    assert_eq!(refused(&|_| (), &changed(steps + 2, 5)), Some(UNREADABLE));
}

#[test]
fn cut_padded_and_changed_bytes_are_refused() {
    let wire = unsigned(me(), &[pay(MAINNET_USDC, 8_400_000), memo("hi")]);
    assert!(read_for(&wire, &me(), true).is_ok());
    let (v0, ..) = from_a_table(1);
    for whole in [&wire, &v0] {
        for end in 0..whole.len() {
            assert_eq!(read_for(&whole[..end], &me(), true).err(), Some(UNREADABLE), "cut at {end}");
        }
        assert_eq!(read_for(&[whole, &[0][..]].concat(), &me(), true).err(), Some(UNREADABLE));
    }
    // Too heavy for Solana, by one byte.
    let heavy = |more: usize| {
        let bare = unsigned(me(), &[memo("")]).len();
        unsigned(me(), &[memo(&"x".repeat(MAX_OLDER_WIRE - bare - 1 + more))])
    };
    assert_eq!(heavy(0).len(), MAX_OLDER_WIRE);
    assert!(read_for(&heavy(0), &me(), true).is_ok());
    assert_eq!(read_for(&heavy(1), &me(), true).err(), Some(UNREADABLE));

    let changed = |at: usize, byte: u8| {
        let mut wire = wire.clone();
        wire[at] = byte;
        read_for(&wire, &me(), true).err()
    };
    // More signers than signatures, none, a read-only fee payer, and more
    // read-only accounts than there are.
    assert_eq!(changed(65, 2), Some(UNREADABLE));
    assert_eq!(changed(65, 0), Some(UNREADABLE));
    assert_eq!(changed(66, 1), Some(UNREADABLE));
    assert_eq!(changed(67, 200), Some(UNREADABLE));
    // A length written the long way round, which Solana refuses.
    let mut long = wire.clone();
    long.splice(0..1, [0x81, 0]);
    assert_eq!(read_for(&long, &me(), true).err(), Some(UNREADABLE));
    for bytes in [&[0x80, 0x80, 4][..], &[0xff, 0xff, 0x83, 0], &[0x80, 0]] {
        assert!(Bytes { all: bytes, at: 0 }.length().is_err());
    }
    assert_eq!(Bytes { all: &[0xff, 0xff, 3], at: 0 }.length(), Ok(65_535));

    // Another wallet's, or one that names this wallet but not as a signer.
    assert_eq!(read_for(&wire, &key(3).pubkey(), true).err(), Some(NOT_OURS));
    assert_eq!(read_for(&wire, &ata(me(), MAINNET_USDC), true).err(), Some(NOT_OURS));
    // Nothing in it, and an account named twice.
    assert_eq!(read_for(&unsigned(me(), &[]), &me(), true).err(), Some(UNREADABLE));
    let mut twice = wire.clone();
    let shops = twice.windows(32).position(|w| w == ata(shop(), MAINNET_USDC)).unwrap();
    twice[shops..shops + 32].copy_from_slice(&ata(me(), MAINNET_USDC));
    assert_eq!(review(&serve(&world()), me(), &twice, true).err(), Some(UNREADABLE));
}

#[test]
fn version_1_payments_are_read_tested_and_signed_after_the_message() {
    for mint in [MAINNET_USDC, devnet_usdc::MAINNET_USDT] {
        let world = world();
        let fee = SOL_FEE + 1_234;
        {
            let mut world = world.lock().unwrap();
            world.paid(mint, 8_400_000);
            world.sol(me(), -(fee as i64));
            world.fee = fee;
        }
        let wire = version_1(&unsigned(me(), &[pay(mint, 8_400_000), memo("order 7")]), 0b1111, &limits(1_234));
        let found = review(&serve(&world), me(), &wire, true).unwrap();
        assert_eq!((found.changes.as_slice(), found.fee, found.recipient, found.blockhash), (&[(Some(known(mint)), -8_400_000)][..], fee, Some(shop()), [5; 32]));
        assert_eq!(world.lock().unwrap().asked[0][0], STANDARD.encode(&wire));
        let signed = found.signed(&key(1)).unwrap();
        let end = wire.len() - 64;
        assert_eq!(&signed.wire[..end], &wire[..end]);
        // Over everything before the signatures, the version byte included.
        let signature = Signature::from_slice(&signed.wire[end..]).unwrap();
        VerifyingKey::from_bytes(&me()).unwrap().verify_strict(&wire[..end], &signature).unwrap();
        assert_eq!((&signed.signature, &signed.id, blockhash_of(&signed.wire)), (&text(&signature.to_bytes()), &text(&signature.to_bytes()), Some([5; 32])));
    }

    // A sponsor's signature, first after the message, is kept.
    let sponsor = key(9);
    let world = world();
    {
        let mut world = world.lock().unwrap();
        world.before.insert(sponsor.pubkey(), plain(1_000_000));
        world.after.insert(sponsor.pubkey(), plain(900_000));
        world.paid(MAINNET_USDC, 5);
        world.fee = 100_000;
    }
    let network = serve(&world);
    let mut wire = version_1(&unsigned(sponsor.pubkey(), &[pay(MAINNET_USDC, 5)]), 0b1111, &limits(MAX_FEE + 1));
    let end = wire.len() - 128;
    assert_eq!(review(&network, me(), &wire, true).err(), Some(UNSIGNED));
    let signed = review(&network, me(), &wire, false).unwrap().signed(&key(1)).unwrap();
    assert_eq!((&signed.wire[..end + 64], &signed.wire[end + 64..]), (&wire[..end + 64], &key(1).sign(&wire[..end])[..]));
    let theirs = sponsor.sign(&wire[..end]);
    wire[end..end + 64].copy_from_slice(&theirs);
    // Good over the message without its version byte only: not good.
    let mut other = wire.clone();
    other[end..end + 64].copy_from_slice(&sponsor.sign(&wire[1..end]));
    assert_eq!(review(&network, me(), &other, true).err(), Some(UNSIGNED));
    let found = review(&network, me(), &wire, true).unwrap();
    assert_eq!(found.fee, 0);
    let signed = found.signed(&key(1)).unwrap();
    assert_eq!((&signed.wire[end..end + 64], signed.id, signed.signature), (&theirs[..], text(&theirs), text(&key(1).sign(&wire[..end]))));
}

#[test]
fn version_1_is_held_to_its_own_rules() {
    let legacy = unsigned(me(), &[pay(MAINNET_USDC, 1), memo("hi")]);
    let wire = version_1(&legacy, 0b1111, &limits(1));
    let refused = |wire: &[u8]| read_for(wire, &me(), true).err();
    assert_eq!(refused(&wire), None);
    assert_eq!(read_for(&wire, &shop(), true).err(), Some(NOT_OURS));
    for end in 0..wire.len() {
        assert_eq!(refused(&wire[..end]), Some(UNREADABLE), "cut at {end}");
    }
    assert_eq!(refused(&[&wire[..], &[0]].concat()), Some(UNREADABLE));
    assert_eq!(refused(&[&wire[..], &[0; 64]].concat()), Some(UNREADABLE));

    // Its fee and limits: every one or none, no half of one, no unknown one,
    // and a heap Solana allows.
    let with = |mask: u32, values: &[u8]| refused(&version_1(&legacy, mask, values));
    let heap = |n: u32| with(0b10000, &n.to_le_bytes());
    assert_eq!((with(0, &[]), with(0b11, &[1; 8]), with(0b1100, &[1; 8]), with(0b100, &[1; 4])), (None, None, None, None));
    for (mask, size) in [(0b1, 4), (0b10, 4), (0b1, 8), (0b1101, 12), (0b100000, 4), (0b1000_0000_0000_0000_0000_0000_0000_0000, 4), (0b11, 4), (0, 4), (0b100, 8)] {
        assert_eq!(with(mask, &vec![0; size]), Some(UNREADABLE), "mask {mask:b}, {size} bytes");
    }
    assert_eq!((heap(32 * 1024), heap(33 * 1024), heap(256 * 1024)), (None, None, None));
    for bad in [0, 31 * 1024, 32 * 1024 + 1, 257 * 1024, u32::MAX] {
        assert_eq!(heap(bad), Some(UNREADABLE), "heap {bad}");
    }

    // The head: a version, no signer, a read-only fee payer, too many
    // read-only accounts, and counts that don't fit.
    let changed = |at: usize, byte: u8| {
        let mut wire = wire.clone();
        wire[at] = byte;
        refused(&wire)
    };
    for (at, byte) in [(0, 0x82), (0, 0x80), (1, 0), (1, 2), (2, 1), (3, 200), (40, 0), (40, 1), (40, 65), (41, 0), (41, 65), (41, 5)] {
        assert_eq!(changed(at, byte), Some(UNREADABLE), "{byte} at {at}");
    }
    // A program that is the fee payer or isn't there, an account that isn't.
    let keys = wire[41] as usize;
    let heads = 42 + 32 * keys + 16;
    for program in [0, keys as u8, 255] {
        assert_eq!(changed(heads, program), Some(UNREADABLE));
    }
    assert_eq!(changed(heads + 1, 3), Some(UNREADABLE), "fewer accounts, so bytes left over");
    assert_eq!(changed(heads + 8, keys as u8), Some(UNREADABLE));
    // One account named twice.
    let mut twice = wire.clone();
    twice.copy_within(42 + 32..42 + 64, 42 + 64);
    assert_eq!(review(&serve(&world()), me(), &twice, true).err(), Some(UNREADABLE));

    // As many accounts, signers, instructions and bytes as allowed, and one more.
    let many = |accounts: u8, signers: u8, steps: u8, more: usize| {
        let mut wire = vec![VERSION_1, signers, 0, 0, 0, 0, 0, 0];
        wire.extend([5; 32]);
        wire.extend([steps, accounts]);
        wire.extend(me());
        (1..accounts).for_each(|n| wire.extend([n; 32]));
        (0..steps).for_each(|n| wire.extend([&[1, 0][..], &(if n == 0 { more as u16 } else { 0 }).to_le_bytes()].concat()));
        wire.resize(wire.len() + more + 64 * usize::from(signers), 0);
        read_for(&wire, &me(), false).err()
    };
    assert_eq!((many(64, 1, 1, 0), many(65, 1, 1, 0)), (None, Some(UNREADABLE)));
    assert_eq!((many(20, 12, 1, 0), many(20, 13, 1, 0)), (None, Some(UNREADABLE)));
    assert_eq!((many(2, 1, 64, 0), many(2, 1, 65, 0), many(2, 1, 0, 0)), (None, Some(UNREADABLE), Some(UNREADABLE)));
    let most = MAX_WIRE - (42 + 64 + 4 + 64);
    assert_eq!((many(2, 1, 1, most), many(2, 1, 1, most + 1)), (None, Some(UNREADABLE)));
    // The older ones stay at their own size, whatever version 1 may weigh.
    assert_eq!(MAX_OLDER_WIRE, 1232);

    // A priority fee is counted, and refused before anything is asked.
    let world = world();
    let network = serve(&world);
    assert_eq!(review(&network, me(), &version_1(&legacy, 0b11, &(MAX_FEE + 1).to_le_bytes()), true).err(), Some(HIGH_FEE));
    assert!(world.lock().unwrap().methods.is_empty());
    // A service that leaves it out of the fee isn't believed.
    {
        let mut world = world.lock().unwrap();
        world.paid(MAINNET_USDC, 1);
        world.sol(me(), -(SOL_FEE as i64));
    }
    assert_eq!(review(&network, me(), &version_1(&legacy, 0b11, &(SOL_FEE + 1).to_le_bytes()), true).err(), Some(SILENT));
    // The same refusals as the older ones.
    for (step, why) in [
        (assign(&me(), &[77; 32]), CONTROL),
        (Instruction { program: SYSTEM_PROGRAM, accounts: vec![([50; 32], false, true)], data: vec![4, 0, 0, 0] }, NEVER_EXPIRES),
        (token_step([&[4][..], &[1; 8]].concat(), vec![(ata(me(), MAINNET_USDC), false, true), ([60; 32], false, false), (me(), true, false)]), CONTROL),
    ] {
        assert_eq!(review(&network, me(), &version_1(&unsigned(me(), &[step]), 0b1111, &limits(1)), true).err(), Some(why));
    }
    // Never taken for a message to sign.
    assert!(Message::read(&wire[..wire.len() - 64]).is_ok());
    assert_eq!(message_text(&text(&wire[..wire.len() - 64]), 8192), Err(UNREADABLE));
}

#[test]
fn dangerous_instructions_are_refused_outright() {
    let mine = ata(me(), MAINNET_USDC);
    let system = |kind: u32, accounts: Vec<(Pubkey, bool, bool)>| Instruction { program: SYSTEM_PROGRAM, accounts, data: [&kind.to_le_bytes()[..], &[0; 40]].concat() };
    let quiet = |step: Instruction| refusal(&[pay(MAINNET_USDC, 1), step], |w| w.paid(MAINNET_USDC, 1));
    // Good for ever, wherever it stands and whoever's nonce it is.
    assert_eq!(quiet(system(4, vec![([50; 32], false, true), (me(), true, false)])), NEVER_EXPIRES);
    assert_eq!(refusal(&[system(4, vec![([50; 32], false, true), ([51; 32], false, false)]), pay(MAINNET_USDC, 1)], |_| ()), NEVER_EXPIRES);
    for step in [
        assign(&me(), &[77; 32]),
        allocate(&me(), 8),
        system(9, vec![(me(), true, true)]),
        system(10, vec![(me(), true, true)]),
        // Approve, ApproveChecked and SetAuthority on the wallet's account.
        token_step([&[4][..], &[1; 8]].concat(), vec![(mine, false, true), ([60; 32], false, false), (me(), true, false)]),
        token_step([&[13][..], &[1; 9]].concat(), vec![(mine, false, true), (known(MAINNET_USDC), false, false), ([60; 32], false, false), (me(), true, false)]),
        token_step([&[6, 2, 1][..], &[60; 32]].concat(), vec![(mine, false, true), (me(), true, false)]),
        // The same by an account opened in this very transaction.
        token_step([&[4][..], &[1; 8]].concat(), vec![([61; 32], false, true), ([60; 32], false, false), (me(), true, false)]),
        // Closed, with what it holds going to someone else.
        token_step(vec![9], vec![(mine, false, true), (shop(), false, true), (me(), true, false)]),
    ] {
        let tag = step.data[0];
        assert_eq!(quiet(step), CONTROL, "{tag}");
    }
    // Token-2022 has the same instructions.
    let mut newer = token_step([&[4][..], &[1; 8]].concat(), vec![(mine, false, true), ([60; 32], false, false), (me(), true, false)]);
    newer.program = known(TOKEN_2022);
    assert_eq!(quiet(newer), CONTROL);
    // Accounts the wallet controls that no balance shows: a nonce account
    // and staked SOL.
    for (owner, at) in [(SYSTEM_PROGRAM, 8), (known(HOLDERS[0]), 44), (known(HOLDERS[1]), 13)] {
        let mut data = vec![0; 200];
        data[at..at + 32].copy_from_slice(&me());
        let account = Account { lamports: 9, owner, data, executable: false };
        let step = Instruction { program: [77; 32], accounts: vec![([50; 32], false, true), (me(), true, false)], data: vec![] };
        assert_eq!(
            refusal(&[step], |w| {
                w.before.insert([50; 32], account.clone());
                w.after.insert([50; 32], account);
            }),
            CONTROL
        );
    }
}

#[test]
fn a_checkouts_own_program_is_judged_by_the_test_run() {
    let steps = [checkout(MAINNET_USDC)];
    let found = run(&steps, |w| w.paid(MAINNET_USDC, 8_400_000)).unwrap();
    assert_eq!((found.changes, found.programs, found.recipient), (vec![(Some(known(MAINNET_USDC)), -8_400_000)], vec![[77; 32]], None));
    // Nothing leaves; something arrives.
    let found = run(&steps, |_| ()).unwrap();
    assert!(found.changes.is_empty() && found.fee == SOL_FEE);
    let found = run(&steps, |w| {
        add_units(w.after.get_mut(&ata(me(), MAINNET_USDC)).unwrap(), 3);
        w.sol(me(), -40);
    })
    .unwrap();
    assert_eq!(found.changes, [(None, -40), (Some(known(MAINNET_USDC)), 3)]);
    // A plain transfer beside it: the recipient only gets it all if it does.
    let steps = [checkout(MAINNET_USDC), pay(MAINNET_USDC, 5)];
    let found = run(&steps, |w| w.paid(MAINNET_USDC, 5)).unwrap();
    assert_eq!((found.recipient, found.paid.len()), (Some(shop()), 1));
    let found = run(&steps, |w| w.paid(MAINNET_USDC, 6)).unwrap();
    assert_eq!((found.recipient, found.paid), (None, vec![shop()]));

    // A swap wraps SOL in an account it opens and closes again: that is the
    // wallet's own, not someone it pays.
    const WRAPPED: &str = "So11111111111111111111111111111111111111112";
    let swap = [open(me(), me(), WRAPPED), transfer(&me(), &ata(me(), WRAPPED), 700), checkout(MAINNET_USDC)];
    let found = run(&swap, |w| {
        w.sol(me(), -700);
        add_units(w.after.get_mut(&ata(me(), MAINNET_USDC)).unwrap(), 9);
    })
    .unwrap();
    assert_eq!((found.changes, found.paid.len(), found.recipient, found.deposits.len()), (vec![(None, -700), (Some(known(MAINNET_USDC)), 9)], 0, None, 0));

    // What a program may not do to the wallet or its token accounts.
    let mine = ata(me(), MAINNET_USDC);
    let refused = |set: &dyn Fn(&mut World)| run(&[checkout(MAINNET_USDC)], |w| set(w)).err();
    let edit = |at: usize, bytes: &'static [u8]| move |w: &mut World| w.after.get_mut(&ata(me(), MAINNET_USDC)).unwrap().data[at..at + bytes.len()].copy_from_slice(bytes);
    assert_eq!(refused(&|w| w.after.get_mut(&me()).unwrap().owner = [77; 32]), Some(CONTROL));
    assert_eq!(refused(&|w| w.after.get_mut(&me()).unwrap().data = vec![0; 8]), Some(CONTROL));
    assert_eq!(refused(&edit(32, &[60; 32])), Some(CONTROL), "owner");
    assert_eq!(refused(&edit(0, &[60; 32])), Some(CONTROL), "mint");
    assert_eq!(refused(&edit(72, &[1])), Some(CONTROL), "delegate");
    assert_eq!(refused(&edit(129, &[1])), Some(CONTROL), "close authority");
    assert_eq!(refused(&|w| w.after.get_mut(&mine).unwrap().owner = [77; 32]), Some(CONTROL));
    // A new account of the wallet's that someone else can already spend from.
    let fresh = |at: usize| {
        move |w: &mut World| {
            w.before.remove(&ata(me(), MAINNET_USDC));
            w.after.get_mut(&ata(me(), MAINNET_USDC)).unwrap().data[at] = 1;
        }
    };
    assert_eq!(refused(&fresh(72)), Some(CONTROL));
    assert_eq!(refused(&fresh(129)), Some(CONTROL));
    // A delegate it had before may stay, or be able to spend less.
    let lent = |units: u64| {
        move |w: &mut World| {
            for (all, units) in [(&mut w.before, 50), (&mut w.after, units)] {
                let data = &mut all.get_mut(&ata(me(), MAINNET_USDC)).unwrap().data;
                (data[72], data[76]) = (1, 60);
                data[121..129].copy_from_slice(&units.to_le_bytes());
            }
        }
    };
    assert_eq!((refused(&lent(50)), refused(&lent(49)), refused(&lent(51))), (None, None, Some(CONTROL)));
    // A token the wallet issues, taken over.
    let step = Instruction { program: [77; 32], accounts: vec![([90; 32], false, true), (me(), true, false)], data: vec![] };
    let mut mint = Account { data: vec![0; 82], ..tokens([0; 32], [0; 32], 0) };
    mint.data[0] = 1;
    mint.data[4..36].copy_from_slice(&me());
    let taken = |after: Account| run(&[step.clone()], |w| drop((w.before.insert([90; 32], mint.clone()), w.after.insert([90; 32], after)))).err();
    assert_eq!(taken(mint.clone()), None);
    assert_eq!(taken(Account { data: vec![0; 82], ..mint.clone() }), Some(CONTROL));

    // Closed: its deposit is paid, unless it came back to the wallet.
    let found = run(&[checkout(MAINNET_USDC)], |w| drop(w.after.remove(&mine))).unwrap();
    assert_eq!(found.changes, [(None, -(RENT as i128)), (Some(known(MAINNET_USDC)), -100_000_000)]);
    let found = run(&[checkout(MAINNET_USDC)], |w| {
        w.after.remove(&mine);
        w.sol(me(), RENT as i64);
    })
    .unwrap();
    assert_eq!(found.changes, [(Some(known(MAINNET_USDC)), -100_000_000)]);
}

#[test]
fn the_test_run_must_do_just_what_was_read() {
    let steps = [pay(MAINNET_USDC, 8_400_000)];
    assert!(run(&steps, |w| w.paid(MAINNET_USDC, 8_400_000)).is_ok());
    assert_eq!(refusal(&steps, |w| w.paid(MAINNET_USDC, 8_400_001)), MISMATCH);
    assert_eq!(refusal(&steps, |_| ()), MISMATCH);
    assert_eq!(
        refusal(&steps, |w| {
            w.paid(MAINNET_USDC, 8_400_000);
            w.sol(me(), -1);
        }),
        MISMATCH
    );
    // A different account of the wallet's in the same transaction.
    let both = [pay(MAINNET_USDC, 1), pay(devnet_usdc::MAINNET_USDT, 1)];
    assert_eq!(refusal(&both, |w| w.paid(MAINNET_USDC, 2)), MISMATCH);
    // Money that came in between the two reads is told from the payment by
    // what newer services say was there as the test began.
    let came_in = |said: bool| {
        run(&steps, |w| {
            for all in [&mut w.before, &mut w.after] {
                all.get_mut(&me()).unwrap().lamports += 1_000;
                add_units(all.get_mut(&ata(me(), MAINNET_USDC)).unwrap(), 70);
            }
            w.paid(MAINNET_USDC, 8_400_000);
            w.began = said.then(|| w.before.clone());
            w.before.get_mut(&me()).unwrap().lamports -= 1_000;
            add_units(w.before.get_mut(&ata(me(), MAINNET_USDC)).unwrap(), -70);
        })
    };
    assert_eq!(came_in(true).unwrap().changes, [(Some(known(MAINNET_USDC)), -8_400_000)]);
    assert_eq!(came_in(false).err(), Some(MISMATCH));
    // One of its accounts opened meanwhile: not guessed at.
    let opened = run(&steps, |w| {
        w.began = Some(w.before.clone());
        w.before.remove(&ata(me(), MAINNET_USDC));
        w.paid(MAINNET_USDC, 8_400_000);
    });
    assert_eq!(opened.err(), Some(MISMATCH));
    // A fee nobody should pay.
    let high = |fee: u64| {
        run(&steps, |w| {
            w.paid(MAINNET_USDC, 8_400_000);
            w.sol(me(), SOL_FEE as i64 - fee as i64);
            w.fee = fee;
        })
    };
    assert_eq!(high(MAX_FEE).unwrap().fee, MAX_FEE);
    assert_eq!(high(MAX_FEE + 1).err(), Some(HIGH_FEE));
}

#[test]
fn a_refused_test_run_says_why_when_it_is_sure() {
    let says = |steps: &[Instruction], err: Value, logs: &[&str], set: &dyn Fn(&mut World)| {
        refusal(steps, |w| {
            (w.err, w.logs) = (err, logs.iter().map(|l| (*l).to_owned()).collect());
            set(w);
        })
    };
    let custom = |at: usize| json!({ "InstructionError": [at, { "Custom": 1 }] });
    let usdc = [pay(MAINNET_USDC, 100_000_001)];
    assert_eq!(says(&usdc, custom(0), &[], &|_| ()), NO_USDC);
    assert_eq!(says(&[pay(devnet_usdc::MAINNET_USDT, 100_000_001)], custom(0), &[], &|_| ()), NO_USDT);
    // No USDC account at all.
    assert_eq!(says(&usdc, custom(0), &[], &|w| drop(w.before.remove(&ata(me(), MAINNET_USDC)))), NO_USDC);
    // Enough of it, and refused for another reason.
    assert_eq!(says(&[pay(MAINNET_USDC, 100_000_000)], custom(0), &[], &|_| ()), REFUSED);
    let other = text(&[42; 32]);
    let step = token_step([&[3][..], &9_u64.to_le_bytes()].concat(), vec![([43; 32], false, true), ([44; 32], false, true), (me(), true, false)]);
    assert_eq!(says(&[step], custom(0), &[], &|w| drop(w.before.insert([43; 32], tokens(known(&other), me(), 8)))), NO_TOKENS);

    assert_eq!(says(&usdc, json!("InsufficientFundsForFee"), &[], &|_| ()), NO_FEE);
    assert_eq!(says(&usdc, json!("AccountNotFound"), &[], &|w| drop(w.before.remove(&me()))), NO_FEE);
    assert_eq!(says(&usdc, json!({ "InsufficientFundsForRent": { "account_index": 0 } }), &[], &|_| ()), NO_SOL);
    assert_eq!(says(&[transfer(&me(), &shop(), LAMPORTS_PER_SOL + 1)], custom(0), &[], &|_| ()), NO_SOL);
    assert_eq!(says(&[transfer(&me(), &shop(), LAMPORTS_PER_SOL)], custom(0), &[], &|_| ()), NO_FEE);
    assert_eq!(says(&[open(me(), key(4).pubkey(), MAINNET_USDC)], custom(0), &[], &|_| ()), NO_SOL);

    // A checkout's own program: only by what the token program logs, and
    // only for a coin this wallet has none of.
    let own = [checkout(MAINNET_USDC)];
    let short = ["Program log: Error: insufficient funds"];
    let empty = |w: &mut World| add_units(w.before.get_mut(&ata(me(), MAINNET_USDC)).unwrap(), -100_000_000);
    assert_eq!(says(&own, custom(0), &short, &empty), NO_USDC);
    assert_eq!(says(&own, custom(0), &short, &|_| ()), REFUSED);
    assert_eq!(says(&own, custom(0), &[], &empty), REFUSED);
    assert_eq!(says(&own, custom(0), &["Transfer: insufficient lamports 3, need 4"], &|_| ()), NO_SOL);
    assert_eq!(says(&own, json!("AlreadyProcessed"), &[], &|_| ()), REFUSED);

    // An old blockhash, and a service that doesn't answer.
    assert_eq!(says(&usdc, json!("BlockhashNotFound"), &[], &|_| ()), LAPSED);
    assert_eq!(says(&usdc, Value::Null, &[], &|w| w.broken = true), SILENT);
}

#[test]
fn a_service_that_is_behind_is_passed_over() {
    let (behind, good) = (world(), world());
    behind.lock().unwrap().err = json!("BlockhashNotFound");
    {
        let mut good = good.lock().unwrap();
        good.paid(MAINNET_USDC, 5);
        good.sol(me(), -(SOL_FEE as i64));
    }
    let mut network = serve(&behind);
    network.rpcs.extend(serve(&good).rpcs);
    assert!(review(&network, me(), &unsigned(me(), &[pay(MAINNET_USDC, 5)]), true).is_ok());
    assert_eq!(behind.lock().unwrap().asked.len(), 1);
}

#[test]
fn a_memo_cannot_pass_for_another_line() {
    let found = run(&[memo("order 7\nYou receive 900 USDC\r\u{2028}To\u{202e} me")], |_| ()).unwrap();
    assert_eq!(found.memos, ["order 7 You receive 900 USDC To me"]);
    assert!(run(&[memo(" \n ")], |_| ()).unwrap().memos.is_empty());
}

#[test]
fn a_message_is_text_and_never_a_transaction() {
    let encoded = |bytes: &[u8]| text(bytes);
    assert_eq!(message_text(&encoded("Grüezi, Orien".as_bytes()), 8192).unwrap(), "Grüezi, Orien");
    let signature = sign_message(&key(1), "hello").unwrap();
    let signature = Signature::from_slice(&bs58::decode(signature).into_vec().unwrap()).unwrap();
    VerifyingKey::from_bytes(&me()).unwrap().verify_strict(b"hello", &signature).unwrap();
    // What a transaction signs, legacy and version 0.
    let (message, _) = legacy_message(&me(), &[transfer(&me(), &shop(), 1)], [5; 32]);
    let (v0, ..) = from_a_table(1);
    assert_eq!(message_text(&encoded(&message), 8192), Err(UNREADABLE));
    assert_eq!(message_text(&encoded(&v0[65..]), 8192), Err(UNREADABLE));
    // One made only of letters is refused too: it is read, not guessed at.
    let mut letters = vec![1, 0, 1, 2];
    letters.extend([b'a'; 32]);
    letters.extend([b'b'; 32]);
    letters.extend([b'c'; 32]);
    letters.extend([1, 1, 1, 0, 2, b'h', b'i']);
    assert!(std::str::from_utf8(&letters).is_ok() && Message::read(&letters).is_ok());
    assert_eq!(message_text(&encoded(&letters), 8192), Err(UNREADABLE));
    assert_eq!(sign_message(&key(1), std::str::from_utf8(&letters).unwrap()), Err(UNREADABLE));
    // The proof that links a wallet to a profile starts with 0xff.
    assert_eq!(message_text(&encoded(b"\xffOrien Network wallet link v1"), 8192), Err(UNREADABLE));
    for bad in ["", "0OIl", "not base58!"] {
        assert_eq!(message_text(bad, 8192), Err(UNREADABLE));
    }
    assert!(message_text(&encoded(&[b'z'; 8192]), 8192).is_ok());
    assert_eq!(message_text(&encoded(&[b'z'; 8193]), 8192), Err(UNREADABLE));
}

/// Solana's main network, or the service named in ORIEN_SOL_RPC.
fn live() -> Solana {
    let service = std::env::var("ORIEN_SOL_RPC").unwrap_or_else(|_| "https://api.mainnet-beta.solana.com".into());
    Solana::with(&[&service], None)
}

/// Every transaction of a recent real block is read whole, its signatures
/// check out, and its tables' accounts are the ones Solana used.
#[test]
#[ignore]
fn reads_every_transaction_of_a_real_block() {
    let network = live();
    let call = |method: &str, params: Value| network.first(|rpc| rpc.call(method, params.clone(), None)).unwrap();
    let slot = call("getSlot", json!([{ "commitment": "finalized" }])).as_u64().unwrap();
    let options = json!({ "encoding": "base64", "transactionDetails": "full", "rewards": false, "maxSupportedTransactionVersion": 1, "commitment": "finalized" });
    // Free services allow few of these: one try every five seconds.
    let block = (slot - 40..slot - 28)
        .find_map(|slot| {
            std::thread::sleep(Duration::from_secs(5));
            network.first(|rpc| rpc.call("getBlock", json!([slot, options]), None)).ok()
        })
        .unwrap();
    let (mut legacy, mut tabled, mut later, mut empty) = (0, Vec::new(), Vec::new(), 0);
    for row in block["transactions"].as_array().unwrap() {
        let wire = STANDARD.decode(row["transaction"][0].as_str().unwrap()).unwrap();
        // Solana takes one that does nothing but pay a fee. A wallet has no
        // reason to sign it.
        if row["version"] == 1 && wire[40] == 0 {
            assert_eq!(Transaction::read(&wire).err(), Some(UNREADABLE));
            empty += 1;
            continue;
        }
        let found = Transaction::read(&wire).unwrap_or_else(|why| panic!("{why} version {}: {}", row["version"], row["transaction"][0]));
        assert!((0..found.message.signers).all(|i| found.signed(&wire, i)));
        if row["version"] == 1 {
            // Every account it names, in its place, and its fee.
            assert_eq!(row["meta"]["preBalances"].as_array().unwrap().len(), found.message.accounts(&[]).unwrap().len());
            assert!(row["meta"]["fee"].as_u64().unwrap() >= found.message.priority + SOL_FEE * found.message.signers as u64);
            later.push((found, wire));
        } else if found.message.tables.is_empty() {
            legacy += 1;
        } else {
            tabled.push((found, row["meta"]["loadedAddresses"].clone()));
        }
    }
    // Some of version 1 against Solana's own reading of them, whole.
    let mut compared = 0;
    for (found, wire) in later.iter().step_by(later.len().div_ceil(8).max(1)) {
        std::thread::sleep(Duration::from_secs(1));
        let id = text(&wire[found.signatures..found.signatures + 64]);
        let theirs = call("getTransaction", json!([id, { "encoding": "json", "commitment": "finalized", "maxSupportedTransactionVersion": 1 }]));
        let (m, theirs) = (&found.message, &theirs["transaction"]["message"]);
        assert_eq!(theirs["accountKeys"], json!(m.keys.iter().map(|k| text(k)).collect::<Vec<_>>()));
        assert_eq!(theirs["recentBlockhash"], text(&m.blockhash));
        let header = &theirs["header"];
        assert_eq!((&header["numRequiredSignatures"], &header["numReadonlySignedAccounts"], &header["numReadonlyUnsignedAccounts"]), (&json!(m.signers), &json!(m.readonly_signers), &json!(m.readonly_others)));
        let steps = theirs["instructions"].as_array().unwrap();
        assert_eq!(steps.len(), m.steps.len());
        for (step, theirs) in m.steps.iter().zip(steps) {
            assert_eq!((&theirs["programIdIndex"], &theirs["accounts"], &theirs["data"]), (&json!(step.program), &json!(step.accounts), &json!(text(&step.data))));
        }
        compared += 1;
    }
    let mut checked = 0;
    for (found, loaded) in tabled.iter().step_by(tabled.len().div_ceil(12).max(1)) {
        let tables: Vec<Pubkey> = found.message.tables.iter().map(|t| t.at).collect();
        let held = network.first(|rpc| read_accounts(rpc, &tables, false)).unwrap().1;
        if held.iter().any(Option::is_none) {
            continue;
        }
        let accounts = found.message.accounts(&held).unwrap();
        let from_tables: Vec<(String, bool)> = accounts[found.message.keys.len()..].iter().map(|(key, writable)| (text(key), *writable)).collect();
        let expected: Vec<(String, bool)> = [("writable", true), ("readonly", false)]
            .iter()
            .flat_map(|(kind, writable)| loaded[*kind].as_array().unwrap().iter().map(|k| (k.as_str().unwrap().to_owned(), *writable)))
            .collect();
        assert_eq!(from_tables, expected);
        checked += 1;
        std::thread::sleep(Duration::from_millis(500));
    }
    eprintln!("read {legacy} without tables and {} with; {checked} compared with Solana's own list; {} of version 1, {compared} compared whole; {empty} empty ones refused", tabled.len(), later.len());
    assert!(legacy > 0 && checked > 0 && compared > 0);
}

/// Real wallets on Solana's main network: an unsigned USDC and an unsigned
/// USDT payment, read and tested there. Signs and sends nothing. The payer
/// is ORIEN_SOL_WALLET, or a large exchange's public wallet; the service is
/// ORIEN_SOL_RPC, or Solana's own.
#[test]
#[ignore]
fn tests_real_usdc_and_usdt_payments_without_sending() {
    let network = live();
    let payer = std::env::var("ORIEN_SOL_WALLET").unwrap_or_else(|_| "H8sMJSCQxfKiFTCfDR3DUMLPwcRbM61LGFJ8N4dK3WjS".into());
    let payer = address(&payer).unwrap();
    // One wallet that has its accounts, and a fresh one that has none.
    let settled = address("9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWM").unwrap();
    for mint in [MAINNET_USDC, devnet_usdc::MAINNET_USDT] {
        let token = |owner| ata(owner, mint);
        for to in [settled, Keypair::random().pubkey()] {
            let units = 8_400_000_u64;
            let step = token_step([&[12][..], &units.to_le_bytes(), &[6]].concat(), vec![(token(payer), false, true), (known(mint), false, false), (token(to), false, true), (payer, true, false)]);
            let (message, _) = legacy_message(&payer, &[budget(), open(payer, to, mint), step, memo("Orien test")], network.blockhash().unwrap());
            let wire = [&[1][..], &[0; 64], &message].concat();
            let found = review(&network, payer, &wire, true).unwrap();
            eprintln!("{mint} to {}: {:?}, fee {}, deposits {:?}, memos {:?}", text(&to), found.changes, found.fee, found.deposits, found.memos);
            assert_eq!(found.changes, [(Some(known(mint)), -i128::from(units))]);
            assert_eq!((found.recipient, found.programs.len()), (Some(to), 0));
            assert!(found.fee >= SOL_FEE && found.deposits.len() == usize::from(to != settled));
            std::thread::sleep(Duration::from_secs(2));
        }
        // The same as version 1, with a priority fee in its head.
        let step = token_step([&[12][..], &8_400_000_u64.to_le_bytes(), &[6]].concat(), vec![(token(payer), false, true), (known(mint), false, false), (token(settled), false, true), (payer, true, false)]);
        let (message, _) = legacy_message(&payer, &[step, memo("Orien test")], network.blockhash().unwrap());
        let wire = version_1(&[&[1][..], &[0; 64], &message].concat(), 0b1111, &limits(1_234));
        let found = review(&network, payer, &wire, true).unwrap();
        eprintln!("{mint}, version 1: {:?}, fee {}", found.changes, found.fee);
        assert_eq!((found.changes, found.fee, found.recipient), (vec![(Some(known(mint)), -8_400_000)], SOL_FEE + 1_234, Some(settled)));
        std::thread::sleep(Duration::from_secs(2));
        // More than it could ever hold.
        let step = token_step([&[12][..], &(u64::MAX / 2).to_le_bytes(), &[6]].concat(), vec![(token(payer), false, true), (known(mint), false, false), (token(settled), false, true), (payer, true, false)]);
        let (message, _) = legacy_message(&payer, &[step], network.blockhash().unwrap());
        let refused = review(&network, payer, &[&[1][..], &[0; 64], &message].concat(), true).err();
        eprintln!("{mint}, too much: {refused:?}");
        assert_eq!(refused, Some(if mint == MAINNET_USDC { NO_USDC } else { NO_USDT }));
    }
}
