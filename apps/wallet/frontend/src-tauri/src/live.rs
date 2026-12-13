//! Only compiled for the local Live bundle. Keep the embedded UI as a fallback.
use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use tauri::{Builder, Context, Runtime, Url, plugin, utils::config::FrontendDist};

const PORT: &str = "14202";

fn serve(node: &str) -> std::io::Result<Child> {
    let mut child = Command::new(node)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .args(["scripts/live.mjs", PORT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;

    // A port probe could find an unrelated process. Only trust readiness
    // from our own Vite child, and bound the wait before showing the window.
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = tx.send(output.read_line(&mut line).is_ok() && line.trim() == "ready");
        let _ = std::io::copy(&mut output, &mut std::io::sink());
    });
    if rx.recv_timeout(Duration::from_secs(10)) == Ok(true) {
        return Ok(child);
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(std::io::Error::other("Vite did not start"))
}

pub fn configure<R: Runtime>(
    builder: Builder<R>,
    mut context: Context<R>,
) -> (Builder<R>, Context<R>) {
    if context.config().identifier != "network.orien.wallet2.live" {
        return (builder, context);
    }
    let Some(server) = option_env!("ORIEN_LIVE_NODE").and_then(|node| serve(node).ok()) else {
        return (builder, context);
    };
    let url = Url::parse(&format!("http://127.0.0.1:{PORT}/")).unwrap();
    context.config_mut().build.frontend_dist = Some(FrontendDist::Url(url.clone()));

    // Keep stdin open for the lifetime of the app. Refuse a page reload if
    // the server died and a different process took its place.
    let child = RefCell::new(server);
    let guard = plugin::Builder::<R>::new("live")
        .on_navigation(move |view, next| {
            // Mini apps have their own protocol and per-window navigation guard.
            if view.label().starts_with("miniapp-") {
                return true;
            }
            next.origin() == url.origin() && matches!(child.borrow_mut().try_wait(), Ok(None))
        })
        .build();
    (builder.plugin(guard), context)
}
