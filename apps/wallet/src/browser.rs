/// Opens `url` in that browser if it's installed here; false if it isn't.
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub(crate) fn open_in(browser: &str, url: &str) -> bool {
    use std::path::PathBuf;
    use std::process::Command;
    #[cfg(target_os = "macos")]
    {
        let name = match browser {
            "chrome" => "Google Chrome",
            "edge" => "Microsoft Edge",
            "firefox" => "Firefox",
            _ => "Brave Browser",
        };
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let found = [PathBuf::from("/Applications"), home.join("Applications")]
            .into_iter()
            .map(|dir| dir.join(format!("{name}.app")))
            .find(|app| app.exists());
        found.is_some_and(|app| {
            Command::new("open")
                .arg("-a")
                .arg(app)
                .arg(url)
                .spawn()
                .is_ok()
        })
    }
    #[cfg(windows)]
    {
        let inside = match browser {
            "chrome" => r"Google\Chrome\Application\chrome.exe",
            "edge" => r"Microsoft\Edge\Application\msedge.exe",
            "firefox" => r"Mozilla Firefox\firefox.exe",
            _ => r"BraveSoftware\Brave-Browser\Application\brave.exe",
        };
        let found = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(|dir| PathBuf::from(dir).join(inside))
            .find(|exe| exe.exists());
        found.is_some_and(|exe| Command::new(exe).arg(url).spawn().is_ok())
    }
    #[cfg(target_os = "linux")]
    {
        let names: &[&str] = match browser {
            "chrome" => &["google-chrome", "google-chrome-stable"],
            "edge" => &["microsoft-edge", "microsoft-edge-stable"],
            "firefox" => &["firefox"],
            _ => &["brave-browser", "brave"],
        };
        let path = std::env::var_os("PATH").unwrap_or_default();
        let found = names
            .iter()
            .flat_map(|name| std::env::split_paths(&path).map(move |dir| dir.join(name)))
            .find(|exe| exe.is_file());
        found.is_some_and(|exe| Command::new(exe).arg(url).spawn().is_ok())
    }
}
#[cfg(any(target_os = "ios", target_os = "android"))]
pub(crate) fn open_in(_: &str, _: &str) -> bool {
    false
}
