//! https://developers.cloudflare.com/email-service/api/send-emails/rest-api/
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::Duration;

/// Market's own attempts since startup. These are neither account quotas nor
/// final delivery receipts. Never store recipients or provider response text.
#[derive(Clone, Default, Serialize)]
pub(crate) struct CloudflareUsage {
    accepted: u64,
    rejected: u64,
    failed: u64,
    pub(crate) problem: Option<String>,
}

pub(super) struct Client {
    url: String,
    token: String,
    usage: Mutex<CloudflareUsage>,
    post: fn(&str, &str, &Value) -> Result<(u16, Value)>,
}

/// Keep the existing --from syntax and split out the display name for Cloudflare.
pub(super) fn sender(from: &str) -> Result<Value> {
    let from = from.trim();
    let (name, address) = match from.strip_suffix('>').and_then(|s| s.rsplit_once('<')) {
        Some((name, address)) => (name.trim().trim_matches('"'), address.trim()),
        None => ("", from),
    };
    ensure!(
        !from.chars().any(char::is_control) && !address.contains(['<', '>'])
            && address.is_ascii() && crate::store::email(address).is_ok(),
        "invalid Cloudflare sender in --from"
    );
    Ok(if name.is_empty() { json!(address) } else { json!({ "name": name, "address": address }) })
}

impl Client {
    pub(super) fn new(account: &str, token: String) -> Result<Self> {
        ensure!(account.len() == 32 && account.bytes().all(|b| b.is_ascii_hexdigit()), "invalid Cloudflare account ID");
        ensure!(!token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()), "invalid Cloudflare token file");
        Ok(Self {
            url: format!("https://api.cloudflare.com/client/v4/accounts/{account}/email/sending/send"),
            token,
            usage: Mutex::default(),
            post,
        })
    }

    pub(super) fn usage(&self) -> CloudflareUsage {
        self.usage.lock().unwrap().clone()
    }

    pub(super) fn send(&self, to: &str, body: &Value) -> Result<()> {
        let outcome = (self.post)(&self.url, &self.token, body)
            .and_then(|(status, answer)| accepted(status, answer, to));
        let mut usage = self.usage.lock().unwrap();
        match outcome {
            Ok(true) => {
                usage.accepted += 1;
                usage.problem = None;
                Ok(())
            }
            Ok(false) => {
                usage.rejected += 1;
                bail!("Cloudflare rejected the email or recipient")
            }
            Err(error) => {
                usage.failed += 1;
                usage.problem = Some(error.to_string());
                Err(error)
            }
        }
    }
}

fn post(url: &str, token: &str, body: &Value) -> Result<(u16, Value)> {
    let mut response = ureq::post(url)
        .header("Authorization", &format!("Bearer {token}"))
        .config()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .build()
        .send_json(body)
        .map_err(|_| anyhow::anyhow!("Cloudflare Email Sending request failed"))?;
    let status = response.status().as_u16();
    let answer = response.body_mut().with_config().limit(64 * 1024).read_json().unwrap_or(Value::Null);
    Ok((status, answer))
}

#[derive(Deserialize)]
struct Delivery {
    delivered: Vec<String>,
    queued: Vec<String>,
    permanent_bounces: Vec<String>,
    #[serde(default)]
    suppressed_recipients: Vec<String>,
}

