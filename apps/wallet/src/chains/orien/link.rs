//! A site session only grants permission to request a profile link. The
//! reviewed username, public addresses, relay request and wallet stay bound.
use super::*;

const ORIGIN: &str = "https://orien.network";
const CHANGED: &str = "Profile link changed or expired. Request a new link.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    challenge: ProfileChallenge,
    origin: String,
    binding: String,
    expires: u64,
}

impl Call {
    fn check(&self, owner: &str) -> Result<()> {
        let c = &self.challenge;
        ensure!(self.origin == ORIGIN, CHANGED);
        validate_request(owner, &c.orn, &self.binding, &self.origin, self.expires)?;
        check_profile(c, c.account, &c.name, owner)?;
        Ok(())
    }
}

struct Review {
    call: Call,
    generation: u64,
    id: u64,
    started: Instant,
}
static REVIEW: Mutex<Option<Review>> = Mutex::new(None);

pub(in super::super) fn review(owner: &str, generation: u64, call: Call) -> Result<Value> {
    call.check(owner)?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let view = json!({"id":id,"challenge":call.challenge});
    *REVIEW.lock().map_err(|_| CHANGED)? = Some(Review {
        call,
        generation,
        id,
        started: Instant::now(),
    });
    Ok(view)
}

pub(in super::super) fn approve(
    host: &impl Host,
    owner: &str,
    generation: u64,
    id: u64,
    binding: &str,
) -> Result<Value> {
    let review = REVIEW.lock().map_err(|_| CHANGED)?.take().ok_or(CHANGED)?;
    let call = review.call;
    ensure!(
        review.id == id && review.generation == generation && call.binding == binding,
        CHANGED
    );
    let check = || {
        host.available()?;
        ensure!(review.started.elapsed() < Duration::from_secs(120), CHANGED);
        call.check(owner)
    };
    check()?;
    let _lock = host.writer(false)?;
    let mut wallet = host.unlock_profile(&format!(
        "publish this wallet’s ORN, Solana, Bitcoin and shared EVM addresses on @{}’s ORIEN Network profile",
        call.challenge.name
    ))?;
    check()?;
    let result = profile_proof(host.root(), &mut wallet, ORIGIN, call.challenge.clone())?;
    check()?;
    Ok(json!(result))
}
