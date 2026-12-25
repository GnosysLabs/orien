use borsh::{BorshDeserialize, BorshSerialize};
use orien_crypto::keytree::{self, TreeSignature};
use orien_crypto::{Hash32, Tag, hash, merkle, ots};

/// An account is named by its address: a commitment to its first one-time
/// key and to its spare keys.
pub type AccountId = Hash32;

/// One coin, in the units amounts are counted in: a coin has nine decimal
/// places.
pub const COIN: u64 = 1_000_000_000;

/// An amount in coins, with as many decimals as it needs: "12", "0.25".
pub fn coins(units: i128) -> String {
    let sign = if units < 0 { "-" } else { "" };
    let units = units.unsigned_abs();
    let (whole, fraction) = (units / COIN as u128, units % COIN as u128);
    if fraction == 0 {
        return format!("{sign}{whole}");
    }
    let fraction = format!("{fraction:09}");
    format!("{sign}{whole}.{}", fraction.trim_end_matches('0'))
}

/// Reads an amount in coins, with up to nine decimals, into units.
pub fn parse_coins(text: &str) -> Result<u64, String> {
    let invalid = || format!("'{text}' is not an amount of coins, such as 12 or 0.25");
    let (whole, fraction) = text.trim().split_once('.').unwrap_or((text.trim(), ""));
    if whole.is_empty() && fraction.is_empty() {
        return Err(invalid());
    }
    if fraction.len() > 9 || !(whole.chars().chain(fraction.chars())).all(|c| c.is_ascii_digit()) {
        return Err(if fraction.len() > 9 { format!("'{text}' has more than nine decimals") } else { invalid() });
    }
    let whole: u64 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| invalid())? };
    let fraction: u64 = format!("{fraction:0<9}").parse().map_err(|_| invalid())?;
    whole.checked_mul(COIN).and_then(|units| units.checked_add(fraction)).ok_or_else(|| format!("'{text}' is too large"))
}

/// An account has 2^SPARE_HEIGHT spare keys, under one root.
pub const SPARE_HEIGHT: u8 = 4;

/// The address of the account whose first key has this commitment and whose
/// spare keys have this root. Both are fixed before the account ever signs
/// anything, so whoever later learns to forge one of its used keys still has
/// no hold on its spares.
pub fn address(first_key: &Hash32, spare: &Hash32) -> AccountId {
    hash(Tag::Address, &[first_key.as_bytes(), spare.as_bytes()])
}

