use super::*;

const SOL: u64 = 1_000_000_000;
const HOUR: u64 = 3600;

fn desk(name: &str) -> Desk {
    let root = std::env::temp_dir().join(format!("orien-ai-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    Desk::open(root)
}

fn sol(lamports: u64) -> Spend {
    Spend { lamports, orn: 0 }
}

fn orn(orn: u64) -> Spend {
    Spend { lamports: 0, orn }
}

fn approve(desk: &mut Desk, owner: &str, trade: Leave, limits: Spend) {
    desk.approval = Some(Approval { owner: owner.into(), password: None, trade, limits });
    desk.settings.trade = trade;
    desk.settings.limits = limits;
}

fn key(desk: &Desk, id: &str) -> String {
    std::fs::read_to_string(desk.key_file(id)).unwrap()
}

/// What an AI can do is what is listed here, and nothing else.
#[test]
fn the_tools_read_and_trade_and_nothing_more() {
    let tools = tools();
    let names: Vec<_> = tools.iter().map(|tool| tool.name).collect();
    assert_eq!(names, ["wallet_status", "market", "my_orders", "my_trades", "place_order", "trade_now", "reprice_order", "cancel_order", "check_action"]);
    let trading: Vec<_> = tools.iter().filter(|tool| tool.needs == Need::Trade).map(|tool| tool.name).collect();
    assert_eq!(trading, ["place_order", "trade_now", "reprice_order", "cancel_order"]);
    for tool in &tools {
        assert_eq!(tool.input["type"], "object", "{}", tool.name);
        assert_eq!(tool.input["additionalProperties"], false, "{}", tool.name);
        for key in tool.input["required"].as_array().unwrap() {
            assert!(tool.input["properties"][key.as_str().unwrap()].is_object(), "{} {key}", tool.name);
        }
    }
}

#[test]
fn a_mistyped_or_missing_argument_is_said() {
    let tools = tools();
    let place = tools.iter().find(|tool| tool.name == "place_order").unwrap();
    assert_eq!(check_args(place, &json!({"side":"buy","orn":"5","price":"0.01"})), Ok(()));
    assert_eq!(check_args(place, &json!({"side":"buy","orn":"5","price":"0.01","expires":"1h"})).unwrap_err(), "place_order has no \"expires\". It takes: orn, price, side.");
    assert_eq!(check_args(place, &json!({"side":"buy","orn":"5"})).unwrap_err(), "place_order needs \"price\".");
    assert_eq!(check_args(place, &json!({"side":"buy","orn":"5","price":null})).unwrap_err(), "place_order needs \"price\".");
    assert!(check_args(place, &json!(["buy"])).is_err());
}

#[test]
fn an_app_is_known_by_its_key_until_it_is_disconnected() {
    let mut desk = desk("keys");
    desk.connect("claude").unwrap();
    let first = key(&desk, "claude");
    assert_eq!(first.len(), 64);
    assert!(desk.knows("claude", &first));
    assert!(!desk.knows("claude", "") && !desk.knows("codex", &first) && !desk.knows("other", ""));
    // Only its hash is in the settings.
    assert!(!std::fs::read_to_string(desk.root.join("ai.json")).unwrap().contains(&first));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(desk.key_file("claude")).unwrap().permissions().mode() & 0o077, 0, "only this user may read it");
    }
    // Connected again: the old key ends.
    desk.connect("claude").unwrap();
    assert!(!desk.knows("claude", &first));
    let second = key(&desk, "claude");
    // Kept over a restart, unlike an approval.
    approve(&mut desk, "me", Leave::On, sol(1));
    desk.save_settings().unwrap();
    let again = Desk::open(desk.root.clone());
    assert!(again.knows("claude", &second) && again.approval.is_none());
    assert_eq!(again.may_trade("me").unwrap_err().0, WAITING);
    // The last one gone: trading is off for whoever comes next.
    desk.connect("codex").unwrap();
    desk.disconnect("claude").unwrap();
    assert!(!desk.knows("claude", &second) && !desk.key_file("claude").exists());
    assert!(desk.approval.is_some());
    desk.disconnect("codex").unwrap();
    assert!(desk.approval.is_none() && desk.settings.trade == Leave::Off);
}

