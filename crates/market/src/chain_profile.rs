//! Publish Solana, Bitcoin and EVM together once the parent ORN payment is final.
use crate::{
    api::{App, Failure, refused},
    store::{Store, now, orien_address, random},
};
use anyhow::{Result, ensure};
use axum::{Json, extract::State, http::HeaderMap};
use orien_swap::profile::Proof;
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
        tx.execute(
            "INSERT INTO sol_devnet_links(account,orn,sol) VALUES(?,?,?) ON CONFLICT DO NOTHING",
            params![account, link.orn, sol],
        )?;
        let same: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sol_devnet_links WHERE account=? AND orn=? AND sol=?)",
            params![account, link.orn, sol],
            |row| row.get(0),
        )?;
        ensure!(same, "this wallet already has a different Solana link");
        tx.execute(
            "INSERT INTO chain_links VALUES(?,?,?,?) ON CONFLICT DO NOTHING",
            params![account, link.orn, btc, evm],
        )?;
        let matches: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM chain_links WHERE account=? AND orn=? AND bitcoin=? AND evm=?)",
            params![account, link.orn, btc, evm],
            |row| row.get(0),
        )?;
        ensure!(matches, "this wallet already has a different profile link");
        tx.execute(
            "DELETE FROM chain_challenges WHERE account=? AND orn=?",
            params![account, link.orn],
        )?;
        tx.commit()?;
        Ok(())
    }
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
}