/// What an order does. New kinds are added as new variants at the end,
/// which leaves the encoding of the existing ones alone.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Kind {
    /// Moves `amount` from `from` to `to`.
    Payment,
    /// Locks `amount` of the account's coins as stake behind this
    /// validator, and names the account's validator: a later stake order
    /// can name a new key tree or a new address. `to` must be the account
    /// itself; staking with someone else's validator is not built.
    ///
    /// `proof` is the validator's own signature, with the key tree named,
    /// over `stake_proof_item`. Without it anyone could name a key tree
    /// that is not theirs, such as a working validator's, and push that
    /// validator out by staking more.
    Stake { validator: Validator, proof: TreeSignature },
    /// Starts the release of `amount` of the account's stake. The coins
    /// stay locked, and can still be taken for cheating, until the wait set
    /// in the genesis file is over. `to` must be the account itself.
    Unstake,
    /// Locks `amount` for `to`, who can claim it by revealing the secret
    /// whose SHA-256 is `hash`, until epoch `until` begins. Unclaimed, it goes
    /// back to the sender at the checkpoint that closes epoch `until - 1`.
    /// SHA-256, not BLAKE3, so that the same secret can unlock a matching
    /// lock on Bitcoin or Ethereum: this is what makes a swap trustless.
    Lock { hash: [u8; 32], until: u64 },
    /// Claims the locked payment that account `from` made as order number
    /// `seq`, by revealing its secret: `to` is the payee and `amount` the
    /// locked amount. Its fee comes out of the locked amount, so a payee
    /// holding nothing can claim. At first only the payee could sign it,
    /// from its own account; once claims are open (see
    /// `State::set_open_claims_from`), anyone may, and the payee is paid all
    /// the same, so a swap's seller can finish the buyer's side.
    Claim { from: AccountId, seq: u64, secret: [u8; 32] },
    /// Locks `amount` of the account's coins behind the validator that
    /// account `to` runs: they add to its weight in the vote, and earn a
    /// share of what it earns. `to` is the account whose stake order named
    /// the validator, never the sender's own; an account backs its own
    /// validator with a stake order. It takes no signature from the
    /// validator, since coins behind it can take nothing from it. See
    /// `delegation`.
    Delegate,
    /// Starts the release of `amount` of the coins the account has behind
    /// the validator that account `to` runs. They stop counting and earning
    /// at the next checkpoint, stay locked, and can still be taken if that
    /// validator is caught cheating, until the wait set in the genesis file
    /// is over.
    Undelegate,
    /// Sets the share the account's validator keeps of what the coins of
    /// others earn behind it, in millionths. `to` must be the account
    /// itself and `amount` zero: it moves no coins. A cut holds at once; a
    /// raise holds a week of epochs later.
    Commission { rate: u32 },
    /// Locks `amount` for sale, before anyone knows who will buy it. `to`
    /// is the sale's agent: the one account that may hand out parts of it
    /// (`Part`), and the one that can give coins back early (`Return`). It
    /// can do nothing else with them. Whatever is left when epoch `until`
    /// begins goes back to the sender.
    ///
    /// `root` commits the seller to `SALE_SECRETS` secret hashes (see
    /// `secrets_root`), one for each part the sale can ever have. A part is
    /// claimed with its own secret, so whoever holds the secrets decides
    /// when a buyer has paid. See `State` and docs/locked-sell-orders.md.
    Sell { root: [u8; 32], until: u64 },
    /// Hands `amount` of a sale to the buyer `to`: a locked payment like any
    /// other from then on, named by this order's sender and number, which
    /// the buyer claims with the secret behind `hash` until epoch `until`
    /// begins. Unclaimed, it goes back to the sale. Only the sale's agent
    /// can make it, and its fee comes out of the sale.
    ///
    /// `hash` is number `index` of the hashes the sale committed to, as
    /// `proof` shows, and each is good for one part.
    Part { seller: AccountId, seq: u64, index: u8, hash: [u8; 32], proof: [[u8; 32]; SALE_DEPTH], until: u64 },
    /// Gives `amount` of the sale that account `to` made as order `seq` back
    /// to it at once. Only the sale's agent can make it: a sale's coins
    /// leave it in one account's orders alone, which go in order, so no two
    /// can ever take the same coins. Its fee comes out of the sale.
    Return { seq: u64 },
    /// Ends the sale the account made as order `seq`, without its agent:
    /// what is left goes back at the checkpoint that closes the epoch, and
    /// a part in progress that is never claimed follows at its own
    /// deadline. `to` must be the account itself and `amount` zero. It is
    /// taken even when nothing of the sale is left: refused for good, it
    /// would leave the account unable to make another order. The first one
    /// for a sale is free, for a seller who listed every coin.
    Withdraw { seq: u64 },
}

impl Kind {
    /// Whether this is one of the kinds of order delegation brought, which
    /// a network takes only from the epoch it opens delegation at.
    pub fn is_delegation(&self) -> bool {
        matches!(self, Kind::Delegate | Kind::Undelegate | Kind::Commission { .. })
    }

    /// Whether this is one of the kinds of order locked sales brought, which
    /// a network takes only from the epoch it opens them at.
    pub fn is_sale(&self) -> bool {
        matches!(self, Kind::Sell { .. } | Kind::Part { .. } | Kind::Return { .. } | Kind::Withdraw { .. })
    }
}

/// How many epochs a locked payment may last: at least 2, so that it is
/// open for at least one whole epoch, and at most 720, a month of hours.
pub const LOCK_EPOCHS: std::ops::RangeInclusive<u64> = 2..=720;

/// How many epochs a sale may stay open: at least 2 to be of any use, and at
/// most 2,160, ninety days of hours. A sale that reaches the network with
/// less time than that is taken, and goes back at the next checkpoint.
pub const SALE_EPOCHS: std::ops::RangeInclusive<u64> = 2..=2160;

