//! Publish all receiving addresses together. Keep the paid path for older clients.
use crate::{
    api::{App, Failure, refused},
    store::{Store, now, orien_address, random},
};
use anyhow::{Result, ensure};
use axum::{Json, extract::State, http::HeaderMap};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use orien_swap::profile::{Challenge, Proof, Publication};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Deserialize)]
pub(crate) struct Link {
    account: i64,
    orn: String,
}

impl Link {
    fn check(&self, store: &Store, account: i64) -> Result<()> {
        ensure!(account == self.account, "the signed-in profile changed");
        ensure!(
            self.orn == orien_address(&self.orn)?
                && store.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM verified_wallets WHERE account=? AND address=?)",
                    params![account, self.orn],
                    |row| row.get::<_, bool>(0)
                )?,
            "verify this ORN wallet first"
        );
        Ok(())
    }
}

impl Store {
    pub(crate) fn create_chain_links(&self) -> Result<()> {
        self.db.execute_batch("CREATE TABLE IF NOT EXISTS chain_links (
            account INTEGER NOT NULL, orn TEXT NOT NULL, bitcoin TEXT NOT NULL UNIQUE, evm TEXT NOT NULL UNIQUE,
            PRIMARY KEY(account, orn), FOREIGN KEY(account, orn) REFERENCES verified_wallets(account,address) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS profile_challenges (
            account INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
            name TEXT NOT NULL, orn TEXT NOT NULL, nonce TEXT NOT NULL, expires INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS chain_challenges (
            account INTEGER NOT NULL, orn TEXT NOT NULL, nonce BLOB NOT NULL, expires INTEGER NOT NULL,
            PRIMARY KEY(account, orn), FOREIGN KEY(account, orn) REFERENCES verified_wallets(account,address) ON DELETE CASCADE
        );")?;
        Ok(())
    }

    fn challenge_chains(&self, account: i64, link: &Link) -> Result<[u8; 32]> {
        link.check(self, account)?;
        let nonce = random::<32>()?;
        self.db.execute(
            "INSERT INTO chain_challenges VALUES (?,?,?,?)
            ON CONFLICT(account,orn) DO UPDATE SET nonce=excluded.nonce, expires=excluded.expires",
            params![account, link.orn, nonce, now() + 300],
        )?;
        Ok(nonce)
    }

    fn change_chains(
        &mut self,
        origin: &str,
        account: i64,
        link: &Link,
        proof: &Proof,
    ) -> Result<()> {
        link.check(self, account)?;
        ensure!(
            self.is_verified_wallet(account, &link.orn)?,
            "waiting for ORN confirmation"
        );
        let tx = self.db.transaction()?;
        let nonce: [u8; 32] = tx
            .query_row(
                "SELECT nonce FROM chain_challenges WHERE account=? AND orn=? AND expires>?",
                params![account, link.orn, now()],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| anyhow::anyhow!("the challenge expired. Link the wallet again"))?;
        let (sol, btc, evm) = proof.verify(origin, account, &link.orn, &nonce)?;
        Self::publish(&tx, account, &link.orn, (sol, btc, evm))?;
        tx.commit()?;
        Ok(())
    }

    fn publish(
        tx: &rusqlite::Transaction,
        account: i64,
        orn: &str,
        (sol, btc, evm): (String, String, String),
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO sol_devnet_links(account,orn,sol) VALUES(?,?,?) ON CONFLICT DO NOTHING",
            params![account, orn, sol],
        )?;
        let same: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sol_devnet_links WHERE account=? AND orn=? AND sol=?)",
            params![account, orn, sol],
            |row| row.get(0),
        )?;
        ensure!(same, "this wallet already has a different Solana link");
        tx.execute(
            "INSERT INTO chain_links VALUES(?,?,?,?) ON CONFLICT DO NOTHING",
            params![account, orn, btc, evm],
        )?;
        let matches: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM chain_links WHERE account=? AND orn=? AND bitcoin=? AND evm=?)",
            params![account, orn, btc, evm],
            |row| row.get(0),
        )?;
        ensure!(matches, "this wallet already has a different profile link");
        tx.execute(
            "DELETE FROM chain_challenges WHERE account=? AND orn=?",
            params![account, orn],
        )?;
        Ok(())
    }

    fn start_link(&self, account: i64, link: &Link) -> Result<Challenge> {
        ensure!(account == link.account, "the signed-in profile changed");
        ensure!(orien_address(&link.orn)? == link.orn, "invalid ORN address");
        self.ensure_orn_available(account, &link.orn)?;
        let name = self
            .account(account)?
            .ok_or_else(|| anyhow::anyhow!("sign in again"))?
            .name;
        let challenge = Challenge {
            account,
            name,
            orn: link.orn.clone(),
            nonce: hex::encode(random::<32>()?),
            expires: now() + 300,
        };
        self.db.execute(
            "INSERT OR REPLACE INTO profile_challenges(account,name,orn,nonce,expires) VALUES(?,?,?,?,?)",
            params![account, challenge.name, challenge.orn, challenge.nonce, challenge.expires],
        )?;
        Ok(challenge)
    }

    fn confirm_link(&self, origin: &str, account: i64, publication: &Publication) -> Result<()> {
        let Publication {
            challenge: c,
            proof,
            signature,
        } = publication;
        ensure!(account == c.account, "the signed-in profile changed");
        let tx = self.db.unchecked_transaction()?;
        let consumed = tx.execute(
            "DELETE FROM profile_challenges WHERE account=? AND name=? AND orn=? AND nonce=? AND expires=? AND expires>?
             AND name=(SELECT name FROM accounts WHERE id=?)",
            params![account, c.name, c.orn, c.nonce, c.expires, now(), account],
        )?;
        ensure!(
            consumed == 1,
            "this link changed or expired. Link the wallet again"
        );
        let addresses = proof.verify(origin, account, &c.orn, &c.nonce_bytes()?)?;
        let (purpose, digest) = c.statement(origin, proof);
        ensure!(signature.len() <= 65536, "invalid wallet signature");
        let signed = borsh::from_slice(&URL_SAFE_NO_PAD.decode(signature)?)?;
        let owner = orien_crypto::signin::verify(&signed, &purpose, &digest, now())
            .map_err(|_| anyhow::anyhow!("invalid wallet signature"))?;
        ensure!(owner.to_string() == c.orn, "the wallet changed");

        // A new link has no payment. An old pending link can be finished
        // directly. Preserve the timestamp and payout of an existing link.
        tx.execute(
            "INSERT INTO verified_wallets(account,address,amount,epoch,created)
                    VALUES(?,?,0,0,?) ON CONFLICT(account,address) DO NOTHING",
            params![account, c.orn, now()],
        )?;
        let count: usize = tx.query_row(
            "SELECT COUNT(*) FROM verified_wallets WHERE account=?",
            [account],
            |r| r.get(0),
        )?;
        ensure!(
            count <= crate::proofs::MAX_WALLETS,
            "remove a wallet before linking another"
        );
        self.finish_verification(account, &c.orn)?;
        Self::publish(&tx, account, &c.orn, addresses)?;
        tx.commit()?;
        Ok(())
    }
}

