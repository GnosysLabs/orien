// Exercise the production badge refresh against a controlled checkpoint cache.
use super::*;
use crate::{badges, images::Folder, mail::Mailer, screen::Screener, store::Store, wallets::Fake};
use rusqlite::params;

#[test]
fn passport_profile_thresholds_and_verified_ownership() -> anyhow::Result<()> {
    let store = Store::in_memory()?;
    let a = store.create_account("Lark", "lark")?.id;
    let b = store.create_account("Wren", "wren")?.id;
    let cutoff = 1_797_206_400_u64;
    let id = |n| orien_crypto::Hash32([n; 32]);
    let address = |n| hex::encode(id(n).as_bytes());
    let db = &store.db;
    db.execute(
        "INSERT INTO verified_wallets VALUES
        (?1,?3,0,0,1,NULL),(?1,?4,0,0,1,NULL),(?2,?5,0,0,1,?6)",
        params![a, b, address(1), address(2), address(3), cutoff],
    )?;
    db.execute("INSERT INTO referral_claims(invitee,inviter,claimed) VALUES ('wren','lark',1)", [])?;
    db.execute(
        "INSERT INTO app_reports(account,place_kind,place,what,email,app,trail,errors,created)
        VALUES (?1,'wallet','','issue','','','','',1)",
        [a],
    )?;
    assert!(store.badges(a)?.is_empty());
    let fake = Arc::new(Fake::default());
    *fake.epoch.lock().unwrap() = 168;
    *fake.spendable.lock().unwrap() = vec![(id(1), 9_999_999_999_998), (id(2), 1), (id(3), 0)];
    let folder = std::env::temp_dir().join(format!("orien-passport-{}", std::process::id()));
    std::fs::create_dir(&folder)?;
    let app = App::new(
        store,
        Folder::open(&folder.join("images"))?,
        "https://offline.invalid",
        false,
        Mailer::log_only(),
        Screener::refusing_for_tests("unused"),
        fake.clone(),
        &address(9),
    )?;
    std::fs::remove_dir_all(&folder)?;
    let explorer = app.explorer();
    let checkpoint = Checkpoint {
        epoch: 167,
        time: cutoff + 167 * 3600,
        payments: 1,
        released: "1".into(),
        agreed: vec![],
        merged: vec![],
        of: 1,
        seats: 1,
        out: vec![],
        round: 0,
        state: String::new(),
        digest: String::new(),
        next: vec![orien_ledger::Member {
            root: id(5),
            height: 16,
            stake: 50000_000_000_000,
            address: "203.0.113.5:7101".into(),
            account: Some(id(1)),
            seat: None,
        }],
        target: 1,
        digest_bytes: id(8),
    };
    explorer.checkpoints.lock().unwrap().insert(167, checkpoint);
    *explorer.earned.lock().unwrap() = Earned {
        since: Some(0),
        upto: Some(167),
        by_epoch: (0..168)
            .map(|e| (e, vec![(id(1), if e == 0 { Income::Fees } else { Income::Mining }, 1)]))
            .collect(),
        ..Earned::default()
    };
    badges::refresh(&app)?;
    // Neither an unproven address nor a still-open report/referral qualifies.
    assert!(app.store().badges(a)?.is_empty());
    assert_eq!(app.store().badges(b)?, ["verified"]);
    {
        let store = app.store();
        store
            .db
            .execute("UPDATE verified_wallets SET proven=?1 WHERE account=?2", params![cutoff - 1, a])?;
        store.db.execute("UPDATE referral_claims SET earned_epoch=10", [])?;
        store.db.execute("UPDATE app_reports SET done=2", [])?;
        store
            .db
            .execute("INSERT INTO collectables(collection,n,owner,hold_until) VALUES('1',1,?1,0)", [a])?;
        store.give_badge(a, "team", true)?;
        assert!(store.feature_collectable(b, Some(("1", 1)), cutoff).is_err());
        store.feature_collectable(a, Some(("1", 1)), cutoff)?;
        store.feature_collectable(a, None, cutoff + 1)?;
        let curator = |account| {
            store
                .db
                .query_row("SELECT earned FROM passport_makers WHERE account=?1 AND stamp='curator'", [account], |r| {
                    r.get::<_, u64>(0)
                })
        };
        assert_eq!(curator(a)?, cutoff);
        assert!(matches!(curator(b), Err(rusqlite::Error::QueryReturnedNoRows)));
    }
    badges::refresh(&app)?;
    let mut actual = app.store().badges(a)?;
    actual.sort();
    assert_eq!(actual, ["bughunter", "collector", "early", "referrer", "team", "validator", "verified"]);
    // 167 mining hours plus one fee is short. So is a combined balance one unit below 10k.
    explorer.earned.lock().unwrap().by_epoch.insert(0, vec![(id(1), Income::Mining, 1)]);
    fake.spendable.lock().unwrap()[1].1 += 1;
    badges::refresh(&app)?;
    let mut actual = app.store().badges(a)?;
    actual.sort();
    assert_eq!(
        actual,
        [
            "bughunter",
            "collector",
            "early",
            "holder",
            "referrer",
            "streak",
            "team",
            "validator",
            "verified"
        ]
    );
    assert_eq!(app.store().badges(b)?, ["verified"]);
    let stamps = app.store().passport_pages(a)?;
    assert_eq!(stamps["achievements"], serde_json::json!(actual));
    // A background settlement cannot grant an anniversary. A return can.
    app.store().db.execute("UPDATE accounts SET created=unixepoch('2024-02-29') WHERE id=?1", [a])?;
    let anniversary = 1_740_700_800;
    let returned = || {
        app.store()
            .db
            .query_row("SELECT count(*) FROM passport_makers WHERE stamp='anniversary'", [], |r| r.get::<_, usize>(0))
    };
    app.store().settle_makers(anniversary)?;
    app.passport_visit(a, anniversary - 1)?;
    assert_eq!(returned()?, 0);
    app.passport_visit(a, anniversary)?;
    app.passport_visit(a, anniversary + 1)?;
    assert_eq!(returned()?, 1);
    Ok(())
}