/// How many secrets a sale commits to: the most parts it can ever have. The
/// same as Orien's buy orders on Solana (`programs/orien-book`).
pub const SALE_SECRETS: usize = 64;

/// The levels of the tree over them.
pub const SALE_DEPTH: usize = 6;

/// The root that the secret hash at `index` proves to with `proof`, its
/// sibling at each level from the leaves up. A node is the SHA-256 of 0x01,
/// left and right, never of a bare 32 bytes, so a node cannot pass as a
/// secret's hash. The same tree as Orien's buy orders on Solana use.
pub fn secrets_root(hash: &[u8; 32], index: u8, proof: &[[u8; 32]; SALE_DEPTH]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut node = *hash;
    let mut at = index;
    for sibling in proof {
        let (left, right) = if at & 1 == 0 { (&node, sibling) } else { (sibling, &node) };
        node = Sha256::new().chain_update([1u8]).chain_update(left).chain_update(right).finalize().into();
        at >>= 1;
    }
    node
}

/// The SHA-256 of a locked payment's secret.
pub fn lock_hash(secret: &[u8; 32]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(secret).into()
}

/// The longest network address a stake order may name.
pub const MAX_ADDRESS: usize = 64;

/// A validator as a stake order names it: the key tree it signs with and
/// where to reach it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Validator {
    pub root: Hash32,
    pub height: u8,
    pub address: String,
}

/// The one-time key of a validator's key tree kept for stake proofs. A
/// validator never signs anything else with it, and signing the same proof
/// again gives the same signature, so a proof can be made as often as it is
/// needed. Naming a new address takes a new key tree.
pub const STAKE_PROOF_LEAF: u32 = 0;

/// The proof that the validator with this key tree backs `account`'s stake
/// at `address`.
pub fn sign_stake_proof(tree: &keytree::KeyTree, network: &Hash32, account: &AccountId, address: &str) -> TreeSignature {
    tree.sign_with_leaf(STAKE_PROOF_LEAF, stake_proof_item(network, account, address).as_bytes())
}

/// What a validator signs to show that it backs `account`'s stake, at
/// `address`, on this network.
pub fn stake_proof_item(network: &Hash32, account: &AccountId, address: &str) -> Hash32 {
    hash(Tag::StakeProof, &[network.as_bytes(), account.as_bytes(), address.as_bytes()])
}

impl Validator {
    /// A key tree that can be built, and an address of sensible length.
    pub fn is_usable(&self) -> bool {
        self.height <= keytree::MAX_HEIGHT && !self.address.is_empty() && self.address.len() <= MAX_ADDRESS
    }
}

/// "Account `from`, order number `seq`: send `amount` to `to`."
///
/// An order that is signed but not yet final cannot be signed again, because
/// its key is one-time. So this format carries everything later features
/// need, and is not meant to change.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Order {
    pub kind: Kind,
    pub from: AccountId,
    /// The sender's own counter, starting at 0.
    pub seq: u64,
    pub to: AccountId,
    pub amount: u64,
    /// The largest fee the owner accepts for this order. Stated in the
    /// order, so that a change of fee while it is unfinished cannot leave it
    /// neither payable nor replaceable.
    pub max_fee: u64,
    /// Commitment to the one-time key that will sign order `seq + 1`.
    pub next_key: Hash32,
    /// The root of the account's spare keys. An account's first order
    /// reveals it, checked against the address. Later orders repeat it.
    pub spare: Hash32,
}

impl Order {
    /// What gets signed. Bound to one network so an order cannot be replayed
    /// on another.
    pub fn digest(&self, network: &Hash32) -> Hash32 {
        let bytes = borsh::to_vec(self).expect("serializing to memory cannot fail");
        hash(Tag::Order, &[network.as_bytes(), &bytes])
    }

    /// False for a stake order whose validator did not sign that it backs
    /// this account at this address. True for every other order.
    pub fn stake_proof_holds(&self, network: &Hash32) -> bool {
        self.kind.stake_proof_holds(network, &self.from)
    }
}

