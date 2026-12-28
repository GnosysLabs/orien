use super::*;

fn request() -> Value {
    json!({ "currency": "RAYS", "amount": "25", "memo": "50 gems", "order": "order-1182" })
}

#[test]
fn only_a_whole_number_of_rays_for_a_named_thing_is_asked() {
    assert_eq!(Asked::read(&request()).unwrap(), Asked { rays: 25, item: "50 gems".into(), order: "order-1182".into() });
    let with = |name: &str, value: Value| {
        let mut asked = request();
        asked[name] = value;
        Asked::read(&asked)
    };
    assert_eq!(with("amount", json!("1000")).unwrap().rays, 1000);
    assert_eq!(with("order", Value::Null).unwrap().order, "");
    for amount in [json!("0"), json!("1001"), json!("9999"), json!("2.5"), json!("-5"), json!("+5"), json!("007"), json!(" 5"), json!(""), json!("1e3"), json!(25), Value::Null] {
        assert!(with("amount", amount.clone()).is_err(), "{amount}");
    }
    for memo in [json!(""), json!("  "), json!("two\nlines"), json!("x".repeat(121)), json!(5), Value::Null] {
        assert!(with("memo", memo.clone()).is_err(), "{memo}");
    }
    assert!(with("order", json!("x".repeat(121))).is_err());
    assert!(with("order", json!("a\u{0}b")).is_err());
    assert!(with("to", json!("a".repeat(64))).is_err());
    assert!(with("nonce", json!("abc")).is_err());
}

fn offered(balance: f64, left: i64, test: bool) -> Value {
    json!({ "app": { "id": "game", "name": "Game" }, "developer": { "name": "Ada", "picture": null }, "balance": balance,
            "test": test, "reason": null, "most": 1000, "left_today": left, "payments": [] })
}

#[test]
fn what_the_person_cant_pay_is_known_before_they_are_asked() {
    let short = |balance, left, test| read_quote(&offered(balance, left, test), 25).unwrap().short;
    assert_eq!(short(25.0, 25, false), None);
    assert_eq!(short(24.75, 2000, false), Some(Short::Rays));
    assert_eq!(short(500.0, 24, false), Some(Short::Today));
    // Nothing moves in a test.
    assert_eq!(short(0.0, 0, true), None);

    let mut refused = offered(500.0, 2000, false);
    refused["reason"] = json!("You can't pay right now: verify a wallet to earn Rays.");
    assert_eq!(read_quote(&refused, 25).err().unwrap(), "You can't pay right now: verify a wallet to earn Rays.");
    let mut nobody = offered(500.0, 2000, false);
    nobody["developer"] = Value::Null;
    assert!(read_quote(&nobody, 25).is_err());
    nobody["test"] = json!(true);
    assert!(read_quote(&nobody, 25).is_ok());
    assert!(read_quote(&json!({}), 25).is_err());
}

fn shown(app: &str, short: Option<Short>) -> Shown {
    Shown {
        id: 0,
        app: AppShown { name: app.into(), icon: None },
        item: "50 gems".into(),
        short,
        pays: Pays::Rays { rays: 25, developer: json!({ "name": "Ada", "picture": null }), balance: 90.0, test: false },
    }
}

