mod live;
// Independent host for the wallet's real UI. Only the bundled offline Market
// is registered. No wallet profile, credentials, updater or network client.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::Mutex,
};

struct Market {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Market {
    fn start() -> std::io::Result<Self> {
        let binary = std::env::current_exe()?.with_file_name("rays-offline-market");
        let mut child = Command::new(binary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            _child: child,
        })
    }
    fn request(&mut self, request: Value) -> Result<Value, String> {
        let lost = |_: std::io::Error| "Offline Market stopped. Reopen the offline app.".to_owned();
        writeln!(self.input, "{}", request).map_err(lost)?;
        self.input.flush().map_err(lost)?;
        let mut line = String::new();
        self.output.read_line(&mut line).map_err(lost)?;
        let mut response: Value =
            serde_json::from_str(&line).map_err(|_| "Offline Market did not respond.")?;
        if let Some(e) = response["error"].as_str() {
            return Err(e.to_owned());
        }
        Ok(response["ok"].take())
    }
}

#[tauri::command]
fn market_call(
    state: tauri::State<'_, Mutex<Market>>,
    method: String,
    path: String,
    body: Option<Value>,
) -> Result<Value, String> {
    state
        .lock()
        .map_err(|_| "Offline Market failed.")?
        .request(json!({"method":method,"path":path,"body":body}))
}

#[tauri::command]
fn offline_ready(app: tauri::AppHandle, ready: bool, detail: String) {
    if std::env::args().nth(1).as_deref() == Some("--check-webview") {
        eprintln!("Offline WebKit startup: {detail}");
        app.exit(if ready { 0 } else { 1 });
    }
}

pub fn run() {
    let mut market = Market::start().expect("bundled offline Market");
    if std::env::args().nth(1).as_deref() == Some("--check-offline") {
        // Run inside the signed sandbox, without constructing any windows.
        let mut call = |method: &str, path: &str, body: Value| {
            market
                .request(json!({"method":method,"path":path,"body":body}))
                .unwrap()
        };
        assert_eq!(call("GET", "/me/rays", Value::Null)["eligible"], true);
        assert_eq!(
            call("POST", "/community/posts/6/repost", Value::Null)["reposted"],
            true
        );
        call("LOCAL", "switch", json!("Lumi"));
        let rays = call("GET", "/me/rays", Value::Null);
        assert_eq!(rays["events"][0]["kind"], "got_repost");
        assert_eq!(rays["pending"], 3.0);
        call("LOCAL", "reset", Value::Null);
        call("LOCAL", "switch", json!("Lumi"));
        assert_eq!(call("GET", "/me/rays", Value::Null)["pending"], 0.0);
        println!("Offline Market passed eligibility, repost, switch and reset.");
        return;
    }
    let mut context = tauri::generate_context!();
    let source = live::Live::install(&mut context);
    let probe = std::env::args().nth(1).as_deref() == Some("--check-webview");
    if probe {
        let window = &mut context.config_mut().app.windows[0];
        window.visible = false;
        window.focus = false;
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(15));
            eprintln!("Offline WebKit startup timed out");
            std::process::exit(1);
        });
    }
    tauri::Builder::default()
        .setup(move |app| {
            if probe {
                app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
            }
            Ok(())
        })
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("offline")
                .on_navigation(|_, url| {
                    url.scheme() == "tauri" && url.host_str() == Some("localhost")
                })
                .build(),
        )
        .manage(source)
        .manage(Mutex::new(market))
        .invoke_handler(tauri::generate_handler![
            market_call,
            offline_ready,
            live::ui_change
        ])
        .run(context)
        .expect("offline app");
}