pub(crate) async fn start_link(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(link): Json<Link>,
) -> Result<Json<Challenge>, Failure> {
    let account = app.signed_in(&headers)?;
    app.store()
        .start_link(account, &link)
        .map(Json)
        .map_err(refused)
}

pub(crate) async fn confirm_link(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(publication): Json<Publication>,
) -> Result<Json<Value>, Failure> {
    let account = app.signed_in(&headers)?;
    app.store()
        .confirm_link(app.origin(), account, &publication)
        .map_err(refused)?;
    Ok(Json(json!({"linked":true})))
}

#[derive(Deserialize)]
pub(crate) struct Signed {
    #[serde(flatten)]
    link: Link,
    proof: Proof,
}

pub(crate) async fn challenge(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(link): Json<Link>,
) -> Result<Json<Value>, Failure> {
    let account = app.signed_in(&headers)?;
    let nonce = app
        .store()
        .challenge_chains(account, &link)
        .map_err(refused)?;
    Ok(Json(json!({"nonce": hex::encode(nonce)})))
}
pub(crate) async fn confirm(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(signed): Json<Signed>,
) -> Result<Json<Value>, Failure> {
    let account = app.signed_in(&headers)?;
    app.store()
        .change_chains(app.origin(), account, &signed.link, &signed.proof)
        .map_err(refused)?;
    Ok(Json(json!({"linked": true})))
}
#[cfg(test)]
mod tests {
    use super::*;
    use orien_swap::{bitcoin::secp256k1::SecretKey, profile::sign};
    #[test]
    fn verified_destinations_are_scoped_revocable_and_never_replayed() {
        let mut store = Store::in_memory().unwrap();
        let account = store.create_account("Maya", "maya").unwrap().id;
        let link = Link {
            account,
            orn: "ab".repeat(32),
        };
        let origin = "https://orien.network";
        assert!(store.challenge_chains(account, &link).is_err());
        store
            .start_proof(account, Some(&link.orn), 0, "to")
            .unwrap();
        assert!(store.challenge_chains(account + 1, &link).is_err());
        let key = orien_swap::solana::Keypair::random();
        let proof_for = |nonce| {
            sign(
                origin,
                account,
                &link.orn,
                &nonce,
                &key,
                &SecretKey::from_slice(&[1; 32]).unwrap(),
                &SecretKey::from_slice(&[2; 32]).unwrap(),
            )
        };
        let proof = proof_for(store.challenge_chains(account, &link).unwrap());
        assert!(store.change_chains(origin, account, &link, &proof).is_err());
        store.mark_proven(account, &link.orn).unwrap();
        assert!(
            store
                .change_chains("other", account, &link, &proof)
                .is_err()
        );
        store.change_chains(origin, account, &link, &proof).unwrap();
        assert!(store.change_chains(origin, account, &link, &proof).is_err());
        let wallets = &store.search_payable("maya", None).unwrap()[0].wallets;
        assert_eq!(
            wallets[0].solana_devnet,
            Some(orien_swap::solana::text(&key.pubkey()))
        );
        assert!(wallets[0].bitcoin.as_ref().unwrap().starts_with("bc1q"));
        assert_eq!(
            wallets[0].evm.as_deref(),
            Some("0x5050A4F4b3f9338C3472dcC01A87C76A144b3c9c")
        );
        // Upgrade a legacy ORN + Solana link without changing its payout wallet.
        store
            .db
            .execute("DELETE FROM chain_links WHERE account=?", [account])
            .unwrap();
        let legacy = store
            .start_proof(account, Some(&link.orn), 0, "to")
            .unwrap()
            .unwrap();
        assert!(legacy.verified && legacy.solana_devnet.is_some() && legacy.bitcoin.is_none());
        let next = proof_for(store.challenge_chains(account, &link).unwrap());
        store.change_chains(origin, account, &link, &next).unwrap();
        assert!(store.proofs(account, "to").unwrap()[0].bitcoin.is_some());
        let pending = proof_for(store.challenge_chains(account, &link).unwrap());
        store.remove_proof(account, &link.orn).unwrap();
        store.verified_wallet_for_tests(account, &link.orn).unwrap();
        assert!(
            store
                .change_chains(origin, account, &link, &pending)
                .is_err()
        );
        let row = &store.verified_wallets(account).unwrap()[0];
        assert!(row.evm.is_none() && row.bitcoin.is_none() && row.solana_devnet.is_none());
    }
    #[test]
    fn profile_link_requires_all_signatures_and_publishes_atomically() {
        let store = Store::in_memory().unwrap();
        let account = store.create_account("Maya", "maya").unwrap().id;
        let origin = "https://orien.network";
        let file = std::env::temp_dir().join(format!("profile-link-{}", getrandom::u64().unwrap()));
        let mut wallet = orien_net::keys::Wallet::from_master(&file, [72; 32], 2).unwrap();
        let link = Link {
            account,
            orn: wallet.address().to_string(),
        };
        let challenge = store.start_link(account, &link).unwrap();
        assert!(store.waiting_proofs().unwrap().is_empty());
        let second = store.create_account("Zoe", "zoe").unwrap().id;
        let competing = Link { account: second, orn: link.orn.clone() };
        store.start_link(second, &competing).unwrap();
        store.start_proof(second, Some(&link.orn), 0, "to").unwrap();
        let make = |byte| {
            sign(
                origin,
                account,
                &link.orn,
                &challenge.nonce_bytes().unwrap(),
                &orien_swap::solana::Keypair::random(),
                &SecretKey::from_slice(&[byte; 32]).unwrap(),
                &SecretKey::from_slice(&[2; 32]).unwrap(),
            )
        };
        let proof = make(1);
        let other = make(3);
        let (purpose, digest) = challenge.statement(origin, &proof);
        let mut signature = |leaf, domain: &str| {
            URL_SAFE_NO_PAD.encode(
                borsh::to_vec(
                    &wallet
                        .sign_in(1, leaf, domain, &digest, now(), now() + 300)
                        .unwrap(),
                )
                .unwrap(),
            )
        };
        let mut publication = Publication {
            challenge,
            proof,
            signature: signature(0, origin),
        };
        assert!(store.confirm_link(origin, account, &publication).is_err());
        publication.signature = signature(1, &purpose);
        assert!(
            store
                .confirm_link(origin, account + 1, &publication)
                .is_err()
        );
        let original = std::mem::replace(&mut publication.proof, other);
        assert!(store.confirm_link(origin, account, &publication).is_err());
        publication.proof = original;
        // Simulate a conflict after the ORN and Solana inserts.
        store.db.execute_batch("CREATE TRIGGER conflict BEFORE INSERT ON chain_links BEGIN SELECT RAISE(ABORT, 'conflict'); END;").unwrap();
        assert!(store.confirm_link(origin, account, &publication).is_err());
        assert!(store.verified_wallets(account).unwrap().is_empty());
        assert!(!store.wallet_verified(account).unwrap());
        store.db.execute_batch("DROP TRIGGER conflict").unwrap();
        store.confirm_link(origin, account, &publication).unwrap();
        assert!(store.wallet_verified(account).unwrap());
        assert!(store.waiting_proofs().unwrap().is_empty());
        assert!(store.start_link(second, &competing).is_err());
        assert!(store.start_proof(second, Some(&link.orn), 0, "to").is_err());
        assert!(store.mark_proven(second, &link.orn).is_err());
        assert!(store.verified_wallets(second).unwrap().is_empty());
        let wallets = &store.search_payable("maya", None).unwrap()[0].wallets;
        assert_eq!(wallets.len(), 1);
        assert_eq!(wallets[0].address, link.orn);
        assert!(
            wallets[0].solana_devnet.is_some()
                && wallets[0].bitcoin.is_some()
                && wallets[0].evm.is_some()
        );
        assert!(store.confirm_link(origin, account, &publication).is_err());
        store.remove_proof(account, &link.orn).unwrap();
        assert!(store.verified_wallets(account).unwrap().is_empty());
        assert!(store.confirm_link(origin, account, &publication).is_err());
        std::fs::remove_file(file).unwrap();
    }
}