impl Kind {
    /// `Order::stake_proof_holds`, for an order of this kind from `account`.
    pub fn stake_proof_holds(&self, network: &Hash32, account: &AccountId) -> bool {
        match self {
            Kind::Stake { validator, proof } => {
                let item = stake_proof_item(network, account, &validator.address);
                validator.height <= keytree::MAX_HEIGHT
                    && keytree::verify(&validator.root, validator.height, proof, item.as_bytes())
            }
            _ => true,
        }
    }
}

/// The owner's signature on an order.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Signature {
    /// Made with the account's current one-time key. The usual case.
    Key(ots::Signature),
    /// Made with one of the account's spare keys, after its current key was
    /// used twice and a checkpoint cancelled what it signed.
    Spare(TreeSignature),
}

/// What a signature proves about the key that made it. Finding this is the
/// expensive part of checking an order, and needs no ledger state, so it is
/// done before the ledger is consulted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignedBy {
    /// The one-time key with this commitment.
    Key(Hash32),
    /// Key number `leaf` of the spare tree with this root.
    Spare { root: Hash32, leaf: u32 },
}

impl Signature {
    /// Who signed the order with this digest, or `None` if the signature is
    /// malformed.
    pub fn signed_by(&self, digest: &Hash32) -> Option<SignedBy> {
        match self {
            Signature::Key(signature) => Some(SignedBy::Key(ots::recover(signature, digest.as_bytes()))),
            Signature::Spare(signature) => {
                let root = keytree::recover_root(SPARE_HEIGHT, signature, digest.as_bytes())?;
                Some(SignedBy::Spare { root, leaf: signature.leaf })
            }
        }
    }
}

/// An order with its owner's signature.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct SignedOrder {
    pub order: Order,
    pub signature: Signature,
}

impl SignedOrder {
    /// Who signed this order, on this network.
    pub fn signed_by(&self, network: &Hash32) -> Option<SignedBy> {
        self.signature.signed_by(&self.order.digest(network))
    }
}

/// One validator's signature over a batch that contains some item. The
/// validator signed the whole batch at once; `batch_path` ties the item to
/// that signature. For a vote the item is an order's digest.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Vote {
    pub validator: u16,
    pub batch_path: merkle::Path,
    pub signature: TreeSignature,
}

/// A validator's statement that it has recorded an order's certificate. It
/// has the shape of a vote; the item signed is `confirmation_item`.
pub type Confirmation = Vote;

/// What a validator signs to confirm the order with this digest. Tagged
/// apart from the digest itself, so a vote can never pass for a
/// confirmation or the other way round.
pub fn confirmation_item(order_digest: &Hash32) -> Hash32 {
    hash(Tag::Confirmation, &[order_digest.as_bytes()])
}

/// Votes for one order, all cast in one epoch, from validators holding more
/// than two thirds of the stake. No other order under the same account and
/// number can gather that many in the same epoch.
///
/// A certificate is not yet proof that the payment is final. That takes a
/// `Receipt`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Certificate {
    pub epoch: u64,
    pub order: Order,
    /// The owner's signature on the order. Kept so that the order can be
    /// voted on again if a checkpoint leaves this certificate out. Votes do
    /// not cover it: a validator checks it against the account's key before
    /// it applies the certificate.
    pub signature: Signature,
    pub votes: Vec<Vote>,
}

impl Certificate {
    pub fn new(epoch: u64, signed: &SignedOrder, votes: Vec<Vote>) -> Certificate {
        Certificate { epoch, order: signed.order.clone(), signature: signed.signature.clone(), votes }
    }

    pub fn signed(&self) -> SignedOrder {
        SignedOrder { order: self.order.clone(), signature: self.signature.clone() }
    }
}

/// Proof that a payment is final: its certificate, and confirmations from
/// validators holding more than two thirds of the stake that they recorded
/// it, in the same epoch. Anyone can check it knowing only who the
/// validators of that epoch were.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Receipt {
    pub certificate: Certificate,
    pub confirmations: Vec<Confirmation>,
}
