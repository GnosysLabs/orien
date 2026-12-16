//! Native WalletConnect supports sign-in challenges and reviewed ORN payments.
//! The site cannot supply an arbitrary payload to sign or a network URL.
use super::*;
pub(super) mod payment;
pub(super) mod link;
use base64::Engine;
use std::time::{SystemTime, UNIX_EPOCH};

const INVALID: &str = "Invalid Orien sign-in challenge.";
const STALE: &str = "Sign-in changed or expired. Request a new sign-in.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Challenge {
    account: String,
    origin: String,
    nonce: String,
    binding: String,
    expires: u64,
}

struct Pending {
    id: u64,
    generation: u64,
    challenge: Challenge,
    started: Instant,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

fn now() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| STALE.into())
}

fn validate_request(
    owner: &str,
    account: &str,
    binding: &str,
    origin: &str,
    expires: u64,
) -> Result<()> {
    let hex = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    ensure!(hex(owner) && account == owner, "Invalid ORIEN request.");
    ensure!(
        binding
            .split_once(':')
            .is_some_and(|(topic, id)| hex(topic) && id.parse::<u64>().is_ok()),
        "Invalid ORIEN request."
    );
    ensure!(
        origin.len() <= 200
            && tauri::Url::parse(origin)
                .is_ok_and(|u| u.scheme() == "https" && u.origin().ascii_serialization() == origin),
        "Invalid ORIEN request."
    );
    let time = now()?;
    ensure!(
        expires > time && expires <= time + 125,
        "This request expired."
    );
    Ok(())
}

impl Challenge {
    fn validate(&self, owner: &str) -> Result<()> {
        validate_request(
            owner,
            &self.account,
            &self.binding,
            &self.origin,
            self.expires,
        )?;
        ensure!(
            (16..=128).contains(&self.nonce.len())
                && self
                    .nonce
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            INVALID
        );
        Ok(())
    }
}

pub(super) fn review(owner: &str, generation: u64, call: Challenge) -> Result<Value> {
    call.validate(owner)?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let view = json!({"id":id,"origin":call.origin,"account":call.account,"nonce":call.nonce});
    *PENDING.lock().map_err(|_| STALE)? = Some(Pending {
        id,
        generation,
        challenge: call,
        started: Instant::now(),
    });
    Ok(view)
}

pub(super) fn approve(
    host: &impl Host,
    owner: &str,
    generation: u64,
    id: u64,
    binding: &str,
) -> Result<Value> {
    let pending = PENDING.lock().map_err(|_| STALE)?.take().ok_or(STALE)?;
    let call = pending.challenge;
    ensure!(
        pending.id == id && pending.generation == generation && call.binding == binding,
        STALE
    );
    let check = || {
        host.check()?;
        ensure!(pending.started.elapsed() < Duration::from_secs(120), STALE);
        call.validate(owner)
    };
    check()?;
    host.available()?;
    let _writer = host.writer(false)?;
    let mut wallet = host.unlock_sign_in(&format!("sign in to {} with Orien", call.origin))?;
    check()?;
    ensure!(wallet.address().to_string() == owner, STALE);

    // Reserve before signing, even if the relay response is later lost.
    let (slot, leaf) = crate::signin_slots::reserve(host.root(), owner)?;
    let issued = now()?;
    let proof = wallet
        .sign_in(slot, leaf, &call.origin, &call.nonce, issued, issued + 300)
        .map_err(|_| "Could not sign in with this wallet.")?;
    check()?;
    let bytes = borsh::to_vec(&proof).map_err(|_| INVALID)?;
    Ok(
        json!({"address":owner,"proof":base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Host for Fixture {
        fn root(&self) -> &Path {
            &self.0
        }
        fn check(&self) -> Result<()> {
            Ok(())
        }
        fn can_send(&self) -> bool {
            false
        }
        fn solana_address(&self) -> Option<String> {
            None
        }
        fn writer(&self, payment: bool) -> Result<fs::File> {
            assert!(!payment);
            fs::File::open(self.0.join("fixture")).map_err(|e| e.to_string())
        }
        fn unlock(&self, prompt: &str) -> Result<Wallet> {
            assert!(prompt.contains("https://login.example"));
            Wallet::open(&self.0.join("fixture"), None).map_err(|e| e.to_string())
        }
        fn available(&self) -> Result<()> {
            Ok(())
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn native_proof_is_single_use_and_website_bound() {
        let root = std::env::temp_dir().join(format!("orien-signin-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let host = Fixture(root);
        let file = host.root().join("fixture");
        let wallet = Wallet::from_master_with_password(&file, [86; 32], 1, None).unwrap();
        let owner = wallet.address().to_string();
        let origin = "https://login.example";
        let nonce = "1f2c1e8afde94686b17f430c7fc0e34d";
        let binding = format!("{}:123", "a".repeat(64));
        let call = || Challenge {
            account: owner.clone(),
            origin: origin.into(),
            nonce: nonce.into(),
            binding: binding.clone(),
            expires: now().unwrap() + 120,
        };
        assert!(
            review(
                &owner,
                7,
                Challenge {
                    expires: 1,
                    ..call()
                }
            )
            .is_err()
        );
        assert!(
            review(
                &owner,
                7,
                Challenge {
                    origin: format!("{origin}/wrong"),
                    ..call()
                }
            )
            .is_err()
        );
        assert!(review(&"a".repeat(64), 7, call()).is_err());
        let prepare = || review(&owner, 7, call()).unwrap()["id"].as_u64().unwrap();
        assert!(approve(&host, &owner, 7, prepare(), "different").is_err());
        assert!(approve(&host, &owner, 8, prepare(), &binding).is_err());
        let id = prepare();
        let answer = approve(&host, &owner, 7, id, &binding).unwrap();
        assert!(approve(&host, &owner, 7, id, &binding).is_err());
        // Optional interoperability check for the website SDK, with synthetic data only.
        if let Ok(path) = std::env::var("ORIEN_TEST_SIGNIN_VERIFIER") {
            use std::io::Write;
            use std::process::{Command, Stdio};
            let mut node = Command::new("node").arg("-e").arg(r#"
                const {verifySignIn} = require(process.argv[1]);
                const {address,proof,origin,nonce} = JSON.parse(require('fs').readFileSync(0,'utf8'));
                if (verifySignIn(proof, {origin,nonce}) !== address) process.exit(1);
            "#).arg(path).stdin(Stdio::piped()).spawn().unwrap();
            let fixture =
                json!({"address":owner,"proof":answer["proof"],"origin":origin,"nonce":nonce});
            node.stdin
                .take()
                .unwrap()
                .write_all(fixture.to_string().as_bytes())
                .unwrap();
            assert!(node.wait().unwrap().success());
        }
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(answer["proof"].as_str().unwrap())
            .unwrap();
        let proof = borsh::from_slice::<orien_crypto::signin::Proof>(&raw).unwrap();
        let verify =
            |site, challenge| orien_crypto::signin::verify(&proof, site, challenge, now().unwrap());
        assert_eq!(verify(origin, nonce).unwrap().to_string(), owner);
        assert!(verify("https://other.example", nonce).is_err());
        assert!(verify(origin, "other").is_err());
        assert_eq!(
            Wallet::open(&file, None).unwrap().next_seq(),
            wallet.next_seq()
        );
        let settings = host.root().join("settings.json");
        let earlier = fs::read(&settings).unwrap();
        assert_eq!(
            crate::signin_slots::reserve(host.root(), &owner).unwrap().1,
            1
        );
        fs::write(&settings, earlier).unwrap();
        assert!(crate::signin_slots::reserve(host.root(), &owner).is_err());
    }
}
