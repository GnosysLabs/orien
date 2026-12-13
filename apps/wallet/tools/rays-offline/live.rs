// Dev build only. Serve checkout files via Tauri's existing local protocol.
// Never start a server, accept a path from JS, or modify the signed bundle.
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};
use tauri::{
    Assets, Wry,
    utils::assets::{AssetKey, AssetsIter, CspHash, SCRIPT_NONCE_TOKEN},
};

const ROOT: &str = include_str!("ui-root.txt");
type Stamp = Vec<(PathBuf, SystemTime, u64)>;

fn scan(dir: &Path, stamp: &mut Stamp) -> io::Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        if item.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let ty = item.file_type()?;
        if ty.is_dir() {
            scan(&item.path(), stamp)?;
        }
        if ty.is_file() {
            let meta = item.metadata()?;
            stamp.push((item.path(), meta.modified()?, meta.len()));
        }
    }
    Ok(())
}

struct Page {
    html: String,
    shell: blake3::Hash,
    files: Stamp,
    style: std::ops::Range<usize>,
}

impl Page {
    fn read(root: &Path, previous: Option<&Self>) -> Result<Option<Self>, String> {
        let mut files = vec![];
        scan(root, &mut files).map_err(|e| e.to_string())?;
        files.sort_unstable();
        if previous.is_some_and(|page| page.files == files) {
            return Ok(None);
        }
        let index = root.join("index.html");
        if !files.iter().any(|f| f.0 == index) {
            return Err("Waiting for index.html".into());
        }
        let mut html = fs::read_to_string(&index).map_err(|e| e.to_string())?;
        // Use exactly the same offline startup and controls as the bundled copy.
        let rules: Vec<(String, String)> =
            serde_json::from_str(include_str!("rules.json")).unwrap();
        for (old, new) in rules {
            if html.matches(&old).count() != 1 {
                return Err(format!(
                    "Offline adapter needs one match for {}",
                    old.trim()
                ));
            }
            html = html.replacen(&old, &new, 1);
        }
        html = html.replace("localStorage", "sessionStorage").replace(
            "<script>",
            &format!("<script nonce=\"{SCRIPT_NONCE_TOKEN}\">"),
        );
        let start = html.find("<style>").ok_or("Missing wallet styles")? + "<style>".len();
        let end = html[start..]
            .find("</style>")
            .ok_or("Incomplete wallet styles")?
            + start;
        let mut hash = blake3::Hasher::new();
        hash.update(html[..start].as_bytes())
            .update(html[end..].as_bytes());
        for file in &files {
            if file.0 != index {
                hash.update(format!("{file:?}").as_bytes());
            }
        }
        Ok(Some(Self {
            html,
            shell: hash.finalize(),
            files,
            style: start..end,
        }))
    }
}

struct Source {
    root: PathBuf,
    page: Mutex<Option<Page>>,
}

#[derive(Clone, Default)]
pub struct Live(Option<Arc<Source>>);

impl Live {
    pub fn install(context: &mut tauri::Context<Wry>) -> Self {
        if ROOT.is_empty() {
            return Self::default();
        }
        let root = PathBuf::from(ROOT);
        let source = Arc::new(Source {
            root,
            page: Mutex::new(None),
        });
        context.set_assets(Box::new(Checkout(source.clone())));
        Self(Some(source))
    }
}

struct Checkout(Arc<Source>);
impl Assets<Wry> for Checkout {
    fn get(&self, key: &AssetKey) -> Option<Cow<'_, [u8]>> {
        let name = key.as_ref().strip_prefix('/')?;
        if name == "index.html" {
            let mut current = self.0.page.lock().ok()?;
            match Page::read(&self.0.root, current.as_ref()) {
                Ok(Some(page)) => *current = Some(page),
                Err(e) if current.is_none() => {
                    eprintln!("Hot reload: {e}");
                    return Some(Cow::Borrowed(
                        b"Waiting for the wallet UI. Check the source folder and reopen.",
                    ));
                }
                _ => {}
            }
            return Some(Cow::Owned(current.as_ref()?.html.as_bytes().to_vec()));
        }
        let path = self.0.root.join(name).canonicalize().ok()?;
        if !path.starts_with(&self.0.root) || !path.is_file() {
            return None;
        }
        fs::read(path).ok().map(Cow::Owned)
    }
    fn iter(&self) -> Box<AssetsIter<'_>> {
        Box::new(std::iter::empty())
    }
    fn csp_hashes(&self, _: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        Box::new(std::iter::empty())
    }
}

// Poll metadata off the UI thread. Only read the document again after a save.
#[tauri::command]
pub async fn ui_change(live: tauri::State<'_, Live>) -> Result<Value, String> {
    let source = live.0.as_ref().ok_or("Not a development build")?;
    let mut current = source.page.lock().map_err(|_| "UI unavailable")?;
    let Some(next) = Page::read(&source.root, current.as_ref())? else {
        return Ok(Value::Null);
    };
    let update = if current
        .as_ref()
        .is_some_and(|page| page.shell == next.shell)
    {
        json!({"css":&next.html[next.style.clone()]})
    } else {
        json!({"reload":true})
    };
    *current = Some(next);
    Ok(update)
}
