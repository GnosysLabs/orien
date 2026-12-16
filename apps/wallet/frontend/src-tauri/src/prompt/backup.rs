//! Only export the words of a pending backup. The webview supplies neither
//! the file contents nor a destination, and saving never answers the prompt.
use super::{Kind, Prompt, open};
use std::io::Write;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use zeroize::Zeroizing;

const FAILED: &str = "save_failed";
const EXPIRED: &str = "expired";

fn backup(prompt: &Prompt) -> Result<u32, &'static str> {
    match prompt.kind {
        Kind::Backup { account } if account > 0 && prompt.words.len() == 24 => Ok(account),
        _ => Err(EXPIRED),
    }
}

fn contents(prompt: &Prompt) -> Result<Zeroizing<String>, &'static str> {
    use std::fmt::Write;
    let account = backup(prompt)?;
    let mut text = Zeroizing::new(String::with_capacity(1024));
    writeln!(text, "ORIEN Wallet recovery phrase\nAccount {account}\n").unwrap();
    for (index, word) in prompt.words.iter().enumerate() {
        writeln!(text, "{:>2}. {word}", index + 1).unwrap();
    }
    text.push_str("\nAnyone with these 24 words can spend funds from all accounts under this phrase. Keep this file private.\n");
    Ok(text)
}

fn with_prompt<T>(
    id: u64,
    read: impl FnOnce(&Prompt) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    read(&open().get(&id).ok_or(EXPIRED)?.prompt)
}

#[tauri::command]
pub async fn save_backup(app: AppHandle, id: u64) -> Result<bool, &'static str> {
    tauri::async_runtime::spawn_blocking(move || save(&app, id))
        .await
        .map_err(|_| FAILED)?
}

fn save(app: &AppHandle, id: u64) -> Result<bool, &'static str> {
    with_prompt(id, backup)?;
    let Some(file) = app
        .dialog()
        .file()
        .set_file_name("ORIEN Wallet recovery phrase.txt")
        .add_filter("Text", &["txt"])
        .blocking_save_file()
    else {
        return Ok(false);
    };
    // Release the prompt lock during the dialog and check for timeout again.
    let text = with_prompt(id, contents)?;
    write_new(&file.into_path().map_err(|_| FAILED)?, text.as_bytes())?;
    Ok(true)
}

fn write_new(path: &std::path::Path, bytes: &[u8]) -> Result<(), &'static str> {
    // Private on Unix, cleaned up on failure, never replace another backup.
    let mut draft =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(FAILED)?).map_err(|_| FAILED)?;
    draft.write_all(bytes).map_err(|_| FAILED)?;
    draft.as_file().sync_all().map_err(|_| FAILED)?;
    draft
        .persist_noclobber(path)
        .map_err(|e| match e.error.kind() {
            std::io::ErrorKind::AlreadyExists => "exists",
            _ => FAILED,
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_only_a_backup_and_preserve_other_files() {
        let mut prompt = Prompt {
            id: 1,
            kind: Kind::Password,
            title: String::new(),
            detail: String::new(),
            remember: false,
            words: (1..=24).map(|n| format!("sample{n}")).collect(),
        };
        assert!(contents(&prompt).is_err());
        prompt.kind = Kind::Words;
        assert!(contents(&prompt).is_err());
        prompt.kind = Kind::Backup { account: 7 };
        assert_eq!(serde_json::to_value(&prompt).unwrap()["kind"], "backup");
        let text = contents(&prompt).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.txt");
        write_new(&path, text.as_bytes()).unwrap();
        assert_eq!(write_new(&path, b"other"), Err("exists"));
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("Account 7\n\n 1. sample1\n"));
        assert!(saved.contains("24. sample24\n"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        prompt.words.pop();
        assert!(contents(&prompt).is_err());
        assert!(with_prompt(u64::MAX, contents).is_err());
    }
}