/// Nothing is allowed by a settings file that can't be read.
#[test]
fn an_unreadable_file_allows_nothing() {
    let desk = desk("unreadable");
    std::fs::write(desk.root.join("ai.json"), b"{ \"trade\": \"on\", \"apps\": ").unwrap();
    let again = Desk::open(desk.root.clone());
    assert!(again.settings.apps.is_empty() && again.settings.trade == Leave::Off);
    assert!(desk.root.join("ai.unreadable").exists());
}

#[test]
fn trading_needs_the_person() {
    let mut desk = desk("trading");
    assert_eq!(desk.may_trade("me").unwrap_err().0, TRADING_OFF);
    desk.settings.trade = Leave::On;
    assert_eq!(desk.may_trade("me").unwrap_err().0, WAITING);
    approve(&mut desk, "me", Leave::On, sol(1));
    assert_eq!(desk.may_trade("me"), Ok(Leave::On));
    assert_eq!(desk.may_trade("my other wallet").unwrap_err().0, OTHER_WALLET);
    desk.settings.running = false;
    assert_eq!(desk.may_trade("me").unwrap_err().0, STOPPED);
}

/// Less than was approved is just saved; more is approved again.
#[test]
fn only_allowing_more_asks_for_the_password() {
    let mut desk = desk("needs");
    let limits = Spend { lamports: 200, orn: 1000 };
    assert!(!desk.needs_person("me", Leave::Off, limits));
    assert!(desk.needs_person("me", Leave::Ask, limits) && desk.needs_person("me", Leave::On, limits));
    approve(&mut desk, "me", Leave::Ask, limits);
    assert!(!desk.needs_person("me", Leave::Ask, limits) && !desk.needs_person("me", Leave::Off, limits));
    assert!(!desk.needs_person("me", Leave::Ask, Spend { lamports: 100, orn: 1000 }));
    assert!(desk.needs_person("me", Leave::Ask, Spend { lamports: 201, orn: 1000 }));
    assert!(desk.needs_person("me", Leave::Ask, Spend { lamports: 200, orn: 1001 }));
    assert!(desk.needs_person("me", Leave::On, limits), "no longer asked each time");
    assert!(desk.needs_person("my other wallet", Leave::Ask, limits));
    approve(&mut desk, "me", Leave::On, limits);
    assert!(!desk.needs_person("me", Leave::Ask, limits));
}

/// Writing a higher limit into the file changes nothing without approval.
#[test]
fn the_file_never_raises_what_was_approved() {
    let mut desk = desk("file");
    approve(&mut desk, "me", Leave::On, Spend { lamports: 200, orn: 1000 });
    desk.settings.limits = Spend { lamports: 9000, orn: 10 };
    assert_eq!(desk.limits(), Spend { lamports: 200, orn: 10 });
}

#[test]
fn orders_fit_the_limit_together() {
    let mut desk = desk("limit");
    approve(&mut desk, "me", Leave::On, Spend { lamports: SOL / 5, orn: 1000 * SOL });
    // 0.15 of 0.2 SOL, set aside before it is placed.
    desk.hold(1, sol(SOL * 15 / 100), None).unwrap();
    let (why, say) = desk.hold(2, sol(SOL * 6 / 100), None).unwrap_err();
    assert_eq!(why, "That would go over your limit of 0.2 SOL in 24 hours.");
    assert!(say.contains("0.2 SOL in 24 hours, of which 0.05 SOL is left"), "{say}");
    // ORN have a limit of their own.
    desk.hold(3, orn(1000 * SOL), None).unwrap();
    assert_eq!(desk.hold(4, orn(1), None).unwrap_err().0, "That would go over your limit of 1,000 ORN in 24 hours.");
    // Placed: it counts once, not both as held and as placed.
    desk.count(1, "a", sol(SOL * 15 / 100), false, 100);
    assert_eq!(desk.held[&1], Spend::default());
    desk.hold(2, sol(SOL * 5 / 100), None).unwrap();
    assert!(desk.hold(5, sol(1), None).is_err());
    // One that came to nothing gives its part back.
    desk.held.remove(&2);
    desk.hold(5, sol(SOL * 5 / 100), None).unwrap();
    // Cancelling spends nothing and always fits.
    desk.hold(6, Spend::default(), None).unwrap();
}