/// Ok(false) is a message-specific rejection, not a service outage. This
/// mailer always sends to one recipient. HTTP 200 alone is insufficient.
fn accepted(status: u16, answer: Value, to: &str) -> Result<bool> {
    let code = answer["errors"][0]["code"].as_u64();
    if status == 400 && matches!(code, Some(10202 | 10205)) {
        return Ok(false);
    }
    if status != 200 || answer["success"] != true || !answer["errors"].as_array().is_some_and(Vec::is_empty) {
        let detail = code.map_or(String::new(), |c| format!(", code {c}"));
        bail!("Cloudflare Email Sending failed (HTTP {status}{detail})");
    }
    let result = Delivery::deserialize(&answer["result"])
        .map_err(|_| anyhow::anyhow!("Invalid Cloudflare Email Sending result"))?;
    if !result.permanent_bounces.is_empty() || !result.suppressed_recipients.is_empty() {
        return Ok(false);
    }
    ensure!(
        result.delivered.iter().chain(&result.queued).any(|address| address.eq_ignore_ascii_case(to)),
        "Cloudflare did not confirm acceptance for the recipient"
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::{CONTACT, Mailer, Transport};

    const ACCOUNT: &str = "0123456789abcdef0123456789abcdef";
    const TO: &str = "recipient@example.invalid";

    fn offline(post: fn(&str, &str, &Value) -> Result<(u16, Value)>) -> Mailer {
        let mut mailer = Mailer::cloudflare(ACCOUNT, "synthetic".into(), "Example <sender@example.invalid>").unwrap();
        let Some(Transport::Cloudflare(client)) = &mut mailer.transport else { panic!() };
        client.post = post;
        mailer
    }

    fn queued(to: &str) -> Value {
        json!({"success":true, "errors":[], "result":{
            "message_id":"test", "queued":[to], "delivered":[], "permanent_bounces":[], "suppressed_recipients":[]
        }})
    }

    #[test]
    fn sender_and_configuration_are_checked_before_sending() {
        assert_eq!(sender(TO).unwrap(), json!(TO));
        assert!(sender("Example <bad").is_err());
        assert!(sender("Name\nBcc: other <sender@example.invalid>").is_err());
        assert!(Client::new("../other", "synthetic".into()).is_err());
        assert!(Client::new(ACCOUNT, "bad\ntoken".into()).is_err());
    }

    #[test]
    fn all_templates_share_the_sender_and_only_contact_sets_reply_to() {
        let mailer = offline(|url, token, body| {
            assert_eq!(url, format!("https://api.cloudflare.com/client/v4/accounts/{ACCOUNT}/email/sending/send"));
            assert_eq!(token, "synthetic");
            assert_eq!(body["from"], json!({"name":"Example","address":"sender@example.invalid"}));
            for field in ["subject", "text", "html"] {
                assert!(!body[field].as_str().unwrap().is_empty());
            }
            let to = body["to"][0].as_str().unwrap();
            if to == CONTACT {
                assert_eq!(body["reply_to"], TO);
                assert!(body["html"].as_str().unwrap().contains("&lt;sample&gt;"));
            } else {
                assert_eq!(body["to"], json!([TO]));
                assert!(body.get("reply_to").is_none());
            }
            Ok((200, queued(to)))
        });
        mailer.send_contact("Tester", "", TO, "Hello <sample>").unwrap();
        mailer.send_code(TO, "123456").unwrap();
        let origin = "https://example.invalid";
        let notice = crate::messages::Notice {
            to_email: TO.into(), from_name: "Tester".into(), listing_title: Some("Test".into()), conversation: 1,
        };
        mailer.send_notice(&notice, origin).unwrap();
        mailer.send_swap_taken(TO, "Tester", origin).unwrap();
        mailer.send_swap_accepted(TO, "Tester", "1 BTC", origin).unwrap();
        assert_eq!(mailer.cloudflare_usage().unwrap().accepted, 5);
        assert!(mailer.resend_usage().is_none());
        assert!(Mailer::resend("synthetic".into(), TO).cloudflare_usage().is_none());
    }

    #[test]
    fn require_a_positive_result_for_the_intended_recipient() {
        let mut answer = queued(TO);
        answer["result"]["queued"] = json!([]);
        assert!(accepted(200, answer.clone(), TO).is_err());
        answer["result"]["delivered"] = json!([TO]);
        assert!(accepted(200, answer.clone(), TO).unwrap());
        for field in ["suppressed_recipients", "permanent_bounces"] {
            let mut refused = answer.clone();
            refused["result"][field] = json!([TO]);
            assert!(!accepted(200, refused, TO).unwrap());
        }
        assert!(accepted(200, queued("other@example.invalid"), TO).is_err());
        assert!(accepted(200, Value::Null, TO).is_err());
        answer["success"] = json!(false);
        assert!(accepted(200, answer, TO).is_err());
        assert!(!accepted(400, json!({"errors":[{"code":10205}]}), TO).unwrap());
        for status in [200, 403, 409, 429, 503] {
            let error = accepted(status, json!({"errors":[{"code":10004,"message":TO}]}), TO).unwrap_err();
            assert!(!error.to_string().contains(TO));
        }
    }

    #[tokio::test]
    async fn failed_login_forgets_code_and_allows_immediate_retry() {
        use crate::{api, images::Folder, screen::Screener, store::Store, wallets::Fake};
        use axum::{body::Body, http::Request};
        use std::sync::Arc;
        use tower::ServiceExt;

        let mailer = offline(|_, _, _| Ok((429, json!({"success":false, "errors":[{"code":10004}]}))));
        let root = std::env::temp_dir().join(format!("orien-mail-test-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let app = Arc::new(api::App::new(
            Store::in_memory().unwrap(), Folder::open(&root.join("images")).unwrap(),
            "https://example.invalid", true, mailer, Screener::off(), Arc::new(Fake::default()), &"ab".repeat(32),
        ).unwrap());
        for _ in 0..2 {
            let request = Request::post("/api/market/email/start").header("content-type", "application/json")
                .body(Body::from(json!({"email":TO}).to_string())).unwrap();
            assert_eq!(api::router(app.clone()).oneshot(request).await.unwrap().status(), 400);
        }
        let usage = app.mailer().cloudflare_usage().unwrap();
        assert_eq!(usage.failed, 2);
        assert!(usage.problem.unwrap().contains("429"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
