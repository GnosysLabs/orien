/// The mini apps people can add (Discover), or one of them.
pub fn apps_catalog(id: Option<&str>) -> Result<Value, String> {
    let path = match id {
        Some(id) => format!("/api/market/apps/{id}"),
        None => "/api/market/apps".to_string(),
    };
    agent().get(&format!("{}{path}", base())).call().map_err(|error| error.to_string())?.into_json().map_err(|error| error.to_string())
}

/// What the makers say about apps in Discover, in another language (see the
/// Market's translate.rs). The first to ask waits while it is translated.
#[allow(dead_code)] // Wallet 1.x shares this file.
pub fn app_words(ask: &Value) -> Result<Value, String> {
    agent()
        .post(&format!("{}/api/market/app-translations", base()))
        .timeout(Duration::from_secs(90))
        .send_json(ask)
        .map_err(|error| error.to_string())?
        .into_json()
        .map_err(|error| error.to_string())
}

/// A published version of an app, as its zip: at most 50 MB.
pub fn app_package(id: &str, version: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let response = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(300))
        .user_agent(concat!("orien-wallet/", env!("CARGO_PKG_VERSION")))
        .build()
        .get(&format!("{}/api/market/apps/{id}/{version}/package.zip", base()))
        .call()
        .map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    response.into_reader().take((50 << 20) + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() > 50 << 20 {
        return Err("That app is too big.".into());
    }
    Ok(bytes)
}
