//! Public, read-only Explorer queries. No wallet file, account, cookie or signing session.
use crate::{Result, check_session};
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
}

impl Query {
    fn path(self) -> Result<String> {
        Ok(match self {
            Self::Overview {} => "overview".into(),
            Self::Top {} => "top".into(),
            Self::Checkpoints { before } => format!("checkpoints?before={before}"),
            Self::Checkpoint { epoch } => format!("checkpoints/{epoch}"),
            Self::Address { address } => {
                if address.len() != 64 || !address.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("invalid");
                }
                format!("address/{}", address.to_ascii_lowercase())
            }
        })
    }
}

fn get(query: Query) -> Result<Value> {
    let path = query.path()?;
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .redirects(0)
        .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
        .build();
    let response = agent
        .get(&format!("https://orien.network/api/explorer/{path}"))
        .call()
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
    fn only_typed_public_pages() {
        assert_eq!(
            Query::Checkpoints { before: 41 }.path().unwrap(),
            "checkpoints?before=41"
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
            format!("address/{}", "a1".repeat(32))
        );
    }
}
