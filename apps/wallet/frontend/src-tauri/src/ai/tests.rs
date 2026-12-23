use super::*;

fn desk(name: &str) -> Desk {
    let root = std::env::temp_dir().join(format!("orien-ai-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    Desk::open(root)
}

fn opened(desk: &mut Desk, owner: &str) {
    desk.approval = Some(Approval { owner: owner.into(), password: None });
    desk.settings.trading = true;
}

fn key(desk: &Desk, id: &str) -> String {
    std::fs::read_to_string(desk.key_file(id)).unwrap()
}

/// What an AI can do is what is listed here, and nothing else.
#[test]
fn the_tools_are_these_and_nothing_more() {
    let tools = tools();
    let of = |needs: Need| tools.iter().filter(|tool| tool.needs == needs).map(|tool| tool.name).collect::<Vec<_>>();
    assert_eq!(of(Need::Look), ["wallet_status", "market", "my_orders", "my_trades", "check_action"]);
    assert_eq!(of(Need::Trade), ["place_order", "trade_now", "reprice_order", "cancel_order"]);
    assert_eq!(of(Need::Community), ["community_feed", "community_post", "community_pictures", "community_search", "community_notices", "my_community_profile", "my_videos"]);
    assert_eq!(of(Need::Post), ["post_to_community", "reply_to_post", "react_to_post", "repost", "delete_my_post", "upload_video", "edit_video"]);
    assert_eq!(of(Need::Several), [LIST]);
    let list = tools.iter().find(|tool| tool.name == LIST).unwrap();
    assert_eq!(list.input["properties"]["changes"]["items"]["properties"]["tool"]["enum"], json!([of(Need::Trade), of(Need::Post)].concat()));
    for tool in &tools {
        assert_eq!(tool.input["type"], "object", "{}", tool.name);
        assert_eq!(tool.input["additionalProperties"], false, "{}", tool.name);
        for key in tool.input["required"].as_array().into_iter().flatten() {
            assert!(tool.input["properties"][key.as_str().unwrap()].is_object(), "{} {key}", tool.name);
        }
    }
}

/// A list is given back whole when one of its changes can't be read.
#[test]
fn a_list_is_read_before_anything_is_done() {
    let tools = tools();
    let list = tools.iter().find(|tool| tool.name == LIST).unwrap();
    let read = |changes: Value| steps(list, &json!({ "changes": changes })).map(|steps| steps.iter().map(|step| step.tool).collect::<Vec<_>>());
    let cancel = |id: &str| json!({ "tool": "cancel_order", "arguments": { "id": id } });
    let reply = json!({ "tool": "reply_to_post", "arguments": { "post": 7, "text": "Hi" } });
    assert_eq!(read(json!([cancel("a"), reply, cancel("b")])), Ok(vec!["cancel_order", "reply_to_post", "cancel_order"]));
    assert_eq!(read(json!([cancel("a"), { "tool": "cancel_order" }])).unwrap_err(), "Nothing in the list was done. Change 2 isn't possible: cancel_order needs \"id\".");
    assert!(read(json!([cancel("a"), cancel("a")])).unwrap_err().contains("Change 2 isn't possible: an earlier change is about the same order"));
    // Not one that only reads, nor a list in a list.
    for tool in ["my_orders", LIST, "send_coins", "check_action"] {
        assert!(read(json!([{ "tool": tool, "arguments": {} }])).unwrap_err().contains("isn't one that makes a change"), "{tool}");
    }
    assert!(read(json!([])).is_err() && read(json!("all")).is_err() && read(json!(vec![reply.clone(); LIST_MOST + 1])).is_err());
    assert!(read(json!(vec![reply; LIST_MOST])).is_ok());
    let one = tools.iter().find(|tool| tool.name == "place_order").unwrap();
    assert_eq!(steps(one, &json!({})).unwrap().len(), 1);
}

#[test]
fn only_what_costs_nothing_goes_without_a_yes() {
    let without: Vec<_> = ["buy_order", "sell_order", "buy_now", "sell_now", "cancel", "reprice", "post", "reply", "quote", "react", "repost", "delete_post", "upload_video", "edit_video", ""]
        .into_iter()
        .filter(|kind| !needs_yes(&Act { kind: (*kind).into(), ..Default::default() }))
        .collect();
    assert_eq!(without, ["cancel", "react"]);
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
    opened(&mut desk, "me");
    desk.settings.community = true;
    desk.save_settings().unwrap();
    let again = Desk::open(desk.root.clone());
    assert!(again.knows("claude", &second) && again.approval.is_none());
    assert!(again.settings.trading && again.settings.community);
    // The last one gone: everything is off for whoever comes next.
    desk.connect("codex").unwrap();
    desk.disconnect("claude").unwrap();
    assert!(!desk.knows("claude", &second) && !desk.key_file("claude").exists());
    assert!(desk.approval.is_some());
    desk.disconnect("codex").unwrap();
    assert!(desk.approval.is_none() && !desk.settings.trading && !desk.settings.community);
}

/// Nothing is allowed by a settings file that can't be read.
#[test]
fn an_unreadable_file_allows_nothing() {
    let desk = desk("unreadable");
    std::fs::write(desk.root.join("ai.json"), b"{ \"trading\": true, \"apps\": ").unwrap();
    let again = Desk::open(desk.root.clone());
    assert!(again.settings.apps.is_empty() && !again.settings.trading && !again.settings.community);
    assert!(desk.root.join("ai.unreadable").exists());
}

#[test]
fn trading_and_community_are_each_off_until_switched_on() {
    let mut desk = desk("may");
    let all = [Need::Look, Need::Trade, Need::Community, Need::Post];
    let may = |desk: &Desk| all.map(|need| desk.may(need).err().map(|(why, _)| why));
    assert_eq!(may(&desk), [None, Some(TRADING_OFF), Some(COMMUNITY_OFF), Some(COMMUNITY_OFF)]);
    desk.settings.trading = true;
    assert_eq!(may(&desk), [None, None, Some(COMMUNITY_OFF), Some(COMMUNITY_OFF)]);
    (desk.settings.trading, desk.settings.community) = (false, true);
    assert_eq!(may(&desk), [None, Some(TRADING_OFF), None, None]);
    desk.settings.running = false;
    assert_eq!(may(&desk), [Some(STOPPED); 4]);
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
    let action = |id, by: &str, asked: &str, done| Action { id, by: by.into(), asked: asked.into(), in_line: false, done };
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
    lock(&ACTIONS).push(Action { id: 9001, by: "claude".into(), asked: "x".into(), in_line: false, done: None });
    let going = outcome("claude", 9001, Duration::ZERO).unwrap();
    assert_eq!((going["status"].as_str(), going["action"].as_u64()), (Some("working"), Some(9001)));
    assert!(going["what_now"].as_str().unwrap().starts_with("Still going."));
    assert!(busy());
    let (reply, answer) = mpsc::sync_channel(1);
    lock(&QUESTIONS).insert(9002, Question { action: 9001, by: "claude".into(), app: "Claude".into(), wallet: None, acts: vec![Act { kind: "reply".into(), ..Default::default() }; 3], reply });
    assert!(outcome("claude", 9001, Duration::ZERO).unwrap()["what_now"].as_str().unwrap().contains("say yes in Orien Wallet"));
    assert_eq!(next_question(0, Duration::ZERO).map(|asked| (asked.id, asked.app)), Some((9002, "Claude".into())));
    assert!(next_question(9002, Duration::ZERO).is_none(), "it was shown already");
    assert_eq!(ai_open(), [9002]);
    ai_answer(9002, true, vec![1], BTreeMap::from([("2".to_string(), "Hello".to_string())]));
    ai_answer(9002, false, vec![], BTreeMap::new());
    assert_eq!(answer.recv(), Ok(Some(Yes { skip: [1].into(), words: [(2, "Hello".to_string())].into() })), "the first answer counts");
    assert!(ai_open().is_empty());

    assert!(outcome("codex", 9001, Duration::ZERO).is_err(), "another app's action");
    let waiting = std::thread::spawn(|| outcome("claude", 9001, Duration::from_secs(20)));
    std::thread::sleep(Duration::from_millis(50));
    finish(9001, Ok(json!({"id":"offer-7"})));
    assert_eq!(waiting.join().unwrap().unwrap()["id"], "offer-7");
    assert!(!busy());

    // A no, and a yes to nothing at all.
    for (allow, skip) in [(false, vec![]), (true, vec![0, 1])] {
        let (reply, answer) = mpsc::sync_channel(1);
        lock(&QUESTIONS).insert(9004, Question { action: 9001, by: "claude".into(), app: "Claude".into(), wallet: None, acts: vec![Act::default(); 2], reply });
        ai_answer(9004, allow, skip, BTreeMap::new());
        assert_eq!(answer.recv(), Ok(None));
    }

    // Stop, or a lock: whoever waits for an answer is let go.
    let (reply, answer) = mpsc::sync_channel(1);
    lock(&QUESTIONS).insert(9003, Question { action: 9001, by: "claude".into(), app: "Claude".into(), wallet: None, acts: vec![Act::default()], reply });
    let before = STOPS.load(Ordering::Acquire);
    end_all();
    assert_eq!(answer.recv_timeout(ANSWER), Err(mpsc::RecvTimeoutError::Disconnected));
    assert_eq!(STOPS.load(Ordering::Acquire), before + 1);
    lock(&ACTIONS).retain(|action| action.id != 9001);
}

/// However many reactions come at the same moment, all are taken, and go out
/// one after another in the order they were asked for.
#[test]
fn reactions_wait_in_line_and_none_is_turned_away() {
    let action = |id, in_line| Action { id, by: "line".into(), asked: id.to_string(), in_line, done: None };
    let mut going: Vec<Action> = (0..AT_ONCE as u64).map(|id| action(id, false)).collect();
    assert!(full(&going, false).is_some());
    assert_eq!(full(&going, true), None, "other changes don't hold them up");
    going = (0..social::REACTIONS_A_DAY as u64).map(|id| action(id, true)).collect();
    assert!(full(&going, true).is_some());
    assert_eq!(full(&going[1..], true), None);
    assert_eq!(full(&going, false), None, "nor they other changes");

    let ids = 8001..8031;
    lock(&ACTIONS).extend(ids.clone().map(|id| action(id, true)));
    let (went, order) = mpsc::channel();
    for id in ids.clone().rev() {
        let went = went.clone();
        std::thread::spawn(move || {
            wait_in_line(id);
            went.send(id).unwrap();
            finish(id, Ok(json!(id)));
        });
    }
    let order: Vec<u64> = ids.clone().map(|_| order.recv_timeout(Duration::from_secs(20)).unwrap()).collect();
    assert_eq!(order, ids.clone().collect::<Vec<_>>());
    lock(&ACTIONS).retain(|action| action.by != "line");
}

/// Each reason the person reads has its own words for the AI, where theirs
/// wouldn't tell it what to do.
#[test]
fn the_ai_is_told_what_to_do() {
    for why in [SAID_NO, NO_ANSWER, TAKEN_OUT, STOPPED, TRADING_OFF, COMMUNITY_OFF, OTHER_WALLET, CLOSED, "signed-out", "locked"] {
        assert_ne!(told(why.into()), why);
    }
    assert_eq!(told("Order not placed.".into()), "Order not placed.");
}

/// From the person's yes on, each change they allowed says where it is, until
/// all came to something; a fault leaves none hanging.
#[test]
fn what_was_allowed_says_how_far_it_is() {
    let ready = |kind: &str, not| Ready {
        needs: Need::Trade,
        plan: Plan { act: Act { kind: kind.into(), ..Default::default() }, takes: Coins::default(), frees: Coins::default(), run: Box::new(|_, _| Ok(Value::Null)) },
        not,
    };
    let list = [ready("sell_order", None), ready("react", None), ready("buy_order", Some(TAKEN_OUT)), ready("buy_order", None), ready("buy_order", None), ready("cancel", None)];
    let (places, parts) = parts_of(&list);
    assert_eq!(places, BTreeMap::from([(0, 0), (3, 1), (4, 2), (5, 3)]), "neither reactions nor what was taken out");

    lock(&PROGRESS).push(Progress { id: 9101, app: "Codex".into(), root: PathBuf::new(), owner: String::new(), parts, ended: None });
    let states = |up: &str| {
        let all = lock(&PROGRESS);
        let seen = shown(all.iter().find(|one| one.id == 9101).unwrap(), |order| order == up);
        seen["parts"].as_array().unwrap().iter().map(|part| (part["state"].as_str().unwrap().to_string(), part["why"].as_str().map(str::to_string))).collect::<Vec<_>>()
    };
    let is = |state: &str| (state.to_string(), None);
    assert_eq!(states(""), vec![is("waiting"); 4]);
    progress(9101, |all| all.parts[0].now = Now::Done(Some("offer-7".into())));
    progress(9101, |all| all.parts[1].now = Now::Done(Some("ab12".into())));
    progress(9101, |all| all.parts[2].now = Now::Doing);
    assert_eq!(states("ab12"), [is("done"), is("listing"), is("doing"), is("waiting")]);
    assert_eq!(states("")[1], is("done"), "it is on the order book now");
    let why = exchange::NO_SOLANA.to_string();
    progress(9101, |all| all.parts[2].now = Now::Not(why.clone()));
    finish(9101, Ok(Value::Null));
    assert_eq!(states("")[2..], [("not".to_string(), Some(why)), ("not".to_string(), Some("Something went wrong.".to_string()))]);
    lock(&PROGRESS).retain(|one| one.id != 9101);
}
