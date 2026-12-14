//! Public, read-only Explorer queries. No wallet file, account, cookie or signing session.
use crate::{Result, check_session, contacts};
use serde::Deserialize;
use serde_json::Value;
use std::{io::Read, time::Duration};
use tauri::AppHandle;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Query {
    Overview {},
    Top {},
    Checkpoints { before: u64 },
    Checkpoint { epoch: u64 },
    Address { address: String },
    Names { addresses: Vec<String> },
}

impl Query {
    fn path(&self) -> Result<String> {
        let page = match self {
            Self::Names { addresses } => {
                if !(1..=100).contains(&addresses.len())
                    || !addresses.iter().all(|a| contacts::is_orien(a))
                {
                    return Err("invalid");
                }
                return Ok("market/wallets/lookup".into());
            }
            Self::Overview {} => "overview".into(),
            Self::Top {} => "top".into(),
            Self::Checkpoints { before } => format!("checkpoints?before={before}"),
            Self::Checkpoint { epoch } => format!("checkpoints/{epoch}"),
            Self::Address { address } => {
                if !contacts::is_orien(address) {
                    return Err("invalid");
                }
                format!("address/{}", address.to_ascii_lowercase())
            }
        };
        Ok(format!("explorer/{page}"))
    }
}

fn get(query: Query) -> Result<Value> {
    let url = format!("https://orien.network/api/{}", query.path()?);
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .redirects(0)
        .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
        .build();
    let response = match query {
        Query::Names { mut addresses } => {
            for address in &mut addresses {
                address.make_ascii_lowercase();
            }
            agent
                .post(&url)
                .send_json(serde_json::json!({ "addresses": addresses }))
        }
        _ => agent.get(&url).call(),
    }
    .map_err(|error| match error {
        ureq::Error::Status(404, _) => "not-found",
        _ => "unavailable",
    })?;
    if response.status() != 200 {
        return Err("unavailable");
    }
    serde_json::from_reader(response.into_reader().take(8 * 1024 * 1024)).map_err(|_| "unavailable")
}

#[tauri::command]
pub async fn read_explorer(app: AppHandle, generation: u64, query: Query) -> Result<Value> {
    check_session(app.clone(), generation)?;
    let response = tauri::async_runtime::spawn_blocking(move || get(query))
        .await
        .map_err(|_| "unavailable")?;
    check_session(app, generation)?;
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_only_look_up_a_bounded_page_of_orien_addresses() {
        let batch = |n| {
            Query::Names {
                addresses: vec!["ab".repeat(32); n],
            }
            .path()
        };
        assert_eq!(batch(100).unwrap(), "market/wallets/lookup");
        assert!(batch(101).is_err());
        assert!(batch(0).is_err());
        assert!(
            Query::Names {
                addresses: vec!["not an address".into()]
            }
            .path()
            .is_err()
        );
    }

    #[test]
    fn only_typed_public_pages() {
        assert_eq!(
            Query::Checkpoints { before: 41 }.path().unwrap(),
            "explorer/checkpoints?before=41"
        );
        assert!(
            Query::Address {
                address: "x".repeat(64)
            }
            .path()
            .is_err()
        );
        assert!(serde_json::from_str::<Query>(r#"{"kind":"top","path":"/other"}"#).is_err());
        let query = Query::Address {
            address: "A1".repeat(32),
        };
        assert_eq!(
            query.path().unwrap(),
            format!("explorer/address/{}", "a1".repeat(32))
        );
    }
}