/// However it is timed, no 24 hours ever see more than the limit spent: an
/// order counts while it is open, and for a day once it is over.
#[test]
fn an_order_counts_while_open_and_a_day_after() {
    let mut desk = desk("day");
    desk.count(1, "a", sol(100), false, 0);
    desk.recount(30 * HOUR, |_| Became::Open);
    assert_eq!(desk.used(), sol(100), "still open after a day");
    // Cancelled with 40 of it bought.
    desk.recount(31 * HOUR, |_| Became::Ended(sol(40)));
    assert_eq!(desk.used(), sol(40));
    // Over is over: it is never asked about again.
    desk.recount(54 * HOUR, |_| panic!("asked about an order that is over"));
    assert_eq!(desk.used(), sol(40));
    desk.recount(55 * HOUR, |_| Became::Unknown);
    assert_eq!(desk.used(), sol(0));
    assert!(desk.record.counted.is_empty());
    // Never more than it was placed for, whatever is said of it.
    desk.count(2, "b", sol(100), false, 60 * HOUR);
    desk.recount(60 * HOUR, |_| Became::Ended(sol(500)));
    assert_eq!(desk.used(), sol(100));
    // It counts after a restart too.
    assert_eq!(Desk::open(desk.root.clone()).used(), sol(100));
}

/// Moving an order to a new price counts what is left of it once.
#[test]
fn a_repriced_order_counts_once() {
    let mut desk = desk("reprice");
    approve(&mut desk, "me", Leave::On, Spend { lamports: 0, orn: 100 });
    desk.count(1, "offer-1", orn(100), false, 0);
    assert!(desk.hold(2, orn(60), None).is_err());
    // 40 of it sold, 60 left: only those 60 are free to be placed again.
    let left = ("offer-1".to_string(), orn(60));
    assert!(desk.hold(2, orn(61), Some(&left)).is_err());
    desk.hold(2, orn(60), Some(&left)).unwrap();
    desk.uncount("offer-1", orn(60));
    desk.count(2, "offer-2", orn(60), false, 0);
    desk.held.remove(&2);
    assert_eq!(desk.used(), orn(100));
    assert!(desk.hold(3, orn(1), None).is_err());
    // The person's own order, repriced by an AI: it never counted, so it does now.
    assert!(desk.hold(3, orn(5), Some(&("offer-9".to_string(), orn(5)))).is_err());
}

/// An AI's order that went into the person's own of the same price can't be
/// told apart any more: taking that one down frees nothing.
#[test]
fn an_order_joined_to_the_persons_own_frees_nothing() {
    let mut desk = desk("shared");
    desk.count(1, "offer-1", orn(10), true, 0);
    assert_eq!(desk.freed_by("offer-1", orn(50)), orn(0));
    desk.uncount("offer-1", orn(50));
    assert_eq!(desk.used(), orn(10));
}

#[test]
fn the_log_keeps_the_last_lines() {
    let mut desk = desk("log");
    for n in 0..LOG_KEPT as u64 + 5 {
        desk.note("claude", Act { kind: "cancel".into(), ..Default::default() }, (n % 2 == 0).then(|| STOPPED.into()), n);
    }
    let again = Desk::open(desk.root.clone());
    assert_eq!((again.record.log.len(), again.record.log[0].at), (LOG_KEPT, 5));
    assert!(again.record.log[0].ok && again.record.log[1].why.as_deref() == Some(STOPPED));
}

#[test]
fn another_app_goes_by_the_name_it_gives() {
    let mut desk = desk("name");
    desk.connect("other").unwrap();
    assert_eq!(desk.name("claude"), "Claude");
    assert_eq!(desk.name("other"), "Another app");
    for (client, name) in [("Zed 0.214.3", "Zed"), ("my agent v2", "my agent"), ("Goose", "Goose"), ("  ", "Another app"), ("3.1", "3.1")] {
        desk.settings.apps.get_mut("other").unwrap().client = client.into();
        assert_eq!(desk.name("other"), name, "{client}");
    }
}

