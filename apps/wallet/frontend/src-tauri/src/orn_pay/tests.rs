use super::*;

fn request() -> Value {
    json!({ "to": "AB".repeat(32), "amount": "12.5", "memo": "Season pass", "currency": "ORN", "order": "order-1182" })
}

#[test]
fn only_an_exact_amount_to_an_orien_address_is_asked() {
    let asked = Asked::read(&request()).unwrap();
    assert_eq!((asked.to.to_string(), asked.units, asked.item.as_str(), asked.order.as_str()), ("ab".repeat(32), 12_500_000_000, "Season pass", "order-1182"));
    assert!(!asked.signs_in());
    let with = |name: &str, value: Value| {
        let mut asked = request();
        asked[name] = value;
        Asked::read(&asked)
    };
    assert_eq!(with("amount", json!("0.000000001")).unwrap().units, 1);
    for amount in [json!("0"), json!("0.0000000001"), json!("-5"), json!("+5"), json!("1,000"), json!(" 5"), json!(""), json!(".5"), json!("1e3"), json!("1.2.3"), json!("99999999999999999999"), json!(5), Value::Null] {
        assert!(with("amount", amount.clone()).is_err(), "{amount}");
    }
    for to in [json!("ab"), json!("zz".repeat(32)), json!(format!(" {}", "a".repeat(63))), json!(5), Value::Null] {
        assert!(with("to", to.clone()).is_err(), "{to}");
    }
    // Everything it says is shown on one line.
    assert_eq!(with("memo", json!("two\nlines\t here ")).unwrap().item, "two lines here");
    assert_eq!(with("memo", Value::Null).unwrap().item, "");
    assert!(with("memo", json!("x".repeat(121))).is_err());
    assert!(with("order", json!("x".repeat(121))).is_err());
    assert!(with("order", json!("a\nb")).is_err());
}

/// A receipt is only ever for the payment just made: an app can't have one
/// signed for another by calling it a sign-in.
#[test]
fn a_sign_in_never_signs_a_receipt() {
    let with = |nonce: Value| {
        let mut asked = request();
        asked["nonce"] = nonce;
        Asked::read(&asked)
    };
    assert!(with(json!("from-the-server")).unwrap().signs_in());
    for nonce in [json!("orien-pay/1 41 order-1182"), json!(""), json!("a\nb"), json!("x".repeat(201)), json!(5)] {
        assert!(with(nonce.clone()).is_err(), "{nonce}");
    }
}

#[test]
fn an_app_is_told_why_but_never_a_figure_or_a_path() {
    assert_eq!(for_app("Payment approval cancelled."), SAID_NO);
    let wrong = "Could not unlock this wallet. Check your password.";
    assert_eq!(for_app(wrong), wrong);
    for private in ["not enough funds: this wallet has 3.5 ORN", "Not enough funds", "could not open /home/maya/wallet", "C:\\Users\\maya", ""] {
        assert_eq!(for_app(private), NOT_DONE, "{private}");
    }
}

#[test]
fn a_receipt_is_tried_again_only_when_nobody_answered() {
    let tried = |answers: Vec<Heard>| {
        let mut left = answers.into_iter();
        let mut sent = 0;
        (keep_receipt(|| { sent += 1; left.next().unwrap_or(Heard::Nothing) }, Duration::ZERO), sent)
    };
    assert_eq!(tried(vec![Heard::Yes(json!({}))]), (true, 1));
    assert_eq!(tried(vec![Heard::Nothing, Heard::Yes(json!({}))]), (true, 2));
    assert_eq!(tried(vec![Heard::No("this payment already has a receipt".into())]), (false, 1));
    assert_eq!(tried(vec![]), (false, 3));
}

#[test]
fn an_app_gets_plain_numbers_and_the_payments_own_name() {
    let sent = json!({ "to": "ab", "amount": "1,250.5", "fee": "0.12505", "total": "1,250.62505" });
    let paid = told(&sent, "cd", Some(41), "order-1182", true, None);
    assert_eq!(paid, json!({ "currency": "ORN", "from": "cd", "to": "ab", "amount": "1250.5", "fee": "0.12505", "seq": 41, "order": "order-1182", "receipt": true }));
    let paid = told(&sent, "cd", Some(41), "", false, Some(json!({ "address": "cd", "proof": "p" })));
    assert_eq!((paid["address"].as_str(), paid["proof"].as_str(), paid["receipt"].as_bool()), (Some("cd"), Some("p"), Some(false)));
}