/// The id of `app`'s question, once it is up. Other tests ask at the same time.
fn waiting(app: &str) -> u64 {
    loop {
        if let Some((id, _)) = lock(&QUESTIONS).iter().find(|(_, question)| question.shown.app.name == app) {
            return *id;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

const LONG: Duration = Duration::from_secs(30);

#[test]
fn only_the_windows_yes_to_that_question_pays() {
    let asker = std::thread::spawn(|| ask(shown("yes", None), LONG, || true));
    let id = waiting("yes");
    assert_eq!(next_question(id - 1, Duration::ZERO).unwrap().id, id);
    rays_answer(id + 10_000, true);
    assert!(rays_open().contains(&id));
    rays_answer(id, true);
    assert_eq!(asker.join().unwrap(), Ok(true));
    // Gone: a second answer reaches nobody.
    assert!(!rays_open().contains(&id));
    rays_answer(id, true);

    let asker = std::thread::spawn(|| ask(shown("no", None), LONG, || true));
    rays_answer(waiting("no"), false);
    assert_eq!(asker.join().unwrap(), Ok(false));

    // A yes to what can't be paid is a no.
    let asker = std::thread::spawn(|| ask(shown("short", Some(Short::Rays)), LONG, || true));
    rays_answer(waiting("short"), true);
    assert_eq!(asker.join().unwrap(), Ok(false));
}

/// The window says it's paying until the ORN is there, and a second press pays nothing.
#[test]
fn orn_said_yes_to_stays_until_it_is_settled() {
    let orn = |app: &str| Shown {
        pays: Pays::Orn(crate::orn_pay::OrnShown {
            amount: "12.5".into(),
            fee: "0.00125".into(),
            total: "12.50125".into(),
            to: "ab".repeat(32),
            name: None,
            wallet: "Main".into(),
            missing: None,
            signs_in: false,
            dev: false,
        }),
        ..shown(app, None)
    };
    let put = Put::new(orn("orn"));
    let id = waiting("orn");
    rays_answer(id, true);
    assert_eq!(put.wait(LONG, || true), Ok(true));
    rays_answer(id, true);
    assert!(rays_open().contains(&id));
    drop(put);
    assert!(!rays_open().contains(&id));

    let put = Put::new(orn("orn no"));
    let id = waiting("orn no");
    rays_answer(id, false);
    assert!(!rays_open().contains(&id));
    assert_eq!(put.wait(LONG, || true), Ok(false));

    // The names the window reads.
    let seen = serde_json::to_value(orn("names")).unwrap();
    assert_eq!((seen["kind"].as_str(), seen["amount"].as_str(), seen["signsIn"].as_bool()), (Some("orn"), Some("12.5"), Some(false)));
    let seen = serde_json::to_value(shown("names", Some(Short::Rays))).unwrap();
    assert_eq!((seen["kind"].as_str(), seen["rays"].as_u64(), seen["short"].as_str()), (Some("rays"), Some(25), Some("rays")));
}

#[test]
fn a_question_goes_away_with_its_app_or_its_time() {
    static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
    let asker = std::thread::spawn(|| ask(shown("closed", None), LONG, || OPEN.load(Ordering::Relaxed)));
    let id = waiting("closed");
    OPEN.store(false, Ordering::Relaxed);
    assert_eq!(asker.join().unwrap(), Err(ENDED));
    assert!(!rays_open().contains(&id));

    // Pressed just as the app closed: nothing is paid.
    static STILL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
    let asker = std::thread::spawn(|| ask(shown("late", None), LONG, || STILL.load(Ordering::Relaxed)));
    let id = waiting("late");
    STILL.store(false, Ordering::Relaxed);
    rays_answer(id, true);
    assert_eq!(asker.join().unwrap(), Err(ENDED));

    assert_eq!(ask(shown("slow", None), Duration::ZERO, || true), Err(NO_ANSWER));
}

#[test]
fn an_app_asks_one_thing_at_a_time() {
    let turn = Turn::take("miniapp-one").unwrap();
    assert_eq!(Turn::take("miniapp-one").err().unwrap(), ALREADY);
    assert!(Turn::take("miniapp-two").is_ok());
    drop(turn);
    assert!(Turn::take("miniapp-one").is_ok());
}

fn charged(answers: Vec<Heard>) -> (Result<Value, &'static str>, usize) {
    let mut left = answers.into_iter();
    let mut sent = 0;
    let end = charge(|| { sent += 1; left.next().unwrap_or(Heard::Nothing) }, 25, Duration::ZERO);
    (end, sent)
}

#[test]
fn a_lost_answer_is_asked_about_again_and_never_called_unpaid() {
    let receipt = || json!({ "id": "abc", "app": "game", "rays": 25, "item": "50 gems", "order": "order-1182", "test": false, "at": 1_800_000_000 });
    let yes = || Heard::Yes(receipt());
    assert_eq!(charged(vec![yes()]), (Ok(receipt()), 1));
    assert_eq!(charged(vec![Heard::Nothing, Heard::Nothing, yes()]), (Ok(receipt()), 3));
    assert_eq!(charged(vec![]), (Err(UNSURE), 4));
    assert_eq!(charged(vec![Heard::SignedOut]), (Err(SIGN_IN), 1));
    assert_eq!(charged(vec![Heard::Nothing, Heard::SignedOut]), (Err(UNSURE), 2));
    // The Market's words may give a balance away: the app gets ours.
    assert_eq!(charged(vec![Heard::No("You need 12 more Rays for this.".into())]), (Err(NOT_DONE), 1));
    // Not this payment's receipt.
    assert_eq!(charged(vec![Heard::Yes(json!({ "id": "abc", "rays": 5 }))]).0, Err(UNSURE));
}

#[test]
fn the_markets_answers_are_told_apart() {
    let answer = |status, body: &str| ureq::Response::new(status, "x", body).unwrap();
    let failed = |status, body: &str| Err(ureq::Error::Status(status, answer(status, body)));
    assert_eq!(hear(Ok(answer(200, r#"{"id":"a"}"#))), Heard::Yes(json!({ "id": "a" })));
    assert_eq!(hear(Ok(answer(200, "<html>"))), Heard::Nothing);
    assert_eq!(hear(failed(400, r#"{"error":"no such app"}"#)), Heard::No("no such app".into()));
    assert_eq!(hear(failed(401, "{}")), Heard::SignedOut);
    for status in [429, 500, 502, 503] {
        assert_eq!(hear(failed(status, "{}")), Heard::Nothing);
    }
}

#[test]
fn past_payments_say_only_what_was_paid() {
    let mut quote = offered(77.5, 2000, false);
    quote["payments"] = json!([{ "id": "b", "app": "game", "rays": 40, "item": "A hat", "order": "", "test": true, "at": 9 }]);
    assert_eq!(listed(&quote), json!({ "payments": [{ "id": "b", "amount": "40", "memo": "A hat", "order": "", "test": true, "at": 9 }] }));
    assert_eq!(plain("one\ntwo"), "onetwo");
    assert!(!plain("  ").trim().is_empty());
}