#[test]
fn the_same_call_again_never_places_a_second_order() {
    let action = |id, by: &str, asked: &str, done| Action { id, by: by.into(), asked: asked.into(), done };
    let long_ago = Instant::now().checked_sub(SAME * 2);
    let actions = [
        action(1, "claude", "going", None),
        action(2, "claude", "just done", Some((Instant::now(), Ok(json!(1))))),
        action(3, "claude", "failed", Some((Instant::now(), Err("no".into())))),
        action(4, "claude", "done long ago", long_ago.map(|at| (at, Ok(json!(1))))),
    ];
    assert_eq!(already(&actions, "claude", "going"), Some(1));
    assert_eq!(already(&actions, "claude", "just done"), Some(2));
    assert_eq!(already(&actions, "claude", "failed"), None, "it did nothing, so it may be tried again");
    if long_ago.is_some() {
        assert_eq!(already(&actions, "claude", "done long ago"), None);
    }
    assert_eq!(already(&actions, "claude", "something else"), None);
    assert_eq!(already(&actions, "codex", "going"), None, "another app's");
}

/// Questions, and a change's outcome, wait for each other. One test, as
/// they are kept once for the whole wallet.
#[test]
fn a_change_waits_for_the_person_and_tells_only_its_own_app() {
    lock(&ACTIONS).push(Action { id: 9001, by: "claude".into(), asked: "x".into(), done: None });
    let going = outcome("claude", 9001, Duration::ZERO).unwrap();
    assert_eq!((going["status"].as_str(), going["action"].as_u64()), (Some("working"), Some(9001)));
    assert!(going["what_now"].as_str().unwrap().starts_with("Still going."));
    assert!(busy());
    let (reply, answer) = mpsc::sync_channel(1);
    lock(&QUESTIONS).insert(9002, Question { action: 9001, by: "claude".into(), app: "Claude".into(), act: Act { kind: "cancel".into(), ..Default::default() }, reply });
    assert!(outcome("claude", 9001, Duration::ZERO).unwrap()["what_now"].as_str().unwrap().contains("say yes in Orien Wallet"));
    assert_eq!(next_question(0, Duration::ZERO).map(|asked| (asked.id, asked.app)), Some((9002, "Claude".into())));
    assert!(next_question(9002, Duration::ZERO).is_none(), "it was shown already");
    assert_eq!(ai_open(), [9002]);
    ai_answer(9002, true);
    ai_answer(9002, false);
    assert_eq!(answer.recv(), Ok(true), "the first answer counts");
    assert!(ai_open().is_empty());

    assert!(outcome("codex", 9001, Duration::ZERO).is_err(), "another app's action");
    let waiting = std::thread::spawn(|| outcome("claude", 9001, Duration::from_secs(20)));
    std::thread::sleep(Duration::from_millis(50));
    finish(9001, Ok(json!({"id":"offer-7"})));
    assert_eq!(waiting.join().unwrap().unwrap()["id"], "offer-7");
    assert!(!busy());

    // Stop, or a lock: whoever waits for an answer is let go.
    let (reply, answer) = mpsc::sync_channel(1);
    lock(&QUESTIONS).insert(9003, Question { action: 9001, by: "claude".into(), app: "Claude".into(), act: Act::default(), reply });
    let before = STOPS.load(Ordering::Acquire);
    end_all();
    assert_eq!(answer.recv_timeout(ANSWER), Err(mpsc::RecvTimeoutError::Disconnected));
    assert_eq!(STOPS.load(Ordering::Acquire), before + 1);
    lock(&ACTIONS).retain(|action| action.id != 9001);
}

/// Each reason the person reads has its own words for the AI, where theirs
/// wouldn't tell it what to do.
#[test]
fn the_ai_is_told_what_to_do() {
    for why in [SAID_NO, NO_ANSWER, STOPPED, TRADING_OFF, WAITING, OTHER_WALLET, CLOSED, "signed-out", "locked"] {
        assert_ne!(told(why.into()), why);
    }
    assert_eq!(told("Order not placed.".into()), "Order not placed.");
}
